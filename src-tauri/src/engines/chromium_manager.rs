//! App-managed Chromium (Chrome for Testing) for the MOTION renderer.
//!
//! Playwright's own `install chromium` downloads without any hash check, so the app does the
//! download itself: the pinned Chrome for Testing archive is fetched over HTTPS from Google's
//! public bucket, **rejected unless its SHA-256 equals the value pinned below**, extracted with
//! the shared defensive extractor into the exact directory layout Playwright expects
//! (`<browsers>/chromium-<revision>/`, plus its `INSTALLATION_COMPLETE` marker) and activated
//! atomically. MOTION then finds it as the "pinned" browser, no `CHROME_PATH` tricks needed.
//!
//! The pin is tied to the lockfile: Playwright 1.65.1 -> Chromium revision 1255 -> Chrome for
//! Testing 159.0.8154.6. [`verify_playwright_pin`] refuses to run when the installed
//! `playwright-core` disagrees, so lock and pin cannot drift silently.
//!
//! Licensing: Chromium is BSD-3-Clause plus many third-party licenses; Chrome for Testing is
//! distributed by Google for automated testing. It is downloaded on the user's machine, not
//! redistributed by ToolsOnDesk. See `docs/MEDIA-DEPENDENCIES.md`.

use crate::engines::managed_archive::{self, ArchiveFormat};
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use tauri::AppHandle;
use uuid::Uuid;

pub const PLAYWRIGHT_VERSION: &str = "1.65.1";
pub const CHROMIUM_REVISION: &str = "1255";
pub const CHROMIUM_VERSION: &str = "159.0.8154.6";
/// Increase when the pin changes (downgrade protection).
pub const CHROMIUM_PIN_SERIAL: u32 = 1;
const PLAYWRIGHT_MARKER: &str = "INSTALLATION_COMPLETE";
const MANIFEST_FILE: &str = ".toolsondesk-chromium.json";
const STAGING_PREFIX: &str = "chromium-staging-";
const MAX_ARCHIVE_BYTES: u64 = 300 * 1024 * 1024;
const MAX_EXTRACTED_BYTES: u64 = 1200 * 1024 * 1024;

pub struct ChromiumPlatform {
    pub id: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    /// Executable relative to `chromium-<revision>/`, exactly as Playwright resolves it.
    pub executable: &'static str,
}

pub const CHROMIUM_PLATFORMS: [ChromiumPlatform; 5] = [
    ChromiumPlatform {
        id: "linux-x64",
        url: "https://storage.googleapis.com/chrome-for-testing-public/159.0.8154.6/linux64/chrome-linux64.zip",
        sha256: "370601106c1b5619aae5f06f7a3fdc60836486135934779461e2a208d777f596",
        executable: "chrome-linux64/chrome",
    },
    ChromiumPlatform {
        id: "linux-arm64",
        url: "https://storage.googleapis.com/chrome-for-testing-public/159.0.8154.6/linux-arm64/chrome-linux-arm64.zip",
        sha256: "4a9ea5f9422e268fff9df19908365b6d1e92da154607d0f90c7138cf6c42ce38",
        executable: "chrome-linux-arm64/chrome",
    },
    ChromiumPlatform {
        id: "darwin-x64",
        url: "https://storage.googleapis.com/chrome-for-testing-public/159.0.8154.6/mac-x64/chrome-mac-x64.zip",
        sha256: "6864109aa423785d5d5d52fd06bc1138e02b002fcd400955a2011358c5a8321f",
        executable: "chrome-mac-x64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    },
    ChromiumPlatform {
        id: "darwin-arm64",
        url: "https://storage.googleapis.com/chrome-for-testing-public/159.0.8154.6/mac-arm64/chrome-mac-arm64.zip",
        sha256: "43609676a41e29d1c7667935eb914a422eca98b2e49dcbfd6f3e9794202de12a",
        executable: "chrome-mac-arm64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    },
    ChromiumPlatform {
        id: "win-x64",
        url: "https://storage.googleapis.com/chrome-for-testing-public/159.0.8154.6/win64/chrome-win64.zip",
        sha256: "3e2514fddb71f6727e2079369e03a6a4e105adcb28f05a6bfd875b782bddc431",
        executable: "chrome-win64/chrome.exe",
    },
];

#[derive(Debug, Serialize, Deserialize)]
struct ChromiumManifest {
    schema: String,
    serial: u32,
    platform: String,
    revision: String,
    version: String,
    archive_sha256: String,
    status: String,
}

pub fn current_platform() -> AppResult<&'static ChromiumPlatform> {
    let id = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("macos", "aarch64") => "darwin-arm64",
        ("windows", "x86_64") => "win-x64",
        ("windows", "aarch64") => {
            return Err(AppError::Dependency(
                "O Motion Studio ainda não é suportado em Windows ARM64: o Chromium exigido não foi validado nessa arquitetura.".into(),
            ));
        }
        (os, arch) => {
            return Err(AppError::Dependency(format!(
                "Este sistema ({os}/{arch}) não é suportado pelo Chromium gerenciado."
            )));
        }
    };
    CHROMIUM_PLATFORMS
        .iter()
        .find(|platform| platform.id == id)
        .ok_or_else(|| AppError::Dependency(format!("Plataforma Chromium desconhecida: {id}.")))
}

/// `<browsers>/chromium-<revision>`: where Playwright looks for this revision.
pub fn install_dir(browsers_dir: &Path) -> PathBuf {
    browsers_dir.join(format!("chromium-{CHROMIUM_REVISION}"))
}

pub fn executable_in(browsers_dir: &Path, platform: &ChromiumPlatform) -> PathBuf {
    install_dir(browsers_dir).join(platform.executable)
}

/// The executable of a complete install of the pinned revision (ours or a compatible legacy one
/// created by `playwright install`), or `None`.
pub fn installed_executable(browsers_dir: &Path, platform: &ChromiumPlatform) -> Option<PathBuf> {
    let dir = install_dir(browsers_dir);
    if !dir.join(PLAYWRIGHT_MARKER).is_file() {
        return None;
    }
    // Our own installs carry a manifest that must match the pin; legacy ones have none and are
    // accepted because the revision directory name already ties them to this Playwright build.
    if let Ok(text) = fs::read_to_string(dir.join(MANIFEST_FILE)) {
        let manifest: ChromiumManifest = serde_json::from_str(&text).ok()?;
        if manifest.status != "complete"
            || manifest.platform != platform.id
            || manifest.serial != CHROMIUM_PIN_SERIAL
            || manifest.archive_sha256 != platform.sha256
        {
            return None;
        }
    }
    let executable = dir.join(platform.executable);
    executable.is_file().then_some(executable)
}

/// Checks that the installed `playwright-core` expects exactly the pinned Chromium.
pub fn verify_playwright_pin(runtime_dir: &Path) -> AppResult<()> {
    let package = runtime_dir.join("node_modules/playwright-core");
    let manifest: serde_json::Value = fs::read_to_string(package.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .ok_or_else(|| {
            AppError::Dependency("O pacote playwright-core não foi encontrado no runtime.".into())
        })?;
    let browsers: serde_json::Value = fs::read_to_string(package.join("browsers.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .ok_or_else(|| {
            AppError::Dependency("O playwright-core não informou os navegadores esperados.".into())
        })?;
    let chromium = browsers["browsers"]
        .as_array()
        .and_then(|list| list.iter().find(|entry| entry["name"] == "chromium"))
        .ok_or_else(|| AppError::Dependency("O playwright-core não declara o Chromium.".into()))?;
    if manifest["version"] != PLAYWRIGHT_VERSION
        || chromium["revision"] != CHROMIUM_REVISION
        || chromium["browserVersion"] != CHROMIUM_VERSION
    {
        return Err(AppError::Dependency(format!(
            "Versões incompatíveis: o runtime usa Playwright {} (Chromium {} rev. {}), mas este aplicativo foi validado com Playwright {PLAYWRIGHT_VERSION} (Chromium {CHROMIUM_VERSION} rev. {CHROMIUM_REVISION}).",
            manifest["version"].as_str().unwrap_or("?"),
            chromium["browserVersion"].as_str().unwrap_or("?"),
            chromium["revision"].as_str().unwrap_or("?"),
        )));
    }
    Ok(())
}

/// Verifies, extracts and activates a downloaded Chromium archive.
pub fn install_from_archive(
    platform: &ChromiumPlatform,
    archive: &Path,
    expected_sha256: &str,
    browsers_dir: &Path,
) -> AppResult<PathBuf> {
    if let Some(manifest) = fs::read_to_string(install_dir(browsers_dir).join(MANIFEST_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<ChromiumManifest>(&text).ok())
    {
        if manifest.serial > CHROMIUM_PIN_SERIAL {
            return Err(AppError::Dependency(
                "Há um Chromium mais novo instalado. Atualize o ToolsOnDesk em vez de reverter."
                    .into(),
            ));
        }
    }
    let actual = crate::engines::motion_node::sha256_of_file(archive)?;
    if !actual.eq_ignore_ascii_case(expected_sha256) {
        return Err(AppError::Dependency(
            "O arquivo do Chromium baixado está corrompido ou foi alterado (verificação SHA-256 falhou). Nada foi instalado; tente novamente.".into(),
        ));
    }
    fs::create_dir_all(browsers_dir).map_err(|error| {
        AppError::Dependency(format!(
            "Não foi possível criar a pasta do navegador ({}): {error}",
            browsers_dir.display()
        ))
    })?;
    let stage = browsers_dir.join(format!("{STAGING_PREFIX}{}", Uuid::new_v4()));
    let result = stage_and_activate(platform, archive, expected_sha256, &stage, browsers_dir);
    let _ = fs::remove_dir_all(&stage);
    result
}

fn stage_and_activate(
    platform: &ChromiumPlatform,
    archive: &Path,
    sha256: &str,
    stage: &Path,
    browsers_dir: &Path,
) -> AppResult<PathBuf> {
    fs::create_dir(stage)?;
    managed_archive::extract_archive(
        archive,
        ArchiveFormat::Zip,
        stage,
        0,
        None,
        MAX_EXTRACTED_BYTES,
    )?;
    if !stage.join(platform.executable).is_file() {
        return Err(AppError::Dependency(
            "O pacote do Chromium não contém o executável esperado.".into(),
        ));
    }
    let manifest = ChromiumManifest {
        schema: "toolsondesk-chromium@1".into(),
        serial: CHROMIUM_PIN_SERIAL,
        platform: platform.id.into(),
        revision: CHROMIUM_REVISION.into(),
        version: CHROMIUM_VERSION.into(),
        archive_sha256: sha256.to_lowercase(),
        status: "complete".into(),
    };
    fs::write(
        stage.join(MANIFEST_FILE),
        serde_json::to_vec_pretty(&manifest)
            .map_err(|error| AppError::Internal(format!("Manifesto Chromium inválido: {error}")))?,
    )?;
    // Written last so a half-extracted tree can never look complete to Playwright.
    fs::write(stage.join(PLAYWRIGHT_MARKER), b"")?;

    let target = install_dir(browsers_dir);
    let backup = if target.exists() {
        let backup = browsers_dir.join(format!(".chromium-backup-{}", Uuid::new_v4().simple()));
        fs::rename(&target, &backup)?;
        Some(backup)
    } else {
        None
    };
    if let Err(error) = fs::rename(stage, &target) {
        if let Some(backup) = &backup {
            let _ = fs::rename(backup, &target);
        }
        return Err(AppError::Dependency(format!(
            "Falha ao ativar o Chromium: {error}"
        )));
    }
    if let Some(backup) = backup {
        let _ = fs::remove_dir_all(backup);
    }
    Ok(target.join(platform.executable))
}

/// Ensures the pinned Chromium is installed (downloading + verifying it when needed).
pub async fn ensure_managed_chromium(
    app: Option<&AppHandle>,
    cancel: Arc<AtomicBool>,
    window: (f64, f64),
    dep_id: &str,
) -> AppResult<PathBuf> {
    let platform = current_platform()?;
    let browsers_dir = crate::platform::PathManager::motion_browser_dir();
    if let Some(executable) = installed_executable(&browsers_dir, platform) {
        return Ok(executable);
    }
    fs::create_dir_all(&browsers_dir).map_err(|error| {
        AppError::Dependency(format!(
            "Não foi possível criar a pasta do navegador ({}): {error}",
            browsers_dir.display()
        ))
    })?;
    let _lock = managed_archive::InstallLock::acquire(&browsers_dir, "chromium")?;
    if let Some(executable) = installed_executable(&browsers_dir, platform) {
        return Ok(executable);
    }
    managed_archive::cleanup_stale(
        &browsers_dir,
        &[STAGING_PREFIX, "chromium-download-"],
        Duration::from_secs(3600),
    );
    let download_dir = browsers_dir.join(format!("chromium-download-{}", Uuid::new_v4()));
    fs::create_dir(&download_dir)?;
    let archive = download_dir.join("chromium.zip");
    let result = async {
        crate::engines::DependencyManager::download_file_mapped(
            platform.url,
            &archive,
            Some(platform.sha256),
            MAX_ARCHIVE_BYTES,
            app,
            dep_id,
            cancel,
            Some(window),
            "Baixando o navegador de renderização (Chromium)...",
        )
        .await?;
        let browsers_dir = browsers_dir.clone();
        let (platform_ref, archive) = (platform, archive.clone());
        tokio::task::spawn_blocking(move || {
            install_from_archive(platform_ref, &archive, platform_ref.sha256, &browsers_dir)
        })
        .await
        .map_err(|error| AppError::Internal(format!("Falha ao instalar o Chromium: {error}")))?
    }
    .await;
    let _ = fs::remove_dir_all(&download_dir);
    result
}

// ---------------------------------------------------------------------------------------------
// Linux system libraries
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DistroInfo {
    pub id: String,
    pub version_id: String,
    pub pretty_name: String,
}

pub fn parse_os_release(text: &str) -> DistroInfo {
    let mut info = DistroInfo {
        id: String::new(),
        version_id: String::new(),
        pretty_name: String::new(),
    };
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"').to_string();
        match key {
            "ID" => info.id = value,
            "VERSION_ID" => info.version_id = value,
            "PRETTY_NAME" => info.pretty_name = value,
            _ => {}
        }
    }
    info
}

/// Distributions the project commits to for 1.0.0 (the ones Playwright publishes Chromium for and
/// where the dependency table below was written against).
pub fn is_supported_distro(distro: &DistroInfo) -> bool {
    match distro.id.as_str() {
        "ubuntu" => matches!(distro.version_id.as_str(), "22.04" | "24.04" | "26.04"),
        "debian" => matches!(distro.version_id.as_str(), "12" | "13"),
        _ => false,
    }
}

/// Sonames reported as `not found` by `ldd`.
pub fn parse_ldd_missing(output: &str) -> Vec<String> {
    let mut missing: Vec<String> = output
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let (name, rest) = line.split_once("=>")?;
            rest.trim()
                .starts_with("not found")
                .then(|| name.trim().to_string())
        })
        .collect();
    missing.sort();
    missing.dedup();
    missing
}

/// `(soname prefix, apt package, dnf package, pacman package)`
const LIB_PACKAGES: &[(&str, &str, &str, &str)] = &[
    ("libnss3", "libnss3", "nss", "nss"),
    ("libnssutil3", "libnss3", "nss", "nss"),
    ("libsmime3", "libnss3", "nss", "nss"),
    ("libnspr4", "libnspr4", "nspr", "nspr"),
    (
        "libatk-1.0",
        "libatk1.0-0t64 (ou libatk1.0-0)",
        "atk",
        "atk",
    ),
    (
        "libatk-bridge-2.0",
        "libatk-bridge2.0-0t64 (ou libatk-bridge2.0-0)",
        "at-spi2-atk",
        "at-spi2-core",
    ),
    (
        "libatspi",
        "libatspi2.0-0t64 (ou libatspi2.0-0)",
        "at-spi2-core",
        "at-spi2-core",
    ),
    (
        "libcups",
        "libcups2t64 (ou libcups2)",
        "cups-libs",
        "libcups",
    ),
    ("libdrm", "libdrm2", "libdrm", "libdrm"),
    ("libdbus-1", "libdbus-1-3", "dbus-libs", "dbus"),
    (
        "libxkbcommon",
        "libxkbcommon0",
        "libxkbcommon",
        "libxkbcommon",
    ),
    (
        "libXcomposite",
        "libxcomposite1",
        "libXcomposite",
        "libxcomposite",
    ),
    ("libXdamage", "libxdamage1", "libXdamage", "libxdamage"),
    ("libXfixes", "libxfixes3", "libXfixes", "libxfixes"),
    ("libXrandr", "libxrandr2", "libXrandr", "libxrandr"),
    ("libXext", "libxext6", "libXext", "libxext"),
    ("libX11", "libx11-6", "libX11", "libx11"),
    ("libxcb", "libxcb1", "libxcb", "libxcb"),
    ("libgbm", "libgbm1", "mesa-libgbm", "mesa"),
    ("libpango", "libpango-1.0-0", "pango", "pango"),
    ("libcairo", "libcairo2", "cairo", "cairo"),
    (
        "libasound",
        "libasound2t64 (ou libasound2)",
        "alsa-lib",
        "alsa-lib",
    ),
    (
        "libglib-2.0",
        "libglib2.0-0t64 (ou libglib2.0-0)",
        "glib2",
        "glib2",
    ),
    (
        "libgio-2.0",
        "libglib2.0-0t64 (ou libglib2.0-0)",
        "glib2",
        "glib2",
    ),
    (
        "libfontconfig",
        "libfontconfig1",
        "fontconfig",
        "fontconfig",
    ),
    ("libexpat", "libexpat1", "expat", "expat"),
];

#[derive(Debug, Clone, Serialize)]
pub struct LinuxDepsReport {
    pub distro: DistroInfo,
    pub supported_distro: bool,
    pub missing_libraries: Vec<String>,
    pub install_hint: Option<String>,
}

/// Plain-language recovery instructions for the missing sonames on this distribution family.
/// Never executed by the app: they need administrator rights.
pub fn install_hint(distro: &DistroInfo, missing: &[String]) -> Option<String> {
    if missing.is_empty() {
        return None;
    }
    let family = match distro.id.as_str() {
        "ubuntu" | "debian" | "linuxmint" | "pop" => 0,
        "fedora" | "rhel" | "centos" | "rocky" | "almalinux" => 1,
        "arch" | "manjaro" | "endeavouros" => 2,
        _ => 3,
    };
    let mut packages: Vec<&str> = Vec::new();
    let mut unknown: Vec<&str> = Vec::new();
    for lib in missing {
        match LIB_PACKAGES
            .iter()
            .find(|(prefix, ..)| lib.starts_with(prefix))
        {
            Some((_, apt, dnf, pacman)) => {
                let package = [*apt, *dnf, *pacman][family.min(2)];
                if !packages.contains(&package) {
                    packages.push(package);
                }
            }
            None => unknown.push(lib),
        }
    }
    let libs = missing.join(", ");
    let command = match family {
        0 => format!(
            "sudo apt-get update && sudo apt-get install -y {}",
            packages.join(" ")
        ),
        1 => format!("sudo dnf install -y {}", packages.join(" ")),
        2 => format!("sudo pacman -S --needed {}", packages.join(" ")),
        _ => String::new(),
    };
    let mut text =
        format!("Faltam bibliotecas do sistema exigidas pelo navegador de renderização: {libs}.");
    if family != 3 && !packages.is_empty() {
        text.push_str(&format!(
            " Peça a um administrador (ou execute no terminal) o comando: {command}"
        ));
    } else {
        text.push_str(" Instale os pacotes que fornecem essas bibliotecas com o gerenciador de pacotes da sua distribuição.");
    }
    if !unknown.is_empty() {
        text.push_str(&format!(
            " (Sem pacote conhecido para: {}.)",
            unknown.join(", ")
        ));
    }
    Some(text)
}

/// Reads `/etc/os-release` and runs `ldd` (never `sudo`) on the Chromium executable.
#[cfg(target_os = "linux")]
pub async fn check_linux_libraries(executable: &Path) -> AppResult<LinuxDepsReport> {
    let distro = parse_os_release(&fs::read_to_string("/etc/os-release").unwrap_or_default());
    // Absolute path: `ldd` must be found even when the app is started with an empty PATH.
    let ldd = ["/usr/bin/ldd", "/bin/ldd", "/usr/local/bin/ldd"]
        .iter()
        .map(Path::new)
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| {
            AppError::Dependency(
                "Não foi possível verificar as bibliotecas do sistema: o utilitário ldd (pacote libc-bin) não foi encontrado.".into(),
            )
        })?;
    let mut command = tokio::process::Command::new(ldd);
    command.arg(executable).stdin(std::process::Stdio::null());
    let output = tokio::time::timeout(Duration::from_secs(30), command.output())
        .await
        .map_err(|_| {
            AppError::Dependency("A verificação das bibliotecas do sistema demorou demais.".into())
        })?
        .map_err(|error| {
            AppError::Dependency(format!(
                "Não foi possível verificar as bibliotecas do sistema (ldd indisponível): {error}"
            ))
        })?;
    let missing = parse_ldd_missing(&String::from_utf8_lossy(&output.stdout));
    Ok(LinuxDepsReport {
        supported_distro: is_supported_distro(&distro),
        install_hint: install_hint(&distro, &missing),
        distro,
        missing_libraries: missing,
    })
}

/// Real launch through the pinned `playwright-core` with the managed Node: opens a page and
/// evaluates JavaScript. Also proves Playwright resolves *our* Chromium. Returns the user agent.
pub async fn launch_smoke_test(
    node: &Path,
    runtime_dir: &Path,
    browsers_dir: &Path,
    expected_executable: &Path,
) -> AppResult<String> {
    const SCRIPT: &str = r#"
const { chromium } = require('playwright-core');
(async () => {
  const exe = chromium.executablePath();
  // Same call MOTION Core makes: explicit executablePath, so the headless-shell package is not needed.
  const browser = await chromium.launch({ executablePath: exe, headless: true, timeout: 45000 });
  const page = await browser.newPage();
  await page.setContent('<canvas id="c" width="8" height="8"></canvas>');
  const ua = await page.evaluate(() => navigator.userAgent);
  await browser.close();
  console.log(JSON.stringify({ exe, ua }));
})().catch((error) => { console.error(String(error && error.message || error).slice(0, 800)); process.exit(3); });
"#;
    let mut command = tokio::process::Command::new(node);
    command
        .args(["-e", SCRIPT])
        .current_dir(runtime_dir)
        .env("PLAYWRIGHT_BROWSERS_PATH", browsers_dir)
        .env("MOTION_DISABLE_SYSTEM_BROWSERS", "1")
        .stdin(std::process::Stdio::null());
    if let Some(node_dir) = node.parent() {
        crate::engines::motion_node::prepend_to_path(&mut command, &[node_dir.to_path_buf()]);
    }
    crate::platform::ProcessManager::configure_command(&mut command);
    let output = tokio::time::timeout(Duration::from_secs(90), command.output())
        .await
        .map_err(|_| {
            AppError::Dependency("O navegador de renderização não respondeu a tempo.".into())
        })?
        .map_err(|error| {
            AppError::Dependency(format!(
                "Não foi possível iniciar o teste do navegador: {error}"
            ))
        })?;
    if !output.status.success() {
        return Err(AppError::Dependency(format!(
            "O navegador de renderização não iniciou: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|error| {
        AppError::Dependency(format!(
            "Resposta inesperada do teste do navegador: {error}"
        ))
    })?;
    let launched = value["exe"].as_str().unwrap_or_default();
    if Path::new(launched) != expected_executable {
        return Err(AppError::Dependency(format!(
            "O Playwright usaria outro navegador ({launched}) em vez do gerenciado ({}).",
            expected_executable.display()
        )));
    }
    Ok(value["ua"].as_str().unwrap_or_default().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tod_chr_{tag}_{}_{}",
            std::process::id(),
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sha(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(bytes))
    }

    fn fake_zip(exe: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::SimpleFileOptions::default().unix_permissions(0o755);
            writer.start_file(exe, options).unwrap();
            writer.write_all(b"#!/bin/sh\necho Chrome\n").unwrap();
            for (name, data) in extra {
                writer.start_file(*name, options).unwrap();
                writer.write_all(data).unwrap();
            }
            writer.finish().unwrap();
        }
        buffer.into_inner()
    }

    fn host() -> &'static ChromiumPlatform {
        current_platform().unwrap_or(&CHROMIUM_PLATFORMS[0])
    }

    #[test]
    fn pinned_table_is_consistent_with_playwright_layout() {
        assert_eq!(CHROMIUM_PLATFORMS.len(), 5);
        for platform in &CHROMIUM_PLATFORMS {
            assert!(
                platform
                    .url
                    .starts_with("https://storage.googleapis.com/chrome-for-testing-public/")
            );
            assert!(platform.url.contains(CHROMIUM_VERSION), "{}", platform.id);
            assert_eq!(platform.sha256.len(), 64);
            assert!(platform.sha256.chars().all(|c| c.is_ascii_hexdigit()));
            // Layout must match Playwright's EXECUTABLE_PATHS for the chromium browser.
            assert!(
                platform.executable.starts_with("chrome-"),
                "{}",
                platform.id
            );
        }
        assert_eq!(install_dir(Path::new("/b")), Path::new("/b/chromium-1255"));
        assert!(
            current_platform().is_ok() || cfg!(all(windows, target_arch = "aarch64")),
            "host platform must be supported"
        );
    }

    #[test]
    fn embedded_lockfile_is_tied_to_the_chromium_pin() {
        let lock: serde_json::Value =
            serde_json::from_str(crate::engines::DependencyManager::MOTION_RUNTIME_LOCKFILE)
                .unwrap();
        assert_eq!(
            lock["packages"]["node_modules/playwright-core"]["version"], PLAYWRIGHT_VERSION,
            "update the Chromium pin (revision, version, hashes) together with the lockfile"
        );
    }

    #[test]
    fn playwright_pin_verification_detects_drift() {
        let runtime = temp("pin");
        let package = runtime.join("node_modules/playwright-core");
        fs::create_dir_all(&package).unwrap();
        let write = |version: &str, revision: &str, browser: &str| {
            fs::write(
                package.join("package.json"),
                format!(r#"{{"version":"{version}"}}"#),
            )
            .unwrap();
            fs::write(
                package.join("browsers.json"),
                format!(r#"{{"browsers":[{{"name":"chromium","revision":"{revision}","browserVersion":"{browser}"}}]}}"#),
            )
            .unwrap();
        };
        write(PLAYWRIGHT_VERSION, CHROMIUM_REVISION, CHROMIUM_VERSION);
        verify_playwright_pin(&runtime).expect("matching pin");
        write("1.70.0", "1300", "170.0.0.0");
        let error = verify_playwright_pin(&runtime).unwrap_err();
        assert!(error.to_string().contains("incompatíveis"), "{error}");
        fs::remove_dir_all(runtime.join("node_modules")).unwrap();
        assert!(verify_playwright_pin(&runtime).is_err(), "missing package");
    }

    #[cfg(unix)]
    #[test]
    fn installs_verified_archive_in_playwright_layout_and_keeps_other_revisions() {
        let platform = host();
        let archive_bytes = fake_zip(platform.executable, &[("LICENSE", b"BSD")]);
        let root = temp("ok");
        let archive = root.join("c.zip");
        fs::write(&archive, &archive_bytes).unwrap();
        let browsers = root.join("browsers");
        fs::create_dir_all(browsers.join("chromium-1248")).unwrap();
        fs::write(browsers.join("chromium-1248/keep.txt"), b"legacy").unwrap();

        let exe =
            install_from_archive(platform, &archive, &sha(&archive_bytes), &browsers).unwrap();
        assert_eq!(exe, executable_in(&browsers, platform));
        assert!(
            browsers
                .join("chromium-1255")
                .join(PLAYWRIGHT_MARKER)
                .is_file()
        );
        assert!(
            browsers.join("chromium-1248/keep.txt").is_file(),
            "other revisions untouched"
        );
        // `installed_executable` requires the manifest to match the *real* pin, so a stand-in
        // archive hash is (correctly) not accepted as the pinned build.
        assert_eq!(installed_executable(&browsers, platform), None);
        let leftovers = fs::read_dir(&browsers)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with(STAGING_PREFIX))
            .count();
        assert_eq!(leftovers, 0);
    }

    #[cfg(unix)]
    #[test]
    fn tampered_archive_is_rejected_and_the_existing_install_survives() {
        let platform = host();
        let good = fake_zip(platform.executable, &[]);
        let root = temp("tamper");
        let archive = root.join("c.zip");
        fs::write(&archive, &good).unwrap();
        let browsers = root.join("browsers");
        install_from_archive(platform, &archive, &sha(&good), &browsers).unwrap();
        let mut bad = good.clone();
        let mid = bad.len() / 2;
        bad[mid] ^= 0xFF;
        fs::write(&archive, &bad).unwrap();
        let error = install_from_archive(platform, &archive, &sha(&good), &browsers).unwrap_err();
        assert!(error.to_string().contains("SHA-256"), "{error}");
        assert!(executable_in(&browsers, platform).is_file());
    }

    #[test]
    fn incomplete_archives_and_foreign_manifests_are_not_installed() {
        let platform = host();
        let root = temp("incomplete");
        let browsers = root.join("browsers");
        // Archive without the executable.
        let bytes = fake_zip("other/file", &[]);
        let archive = root.join("c.zip");
        fs::write(&archive, &bytes).unwrap();
        let error = install_from_archive(platform, &archive, &sha(&bytes), &browsers).unwrap_err();
        assert!(
            error.to_string().contains("não contém o executável"),
            "{error}"
        );
        assert!(!install_dir(&browsers).exists());
        // Interrupted install: executable present but no completion marker.
        let dir = install_dir(&browsers);
        fs::create_dir_all(dir.join(platform.executable).parent().unwrap()).unwrap();
        fs::write(dir.join(platform.executable), b"x").unwrap();
        assert_eq!(installed_executable(&browsers, platform), None);
        // Marker present, manifest from another pin/serial/platform.
        fs::write(dir.join(PLAYWRIGHT_MARKER), b"").unwrap();
        assert!(
            installed_executable(&browsers, platform).is_some(),
            "legacy playwright install accepted"
        );
        for manifest in [
            ChromiumManifest {
                schema: "x".into(),
                serial: CHROMIUM_PIN_SERIAL,
                platform: platform.id.into(),
                revision: "1255".into(),
                version: "v".into(),
                archive_sha256: "00".into(),
                status: "complete".into(),
            },
            ChromiumManifest {
                schema: "x".into(),
                serial: CHROMIUM_PIN_SERIAL,
                platform: platform.id.into(),
                revision: "1255".into(),
                version: "v".into(),
                archive_sha256: platform.sha256.into(),
                status: "downloading".into(),
            },
        ] {
            fs::write(
                dir.join(MANIFEST_FILE),
                serde_json::to_vec(&manifest).unwrap(),
            )
            .unwrap();
            assert_eq!(installed_executable(&browsers, platform), None);
        }
    }

    #[cfg(unix)]
    #[test]
    fn downgrade_is_refused() {
        let platform = host();
        let bytes = fake_zip(platform.executable, &[]);
        let root = temp("downgrade");
        let archive = root.join("c.zip");
        fs::write(&archive, &bytes).unwrap();
        let browsers = root.join("browsers");
        install_from_archive(platform, &archive, &sha(&bytes), &browsers).unwrap();
        let path = install_dir(&browsers).join(MANIFEST_FILE);
        let mut manifest: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        manifest["serial"] = serde_json::json!(CHROMIUM_PIN_SERIAL + 1);
        fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        let error = install_from_archive(platform, &archive, &sha(&bytes), &browsers).unwrap_err();
        assert!(error.to_string().contains("mais novo"), "{error}");
    }

    #[test]
    fn ldd_output_parsing_and_distro_support() {
        let ldd = "\tlinux-vdso.so.1 (0x00007ffc)\n\tlibnss3.so => not found\n\tlibnspr4.so => not found\n\tlibasound.so.2 => not found\n\tlibc.so.6 => /lib/x86_64-linux-gnu/libc.so.6 (0x0000)\n\tlibnss3.so => not found\n";
        assert_eq!(
            parse_ldd_missing(ldd),
            vec!["libasound.so.2", "libnspr4.so", "libnss3.so"]
        );
        assert!(parse_ldd_missing("\tlibc.so.6 => /lib/libc.so.6 (0x1)\n").is_empty());

        let ubuntu = parse_os_release(
            "NAME=\"Ubuntu\"\nID=ubuntu\nVERSION_ID=\"24.04\"\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\n",
        );
        assert_eq!(ubuntu.id, "ubuntu");
        assert!(is_supported_distro(&ubuntu));
        assert!(is_supported_distro(&parse_os_release(
            "ID=debian\nVERSION_ID=\"12\"\n"
        )));
        assert!(!is_supported_distro(&parse_os_release(
            "ID=ubuntu\nVERSION_ID=\"20.04\"\n"
        )));
        assert!(!is_supported_distro(&parse_os_release(
            "ID=alpine\nVERSION_ID=3.20\n"
        )));
        assert!(!is_supported_distro(&parse_os_release("")));
    }

    #[test]
    fn missing_libraries_produce_distro_specific_recovery_instructions_without_running_sudo() {
        let missing = vec![
            "libnss3.so".to_string(),
            "libnspr4.so".to_string(),
            "libweird.so.9".to_string(),
        ];
        let ubuntu = parse_os_release("ID=ubuntu\nVERSION_ID=\"24.04\"\n");
        let hint = install_hint(&ubuntu, &missing).unwrap();
        assert!(
            hint.contains("apt-get install -y libnss3 libnspr4"),
            "{hint}"
        );
        assert!(hint.contains("libweird.so.9"));
        let fedora = parse_os_release("ID=fedora\nVERSION_ID=41\n");
        assert!(
            install_hint(&fedora, &missing)
                .unwrap()
                .contains("dnf install -y nss nspr")
        );
        let arch = parse_os_release("ID=arch\n");
        assert!(
            install_hint(&arch, &missing)
                .unwrap()
                .contains("pacman -S --needed nss nspr")
        );
        let other = parse_os_release("ID=gentoo\n");
        let generic = install_hint(&other, &missing).unwrap();
        assert!(
            !generic.contains("sudo") && generic.contains("gerenciador de pacotes"),
            "{generic}"
        );
        assert_eq!(install_hint(&ubuntu, &[]), None);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn real_ldd_reports_no_missing_libraries_for_a_system_binary() {
        let ls = PathBuf::from("/bin/ls");
        if !ls.is_file() {
            return;
        }
        let report = check_linux_libraries(&ls).await.expect("ldd available");
        assert!(
            report.missing_libraries.is_empty(),
            "{:?}",
            report.missing_libraries
        );
        assert!(report.install_hint.is_none());
        assert!(!report.distro.id.is_empty());
    }

    #[tokio::test]
    async fn offline_download_is_a_clear_network_error() {
        let root = temp("offline");
        let error = crate::engines::DependencyManager::download_file_mapped(
            "http://127.0.0.1:9/chromium.zip",
            &root.join("c.zip"),
            Some(CHROMIUM_PLATFORMS[0].sha256),
            MAX_ARCHIVE_BYTES,
            None,
            "motion-studio",
            Arc::new(AtomicBool::new(false)),
            None,
            "Baixando...",
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("Falha na conexão"), "{error}");
    }
}
