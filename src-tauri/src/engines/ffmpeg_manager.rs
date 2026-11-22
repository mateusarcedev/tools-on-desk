//! App-managed FFmpeg + ffprobe for every supported OS/architecture.
//!
//! Binaries are downloaded from pinned URLs over HTTPS, rejected unless their SHA-256 equals the
//! value pinned below, extracted selectively (only `ffmpeg`, `ffprobe` and the license text),
//! validated by *running* them (including a real libx264 encode checked with ffprobe) and then
//! activated atomically. Nothing global is touched: the files live in the app's managed `binaries`
//! directory, which `ExternalToolManager` already searches before `PATH`.
//!
//! Provenance and licensing (see `docs/MEDIA-DEPENDENCIES.md`):
//! * Linux/Windows: BtbN/FFmpeg-Builds `gpl` static builds, FFmpeg n8.1.3, release tag
//!   `autobuild-2026-11-21-12-37`; hashes copied from the release's `checksums.sha256`.
//! * macOS: Martin Riedl's FFmpeg 9.1 release builds (built from public scripts), hashes from the
//!   `.sha256` files published next to each artifact and re-verified against the downloads.
//!
//! All pinned builds are `--enable-gpl --enable-version3` (GPL-3.0-or-later, libx264/libx265
//! enabled). ToolsOnDesk is GPL-3.0-only and does not redistribute them: the app downloads them on
//! the user's machine, so the source-offer obligations stay with the upstream distributors.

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

/// Increase when the pins change. An installed manifest with a *higher* serial than this build
/// knows about means the app was downgraded: refuse to overwrite the newer media tools.
pub const FFMPEG_PIN_SERIAL: u32 = 1;
const MANIFEST_FILE: &str = "ffmpeg.install.json";
const NOTICE_FILE: &str = "FFMPEG-NOTICE.txt";
const STAGING_PREFIX: &str = "ffmpeg-staging-";
const MAX_EXTRACTED_BYTES: u64 = 700 * 1024 * 1024;

pub struct FfmpegArtifact {
    pub url: &'static str,
    pub sha256: &'static str,
    pub format: ArchiveFormat,
    pub max_bytes: u64,
    /// Leading path components removed from entries before matching `entries`.
    pub strip: usize,
    /// `(path inside the archive after stripping, destination file name)`.
    pub entries: &'static [(&'static str, &'static str)],
}

pub struct FfmpegPlatform {
    pub id: &'static str,
    pub version: &'static str,
    pub source: &'static str,
    pub artifacts: &'static [FfmpegArtifact],
}

const UNIX_BTBN_ENTRIES: &[(&str, &str)] = &[
    ("bin/ffmpeg", "ffmpeg"),
    ("bin/ffprobe", "ffprobe"),
    ("LICENSE.txt", "FFMPEG-LICENSE.txt"),
];
const WIN_BTBN_ENTRIES: &[(&str, &str)] = &[
    ("bin/ffmpeg.exe", "ffmpeg.exe"),
    ("bin/ffprobe.exe", "ffprobe.exe"),
    ("LICENSE.txt", "FFMPEG-LICENSE.txt"),
];

pub const FFMPEG_PLATFORMS: [FfmpegPlatform; 6] = [
    FfmpegPlatform {
        id: "linux-x64",
        version: "n8.1.3-39-g660b5aa7db (BtbN gpl)",
        source: "https://github.com/BtbN/FFmpeg-Builds",
        artifacts: &[FfmpegArtifact {
            url: "https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-11-21-12-37/ffmpeg-n8.1.3-39-g660b5aa7db-linux64-gpl-8.1.tar.xz",
            sha256: "85d6d2c617fa4e2bee9ea105b5532c66ac866ada0a9a650a088e6fb096c7eeff",
            format: ArchiveFormat::TarXz,
            max_bytes: 250 * 1024 * 1024,
            strip: 1,
            entries: UNIX_BTBN_ENTRIES,
        }],
    },
    FfmpegPlatform {
        id: "linux-arm64",
        version: "n8.1.3-39-g660b5aa7db (BtbN gpl)",
        source: "https://github.com/BtbN/FFmpeg-Builds",
        artifacts: &[FfmpegArtifact {
            url: "https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-11-21-12-37/ffmpeg-n8.1.3-39-g660b5aa7db-linuxarm64-gpl-8.1.tar.xz",
            sha256: "d221332b645f15bdef4900948ed509417d68e3f4c07fd6453426c8aa3e99a0ea",
            format: ArchiveFormat::TarXz,
            max_bytes: 250 * 1024 * 1024,
            strip: 1,
            entries: UNIX_BTBN_ENTRIES,
        }],
    },
    FfmpegPlatform {
        id: "win-x64",
        version: "n8.1.3-39-g660b5aa7db (BtbN gpl)",
        source: "https://github.com/BtbN/FFmpeg-Builds",
        artifacts: &[FfmpegArtifact {
            url: "https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-11-21-12-37/ffmpeg-n8.1.3-39-g660b5aa7db-win64-gpl-8.1.zip",
            sha256: "bac21c7550d0daee47ab58f19e93d285fdb040c95252e63d18c36978a131f1ca",
            format: ArchiveFormat::Zip,
            max_bytes: 300 * 1024 * 1024,
            strip: 1,
            entries: WIN_BTBN_ENTRIES,
        }],
    },
    FfmpegPlatform {
        id: "win-arm64",
        version: "n8.1.3-39-g660b5aa7db (BtbN gpl)",
        source: "https://github.com/BtbN/FFmpeg-Builds",
        artifacts: &[FfmpegArtifact {
            url: "https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-11-21-12-37/ffmpeg-n8.1.3-39-g660b5aa7db-winarm64-gpl-8.1.zip",
            sha256: "031c5fa988c7f5bed8b9dd6c807f03e626133bcb15775553cc785ceffd93c712",
            format: ArchiveFormat::Zip,
            max_bytes: 300 * 1024 * 1024,
            strip: 1,
            entries: WIN_BTBN_ENTRIES,
        }],
    },
    FfmpegPlatform {
        id: "darwin-x64",
        version: "9.1 (martin-riedl.de release 1795212433)",
        source: "https://ffmpeg.martin-riedl.de",
        artifacts: &[
            FfmpegArtifact {
                url: "https://ffmpeg.martin-riedl.de/download/macos/amd64/1795212433_9.1/ffmpeg.zip",
                sha256: "35b3d82cccc2c1d644d49d15f5e57eb913a08ef68f798042c90eecec62c51f1e",
                format: ArchiveFormat::Zip,
                max_bytes: 120 * 1024 * 1024,
                strip: 0,
                entries: &[("ffmpeg", "ffmpeg")],
            },
            FfmpegArtifact {
                url: "https://ffmpeg.martin-riedl.de/download/macos/amd64/1795212433_9.1/ffprobe.zip",
                sha256: "41ca7b7cba7992e33f1da3f1bf54db8ec103a4d387b1bfac3162062e8b1074ad",
                format: ArchiveFormat::Zip,
                max_bytes: 120 * 1024 * 1024,
                strip: 0,
                entries: &[("ffprobe", "ffprobe")],
            },
        ],
    },
    FfmpegPlatform {
        id: "darwin-arm64",
        version: "9.1 (martin-riedl.de release 1795207104)",
        source: "https://ffmpeg.martin-riedl.de",
        artifacts: &[
            FfmpegArtifact {
                url: "https://ffmpeg.martin-riedl.de/download/macos/arm64/1795207104_9.1/ffmpeg.zip",
                sha256: "1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1",
                format: ArchiveFormat::Zip,
                max_bytes: 120 * 1024 * 1024,
                strip: 0,
                entries: &[("ffmpeg", "ffmpeg")],
            },
            FfmpegArtifact {
                url: "https://ffmpeg.martin-riedl.de/download/macos/arm64/1795207104_9.1/ffprobe.zip",
                sha256: "6ef2df5f575042923a28537ab37adf936f28bf3e7b85de23a1447ed447ec1dbd",
                format: ArchiveFormat::Zip,
                max_bytes: 120 * 1024 * 1024,
                strip: 0,
                entries: &[("ffprobe", "ffprobe")],
            },
        ],
    },
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FfmpegManifest {
    pub schema: String,
    pub serial: u32,
    pub platform: String,
    pub version: String,
    pub license: String,
    pub source: String,
    pub artifacts: Vec<ManifestArtifact>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestArtifact {
    pub url: String,
    pub sha256: String,
}

/// How strictly freshly installed binaries are validated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Validation {
    /// Both binaries answer `-version` with the expected banner (used by tests with stand-ins).
    Version,
    /// `Version` plus a real libx264 encode that ffprobe must read back (production default).
    Encode,
}

pub fn current_platform() -> AppResult<&'static FfmpegPlatform> {
    let id = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("macos", "aarch64") => "darwin-arm64",
        ("windows", "x86_64") => "win-x64",
        ("windows", "aarch64") => "win-arm64",
        (os, arch) => {
            return Err(AppError::Dependency(format!(
                "Este sistema ({os}/{arch}) não tem FFmpeg gerenciado pelo aplicativo."
            )));
        }
    };
    FFMPEG_PLATFORMS
        .iter()
        .find(|platform| platform.id == id)
        .ok_or_else(|| AppError::Dependency(format!("Plataforma FFmpeg desconhecida: {id}.")))
}

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

pub fn managed_ffmpeg_in(dir: &Path) -> PathBuf {
    dir.join(exe("ffmpeg"))
}

pub fn managed_ffprobe_in(dir: &Path) -> PathBuf {
    dir.join(exe("ffprobe"))
}

fn read_manifest(dir: &Path) -> Option<FfmpegManifest> {
    serde_json::from_str(&fs::read_to_string(dir.join(MANIFEST_FILE)).ok()?).ok()
}

/// Both managed binaries when a *complete* manifest matching this build's pin exists.
pub fn managed_pair_in(dir: &Path, platform: &FfmpegPlatform) -> Option<(PathBuf, PathBuf)> {
    let manifest = read_manifest(dir)?;
    let expected: Vec<&str> = platform.artifacts.iter().map(|a| a.sha256).collect();
    let actual: Vec<&str> = manifest
        .artifacts
        .iter()
        .map(|a| a.sha256.as_str())
        .collect();
    if manifest.status != "complete"
        || manifest.platform != platform.id
        || manifest.serial != FFMPEG_PIN_SERIAL
        || expected != actual
    {
        return None;
    }
    let (ffmpeg, ffprobe) = (managed_ffmpeg_in(dir), managed_ffprobe_in(dir));
    (ffmpeg.is_file() && ffprobe.is_file()).then_some((ffmpeg, ffprobe))
}

/// Managed FFmpeg/ffprobe for this machine, if the app already prepared them.
pub fn managed_pair() -> Option<(PathBuf, PathBuf)> {
    let platform = current_platform().ok()?;
    managed_pair_in(&crate::platform::PathManager::binaries_dir(), platform)
}

fn notice_text(platform: &FfmpegPlatform) -> String {
    format!(
        "FFmpeg/ffprobe managed by ToolsOnDesk\n\
         Platform: {}\nVersion: {}\nSource: {}\n\
         License: GPL-3.0-or-later (built with --enable-gpl --enable-version3; includes libx264/libx265).\n\
         These binaries are downloaded on this computer from the source above and verified against a\n\
         SHA-256 pinned in ToolsOnDesk. ToolsOnDesk does not redistribute them. The corresponding\n\
         source code is offered by the upstream distributor and at https://ffmpeg.org/.\n\
         FFmpeg is a trademark of Fabrice Bellard, originator of the FFmpeg project.\n",
        platform.id, platform.version, platform.source
    )
}

/// Runs `-version` on both binaries; with [`Validation::Encode`] also performs a real libx264
/// encode and reads it back with ffprobe.
pub async fn validate_binaries(
    ffmpeg: &Path,
    ffprobe: &Path,
    level: Validation,
    scratch: &Path,
) -> AppResult<()> {
    for (binary, banner) in [(ffmpeg, "ffmpeg version"), (ffprobe, "ffprobe version")] {
        let output = run_tool(binary, &["-version"]).await.map_err(|error| {
            AppError::Dependency(format!(
                "{} não pôde ser executado neste sistema: {error}",
                binary.file_name().unwrap_or_default().to_string_lossy()
            ))
        })?;
        if !output.status.success() || !String::from_utf8_lossy(&output.stdout).contains(banner) {
            return Err(AppError::Dependency(format!(
                "{} não respondeu como esperado ao teste de versão.",
                binary.file_name().unwrap_or_default().to_string_lossy()
            )));
        }
    }
    if level == Validation::Encode {
        encode_smoke_test(ffmpeg, ffprobe, scratch).await?;
    }
    Ok(())
}

/// Real encode: 15 frames of a test pattern with libx264, then ffprobe must report h264 and 15
/// decodable frames. Used for installation validation and as the render-capability smoke test.
pub async fn encode_smoke_test(ffmpeg: &Path, ffprobe: &Path, scratch: &Path) -> AppResult<()> {
    fs::create_dir_all(scratch)?;
    let video = scratch.join("smoke.mp4");
    let output = run_tool(
        ffmpeg,
        &[
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=128x72:rate=30:duration=0.5",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            video.to_str().unwrap_or_default(),
        ],
    )
    .await
    .map_err(|error| {
        AppError::Dependency(format!("Teste de codificação do FFmpeg falhou: {error}"))
    })?;
    if !output.status.success() || !video.is_file() {
        return Err(AppError::Dependency(format!(
            "O FFmpeg não conseguiu codificar vídeo H.264 (libx264): {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let probe = run_tool(
        ffprobe,
        &[
            "-v",
            "error",
            "-count_frames",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,nb_read_frames",
            "-of",
            "csv=p=0",
            video.to_str().unwrap_or_default(),
        ],
    )
    .await
    .map_err(|error| {
        AppError::Dependency(format!("ffprobe não pôde ler o vídeo de teste: {error}"))
    })?;
    let text = String::from_utf8_lossy(&probe.stdout).trim().to_string();
    if !probe.status.success() || text != "h264,15" {
        return Err(AppError::Dependency(format!(
            "O vídeo de teste não confere (esperado h264,15; obtido {text:?})."
        )));
    }
    let _ = fs::remove_file(&video);
    Ok(())
}

async fn run_tool(binary: &Path, args: &[&str]) -> Result<std::process::Output, String> {
    // A freshly written executable can briefly report ETXTBSY ("text file busy") on Linux when
    // another thread forks while the file was still open for writing; retrying is the standard fix.
    let mut attempt = 0;
    loop {
        let mut command = tokio::process::Command::new(binary);
        command.args(args).stdin(std::process::Stdio::null());
        crate::platform::ProcessManager::configure_command(&mut command);
        let result = tokio::time::timeout(Duration::from_secs(60), command.output())
            .await
            .map_err(|_| "tempo esgotado".to_string())?;
        match result {
            Err(error) if error.raw_os_error() == Some(26) && attempt < 8 => {
                attempt += 1;
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            other => return other.map_err(|error| error.to_string()),
        }
    }
}

/// Verifies, extracts, validates and activates already-downloaded artifacts.
///
/// `archives[i]` is the local file for `platform.artifacts[i]`. `dir` is the managed binaries
/// directory. An existing install is replaced only after the new one validated.
pub async fn install_from_archives(
    platform: &FfmpegPlatform,
    archives: &[PathBuf],
    dir: &Path,
    level: Validation,
) -> AppResult<()> {
    if archives.len() != platform.artifacts.len() {
        return Err(AppError::Internal(
            "Número de arquivos FFmpeg inesperado.".into(),
        ));
    }
    if let Some(installed) = read_manifest(dir) {
        if installed.serial > FFMPEG_PIN_SERIAL {
            return Err(AppError::Dependency(
                "Há uma versão mais nova das ferramentas de mídia instalada. Atualize o ToolsOnDesk em vez de reverter.".into(),
            ));
        }
    }
    for (archive, artifact) in archives.iter().zip(platform.artifacts) {
        let actual = crate::engines::managed_archive::sha256_of_file(archive)?;
        if !actual.eq_ignore_ascii_case(artifact.sha256) {
            return Err(AppError::Dependency(
                "Um arquivo do FFmpeg baixado está corrompido ou foi alterado (verificação SHA-256 falhou). Nada foi instalado; tente novamente.".into(),
            ));
        }
    }
    fs::create_dir_all(dir).map_err(|error| {
        AppError::Dependency(format!(
            "Não foi possível criar a pasta de ferramentas do aplicativo ({}): {error}",
            dir.display()
        ))
    })?;
    let stage = dir.join(format!("{STAGING_PREFIX}{}", Uuid::new_v4()));
    let result = stage_and_activate(platform, archives, dir, &stage, level).await;
    let _ = fs::remove_dir_all(&stage);
    result
}

async fn stage_and_activate(
    platform: &FfmpegPlatform,
    archives: &[PathBuf],
    dir: &Path,
    stage: &Path,
    level: Validation,
) -> AppResult<()> {
    fs::create_dir(stage)?;
    let mut produced: Vec<&'static str> = Vec::new();
    for (archive, artifact) in archives.iter().zip(platform.artifacts) {
        let map = |relative: &Path| -> Option<PathBuf> {
            let key = relative.to_str()?.replace('\\', "/");
            artifact
                .entries
                .iter()
                .find(|(inside, _)| *inside == key)
                .map(|(_, dest)| PathBuf::from(dest))
        };
        managed_archive::extract_archive(
            archive,
            artifact.format,
            stage,
            artifact.strip,
            Some(&map),
            MAX_EXTRACTED_BYTES,
        )?;
        // Only files that were really extracted are activated (e.g. a license may be absent).
        produced.extend(
            artifact
                .entries
                .iter()
                .map(|(_, dest)| *dest)
                .filter(|dest| stage.join(dest).is_file()),
        );
    }
    for name in [exe("ffmpeg"), exe("ffprobe")] {
        if !stage.join(&name).is_file() {
            return Err(AppError::Dependency(format!(
                "O pacote do FFmpeg não continha {name}."
            )));
        }
    }
    let (ffmpeg, ffprobe) = (managed_ffmpeg_in(stage), managed_ffprobe_in(stage));
    validate_binaries(&ffmpeg, &ffprobe, level, &stage.join("validation")).await?;
    let _ = fs::remove_dir_all(stage.join("validation"));

    fs::write(stage.join(NOTICE_FILE), notice_text(platform))?;
    produced.push(NOTICE_FILE);
    let manifest = FfmpegManifest {
        schema: "toolsondesk-ffmpeg@1".into(),
        serial: FFMPEG_PIN_SERIAL,
        platform: platform.id.into(),
        version: platform.version.into(),
        license: "GPL-3.0-or-later".into(),
        source: platform.source.into(),
        artifacts: platform
            .artifacts
            .iter()
            .map(|a| ManifestArtifact {
                url: a.url.into(),
                sha256: a.sha256.into(),
            })
            .collect(),
        status: "complete".into(),
    };
    fs::write(
        stage.join(MANIFEST_FILE),
        serde_json::to_vec_pretty(&manifest)
            .map_err(|error| AppError::Internal(format!("Manifesto FFmpeg inválido: {error}")))?,
    )?;
    // The manifest is activated last: a half-activated install never looks complete.
    let mut names: Vec<String> = produced
        .iter()
        .map(|name| exe_name_if_binary(name))
        .collect();
    names.push(MANIFEST_FILE.into());
    activate_files(stage, dir, &names)
}

fn exe_name_if_binary(name: &str) -> String {
    match name {
        "ffmpeg" | "ffprobe" => exe(name),
        other => other.to_string(),
    }
}

/// Renames each staged file into `dir`, keeping the previous file as a backup until every rename
/// succeeded; on failure everything is rolled back.
fn activate_files(stage: &Path, dir: &Path, names: &[String]) -> AppResult<()> {
    let mut backups: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut activated: Vec<PathBuf> = Vec::new();
    let result = (|| -> AppResult<()> {
        for name in names {
            let target = dir.join(name);
            if target.exists() {
                let backup = dir.join(format!(".{name}.backup-{}", Uuid::new_v4().simple()));
                fs::rename(&target, &backup).map_err(|error| {
                    AppError::Dependency(format!(
                        "Não foi possível substituir {name} (está em uso?): {error}"
                    ))
                })?;
                backups.push((backup, target.clone()));
            }
            fs::rename(stage.join(name), &target).map_err(|error| {
                AppError::Dependency(format!("Falha ao ativar {name}: {error}"))
            })?;
            activated.push(target);
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            for (backup, _) in backups {
                let _ = fs::remove_file(backup);
            }
            Ok(())
        }
        Err(error) => {
            for target in activated {
                let _ = fs::remove_file(target);
            }
            for (backup, target) in backups {
                let _ = fs::rename(backup, target);
            }
            Err(error)
        }
    }
}

/// A working FFmpeg + ffprobe pair: the managed one, or any other found by
/// `ExternalToolManager`, but only if a real libx264 encode succeeds (never trusts the name).
pub async fn usable_pair() -> Option<(PathBuf, PathBuf)> {
    let candidate = managed_pair().or_else(|| {
        Some((
            crate::engines::ExternalToolManager::find_executable("ffmpeg")?,
            crate::engines::ExternalToolManager::find_executable("ffprobe")?,
        ))
    })?;
    let scratch =
        std::env::temp_dir().join(format!("tod-ffmpeg-check-{}", Uuid::new_v4().simple()));
    let ok = encode_smoke_test(&candidate.0, &candidate.1, &scratch)
        .await
        .is_ok();
    let _ = fs::remove_dir_all(&scratch);
    ok.then_some(candidate)
}

/// Ensures the managed FFmpeg/ffprobe exist and are valid, downloading them when needed.
pub async fn ensure_managed_ffmpeg(
    app: Option<&AppHandle>,
    cancel: Arc<AtomicBool>,
    window: (f64, f64),
    dep_id: &str,
) -> AppResult<(PathBuf, PathBuf)> {
    let platform = current_platform()?;
    let dir = crate::platform::PathManager::binaries_dir();
    if let Some(pair) = managed_pair_in(&dir, platform) {
        return Ok(pair);
    }
    fs::create_dir_all(&dir).map_err(|error| {
        AppError::Dependency(format!(
            "Não foi possível criar a pasta de ferramentas do aplicativo ({}): {error}",
            dir.display()
        ))
    })?;
    let _lock = managed_archive::InstallLock::acquire(&dir, "ffmpeg")?;
    if let Some(pair) = managed_pair_in(&dir, platform) {
        return Ok(pair);
    }
    managed_archive::cleanup_stale(
        &dir,
        &[STAGING_PREFIX, "ffmpeg-download-"],
        Duration::from_secs(3600),
    );
    let download_dir = dir.join(format!("ffmpeg-download-{}", Uuid::new_v4()));
    fs::create_dir(&download_dir)?;
    let result = async {
        let count = platform.artifacts.len() as f64;
        let (start, end) = window;
        let mut archives = Vec::new();
        for (index, artifact) in platform.artifacts.iter().enumerate() {
            let file_name = artifact.url.rsplit('/').next().unwrap_or("ffmpeg.bin");
            let path = download_dir.join(format!("{index}-{file_name}"));
            let slice = (end - start) / count;
            crate::engines::DependencyManager::download_file_mapped(
                artifact.url,
                &path,
                Some(artifact.sha256),
                artifact.max_bytes,
                app,
                dep_id,
                cancel.clone(),
                Some((
                    start + slice * index as f64,
                    start + slice * (index as f64 + 1.0),
                )),
                "Baixando FFmpeg e ffprobe...",
            )
            .await?;
            archives.push(path);
        }
        install_from_archives(platform, &archives, &dir, Validation::Encode).await?;
        managed_pair_in(&dir, platform).ok_or_else(|| {
            AppError::Dependency("A verificação final do FFmpeg gerenciado falhou.".into())
        })
    }
    .await;
    let _ = fs::remove_dir_all(&download_dir);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tod_ffm_{tag}_{}_{}",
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

    fn fake_tool(name: &str) -> Vec<u8> {
        format!("#!/bin/sh\necho '{name} version fake'\n").into_bytes()
    }

    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            for (name, data) in entries {
                let options = zip::write::SimpleFileOptions::default().unix_permissions(0o755);
                writer.start_file(*name, options).unwrap();
                writer.write_all(data).unwrap();
            }
            writer.finish().unwrap();
        }
        buffer.into_inner()
    }

    /// Builds a stand-in platform whose single artifact matches `archive`'s hash.
    fn standin(archive: &[u8]) -> (&'static FfmpegPlatform, PathBuf) {
        let sha_hex: &'static str = Box::leak(sha(archive).into_boxed_str());
        let artifacts: &'static [FfmpegArtifact] = Box::leak(Box::new([FfmpegArtifact {
            url: "https://example.invalid/ffmpeg.zip",
            sha256: sha_hex,
            format: ArchiveFormat::Zip,
            max_bytes: 10 << 20,
            strip: 1,
            entries: &[
                ("bin/ffmpeg", "ffmpeg"),
                ("bin/ffprobe", "ffprobe"),
                ("LICENSE.txt", "FFMPEG-LICENSE.txt"),
            ],
        }]));
        let platform: &'static FfmpegPlatform = Box::leak(Box::new(FfmpegPlatform {
            id: current_platform().map(|p| p.id).unwrap_or("linux-x64"),
            version: "test",
            source: "test",
            artifacts,
        }));
        let root = temp("archive");
        let path = root.join("ffmpeg.zip");
        fs::write(&path, archive).unwrap();
        (platform, path)
    }

    #[test]
    fn pinned_table_is_complete_and_consistent() {
        assert_eq!(FFMPEG_PLATFORMS.len(), 6);
        let mut ids = std::collections::HashSet::new();
        for platform in &FFMPEG_PLATFORMS {
            assert!(ids.insert(platform.id));
            assert!(!platform.artifacts.is_empty());
            let produced: Vec<&str> = platform
                .artifacts
                .iter()
                .flat_map(|a| a.entries.iter().map(|(_, d)| d.trim_end_matches(".exe")))
                .collect();
            assert!(
                produced.contains(&"ffmpeg") && produced.contains(&"ffprobe"),
                "{}",
                platform.id
            );
            for artifact in platform.artifacts {
                assert!(artifact.url.starts_with("https://"), "{}", artifact.url);
                assert_eq!(artifact.sha256.len(), 64);
                assert!(artifact.sha256.chars().all(|c| c.is_ascii_hexdigit()));
                for (_, dest) in artifact.entries {
                    assert!(!dest.contains('/') && !dest.contains(".."), "{dest}");
                }
            }
            // Windows artifacts are zips with .exe names; Linux uses tar.xz; macOS two zips.
            if platform.id.starts_with("win-") {
                assert!(
                    platform.artifacts[0]
                        .entries
                        .iter()
                        .any(|(_, d)| *d == "ffmpeg.exe")
                );
            }
            if platform.id.starts_with("darwin-") {
                assert_eq!(platform.artifacts.len(), 2);
            }
        }
        assert!(
            current_platform().is_ok(),
            "host platform must be supported"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn installs_verifies_and_marks_complete_without_touching_other_files() {
        let archive = zip_of(&[
            ("rel/bin/ffmpeg", &fake_tool("ffmpeg")),
            ("rel/bin/ffprobe", &fake_tool("ffprobe")),
            ("rel/bin/ffplay", b"unwanted"),
            ("rel/LICENSE.txt", b"GPL"),
        ]);
        let (platform, path) = standin(&archive);
        let dir = temp("ok");
        fs::write(dir.join("yt-dlp"), b"user tool").unwrap();
        install_from_archives(platform, &[path], &dir, Validation::Version)
            .await
            .expect("install");
        assert!(managed_pair_in(&dir, platform).is_some());
        assert!(
            !dir.join("ffplay").exists(),
            "only wanted entries are extracted"
        );
        assert_eq!(
            fs::read(dir.join("yt-dlp")).unwrap(),
            b"user tool",
            "other tools untouched"
        );
        assert!(dir.join(NOTICE_FILE).is_file() && dir.join("FFMPEG-LICENSE.txt").is_file());
        let leftovers = fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with(STAGING_PREFIX))
            .count();
        assert_eq!(leftovers, 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn tampered_download_is_rejected_and_keeps_the_previous_install() {
        let good = zip_of(&[
            ("rel/bin/ffmpeg", &fake_tool("ffmpeg")),
            ("rel/bin/ffprobe", &fake_tool("ffprobe")),
        ]);
        let (platform, path) = standin(&good);
        let dir = temp("tamper");
        install_from_archives(platform, &[path.clone()], &dir, Validation::Version)
            .await
            .unwrap();
        let before = fs::read(managed_ffmpeg_in(&dir)).unwrap();
        let mut bad = good.clone();
        let last = bad.len() / 2;
        bad[last] ^= 0xFF;
        fs::write(&path, &bad).unwrap();
        let error = install_from_archives(platform, &[path], &dir, Validation::Version)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("SHA-256"), "{error}");
        assert_eq!(fs::read(managed_ffmpeg_in(&dir)).unwrap(), before);
        assert!(managed_pair_in(&dir, platform).is_some());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn missing_ffprobe_and_incompatible_executables_are_rejected() {
        // ffprobe absent from the archive.
        let no_probe = zip_of(&[("rel/bin/ffmpeg", &fake_tool("ffmpeg"))]);
        let (platform, path) = standin(&no_probe);
        let dir = temp("noprobe");
        let error = install_from_archives(platform, &[path], &dir, Validation::Version)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("ffprobe"), "{error}");
        assert!(managed_pair_in(&dir, platform).is_none());

        // "Incompatible executable": not a runnable binary at all (wrong arch / corrupt).
        let broken = zip_of(&[
            ("rel/bin/ffmpeg", b"\x7fELF garbage that cannot execute"),
            ("rel/bin/ffprobe", &fake_tool("ffprobe")),
        ]);
        let (platform2, path2) = standin(&broken);
        let dir2 = temp("broken");
        let error = install_from_archives(platform2, &[path2], &dir2, Validation::Version)
            .await
            .unwrap_err();
        assert!(
            error.to_string().contains("não pôde ser executado")
                || error.to_string().contains("não respondeu"),
            "{error}"
        );
        assert!(managed_pair_in(&dir2, platform2).is_none());
        assert!(
            !fs::read_dir(&dir2)
                .unwrap()
                .filter_map(Result::ok)
                .any(|e| e.file_name().to_string_lossy().starts_with(STAGING_PREFIX))
        );

        // Wrong banner (some other program named ffmpeg).
        let imposter = zip_of(&[
            ("rel/bin/ffmpeg", b"#!/bin/sh\necho hello\n"),
            ("rel/bin/ffprobe", &fake_tool("ffprobe")),
        ]);
        let (platform3, path3) = standin(&imposter);
        let error =
            install_from_archives(platform3, &[path3], &temp("imposter"), Validation::Version)
                .await
                .unwrap_err();
        assert!(
            error.to_string().contains("não respondeu como esperado"),
            "{error}"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn partial_or_foreign_manifests_do_not_count_as_installed_and_downgrade_is_refused() {
        let archive = zip_of(&[
            ("rel/bin/ffmpeg", &fake_tool("ffmpeg")),
            ("rel/bin/ffprobe", &fake_tool("ffprobe")),
        ]);
        let (platform, path) = standin(&archive);
        let dir = temp("manifest");
        install_from_archives(platform, &[path.clone()], &dir, Validation::Version)
            .await
            .unwrap();
        let mut manifest = read_manifest(&dir).unwrap();

        manifest.status = "downloading".into();
        fs::write(
            dir.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        assert!(
            managed_pair_in(&dir, platform).is_none(),
            "interrupted install"
        );

        manifest.status = "complete".into();
        manifest.artifacts[0].sha256 = "0".repeat(64);
        fs::write(
            dir.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        assert!(managed_pair_in(&dir, platform).is_none(), "different pin");

        manifest.artifacts[0].sha256 = platform.artifacts[0].sha256.into();
        manifest.serial = FFMPEG_PIN_SERIAL + 1;
        fs::write(
            dir.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        let error = install_from_archives(platform, &[path], &dir, Validation::Version)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("mais nova"), "{error}");
        assert!(managed_ffmpeg_in(&dir).is_file(), "newer install untouched");

        fs::remove_file(managed_ffprobe_in(&dir)).unwrap();
        manifest.serial = FFMPEG_PIN_SERIAL;
        fs::write(
            dir.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        assert!(managed_pair_in(&dir, platform).is_none(), "missing ffprobe");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn paths_with_spaces_and_unicode_work() {
        let archive = zip_of(&[
            ("rel/bin/ffmpeg", &fake_tool("ffmpeg")),
            ("rel/bin/ffprobe", &fake_tool("ffprobe")),
        ]);
        let (platform, path) = standin(&archive);
        let dir = temp("espaço ñ 日本").join("pasta com espaços");
        install_from_archives(platform, &[path], &dir, Validation::Version)
            .await
            .unwrap();
        let (ffmpeg, _) = managed_pair_in(&dir, platform).unwrap();
        let output = run_tool(&ffmpeg, &["-version"]).await.unwrap();
        assert!(String::from_utf8_lossy(&output.stdout).contains("ffmpeg version"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unwritable_directory_gives_a_clear_error() {
        use std::os::unix::fs::PermissionsExt;
        let base = temp("ro");
        let locked = base.join("locked");
        fs::create_dir(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        if fs::File::create(locked.join("probe")).is_ok() {
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
            return; // privileged user: the check is meaningless
        }
        let archive = zip_of(&[
            ("rel/bin/ffmpeg", &fake_tool("ffmpeg")),
            ("rel/bin/ffprobe", &fake_tool("ffprobe")),
        ]);
        let (platform, path) = standin(&archive);
        let error = install_from_archives(
            platform,
            &[path],
            &locked.join("binaries"),
            Validation::Version,
        )
        .await
        .unwrap_err();
        assert!(
            error.to_string().contains("Não foi possível criar a pasta"),
            "{error}"
        );
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[tokio::test]
    async fn offline_download_reports_a_network_error_and_leaves_nothing() {
        let dir = temp("offline");
        let target = dir.join("ffmpeg.zip");
        let error = crate::engines::DependencyManager::download_file_mapped(
            "http://127.0.0.1:9/ffmpeg.zip",
            &target,
            Some(FFMPEG_PLATFORMS[0].artifacts[0].sha256),
            1 << 20,
            None,
            "ffmpeg",
            Arc::new(AtomicBool::new(false)),
            None,
            "Baixando...",
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("Falha na conexão"), "{error}");
        assert!(!target.exists());
    }

    /// Works with whatever ffmpeg is on the machine (skipped when none): proves the encode smoke
    /// test really encodes and reads back, and that it fails for a binary that cannot encode.
    #[tokio::test]
    async fn encode_smoke_test_uses_real_binaries_when_available() {
        let (Some(ffmpeg), Some(ffprobe)) = (
            crate::engines::ExternalToolManager::find_executable("ffmpeg"),
            crate::engines::ExternalToolManager::find_executable("ffprobe"),
        ) else {
            eprintln!("ffmpeg/ffprobe not found: skipping real encode check");
            return;
        };
        let scratch = temp("encode");
        encode_smoke_test(&ffmpeg, &ffprobe, &scratch)
            .await
            .expect("real encode");
        // ffprobe pointed at a non-ffprobe program must fail the check.
        let sh = PathBuf::from("/bin/sh");
        if sh.is_file() {
            assert!(encode_smoke_test(&ffmpeg, &sh, &scratch).await.is_err());
        }
    }
}
