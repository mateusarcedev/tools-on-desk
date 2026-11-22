use crate::domain::{
    DependencyInfo, DependencyInstallProgress, DependencyOrigin, DependencyStatus, FirstRunStatus,
    SystemDiagnostics,
};
use crate::error::{AppError, AppResult};
use crate::storage::Db;
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use std::env;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use uuid::Uuid;

pub struct DependencyManager;

pub const MOTION_STUDIO_VERSION: &str = "1.1.1";
const MOTION_STUDIO_PACKAGES: &[&str] = &[
    "@technomanceer/motion-core",
    "@technomanceer/motion-cli",
    "@technomanceer/motion-studio",
    "@technomanceer/motion-studio-skills",
];

impl DependencyManager {
    /// Returns the application-managed directory for external binaries.
    /// Primary: %LOCALAPPDATA%\ToolsOnDesk\binaries
    /// Fallback / Legacy check: %LOCALAPPDATA%\ArceTools\binaries
    pub fn get_managed_binaries_dir() -> PathBuf {
        let dir = crate::utils::PathManager::binaries_dir();
        let _ = fs::create_dir_all(&dir);
        dir
    }

    /// Exact npm specifications used by the managed MOTION runtime.
    pub fn motion_package_install_specs() -> Vec<String> {
        MOTION_STUDIO_PACKAGES
            .iter()
            .map(|package| format!("{package}@{MOTION_STUDIO_VERSION}"))
            .collect()
    }

    /// Pinned `package.json` + `package-lock.json` (npm lockfile v3, SHA-512 `integrity` for every
    /// package). Embedded in the binary so `npm ci` verifies exactly what was reviewed.
    pub const MOTION_RUNTIME_PACKAGE_JSON: &'static str =
        include_str!("../../resources/motion-runtime/package.json");
    pub const MOTION_RUNTIME_LOCKFILE: &'static str =
        include_str!("../../resources/motion-runtime/package-lock.json");

    /// Writes the pinned manifest and lockfile into an install stage.
    pub fn write_motion_runtime_manifest(dir: &Path) -> AppResult<()> {
        fs::write(dir.join("package.json"), Self::MOTION_RUNTIME_PACKAGE_JSON)?;
        fs::write(dir.join("package-lock.json"), Self::MOTION_RUNTIME_LOCKFILE)?;
        Ok(())
    }

    /// `npm ci` installs only what the embedded lockfile pins, verifies every integrity hash, and
    /// never runs lifecycle scripts.
    pub fn motion_npm_install_args(runtime_dir: &Path) -> Vec<OsString> {
        vec![
            OsString::from("ci"),
            OsString::from("--prefix"),
            runtime_dir.as_os_str().to_owned(),
            OsString::from("--ignore-scripts"),
            OsString::from("--no-audit"),
            OsString::from("--no-fund"),
            OsString::from("--global=false"),
        ]
    }

    /// Run the official installer against an app-owned workspace and the MOTION profile only.
    pub fn motion_studio_init_args() -> Vec<String> {
        vec![
            "init".into(),
            "--profile=interactive".into(),
            "--agents=codex".into(),
            // No `--strict`: the installer's own doctor lists Python 3 and a PATH FFmpeg as
            // "required" engines, which ToolsOnDesk does not use (its FFmpeg is managed and the
            // video is assembled in Rust). The app validates what it really needs in
            // `motion_readiness` instead, so a clean machine must not fail here.
            "--json".into(),
        ]
    }

    pub(crate) fn motion_installed_versions(runtime_dir: &Path) -> Option<Vec<String>> {
        MOTION_STUDIO_PACKAGES
            .iter()
            .map(|package| {
                let package_path = runtime_dir
                    .join("node_modules")
                    .join(package)
                    .join("package.json");
                let data = fs::read_to_string(package_path).ok()?;
                let value: serde_json::Value = serde_json::from_str(&data).ok()?;
                value.get("version")?.as_str().map(str::to_owned)
            })
            .collect()
    }

    /// True when the pinned Chromium revision is completely installed.
    fn motion_browser_ready(browser_dir: &Path) -> bool {
        crate::engines::chromium_manager::current_platform()
            .ok()
            .and_then(|platform| {
                crate::engines::chromium_manager::installed_executable(browser_dir, platform)
            })
            .is_some()
    }

    /// Reports whether the app-managed runtime has all exact packages, Skill, and browser files.
    pub fn is_motion_studio_installed() -> bool {
        let runtime_dir = crate::platform::PathManager::motion_runtime_dir();
        let versions = Self::motion_installed_versions(&runtime_dir);
        let packages_ready = versions
            .as_ref()
            .map(|versions| {
                versions
                    .iter()
                    .all(|version| version == MOTION_STUDIO_VERSION)
            })
            .unwrap_or(false);
        let manifest_path = runtime_dir.join(".motion").join("install.json");
        let manifest_ready = fs::read_to_string(manifest_path)
            .ok()
            .and_then(|data| serde_json::from_str::<serde_json::Value>(&data).ok())
            .and_then(|manifest| manifest.get("status")?.as_str().map(str::to_owned))
            .map(|status| status == "complete")
            .unwrap_or(false);
        packages_ready
            && manifest_ready
            && Self::motion_node_binary().is_ok()
            && runtime_dir
                .join(".agents")
                .join("skills")
                .join("explainer-motion")
                .join("SKILL.md")
                .is_file()
            && Self::motion_browser_ready(&crate::platform::PathManager::motion_browser_dir())
    }

    /// True when every pinned package is present but no Node.js (managed or legacy) can run them.
    fn packages_present_without_node(_runtime_dir: &Path, versions: &Option<Vec<String>>) -> bool {
        versions
            .as_ref()
            .is_some_and(|values| values.iter().all(|v| v == MOTION_STUDIO_VERSION))
            && Self::motion_node_binary().is_err()
    }

    pub async fn inspect_motion_studio() -> DependencyInfo {
        let runtime_dir = crate::platform::PathManager::motion_runtime_dir();
        let browser_dir = crate::platform::PathManager::motion_browser_dir();
        let versions = Self::motion_installed_versions(&runtime_dir);
        let all_exact = versions
            .as_ref()
            .map(|values| {
                values
                    .iter()
                    .all(|version| version == MOTION_STUDIO_VERSION)
            })
            .unwrap_or(false);
        let installed = Self::is_motion_studio_installed();
        let now = chrono::Utc::now().to_rfc3339();
        let status = if installed {
            DependencyStatus::Ready
        } else if versions.is_some() && !all_exact {
            DependencyStatus::Incompatible
        } else {
            DependencyStatus::NotInstalled
        };
        let detail = if installed {
            None
        } else if versions.is_some() && !all_exact {
            Some("Há pacotes MOTION em versões divergentes da versão gerenciada 1.1.1.".to_string())
        } else if Self::packages_present_without_node(&runtime_dir, &versions) {
            Some("Falta o ambiente de execução (Node.js) do Motion Studio. Use \"Preparar Motion Studio\" para concluir; nada precisa ser instalado manualmente.".to_string())
        } else if runtime_dir.exists() || browser_dir.exists() {
            Some("A preparação do Motion Studio ficou incompleta (possivelmente interrompida). Use \"Preparar Motion Studio\" para continuar; seus projetos não são afetados.".to_string())
        } else {
            None
        };

        DependencyInfo {
            id: "motion-studio".into(),
            name: "MOTION Studio".into(),
            description:
                "Motor local de renderização determinística, composição e QA de motion design"
                    .into(),
            category: "creative".into(),
            status,
            version: if installed {
                Some(MOTION_STUDIO_VERSION.into())
            } else {
                None
            },
            latest_version: Some(MOTION_STUDIO_VERSION.into()),
            origin: if runtime_dir.exists() {
                DependencyOrigin::Managed
            } else {
                DependencyOrigin::Unknown
            },
            path: Some(runtime_dir.to_string_lossy().to_string()),
            is_managed: true,
            can_install: !installed,
            can_update: installed || versions.is_some(),
            can_remove: runtime_dir.exists() || browser_dir.exists(),
            download_size_bytes: None,
            installed_size_bytes: None,
            last_checked_at: Some(now),
            error_message: detail,
        }
    }

    fn find_node_binary() -> AppResult<PathBuf> {
        crate::engines::ExternalToolManager::find_executable("node").ok_or_else(|| {
            AppError::Dependency(
                "Node.js >=20 é obrigatório para instalar o MOTION Studio localmente.".into(),
            )
        })
    }

    /// Resolves the Node runtime used to launch app-managed MOTION packages.
    ///
    /// Order: the app-managed Node.js (pinned, verified) first; otherwise a system Node.js, which
    /// only exists to keep runtimes installed by older app versions working.
    pub fn motion_node_binary() -> AppResult<PathBuf> {
        if let Some(managed) = crate::engines::motion_node::managed_node_binary() {
            return Ok(managed);
        }
        Self::find_node_binary().map_err(|_| {
            AppError::Dependency(
                "O ambiente de execução do Motion Studio ainda não foi preparado. Abra o Setup e escolha \"Preparar Motion Studio\".".into(),
            )
        })
    }

    pub fn resolve_npm_cli(node_binary: &Path) -> AppResult<PathBuf> {
        let mut candidates = Vec::new();
        if let Some(parent) = node_binary.parent() {
            candidates.push(parent.join("node_modules/npm/bin/npm-cli.js"));
            candidates.push(parent.join("../lib/node_modules/npm/bin/npm-cli.js"));
            candidates.push(parent.join("../lib/node_modules/npm/bin/npm-prefix.js"));
        }

        if let Some(path_value) = env::var_os("PATH") {
            for directory in env::split_paths(&path_value) {
                #[cfg(windows)]
                let names = ["npm.cmd", "npm.exe", "npm"];
                #[cfg(not(windows))]
                let names = ["npm", "npm.cmd", "npm.exe"];
                for name in names {
                    let candidate = directory.join(name);
                    if !candidate.is_file() {
                        continue;
                    }
                    if let Ok(real) = fs::canonicalize(&candidate) {
                        if real.extension().is_some_and(|extension| extension == "js") {
                            candidates.push(real);
                        }
                    }
                    candidates.push(directory.join("node_modules/npm/bin/npm-cli.js"));
                }
            }
        }

        candidates
            .into_iter()
            .find(|candidate| candidate.is_file())
            .ok_or_else(|| AppError::Dependency("Não foi possível localizar o npm-cli.js junto do Node.js; instale Node.js com npm.".into()))
    }

    fn emit_motion_progress(app: Option<&AppHandle>, phase: &str, percentage: f64, message: &str) {
        if let Some(app) = app {
            let _ = app.emit(
                "dependency-install-progress",
                DependencyInstallProgress {
                    dependency_id: "motion-studio".into(),
                    phase: phase.into(),
                    bytes_downloaded: 0,
                    total_bytes: None,
                    percentage,
                    message: message.into(),
                },
            );
        }
    }

    async fn run_motion_command(
        app: Option<&AppHandle>,
        cancel: &Arc<AtomicBool>,
        node_binary: &Path,
        args: &[OsString],
        cwd: &Path,
        browser_dir: Option<&Path>,
        phase: &str,
        percentage: f64,
        message: &str,
    ) -> AppResult<String> {
        if cancel.load(Ordering::SeqCst) {
            return Err(AppError::Canceled);
        }

        let mut command = Command::new(node_binary);
        command
            .args(args)
            .current_dir(cwd)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(browser_dir) = browser_dir {
            command.env("PLAYWRIGHT_BROWSERS_PATH", browser_dir);
            command.env("MOTION_DISABLE_SYSTEM_BROWSERS", "1");
        }
        command.env("npm_config_global", "false");
        command.env("npm_config_update_notifier", "false");
        command.env(
            "npm_config_cache",
            crate::platform::PathManager::motion_npm_cache_dir(),
        );
        if let Some(node_dir) = node_binary.parent() {
            crate::engines::motion_node::prepend_to_path(&mut command, &[node_dir.to_path_buf()]);
        }
        crate::platform::ProcessManager::configure_command(&mut command);
        let mut child = command.spawn().map_err(|error| {
            AppError::Dependency(format!("Falha ao iniciar etapa MOTION ({phase}): {error}"))
        })?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::Dependency("Saída do processo MOTION indisponível.".into()))?;
        let stderr = child.stderr.take().ok_or_else(|| {
            AppError::Dependency("Erros do processo MOTION indisponíveis.".into())
        })?;
        let stdout_task = tokio::spawn(async move {
            let mut reader = stdout;
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes).await.map(|_| bytes)
        });
        let stderr_task = tokio::spawn(async move {
            let mut reader = stderr;
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes).await.map(|_| bytes)
        });

        let status = loop {
            if cancel.load(Ordering::SeqCst) {
                let _ = crate::platform::ProcessManager::terminate_process_tree(&mut child).await;
                stdout_task.abort();
                stderr_task.abort();
                return Err(AppError::Canceled);
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    Self::emit_motion_progress(app, phase, percentage, message);
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                Err(error) => {
                    let _ =
                        crate::platform::ProcessManager::terminate_process_tree(&mut child).await;
                    stdout_task.abort();
                    stderr_task.abort();
                    return Err(AppError::Dependency(format!(
                        "Falha ao monitorar processo MOTION: {error}"
                    )));
                }
            }
        };
        let stdout = stdout_task
            .await
            .map_err(|error| {
                AppError::Dependency(format!("Falha ao coletar saída MOTION: {error}"))
            })?
            .map_err(|error| AppError::Dependency(format!("Falha ao ler saída MOTION: {error}")))?;
        let stderr = stderr_task
            .await
            .map_err(|error| {
                AppError::Dependency(format!("Falha ao coletar erros MOTION: {error}"))
            })?
            .map_err(|error| AppError::Dependency(format!("Falha ao ler erros MOTION: {error}")))?;
        let stdout = String::from_utf8_lossy(&stdout).into_owned();
        let stderr = String::from_utf8_lossy(&stderr).into_owned();
        if !status.success() {
            let details = if stderr.trim().is_empty() {
                stdout.trim()
            } else {
                stderr.trim()
            };
            let tail = details
                .lines()
                .rev()
                .take(12)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n");
            return Err(AppError::Dependency(format!(
                "Etapa MOTION falhou ({phase}, código {:?}): {tail}",
                status.code()
            )));
        }
        Ok(stdout)
    }

    fn ensure_managed_directory_parent(path: &Path, expected_parent: &Path) -> AppResult<()> {
        let metadata = fs::symlink_metadata(path);
        if let Ok(metadata) = metadata {
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(AppError::Dependency(format!(
                    "Caminho gerenciado MOTION inválido: {:?}",
                    path
                )));
            }
            let actual_parent = path
                .parent()
                .and_then(|parent| fs::canonicalize(parent).ok());
            let expected = fs::canonicalize(expected_parent).ok();
            if actual_parent != expected {
                return Err(AppError::Dependency(format!(
                    "Caminho MOTION está fora do diretório gerenciado: {:?}",
                    path
                )));
            }
        }
        Ok(())
    }

    fn swap_managed_directory(
        stage: &Path,
        target: &Path,
        root: &Path,
    ) -> AppResult<Option<PathBuf>> {
        let root_real = fs::canonicalize(root)?;
        let stage_parent = stage
            .parent()
            .and_then(|parent| fs::canonicalize(parent).ok());
        let target_parent = target
            .parent()
            .and_then(|parent| fs::canonicalize(parent).ok());
        if stage_parent.as_ref() != Some(&root_real) || target_parent.as_ref() != Some(&root_real) {
            return Err(AppError::Dependency(
                "A instalação MOTION temporária não está no diretório gerenciado.".into(),
            ));
        }
        Self::ensure_managed_directory_parent(target, root)?;
        let backup = if target.exists() {
            let backup_path = root.join(format!(".backup-{}", Uuid::new_v4()));
            fs::rename(target, &backup_path)?;
            Some(backup_path)
        } else {
            None
        };
        if let Err(error) = fs::rename(stage, target) {
            if let Some(backup_path) = &backup {
                let _ = fs::rename(backup_path, target);
            }
            return Err(AppError::Dependency(format!(
                "Falha ao ativar instalação MOTION: {error}"
            )));
        }
        Ok(backup)
    }

    fn rollback_managed_swap(target: &Path, backup: Option<&Path>) -> AppResult<()> {
        if target.exists() {
            fs::remove_dir_all(target)?;
        }
        if let Some(backup) = backup {
            fs::rename(backup, target)?;
        }
        Ok(())
    }

    /// Installs MOTION Studio and its matching Playwright Chromium in isolated app-owned paths.
    pub async fn install_motion_studio(
        app: Option<&AppHandle>,
        cancel: Arc<AtomicBool>,
    ) -> AppResult<()> {
        match Self::run_motion_install(app, cancel).await {
            Ok(()) => {
                Self::emit_motion_progress(
                    app,
                    "completed",
                    100.0,
                    "MOTION Studio 1.1.1 e Chromium gerenciado estão prontos.",
                );
                Ok(())
            }
            Err(error) => {
                let phase = if matches!(error, AppError::Canceled) {
                    "cancelled"
                } else {
                    "failed"
                };
                Self::emit_motion_progress(app, phase, 0.0, &error.to_string());
                Err(error)
            }
        }
    }

    async fn run_motion_install(app: Option<&AppHandle>, cancel: Arc<AtomicBool>) -> AppResult<()> {
        let runtime_root = crate::platform::PathManager::motion_runtime_root_dir();
        let browser_root = crate::platform::PathManager::motion_browser_root_dir();
        for dir in [&runtime_root, &browser_root] {
            fs::create_dir_all(dir).map_err(|error| {
                AppError::Dependency(format!(
                    "Não foi possível gravar na pasta do aplicativo ({}): {error}. Verifique as permissões e o espaço em disco.",
                    dir.display()
                ))
            })?;
        }
        let _lock =
            crate::engines::managed_archive::InstallLock::acquire(&runtime_root, "motion-runtime")?;
        crate::engines::managed_archive::cleanup_stale(
            &runtime_root,
            &["runtime-staging-"],
            Duration::from_secs(3600),
        );
        let runtime_stage = runtime_root.join(format!("runtime-staging-{}", Uuid::new_v4()));
        fs::create_dir(&runtime_stage)?;

        let install_result: AppResult<()> = async {
            Self::emit_motion_progress(app, "validating", 2.0, "Preparando o Motion Studio...");
            // Managed, pinned and hash-verified Node.js: the user never installs Node or npm.
            let node_binary =
                crate::engines::motion_node::ensure_managed_node(app, cancel.clone(), (3.0, 14.0))
                    .await?;
            let npm_cli = Self::resolve_npm_cli(&node_binary)?;

            Self::write_motion_runtime_manifest(&runtime_stage)?;
            let mut npm_args = vec![
                npm_cli.as_os_str().to_owned(),
            ];
            npm_args.extend(Self::motion_npm_install_args(&runtime_stage));
            Self::run_motion_command(
                app,
                &cancel,
                &node_binary,
                &npm_args,
                &runtime_stage,
                None,
                "downloading",
                15.0,
                "Baixando os pacotes do Motion Studio (versões fixas, integridade verificada)...",
            )
            .await?;

            let expected_versions = Self::motion_installed_versions(&runtime_stage)
                .ok_or_else(|| AppError::Dependency("A instalação npm não gravou os metadados dos pacotes MOTION.".into()))?;
            if expected_versions.iter().any(|version| version != MOTION_STUDIO_VERSION) {
                return Err(AppError::Dependency(format!("Versões npm divergentes; esperado MOTION {MOTION_STUDIO_VERSION}: {expected_versions:?}")));
            }

            // The Chromium pin must match what the installed playwright-core expects.
            crate::engines::chromium_manager::verify_playwright_pin(&runtime_stage)?;
            let browser_dir = crate::platform::PathManager::motion_browser_dir();
            Self::emit_motion_progress(app, "downloading", 18.0, "Baixando o navegador de renderização (Chromium) com verificação de integridade...");
            crate::engines::chromium_manager::ensure_managed_chromium(
                app,
                cancel.clone(),
                (18.0, 70.0),
                "motion-studio",
            )
            .await?;

            // FFmpeg/ffprobe: keep a working system install untouched, otherwise prepare the
            // pinned, hash-verified ones in the app's own directory.
            if crate::engines::ffmpeg_manager::usable_pair().await.is_none() {
                Self::emit_motion_progress(app, "downloading", 70.0, "Baixando FFmpeg e ffprobe com verificação de integridade...");
                crate::engines::ffmpeg_manager::ensure_managed_ffmpeg(
                    app,
                    cancel.clone(),
                    (70.0, 88.0),
                    "motion-studio",
                )
                .await?;
            }

            let installer = runtime_stage.join("node_modules/@technomanceer/motion-studio/bin/motion-studio.mjs");
            let init_args = Self::motion_studio_init_args();
            let mut installer_args = vec![installer.as_os_str().to_owned()];
            installer_args.extend(init_args.into_iter().map(OsString::from));
            Self::run_motion_command(
                app,
                &cancel,
                &node_binary,
                &installer_args,
                &runtime_stage,
                Some(&browser_dir),
                "installing",
                90.0,
                "Instalando somente o perfil oficial interactive, incluindo explainer-motion, no workspace isolado...",
            )
            .await?;

            let cli = runtime_stage.join("node_modules/@technomanceer/motion-cli/bin/motion.mjs");
            let version = Self::run_motion_command(
                app,
                &cancel,
                &node_binary,
                &[cli.as_os_str().to_owned(), OsString::from("--version")],
                &runtime_stage,
                Some(&browser_dir),
                "validating",
                94.0,
                "Validando a versão instalada do MOTION CLI...",
            )
            .await?;
            if !version.contains(MOTION_STUDIO_VERSION) {
                return Err(AppError::Dependency(format!("O MOTION CLI respondeu uma versão inesperada: {}", version.trim())));
            }

            let skill = runtime_stage.join(".agents/skills/explainer-motion/SKILL.md");
            let manifest_path = runtime_stage.join(".motion/install.json");
            if !skill.is_file() || !manifest_path.is_file() || !Self::motion_browser_ready(&browser_dir) {
                return Err(AppError::Dependency("A validação do MOTION falhou: Skill explainer-motion, manifesto ou Chromium ausente.".into()));
            }
            Self::emit_motion_progress(app, "validating", 96.0, "Pacotes, Skill e Chromium validados; ativando os diretórios locais...");

            let runtime_dir = crate::platform::PathManager::motion_runtime_dir();
            let runtime_backup = Self::swap_managed_directory(&runtime_stage, &runtime_dir, &runtime_root)?;
            if let Some(backup) = runtime_backup {
                let _ = fs::remove_dir_all(backup);
            }

            if !Self::is_motion_studio_installed() {
                return Err(AppError::Dependency("A verificação final da instalação gerenciada MOTION falhou.".into()));
            }
            Ok(())
        }
        .await;

        if install_result.is_err() {
            let _ = fs::remove_dir_all(&runtime_stage);
        }
        install_result
    }

    /// Checks write permissions in a directory by creating and deleting a temporary file.
    pub fn check_directory_write_permission(dir: &Path) -> bool {
        crate::platform::PlatformSystem::check_directory_write_permission(dir)
    }

    /// Retrieves available free disk space on the drive in megabytes.
    pub fn get_available_disk_space_mb(dir: &Path) -> u64 {
        crate::platform::PlatformSystem::get_available_disk_space_mb(dir)
    }

    /// Tests internet connectivity with a fast timeout (2.5 seconds).
    pub async fn check_internet_connection() -> bool {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_millis(2500))
            .build();

        if let Ok(c) = client {
            // Check reliable endpoints
            if let Ok(res) = c.head("https://www.google.com").send().await {
                if res.status().is_success() || res.status().is_redirection() {
                    return true;
                }
            }
            if let Ok(res) = c.head("https://github.com").send().await {
                if res.status().is_success() || res.status().is_redirection() {
                    return true;
                }
            }
        }
        false
    }

    /// Gathers complete system diagnostics and component statuses.
    pub async fn get_system_diagnostics(db: Option<&Db>) -> SystemDiagnostics {
        let binaries_dir = Self::get_managed_binaries_dir();
        let has_write_perm = Self::check_directory_write_permission(&binaries_dir);
        let disk_space_mb = Self::get_available_disk_space_mb(&binaries_dir);
        let internet = Self::check_internet_connection().await;

        let os_info = crate::platform::PlatformSystem::get_os_info();
        let wv_info = crate::platform::PlatformSystem::get_webview_info();

        let dependencies = Self::check_all_dependencies(db).await;
        let app_data = crate::platform::PathManager::app_root_dir()
            .to_string_lossy()
            .to_string();

        let wv_ver_str = wv_info.version.unwrap_or_else(|| "Embedded".to_string());

        SystemDiagnostics {
            os_version: os_info.formatted_version,
            arch: os_info.arch,
            webview2_available: wv_info.available,
            webview2_version: Some(format!("{} ({})", wv_info.backend, wv_ver_str)),
            app_data_path: app_data,
            binaries_path: binaries_dir.to_string_lossy().to_string(),
            has_write_permission: has_write_perm,
            available_disk_space_mb: disk_space_mb,
            internet_connected: internet,
            dependencies,
        }
    }

    /// Checks the status of all dependencies.
    pub async fn check_all_dependencies(db: Option<&Db>) -> Vec<DependencyInfo> {
        let ffmpeg = Self::inspect_tool(
            "ffmpeg",
            "FFmpeg Multimídia",
            "Conversão, compressão e recorte de áudio e vídeo",
            "audio_video",
        )
        .await;
        let ffprobe = Self::inspect_tool(
            "ffprobe",
            "ffprobe Inspector",
            "Inspeção técnica de metadados, codecs e durações de mídia",
            "audio_video",
        )
        .await;
        let ytdlp = Self::inspect_tool(
            "yt-dlp",
            "yt-dlp Downloader",
            "Motor de download de fontes permitidas sem quebra de DRM",
            "download",
        )
        .await;
        let libreoffice = Self::inspect_libreoffice(db).await;
        let wv_info = crate::platform::PlatformSystem::get_webview_info();
        let webview_desc = format!(
            "Ambiente de renderização visual da interface de usuário ({})",
            wv_info.backend
        );
        let webview2 = DependencyInfo {
            id: "webview2".to_string(),
            name: format!("{} Runtime", wv_info.backend),
            description: webview_desc,
            category: "system".to_string(),
            status: DependencyStatus::Ready,
            version: wv_info.version,
            latest_version: None,
            origin: DependencyOrigin::SystemPath,
            path: None,
            is_managed: false,
            can_install: false,
            can_update: false,
            can_remove: false,
            download_size_bytes: None,
            installed_size_bytes: None,
            last_checked_at: Some(chrono::Utc::now().to_rfc3339()),
            error_message: None,
        };

        let motion_studio = Self::inspect_motion_studio().await;
        vec![ffmpeg, ffprobe, ytdlp, libreoffice, webview2, motion_studio]
    }

    /// Inspects an external tool using find_executable with origin classification and version checking.
    pub async fn inspect_tool(
        binary_name: &str,
        display_name: &str,
        description: &str,
        category: &str,
    ) -> DependencyInfo {
        let exe_name = if cfg!(windows) && !binary_name.ends_with(".exe") {
            format!("{}.exe", binary_name)
        } else {
            binary_name.to_string()
        };

        let managed_dir = Self::get_managed_binaries_dir();
        let managed_path = managed_dir.join(&exe_name);

        let (found_path, origin, is_managed) = if managed_path.is_file() {
            (Some(managed_path), DependencyOrigin::Managed, true)
        } else if let Some(p) = crate::engines::ExternalToolManager::find_executable(binary_name) {
            let p_str = p.to_string_lossy().to_lowercase();
            let orig = if p_str.contains("winget") {
                DependencyOrigin::WinGet
            } else if p_str.contains("binaries") && p_str.contains("arcetools") {
                DependencyOrigin::Managed
            } else {
                DependencyOrigin::SystemPath
            };
            let managed = orig == DependencyOrigin::Managed;
            (Some(p), orig, managed)
        } else {
            (None, DependencyOrigin::Unknown, false)
        };

        let now = chrono::Utc::now().to_rfc3339();

        if let Some(path) = found_path {
            // Verify tool functionality with controlled command
            let arg = if binary_name == "yt-dlp" {
                "--version"
            } else {
                "-version"
            };
            let mut cmd = Command::new(&path);
            cmd.arg(arg);
            crate::platform::ProcessManager::configure_command(&mut cmd);

            match tokio::time::timeout(Duration::from_secs(4), cmd.output()).await {
                Ok(Ok(output)) if output.status.success() => {
                    let out_str = String::from_utf8_lossy(&output.stdout);
                    let first_line = out_str.lines().next().unwrap_or("").trim().to_string();
                    let ver = if binary_name == "yt-dlp" {
                        first_line
                    } else {
                        first_line
                            .split_whitespace()
                            .nth(2)
                            .unwrap_or(&first_line)
                            .to_string()
                    };

                    let file_size = fs::metadata(&path).map(|m| m.len()).ok();

                    DependencyInfo {
                        id: binary_name.to_string(),
                        name: display_name.to_string(),
                        description: description.to_string(),
                        category: category.to_string(),
                        status: DependencyStatus::Ready,
                        version: Some(ver),
                        latest_version: None,
                        origin,
                        path: Some(path.to_string_lossy().to_string()),
                        is_managed,
                        can_install: false,
                        can_update: binary_name == "yt-dlp",
                        can_remove: is_managed,
                        download_size_bytes: None,
                        installed_size_bytes: file_size,
                        last_checked_at: Some(now),
                        error_message: None,
                    }
                }
                Ok(Ok(output)) => DependencyInfo {
                    id: binary_name.to_string(),
                    name: display_name.to_string(),
                    description: description.to_string(),
                    category: category.to_string(),
                    status: DependencyStatus::CheckFailed,
                    version: None,
                    latest_version: None,
                    origin,
                    path: Some(path.to_string_lossy().to_string()),
                    is_managed,
                    can_install: false,
                    can_update: false,
                    can_remove: is_managed,
                    download_size_bytes: None,
                    installed_size_bytes: None,
                    last_checked_at: Some(now),
                    error_message: Some(format!(
                        "O executável retornou código de erro: {}",
                        output.status
                    )),
                },
                Ok(Err(e)) => DependencyInfo {
                    id: binary_name.to_string(),
                    name: display_name.to_string(),
                    description: description.to_string(),
                    category: category.to_string(),
                    status: DependencyStatus::CheckFailed,
                    version: None,
                    latest_version: None,
                    origin,
                    path: Some(path.to_string_lossy().to_string()),
                    is_managed,
                    can_install: false,
                    can_update: false,
                    can_remove: is_managed,
                    download_size_bytes: None,
                    installed_size_bytes: None,
                    last_checked_at: Some(now),
                    error_message: Some(format!("Falha ao iniciar o processo: {}", e)),
                },
                Err(_) => DependencyInfo {
                    id: binary_name.to_string(),
                    name: display_name.to_string(),
                    description: description.to_string(),
                    category: category.to_string(),
                    status: DependencyStatus::CheckFailed,
                    version: None,
                    latest_version: None,
                    origin,
                    path: Some(path.to_string_lossy().to_string()),
                    is_managed,
                    can_install: false,
                    can_update: false,
                    can_remove: is_managed,
                    download_size_bytes: None,
                    installed_size_bytes: None,
                    last_checked_at: Some(now),
                    error_message: Some(
                        "A verificação excedeu o tempo limite de 4 segundos.".to_string(),
                    ),
                },
            }
        } else {
            // Not installed
            let dl_size = match binary_name {
                "ffmpeg" | "ffprobe" => Some(35 * 1024 * 1024), // ~35 MB zip
                "yt-dlp" => Some(18 * 1024 * 1024),             // ~18 MB exe
                _ => None,
            };

            DependencyInfo {
                id: binary_name.to_string(),
                name: display_name.to_string(),
                description: description.to_string(),
                category: category.to_string(),
                status: DependencyStatus::NotInstalled,
                version: None,
                latest_version: None,
                origin: DependencyOrigin::Unknown,
                path: None,
                is_managed: false,
                can_install: true,
                can_update: false,
                can_remove: false,
                download_size_bytes: dl_size,
                installed_size_bytes: None,
                last_checked_at: Some(now),
                error_message: None,
            }
        }
    }

    /// Inspects LibreOffice status, taking into account any custom path set by user.
    pub async fn inspect_libreoffice(db: Option<&Db>) -> DependencyInfo {
        let now = chrono::Utc::now().to_rfc3339();

        // 1. Check custom path preference if DB is provided
        if let Some(database) = db {
            if let Ok(Some(custom_path)) = database.get_preference("custom_libreoffice_path") {
                let p = PathBuf::from(&custom_path);
                if p.is_file() {
                    let mut cmd = Command::new(&p);
                    cmd.arg("--version");
                    crate::platform::ProcessManager::configure_command(&mut cmd);
                    if let Ok(Ok(output)) =
                        tokio::time::timeout(Duration::from_secs(3), cmd.output()).await
                    {
                        if output.status.success() {
                            let ver = String::from_utf8_lossy(&output.stdout).trim().to_string();
                            return DependencyInfo {
                                id: "libreoffice".to_string(),
                                name: "LibreOffice Headless".to_string(),
                                description: "Necessário para conversões fiéis de documentos do Word (.docx) para PDF".to_string(),
                                category: "documents".to_string(),
                                status: DependencyStatus::Ready,
                                version: Some(ver),
                                latest_version: None,
                                origin: DependencyOrigin::CustomPath,
                                path: Some(custom_path),
                                is_managed: false,
                                can_install: false,
                                can_update: false,
                                can_remove: false,
                                download_size_bytes: None,
                                installed_size_bytes: None,
                                last_checked_at: Some(now),
                                error_message: None,
                            };
                        }
                    }
                }
            }
        }

        // 2. Standard system locations
        let status = crate::engines::DocumentEngine::check_libreoffice();
        if status.is_available {
            DependencyInfo {
                id: "libreoffice".to_string(),
                name: "LibreOffice Headless".to_string(),
                description:
                    "Necessário para conversões fiéis de documentos do Word (.docx) para PDF"
                        .to_string(),
                category: "documents".to_string(),
                status: DependencyStatus::Ready,
                version: status.version,
                latest_version: None,
                origin: DependencyOrigin::SystemPath,
                path: status.path,
                is_managed: false,
                can_install: false,
                can_update: false,
                can_remove: false,
                download_size_bytes: None,
                installed_size_bytes: None,
                last_checked_at: Some(now),
                error_message: None,
            }
        } else {
            DependencyInfo {
                id: "libreoffice".to_string(),
                name: "LibreOffice Headless".to_string(),
                description: "Necessário para conversões fiéis de documentos do Word (.docx) para PDF (opcional)".to_string(),
                category: "documents".to_string(),
                status: DependencyStatus::Optional,
                version: None,
                latest_version: None,
                origin: DependencyOrigin::Unknown,
                path: None,
                is_managed: false,
                can_install: true,
                can_update: false,
                can_remove: false,
                download_size_bytes: Some(300 * 1024 * 1024),
                installed_size_bytes: None,
                last_checked_at: Some(now),
                error_message: None,
            }
        }
    }

    /// Securely downloads a file with progress reporting, hash verification and cancellation support.
    pub async fn download_file_with_progress(
        url: &str,
        dest_file: &Path,
        expected_sha256: Option<&str>,
        max_bytes: u64,
        app_handle: Option<&AppHandle>,
        dep_id: &str,
        cancel_token: Arc<AtomicBool>,
    ) -> AppResult<String> {
        Self::download_file_mapped(
            url,
            dest_file,
            expected_sha256,
            max_bytes,
            app_handle,
            dep_id,
            cancel_token,
            None,
            "Baixando componente...",
        )
        .await
    }

    /// Same as [`Self::download_file_with_progress`], but reports progress inside the
    /// `(start, end)` percentage window of a larger multi-step install and uses `label`.
    #[allow(clippy::too_many_arguments)]
    pub async fn download_file_mapped(
        url: &str,
        dest_file: &Path,
        expected_sha256: Option<&str>,
        max_bytes: u64,
        app_handle: Option<&AppHandle>,
        dep_id: &str,
        cancel_token: Arc<AtomicBool>,
        window: Option<(f64, f64)>,
        label: &str,
    ) -> AppResult<String> {
        // Enforce HTTPS
        if !url.starts_with("https://") && !url.starts_with("http://127.0.0.1") {
            return Err(AppError::Dependency(
                "Apenas conexões seguras HTTPS são permitidas para download de componentes.".into(),
            ));
        }

        // Redirects (GitHub release assets, CDNs) are followed only over HTTPS, at most 5 hops.
        let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
            let secure =
                attempt.url().scheme() == "https" || attempt.url().host_str() == Some("127.0.0.1");
            if attempt.previous().len() >= 5 || !secure {
                attempt.stop()
            } else {
                attempt.follow()
            }
        });
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(1800))
            .redirect(redirect_policy)
            .build()
            .map_err(|e| {
                AppError::Dependency(format!("Erro ao inicializar cliente HTTP: {}", e))
            })?;

        let res =
            client.get(url).send().await.map_err(|e| {
                AppError::Dependency(format!("Falha na conexão de download: {}", e))
            })?;

        if !res.status().is_success() {
            return Err(AppError::Dependency(format!(
                "Servidor retornou erro HTTP: {}",
                res.status()
            )));
        }

        let total_size = res.content_length();
        if let Some(size) = total_size {
            if size > max_bytes {
                return Err(AppError::Dependency(format!(
                    "O tamanho do arquivo ({} bytes) excede o limite permitido ({} bytes).",
                    size, max_bytes
                )));
            }
        }

        let mut file = File::create(dest_file)?;
        let mut stream = res.bytes_stream();
        let mut downloaded_bytes: u64 = 0;
        let mut hasher = Sha256::new();
        let mut last_progress_emit = Instant::now();

        while let Some(chunk_res) = stream.next().await {
            if cancel_token.load(Ordering::SeqCst) {
                drop(file);
                let _ = fs::remove_file(dest_file);
                return Err(AppError::Canceled);
            }

            let chunk = chunk_res.map_err(|e| {
                AppError::Dependency(format!("Interrupção durante transferência: {}", e))
            })?;

            file.write_all(&chunk)?;
            hasher.update(&chunk);
            downloaded_bytes += chunk.len() as u64;

            if downloaded_bytes > max_bytes {
                drop(file);
                let _ = fs::remove_file(dest_file);
                return Err(AppError::Dependency(
                    "Download interrompido: o fluxo ultrapassou o limite seguro em bytes.".into(),
                ));
            }

            if last_progress_emit.elapsed() >= Duration::from_millis(150) {
                last_progress_emit = Instant::now();
                let pct = if let Some(tot) = total_size {
                    (downloaded_bytes as f64 / tot as f64) * 100.0
                } else {
                    0.0
                };

                if let Some(app) = app_handle {
                    let overall = match window {
                        Some((start, end)) => start + pct.clamp(0.0, 100.0) * (end - start) / 100.0,
                        None => pct,
                    };
                    let progress = DependencyInstallProgress {
                        dependency_id: dep_id.to_string(),
                        phase: "downloading".to_string(),
                        bytes_downloaded: downloaded_bytes,
                        total_bytes: total_size,
                        percentage: (overall * 10.0).round() / 10.0,
                        message: format!(
                            "{} {:.1} MB",
                            label,
                            downloaded_bytes as f64 / (1024.0 * 1024.0)
                        ),
                    };
                    let _ = app.emit("dependency-install-progress", progress);
                }
            }
        }

        file.flush()?;
        drop(file);

        let final_sha256 = hex::encode(hasher.finalize());

        // Verify SHA-256 integrity if expected hash is provided
        if let Some(expected) = expected_sha256 {
            if !expected.is_empty() && !final_sha256.eq_ignore_ascii_case(expected.trim()) {
                let _ = fs::remove_file(dest_file);
                return Err(AppError::Dependency(format!(
                    "Falha de integridade: o hash SHA-256 ({}) não confere com o esperado ({}).",
                    final_sha256, expected
                )));
            }
        }

        Ok(final_sha256)
    }

    /// Installs the pinned, hash-verified FFmpeg + ffprobe for this OS/architecture into the
    /// managed directory (never replaces tools installed elsewhere on the system).
    pub async fn install_ffmpeg(
        app_handle: Option<&AppHandle>,
        cancel_token: Arc<AtomicBool>,
        db: Option<&Db>,
    ) -> AppResult<()> {
        Self::emit_dependency_progress(
            app_handle,
            "ffmpeg",
            "downloading",
            0.0,
            "Preparando o download do FFmpeg e do ffprobe...",
        );
        let result = crate::engines::ffmpeg_manager::ensure_managed_ffmpeg(
            app_handle,
            cancel_token,
            (0.0, 90.0),
            "ffmpeg",
        )
        .await;
        match result {
            Ok(_) => {
                Self::emit_dependency_progress(
                    app_handle,
                    "ffmpeg",
                    "completed",
                    100.0,
                    "FFmpeg e ffprobe instalados e validados com sucesso!",
                );
                Ok(())
            }
            Err(error) => {
                if !matches!(error, AppError::Canceled) {
                    if let Some(database) = db {
                        let _ = database.insert_error_log(&crate::domain::ErrorLogEntry {
                            id: Uuid::new_v4().to_string(),
                            created_at: chrono::Utc::now().to_rfc3339(),
                            severity: "ERROR".to_string(),
                            source: "dependency_manager".to_string(),
                            module: "audio_video".to_string(),
                            operation: "install_ffmpeg".to_string(),
                            task_id: None,
                            error_code: "DEPENDENCY_INSTALL_FAILED".to_string(),
                            user_message: "Não foi possível preparar o FFmpeg. Verifique a conexão e o espaço em disco e tente novamente.".to_string(),
                            technical_details: Some(error.to_string()),
                            sanitized_stack: None,
                            status: "UNRESOLVED".to_string(),
                            app_version: "0.1.0".to_string(),
                            resolved_at: None,
                        });
                    }
                }
                Err(error)
            }
        }
    }

    fn emit_dependency_progress(
        app: Option<&AppHandle>,
        dependency_id: &str,
        phase: &str,
        percentage: f64,
        message: &str,
    ) {
        if let Some(app) = app {
            let _ = app.emit(
                "dependency-install-progress",
                DependencyInstallProgress {
                    dependency_id: dependency_id.into(),
                    phase: phase.into(),
                    bytes_downloaded: 0,
                    total_bytes: None,
                    percentage,
                    message: message.into(),
                },
            );
        }
    }

    /// Installs or updates yt-dlp in the managed directory with atomic swap and rollback.
    pub async fn install_or_update_ytdlp(
        app_handle: Option<&AppHandle>,
        cancel_token: Arc<AtomicBool>,
        db: Option<&Db>,
    ) -> AppResult<()> {
        let managed_dir = Self::get_managed_binaries_dir();
        let target_exe = managed_dir.join(if cfg!(windows) {
            "yt-dlp.exe"
        } else {
            "yt-dlp"
        });
        let temp_dir = env::temp_dir().join(format!("arce_ytdlp_install_{}", Uuid::new_v4()));
        fs::create_dir_all(&temp_dir)?;

        let staged_exe = temp_dir.join("yt-dlp.tmp");

        // Official standalone yt-dlp executable from official GitHub release
        let download_url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
        let max_size = 35 * 1024 * 1024; // 35 MB max

        if let Some(app) = app_handle {
            let _ = app.emit(
                "dependency-install-progress",
                DependencyInstallProgress {
                    dependency_id: "yt-dlp".to_string(),
                    phase: "downloading".to_string(),
                    bytes_downloaded: 0,
                    total_bytes: Some(18 * 1024 * 1024),
                    percentage: 0.0,
                    message: "Baixando versão mais recente do yt-dlp oficial...".to_string(),
                },
            );
        }

        let dl_result = Self::download_file_with_progress(
            download_url,
            &staged_exe,
            None,
            max_size,
            app_handle,
            "yt-dlp",
            cancel_token.clone(),
        )
        .await;

        if let Err(e) = dl_result {
            let _ = fs::remove_dir_all(&temp_dir);
            if let Some(database) = db {
                let _ = database.insert_error_log(&crate::domain::ErrorLogEntry {
                    id: Uuid::new_v4().to_string(),
                    created_at: chrono::Utc::now().to_rfc3339(),
                    severity: "ERROR".to_string(),
                    source: "dependency_manager".to_string(),
                    module: "download".to_string(),
                    operation: "install_ytdlp".to_string(),
                    task_id: None,
                    error_code: "DEPENDENCY_DOWNLOAD_FAILED".to_string(),
                    user_message: "Não foi possível baixar o motor de downloads yt-dlp."
                        .to_string(),
                    technical_details: Some(e.to_string()),
                    sanitized_stack: None,
                    status: "UNRESOLVED".to_string(),
                    app_version: "0.1.0".to_string(),
                    resolved_at: None,
                });
            }
            return Err(e);
        }

        // Functional check on downloaded file
        if let Some(app) = app_handle {
            let _ = app.emit(
                "dependency-install-progress",
                DependencyInstallProgress {
                    dependency_id: "yt-dlp".to_string(),
                    phase: "validating".to_string(),
                    bytes_downloaded: 0,
                    total_bytes: None,
                    percentage: 90.0,
                    message: "Validando integridade e versão do yt-dlp...".to_string(),
                },
            );
        }

        let mut test_cmd = Command::new(&staged_exe);
        test_cmd.arg("--version");
        #[cfg(windows)]
        {
            test_cmd.creation_flags(0x08000000);
        }

        let valid = match tokio::time::timeout(Duration::from_secs(4), test_cmd.output()).await {
            Ok(Ok(out)) => out.status.success(),
            _ => false,
        };

        if !valid {
            let _ = fs::remove_dir_all(&temp_dir);
            if let Some(database) = db {
                let _ = database.insert_error_log(&crate::domain::ErrorLogEntry {
                    id: Uuid::new_v4().to_string(),
                    created_at: chrono::Utc::now().to_rfc3339(),
                    severity: "ERROR".to_string(),
                    source: "dependency_manager".to_string(),
                    module: "download".to_string(),
                    operation: "validate_ytdlp".to_string(),
                    task_id: None,
                    error_code: "DEPENDENCY_VALIDATION_FAILED".to_string(),
                    user_message: "O executável do yt-dlp baixado falhou no teste funcional."
                        .to_string(),
                    technical_details: Some("Command --version failed or timed out".to_string()),
                    sanitized_stack: None,
                    status: "UNRESOLVED".to_string(),
                    app_version: "0.1.0".to_string(),
                    resolved_at: None,
                });
            }
            return Err(AppError::Dependency(
                "O binário do yt-dlp baixado não respondeu adequadamente ao teste de versão."
                    .into(),
            ));
        }

        // Atomic swap with rollback
        let backup_exe = managed_dir.join(if cfg!(windows) {
            "yt-dlp.exe.old"
        } else {
            "yt-dlp.old"
        });
        if target_exe.is_file() {
            let _ = fs::rename(&target_exe, &backup_exe);
        }

        match fs::copy(&staged_exe, &target_exe) {
            Ok(_) => {
                let _ = fs::remove_file(&backup_exe);
                let _ = fs::remove_dir_all(&temp_dir);
            }
            Err(e) => {
                // Rollback
                if backup_exe.is_file() {
                    let _ = fs::rename(&backup_exe, &target_exe);
                }
                let _ = fs::remove_dir_all(&temp_dir);
                return Err(AppError::Dependency(format!(
                    "Falha ao substituir binário do yt-dlp. Rollback executado: {}",
                    e
                )));
            }
        }

        if let Some(app) = app_handle {
            let _ = app.emit(
                "dependency-install-progress",
                DependencyInstallProgress {
                    dependency_id: "yt-dlp".to_string(),
                    phase: "completed".to_string(),
                    bytes_downloaded: 0,
                    total_bytes: None,
                    percentage: 100.0,
                    message: "yt-dlp instalado e pronto para uso!".to_string(),
                },
            );
        }

        Ok(())
    }

    /// Safely removes a managed dependency from the application directory.
    /// NEVER touches global PATH or Program Files installations!
    pub fn remove_managed_dependency(dependency_id: &str) -> AppResult<()> {
        let managed_dir = Self::get_managed_binaries_dir();

        match dependency_id {
            "motion-studio" => Self::remove_motion_studio(),
            "ffmpeg" | "ffprobe" => {
                let f1 = managed_dir.join(if cfg!(windows) {
                    "ffmpeg.exe"
                } else {
                    "ffmpeg"
                });
                let f2 = managed_dir.join(if cfg!(windows) {
                    "ffprobe.exe"
                } else {
                    "ffprobe"
                });
                if f1.is_file() {
                    fs::remove_file(&f1)?;
                }
                if f2.is_file() {
                    fs::remove_file(&f2)?;
                }
                Ok(())
            }
            "yt-dlp" => {
                let y = managed_dir.join(if cfg!(windows) {
                    "yt-dlp.exe"
                } else {
                    "yt-dlp"
                });
                if y.is_file() {
                    fs::remove_file(&y)?;
                }
                Ok(())
            }
            _ => Err(AppError::Dependency(format!(
                "A dependência '{}' não pode ser removida ou não é gerenciada.",
                dependency_id
            ))),
        }
    }

    fn remove_managed_directory(path: &Path, expected_parent: &Path) -> AppResult<()> {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(AppError::Dependency(format!(
                "Recusa de remover caminho MOTION que não é diretório gerenciado: {:?}",
                path
            )));
        }
        let real_path = fs::canonicalize(path)?;
        let real_parent = real_path.parent();
        let expected = fs::canonicalize(expected_parent)?;
        if real_parent != Some(expected.as_path()) {
            return Err(AppError::Dependency(format!(
                "Recusa de remover caminho fora do diretório MOTION gerenciado: {:?}",
                path
            )));
        }
        fs::remove_dir_all(path)?;
        Ok(())
    }

    fn remove_motion_studio() -> AppResult<()> {
        let runtime_root = crate::platform::PathManager::motion_runtime_root_dir();
        let browser_root = crate::platform::PathManager::motion_browser_root_dir();
        Self::remove_managed_directory(
            &crate::platform::PathManager::motion_runtime_dir(),
            &runtime_root,
        )?;
        Self::remove_managed_directory(
            &crate::platform::PathManager::motion_browser_dir(),
            &browser_root,
        )?;
        Self::remove_managed_directory(
            &crate::platform::PathManager::motion_node_dir(),
            &runtime_root,
        )?;
        Ok(())
    }

    /// Reads first-run setup state from SQLite preferences.
    pub fn get_first_run_status(db: &Db) -> AppResult<FirstRunStatus> {
        let pref = db.get_preference("first_run_status")?;
        let is_completed = pref.as_deref() == Some("completed");
        let is_dismissed = pref.as_deref() == Some("dismissed");

        // Essential tools include the local MOTION renderer required by Creative Studio.
        let ffmpeg_found = crate::engines::ExternalToolManager::find_executable("ffmpeg").is_some();
        let ytdlp_found = crate::engines::ExternalToolManager::find_executable("yt-dlp").is_some();
        let motion_found = Self::is_motion_studio_installed();
        let all_ready = ffmpeg_found && ytdlp_found && motion_found;

        let is_first_run = pref.is_none();

        Ok(FirstRunStatus {
            is_first_run,
            completed: is_completed,
            dismissed: is_dismissed,
            all_essential_ready: all_ready,
        })
    }

    /// Updates first-run setup state in SQLite preferences.
    pub fn set_first_run_status(db: &Db, status: &str) -> AppResult<()> {
        db.set_preference("first_run_status", status)?;
        Ok(())
    }

    /// Sets custom path for LibreOffice.
    pub fn set_custom_libreoffice_path(db: &Db, path: &str) -> AppResult<()> {
        let p = Path::new(path);
        if !p.is_file() {
            return Err(AppError::Dependency(
                "O caminho informado para o LibreOffice (soffice.exe) não existe no disco.".into(),
            ));
        }

        // Test execution
        let mut cmd = std::process::Command::new(p);
        cmd.arg("--version");
        crate::platform::ProcessManager::configure_std_command(&mut cmd);

        match cmd.output() {
            Ok(output) if output.status.success() => {
                db.set_preference("custom_libreoffice_path", path)?;
                Ok(())
            }
            _ => Err(AppError::Dependency(
                "O executável selecionado não respondeu como uma instalação válida do LibreOffice."
                    .into(),
            )),
        }
    }
}
