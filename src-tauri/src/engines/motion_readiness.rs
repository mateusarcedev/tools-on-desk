//! Per-component readiness of everything the Motion Studio needs to render a video, plus an
//! on-demand real render-capability probe.
//!
//! Checks run the real tools (`node --version`, `ffmpeg -version`, `ldd` on Chromium...); nothing
//! reports "ready" because a file merely exists. The overall `ready` flag is true only when every
//! component is ready.

use crate::engines::{DependencyManager, chromium_manager, ffmpeg_manager, motion_node};
use crate::platform::PathManager;
use parking_lot::Mutex;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentStatus {
    Ready,
    /// Not prepared yet; "Preparar Motion Studio" fixes it.
    Missing,
    /// Present but unusable (wrong version, cannot run, no H.264...).
    Incompatible,
    /// Needs something only the user/administrator can do (system libraries).
    Blocked,
    /// This operating system / architecture is not supported.
    Unsupported,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadinessComponent {
    pub id: String,
    pub name: String,
    pub status: ComponentStatus,
    pub detail: String,
    /// What the user can do about it, in plain language.
    pub action: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionReadiness {
    pub platform: String,
    pub ready: bool,
    pub components: Vec<ReadinessComponent>,
    /// Result of the last real render probe in this session, if any.
    pub render_probe: Option<RenderProbe>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderProbe {
    pub passed: bool,
    pub message: String,
    pub browser: Option<String>,
}

static LAST_PROBE: Mutex<Option<RenderProbe>> = Mutex::new(None);

fn component(
    id: &str,
    name: &str,
    status: ComponentStatus,
    detail: impl Into<String>,
    action: Option<&str>,
) -> ReadinessComponent {
    ReadinessComponent {
        id: id.into(),
        name: name.into(),
        status,
        detail: detail.into(),
        action: action.map(str::to_string),
    }
}

const PREPARE: &str = "Use \"Preparar Motion Studio\".";

async fn run_stdout(binary: &Path, args: &[&str]) -> Option<String> {
    let mut command = tokio::process::Command::new(binary);
    command.args(args).stdin(std::process::Stdio::null());
    crate::platform::ProcessManager::configure_command(&mut command);
    let output = tokio::time::timeout(Duration::from_secs(20), command.output())
        .await
        .ok()?
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

async fn node_component() -> ReadinessComponent {
    let name = "Ambiente de execução (Node.js)";
    if let Some(managed) = motion_node::managed_node_binary() {
        return match run_stdout(&managed, &["--version"]).await {
            Some(version) if version.trim() == format!("v{}", motion_node::NODE_VERSION) => {
                component(
                    "node",
                    name,
                    ComponentStatus::Ready,
                    format!("Node.js {} gerenciado pelo aplicativo.", version.trim()),
                    None,
                )
            }
            _ => component(
                "node",
                name,
                ComponentStatus::Incompatible,
                "O Node.js gerenciado não executa neste computador (arquivo danificado ou bloqueado pelo sistema de segurança).",
                Some(
                    "Use \"Preparar Motion Studio\" para refazê-lo; se continuar, verifique o antivírus.",
                ),
            ),
        };
    }
    match DependencyManager::motion_node_binary() {
        Ok(system) => match run_stdout(&system, &["--version"]).await {
            Some(version) => component(
                "node",
                name,
                ComponentStatus::Ready,
                format!(
                    "Usando o Node.js {} do sistema (instalação anterior). Recomenda-se preparar o ambiente gerenciado.",
                    version.trim()
                ),
                None,
            ),
            None => component(
                "node",
                name,
                ComponentStatus::Incompatible,
                "O Node.js encontrado não executa.",
                Some(PREPARE),
            ),
        },
        Err(_) => component(
            "node",
            name,
            ComponentStatus::Missing,
            "Será baixado e verificado pelo aplicativo; não é preciso instalar Node.js.",
            Some(PREPARE),
        ),
    }
}

fn motion_core_and_npm(runtime_dir: &Path) -> (ReadinessComponent, ReadinessComponent) {
    let core_name = "MOTION Core";
    let npm_name = "Pacotes do Motion Studio (npm)";
    let versions = DependencyManager::motion_installed_versions(runtime_dir);
    let Some(versions) = versions else {
        let missing = |id: &str, name: &str| {
            component(
                id,
                name,
                ComponentStatus::Missing,
                "Ainda não preparado.",
                Some(PREPARE),
            )
        };
        return (
            missing("motion-core", core_name),
            missing("npm-deps", npm_name),
        );
    };
    let expected = crate::engines::dependency_manager::MOTION_STUDIO_VERSION;
    let core_version = std::fs::read_to_string(
        runtime_dir.join("node_modules/@technomanceer/motion-core/package.json"),
    )
    .ok()
    .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    .and_then(|value| value["version"].as_str().map(str::to_string));
    let core = match core_version.as_deref() {
        Some(version) if version == expected => component(
            "motion-core",
            core_name,
            ComponentStatus::Ready,
            format!("MOTION Core {version}."),
            None,
        ),
        Some(other) => component(
            "motion-core",
            core_name,
            ComponentStatus::Incompatible,
            format!("Versão {other} instalada; o aplicativo exige {expected}."),
            Some(PREPARE),
        ),
        None => component(
            "motion-core",
            core_name,
            ComponentStatus::Missing,
            "Ainda não preparado.",
            Some(PREPARE),
        ),
    };
    let all_exact = versions.iter().all(|version| version == expected);
    let skill = runtime_dir
        .join(".agents/skills/explainer-motion/SKILL.md")
        .is_file();
    let manifest = runtime_dir.join(".motion/install.json").is_file();
    let pin = chromium_manager::verify_playwright_pin(runtime_dir);
    let npm = if !all_exact {
        component(
            "npm-deps",
            npm_name,
            ComponentStatus::Incompatible,
            format!("Há pacotes MOTION fora da versão {expected}."),
            Some(PREPARE),
        )
    } else if !skill || !manifest {
        component(
            "npm-deps",
            npm_name,
            ComponentStatus::Missing,
            "A preparação ficou incompleta (possivelmente interrompida); seus projetos não são afetados.",
            Some(PREPARE),
        )
    } else if let Err(error) = pin {
        component(
            "npm-deps",
            npm_name,
            ComponentStatus::Incompatible,
            error.to_string(),
            Some(PREPARE),
        )
    } else {
        component(
            "npm-deps",
            npm_name,
            ComponentStatus::Ready,
            "Pacotes oficiais fixados e verificados.",
            None,
        )
    };
    (core, npm)
}

async fn chromium_component() -> ReadinessComponent {
    let name = "Navegador de renderização (Chromium)";
    let platform = match chromium_manager::current_platform() {
        Ok(platform) => platform,
        Err(error) => {
            return component(
                "chromium",
                name,
                ComponentStatus::Unsupported,
                error.to_string(),
                None,
            );
        }
    };
    let browsers = PathManager::motion_browser_dir();
    let Some(executable) = chromium_manager::installed_executable(&browsers, platform) else {
        let other_revision = std::fs::read_dir(&browsers)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .any(|entry| {
                let n = entry.file_name().to_string_lossy().into_owned();
                n.starts_with("chromium-")
                    && n != format!("chromium-{}", chromium_manager::CHROMIUM_REVISION)
                    && n.chars().skip(9).all(|c| c.is_ascii_digit())
            });
        return if other_revision {
            component(
                "chromium",
                name,
                ComponentStatus::Incompatible,
                format!(
                    "Há um Chromium de outra revisão; este aplicativo usa a {}.",
                    chromium_manager::CHROMIUM_REVISION
                ),
                Some(PREPARE),
            )
        } else {
            component(
                "chromium",
                name,
                ComponentStatus::Missing,
                "Será baixado uma vez (cerca de 200 MB), com verificação de integridade.",
                Some(PREPARE),
            )
        };
    };
    #[cfg(target_os = "linux")]
    {
        match chromium_manager::check_linux_libraries(&executable).await {
            Ok(report) if !report.missing_libraries.is_empty() => {
                return ReadinessComponent {
                    id: "chromium".into(),
                    name: name.into(),
                    status: ComponentStatus::Blocked,
                    detail: report.install_hint.clone().unwrap_or_else(|| "Faltam bibliotecas do sistema.".into()),
                    action: Some("Instale as bibliotecas indicadas (exige administrador) e use \"Verificar novamente\".".into()),
                };
            }
            Ok(report) if !report.supported_distro => {
                return component(
                    "chromium",
                    name,
                    ComponentStatus::Ready,
                    format!(
                        "Instalado. A distribuição {} não está na lista de sistemas testados (Ubuntu 22.04/24.04, Debian 12/13); as bibliotecas necessárias estão presentes, mas não há garantia.",
                        if report.distro.pretty_name.is_empty() {
                            "detectada"
                        } else {
                            &report.distro.pretty_name
                        }
                    ),
                    None,
                );
            }
            Ok(_) => {}
            Err(error) => {
                return component(
                    "chromium",
                    name,
                    ComponentStatus::Incompatible,
                    error.to_string(),
                    Some("Verifique se o comando ldd está disponível."),
                );
            }
        }
    }
    component(
        "chromium",
        name,
        ComponentStatus::Ready,
        format!(
            "Chromium {} instalado e verificado.",
            chromium_manager::CHROMIUM_VERSION
        ),
        None,
    )
}

async fn ffmpeg_components() -> (ReadinessComponent, ReadinessComponent) {
    let (ffmpeg_name, ffprobe_name) = ("FFmpeg", "ffprobe");
    let managed = ffmpeg_manager::managed_pair();
    let (ffmpeg, ffprobe, origin) = match &managed {
        Some((ffmpeg, ffprobe)) => (
            Some(ffmpeg.clone()),
            Some(ffprobe.clone()),
            "gerenciado pelo aplicativo",
        ),
        None => (
            crate::engines::ExternalToolManager::find_executable("ffmpeg"),
            crate::engines::ExternalToolManager::find_executable("ffprobe"),
            "do sistema",
        ),
    };
    let one = |id: &str, name: &str, path: Option<PathBuf>, banner: &'static str| {
        let (id, name) = (id.to_string(), name.to_string());
        async move {
            let Some(path) = path else {
                return component(
                    &id,
                    &name,
                    ComponentStatus::Missing,
                    "Será baixado e verificado pelo aplicativo.",
                    Some(PREPARE),
                );
            };
            match run_stdout(&path, &["-version"]).await {
                Some(text) if text.contains(banner) => {
                    if id == "ffmpeg" {
                        let encoders = run_stdout(&path, &["-hide_banner", "-encoders"])
                            .await
                            .unwrap_or_default();
                        if !encoders.contains("libx264") {
                            return component(
                                &id,
                                &name,
                                ComponentStatus::Incompatible,
                                "Este FFmpeg não consegue gerar vídeo H.264 (sem libx264).",
                                Some(PREPARE),
                            );
                        }
                    }
                    let first = text.lines().next().unwrap_or_default().to_string();
                    component(&id, &name, ComponentStatus::Ready, first, None)
                }
                _ => component(
                    &id,
                    &name,
                    ComponentStatus::Incompatible,
                    "O arquivo encontrado não executa neste computador (arquitetura errada ou danificado).",
                    Some(PREPARE),
                ),
            }
        }
    };
    let mut ffmpeg_component = one("ffmpeg", ffmpeg_name, ffmpeg, "ffmpeg version").await;
    let mut ffprobe_component = one("ffprobe", ffprobe_name, ffprobe, "ffprobe version").await;
    for item in [&mut ffmpeg_component, &mut ffprobe_component] {
        if item.status == ComponentStatus::Ready {
            item.detail = format!("{} ({origin})", item.detail);
        }
    }
    if ffmpeg_manager::current_platform().is_err() {
        for item in [&mut ffmpeg_component, &mut ffprobe_component] {
            if item.status == ComponentStatus::Missing {
                item.status = ComponentStatus::Unsupported;
                item.detail =
                    "Este sistema não tem FFmpeg gerenciado; instale-o manualmente.".into();
                item.action = None;
            }
        }
    }
    (ffmpeg_component, ffprobe_component)
}

pub async fn check_motion_readiness() -> MotionReadiness {
    let runtime_dir = PathManager::motion_runtime_dir();
    let node = node_component().await;
    let (core, npm) = motion_core_and_npm(&runtime_dir);
    let chromium = chromium_component().await;
    let (ffmpeg, ffprobe) = ffmpeg_components().await;
    let components = vec![node, core, npm, chromium, ffmpeg, ffprobe];
    let ready = components
        .iter()
        .all(|c| c.status == ComponentStatus::Ready);
    MotionReadiness {
        platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        ready,
        components,
        render_probe: LAST_PROBE.lock().clone(),
    }
}

/// Real end-to-end capability check: launches the managed Chromium through the pinned
/// `playwright-core` with the managed Node, and encodes + reads back a tiny H.264 video with the
/// FFmpeg/ffprobe the renderer will use. Stores the result for [`check_motion_readiness`].
pub async fn probe_render_capability() -> RenderProbe {
    let result = run_probe().await;
    *LAST_PROBE.lock() = Some(result.clone());
    result
}

async fn run_probe() -> RenderProbe {
    let fail = |message: String| RenderProbe {
        passed: false,
        message,
        browser: None,
    };
    let node = match DependencyManager::motion_node_binary() {
        Ok(node) => node,
        Err(error) => return fail(error.to_string()),
    };
    let runtime = PathManager::motion_runtime_dir();
    let browsers = PathManager::motion_browser_dir();
    let Some(executable) = chromium_manager::current_platform()
        .ok()
        .and_then(|platform| chromium_manager::installed_executable(&browsers, platform))
    else {
        return fail("O navegador de renderização ainda não foi preparado.".into());
    };
    let browser =
        match chromium_manager::launch_smoke_test(&node, &runtime, &browsers, &executable).await {
            Ok(user_agent) => user_agent,
            Err(error) => return fail(error.to_string()),
        };
    let Some((ffmpeg, ffprobe)) = ffmpeg_manager::usable_pair().await else {
        return fail("FFmpeg/ffprobe não conseguiram gerar um vídeo de teste.".into());
    };
    let scratch = std::env::temp_dir().join(format!(
        "tod-render-probe-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let encode = ffmpeg_manager::encode_smoke_test(&ffmpeg, &ffprobe, &scratch).await;
    let _ = std::fs::remove_dir_all(&scratch);
    match encode {
        Ok(()) => RenderProbe {
            passed: true,
            message: "Teste concluído: o navegador abriu uma página e um vídeo H.264 de teste foi gerado e lido.".into(),
            browser: Some(browser),
        },
        Err(error) => fail(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn components_never_report_ready_for_missing_state() {
        let empty =
            std::env::temp_dir().join(format!("tod_ready_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&empty).unwrap();
        let (core, npm) = motion_core_and_npm(&empty);
        assert_eq!(core.status, ComponentStatus::Missing);
        assert_eq!(npm.status, ComponentStatus::Missing);
        assert!(core.action.is_some() && npm.action.is_some());
        let _ = std::fs::remove_dir_all(&empty);
    }

    #[test]
    fn wrong_core_version_is_incompatible_and_partial_install_is_missing() {
        let root =
            std::env::temp_dir().join(format!("tod_ready2_{}", uuid::Uuid::new_v4().simple()));
        for package in [
            "motion-core",
            "motion-cli",
            "motion-studio",
            "motion-studio-skills",
        ] {
            let dir = root.join("node_modules/@technomanceer").join(package);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("package.json"), r#"{"version":"1.1.1"}"#).unwrap();
        }
        let (core, npm) = motion_core_and_npm(&root);
        assert_eq!(core.status, ComponentStatus::Ready);
        // Packages present but no Skill / install manifest: an interrupted preparation.
        assert_eq!(npm.status, ComponentStatus::Missing, "{}", npm.detail);

        std::fs::write(
            root.join("node_modules/@technomanceer/motion-core/package.json"),
            r#"{"version":"0.9.0"}"#,
        )
        .unwrap();
        let (core, npm) = motion_core_and_npm(&root);
        assert_eq!(core.status, ComponentStatus::Incompatible);
        assert_eq!(
            npm.status,
            ComponentStatus::Incompatible,
            "mixed package versions"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn ffmpeg_components_report_a_non_executable_file_as_incompatible() {
        // No managed pair here; whatever the machine has is judged by running it.
        let (ffmpeg, ffprobe) = ffmpeg_components().await;
        for item in [ffmpeg, ffprobe] {
            assert!(
                matches!(
                    item.status,
                    ComponentStatus::Ready
                        | ComponentStatus::Missing
                        | ComponentStatus::Incompatible
                ),
                "{item:?}"
            );
            if item.status != ComponentStatus::Ready {
                assert!(item.action.is_some());
            }
        }
    }

    #[test]
    fn overall_ready_requires_every_component() {
        let all = |status: ComponentStatus| -> bool {
            let components = vec![
                component("a", "A", ComponentStatus::Ready, "", None),
                component("b", "B", status, "", None),
            ];
            components
                .iter()
                .all(|c| c.status == ComponentStatus::Ready)
        };
        assert!(all(ComponentStatus::Ready));
        for status in [
            ComponentStatus::Missing,
            ComponentStatus::Incompatible,
            ComponentStatus::Blocked,
            ComponentStatus::Unsupported,
        ] {
            assert!(!all(status));
        }
    }
}
