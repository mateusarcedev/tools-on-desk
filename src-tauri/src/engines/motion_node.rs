//! App-managed Node.js runtime for the MOTION packages.
//!
//! The end user never installs Node.js or npm. The app downloads the official Node.js release
//! archive for the current OS/architecture, verifies it against a SHA-256 pinned in this file,
//! extracts it into an app-owned directory (no administrator rights) and records a completion
//! marker. Installs are staged and swapped atomically, so an interrupted or corrupted install never
//! replaces a working one.
//!
//! Trust anchor: the pinned hashes below were copied from `https://nodejs.org/dist/v24.22.3/SHASUMS256.txt`.
//! The archive is only ever fetched from `nodejs.org` over HTTPS and is rejected on any mismatch.

use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};
use tauri::AppHandle;
use uuid::Uuid;

/// Pinned Node.js LTS release ("Krypton"). MOTION Core 1.1.1 requires Node >= 20.
pub const NODE_VERSION: &str = "24.22.3";
const NODE_DIST_BASE: &str = "https://nodejs.org/dist";
/// Largest archive accepted (the real ones are 30-60 MB).
const MAX_ARCHIVE_BYTES: u64 = 200 * 1024 * 1024;
/// Zip-bomb guards for the extracted tree (a real Node release is ~200 MB, ~10k entries).
const MAX_EXTRACTED_BYTES: u64 = 900 * 1024 * 1024;
const MAX_ENTRIES: usize = 60_000;
const MARKER_FILE: &str = ".toolsondesk-node.json";
const STAGING_PREFIX: &str = "node-staging-";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    TarGz,
    Zip,
}

#[derive(Debug, Clone, Copy)]
pub struct NodeTarget {
    /// Node.js platform id, e.g. `linux-x64`.
    pub id: &'static str,
    pub archive: &'static str,
    pub sha256: &'static str,
    pub kind: ArchiveKind,
    /// Node executable relative to the extracted release root.
    pub binary: &'static str,
}

pub const NODE_TARGETS: [NodeTarget; 6] = [
    NodeTarget {
        id: "linux-x64",
        archive: "node-v24.22.3-linux-x64.tar.gz",
        sha256: "061ec3e3062115705b56b51fa9cc330ab50d34b6969387d4e4b1a50c6809acc2",
        kind: ArchiveKind::TarGz,
        binary: "bin/node",
    },
    NodeTarget {
        id: "linux-arm64",
        archive: "node-v24.22.3-linux-arm64.tar.gz",
        sha256: "261af2af250dfd7e9f25cf151d1b2713a0adf8f10a9ad116c4947f68627affe8",
        kind: ArchiveKind::TarGz,
        binary: "bin/node",
    },
    NodeTarget {
        id: "darwin-x64",
        archive: "node-v24.22.3-darwin-x64.tar.gz",
        sha256: "977614af0504c81045e7fd85596dbca0e5f951b96681516dadafedcca8c447f7",
        kind: ArchiveKind::TarGz,
        binary: "bin/node",
    },
    NodeTarget {
        id: "darwin-arm64",
        archive: "node-v24.22.3-darwin-arm64.tar.gz",
        sha256: "ff6e17d4874b76d272212b908cc020d6e815fba5a6c7eaaa06add725840307fd",
        kind: ArchiveKind::TarGz,
        binary: "bin/node",
    },
    NodeTarget {
        id: "win-x64",
        archive: "node-v24.22.3-win-x64.zip",
        sha256: "e612af99f626ab415ea225af6bce5c971feb448cb5cae250bb1c3fa50c5f7d9f",
        kind: ArchiveKind::Zip,
        binary: "node.exe",
    },
    NodeTarget {
        id: "win-arm64",
        archive: "node-v24.22.3-win-arm64.zip",
        sha256: "b3cc74a295b39d4f273271e96f58c06dd2b35757ca12abec64c7d0598b434f14",
        kind: ArchiveKind::Zip,
        binary: "node.exe",
    },
];

#[derive(Debug, Serialize, Deserialize)]
struct NodeMarker {
    schema: String,
    version: String,
    target: String,
    archive_sha256: String,
    status: String,
}

/// Node.js platform id for the machine the app runs on.
pub fn current_target() -> AppResult<&'static NodeTarget> {
    let id = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("macos", "aarch64") => "darwin-arm64",
        ("windows", "x86_64") => "win-x64",
        ("windows", "aarch64") => "win-arm64",
        (os, arch) => {
            return Err(AppError::Dependency(format!(
                "Este sistema ({os}/{arch}) ainda não tem Node.js gerenciado pelo aplicativo."
            )));
        }
    };
    NODE_TARGETS
        .iter()
        .find(|target| target.id == id)
        .ok_or_else(|| AppError::Dependency(format!("Plataforma Node.js desconhecida: {id}.")))
}

pub fn download_url(target: &NodeTarget) -> String {
    format!("{NODE_DIST_BASE}/v{NODE_VERSION}/{}", target.archive)
}

/// Returns the Node executable of a *complete*, version-matching managed install in `dir`.
pub fn managed_node_binary_in(dir: &Path, target: &NodeTarget) -> Option<PathBuf> {
    let marker: NodeMarker =
        serde_json::from_str(&fs::read_to_string(dir.join(MARKER_FILE)).ok()?).ok()?;
    if marker.status != "complete" || marker.version != NODE_VERSION || marker.target != target.id {
        return None;
    }
    let binary = dir.join(target.binary);
    binary.is_file().then_some(binary)
}

/// Managed Node executable for this machine, when the app already prepared one.
pub fn managed_node_binary() -> Option<PathBuf> {
    let target = current_target().ok()?;
    managed_node_binary_in(&crate::platform::PathManager::motion_node_dir(), target)
}

/// Directory prepended to `PATH` of child processes so MOTION tools that spawn `node` find the
/// managed one even on a machine without Node.js.
pub fn prepend_to_path(command: &mut tokio::process::Command, dirs: &[PathBuf]) {
    let mut paths: Vec<PathBuf> = dirs.to_vec();
    if let Some(existing) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&existing));
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        command.env("PATH", joined);
    }
}

pub fn sha256_of_file(path: &Path) -> AppResult<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn verify_archive_sha256(archive: &Path, expected: &str) -> AppResult<()> {
    let actual = sha256_of_file(archive)?;
    if actual.eq_ignore_ascii_case(expected.trim()) {
        Ok(())
    } else {
        Err(AppError::Dependency(
            "O arquivo do Node.js baixado está corrompido ou foi alterado (verificação de integridade SHA-256 falhou). Nada foi instalado; tente novamente.".into(),
        ))
    }
}

/// Removes the leading release folder (`node-v24.22.3-linux-x64/`) and rejects anything that could
/// escape the extraction root. Returns `None` for the root entry itself.
fn safe_relative(path: &Path) -> AppResult<Option<PathBuf>> {
    let mut components = path.components();
    match components.next() {
        Some(Component::Normal(_)) => {}
        None => return Ok(None),
        _ => return Err(unsafe_archive()),
    }
    let mut relative = PathBuf::new();
    for component in components {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            _ => return Err(unsafe_archive()),
        }
    }
    Ok((!relative.as_os_str().is_empty()).then_some(relative))
}

fn unsafe_archive() -> AppError {
    AppError::Dependency("O arquivo do Node.js contém caminhos inseguros e foi rejeitado.".into())
}

/// A symlink is accepted only when its relative target stays inside the extraction root.
fn symlink_stays_inside(link_relative: &Path, target: &Path) -> bool {
    if target.is_absolute() {
        return false;
    }
    let mut depth: i64 = link_relative.components().count() as i64 - 1;
    for component in target.components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::ParentDir => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            Component::CurDir => {}
            _ => return false,
        }
    }
    true
}

pub fn extract_tar_gz_safe(archive: &Path, dest: &Path) -> AppResult<()> {
    let file = fs::File::open(archive)?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut tar = tar::Archive::new(decoder);
    let mut entries = 0usize;
    let mut total: u64 = 0;
    let corrupt = |error: std::io::Error| {
        AppError::Dependency(format!(
            "O arquivo do Node.js está corrompido e não pôde ser extraído: {error}"
        ))
    };
    for entry in tar.entries().map_err(corrupt)? {
        let mut entry = entry.map_err(corrupt)?;
        entries += 1;
        if entries > MAX_ENTRIES {
            return Err(unsafe_archive());
        }
        let raw = entry.path().map_err(corrupt)?.into_owned();
        let Some(relative) = safe_relative(&raw)? else {
            continue;
        };
        let target = dest.join(&relative);
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            fs::create_dir_all(&target)?;
        } else if kind.is_file() {
            total += entry.header().size().map_err(corrupt)?;
            if total > MAX_EXTRACTED_BYTES {
                return Err(unsafe_archive());
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            entry.unpack(&target).map_err(corrupt)?;
        } else if kind.is_symlink() {
            let link = entry
                .link_name()
                .map_err(corrupt)?
                .ok_or_else(unsafe_archive)?
                .into_owned();
            if !symlink_stays_inside(&relative, &link) {
                return Err(unsafe_archive());
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            entry.unpack(&target).map_err(corrupt)?;
        } else {
            // Hard links, devices, FIFOs and the like never belong in a Node.js release.
            return Err(unsafe_archive());
        }
    }
    Ok(())
}

pub fn extract_zip_safe(archive: &Path, dest: &Path) -> AppResult<()> {
    let file = fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|error| {
        AppError::Dependency(format!(
            "O arquivo do Node.js está corrompido e não pôde ser aberto: {error}"
        ))
    })?;
    if zip.len() > MAX_ENTRIES {
        return Err(unsafe_archive());
    }
    let mut total: u64 = 0;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|error| {
            AppError::Dependency(format!("Entrada inválida no arquivo do Node.js: {error}"))
        })?;
        let enclosed = entry.enclosed_name().ok_or_else(unsafe_archive)?;
        let Some(relative) = safe_relative(&enclosed)? else {
            continue;
        };
        let target = dest.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        total += entry.size();
        if total > MAX_EXTRACTED_BYTES {
            return Err(unsafe_archive());
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut output = fs::File::create(&target)?;
        std::io::copy(&mut entry, &mut output).map_err(|error| {
            AppError::Dependency(format!("Falha ao extrair o Node.js: {error}"))
        })?;
        output.flush()?;
    }
    Ok(())
}

/// Removes staging directories left by an interrupted install (older than `min_age`).
pub fn cleanup_stale_staging(root: &Path, min_age: Duration) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !(name.starts_with(STAGING_PREFIX) || name.starts_with("node-download-")) {
            continue;
        }
        let old_enough = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| SystemTime::now().duration_since(modified).ok())
            .is_some_and(|age| age >= min_age);
        if old_enough {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Verifies, extracts, validates and activates a downloaded Node.js archive.
///
/// `root` is the app-owned directory that holds `final_dir`; staging happens next to it so the final
/// swap is a same-volume rename. An existing install is only replaced after the new one passed
/// verification and `node --version` validation.
pub async fn install_from_archive(
    archive: &Path,
    target: &NodeTarget,
    expected_sha256: &str,
    root: &Path,
    final_dir: &Path,
) -> AppResult<PathBuf> {
    verify_archive_sha256(archive, expected_sha256)?;
    fs::create_dir_all(root).map_err(|error| {
        AppError::Dependency(format!(
            "Não foi possível criar a pasta do aplicativo para o Node.js ({}): {error}",
            root.display()
        ))
    })?;
    let stage = root.join(format!("{STAGING_PREFIX}{}", Uuid::new_v4()));
    let result =
        stage_and_activate(archive, target, expected_sha256, &stage, final_dir, root).await;
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}

async fn stage_and_activate(
    archive: &Path,
    target: &NodeTarget,
    expected_sha256: &str,
    stage: &Path,
    final_dir: &Path,
    root: &Path,
) -> AppResult<PathBuf> {
    fs::create_dir(stage)?;
    match target.kind {
        ArchiveKind::TarGz => extract_tar_gz_safe(archive, stage)?,
        ArchiveKind::Zip => extract_zip_safe(archive, stage)?,
    }
    let staged_binary = stage.join(target.binary);
    if !staged_binary.is_file() {
        return Err(AppError::Dependency(
            "O arquivo do Node.js não contém o executável esperado.".into(),
        ));
    }
    validate_node_binary(&staged_binary).await?;
    let marker = NodeMarker {
        schema: "toolsondesk-node@1".into(),
        version: NODE_VERSION.into(),
        target: target.id.into(),
        archive_sha256: expected_sha256.to_lowercase(),
        status: "complete".into(),
    };
    fs::write(
        stage.join(MARKER_FILE),
        serde_json::to_vec_pretty(&marker).map_err(|error| {
            AppError::Internal(format!("Marcador do Node.js inválido: {error}"))
        })?,
    )?;

    let backup = if final_dir.exists() {
        let backup = root.join(format!(".node-backup-{}", Uuid::new_v4()));
        fs::rename(final_dir, &backup)?;
        Some(backup)
    } else {
        None
    };
    if let Err(error) = fs::rename(stage, final_dir) {
        if let Some(backup) = &backup {
            let _ = fs::rename(backup, final_dir);
        }
        return Err(AppError::Dependency(format!(
            "Falha ao ativar o Node.js gerenciado: {error}"
        )));
    }
    if let Some(backup) = backup {
        let _ = fs::remove_dir_all(backup);
    }
    Ok(final_dir.join(target.binary))
}

/// Runs `node --version` and requires exactly the pinned version, so a wrong or truncated
/// executable is never activated.
async fn validate_node_binary(binary: &Path) -> AppResult<()> {
    let mut command = tokio::process::Command::new(binary);
    command
        .arg("--version")
        .env_remove("NODE_OPTIONS")
        .stdin(std::process::Stdio::null());
    crate::platform::ProcessManager::configure_command(&mut command);
    let output = tokio::time::timeout(Duration::from_secs(30), command.output())
        .await
        .map_err(|_| AppError::Dependency("O Node.js gerenciado não respondeu a tempo.".into()))?
        .map_err(|error| {
            AppError::Dependency(format!(
                "O Node.js gerenciado não pôde ser executado neste sistema: {error}"
            ))
        })?;
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() || version != format!("v{NODE_VERSION}") {
        return Err(AppError::Dependency(format!(
            "O Node.js gerenciado respondeu uma versão inesperada ({version:?}); esperado v{NODE_VERSION}."
        )));
    }
    Ok(())
}

/// Returns the managed Node executable, downloading and installing it first when needed.
///
/// Progress is reported on the `motion-studio` dependency inside the `(start, end)` window.
pub async fn ensure_managed_node(
    app: Option<&AppHandle>,
    cancel: Arc<AtomicBool>,
    window: (f64, f64),
) -> AppResult<PathBuf> {
    let target = current_target()?;
    let final_dir = crate::platform::PathManager::motion_node_dir();
    if let Some(binary) = managed_node_binary_in(&final_dir, target) {
        return Ok(binary);
    }
    let root = crate::platform::PathManager::motion_runtime_root_dir();
    fs::create_dir_all(&root).map_err(|error| {
        AppError::Dependency(format!(
            "Não foi possível criar a pasta do aplicativo ({}): {error}",
            root.display()
        ))
    })?;
    cleanup_stale_staging(&root, Duration::from_secs(3600));

    let download_dir = root.join(format!("node-download-{}", Uuid::new_v4()));
    fs::create_dir(&download_dir)?;
    let archive = download_dir.join(target.archive);
    let result = async {
        crate::engines::DependencyManager::download_file_mapped(
            &download_url(target),
            &archive,
            Some(target.sha256),
            MAX_ARCHIVE_BYTES,
            app,
            "motion-studio",
            cancel,
            Some(window),
            "Baixando o ambiente de execução (Node.js)...",
        )
        .await?;
        install_from_archive(&archive, target, target.sha256, &root, &final_dir).await
    }
    .await;
    let _ = fs::remove_dir_all(&download_dir);
    result
}

/// OsString helper kept here so callers do not need to know the marker layout.
pub fn node_dir_of(binary: &Path) -> Option<OsString> {
    binary.parent().map(|parent| parent.as_os_str().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tod_node_{tag}_{}_{}",
            std::process::id(),
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).expect("create temp root");
        dir
    }

    fn sha(bytes: &[u8]) -> String {
        hex::encode(Sha256::digest(bytes))
    }

    /// Builds a `.tar.gz` whose entries are written through raw headers so tests can also create
    /// hostile paths that the high-level builder refuses to produce.
    fn build_tar_gz(entries: &[(&str, &[u8], u8, Option<&str>, u32)]) -> Vec<u8> {
        let mut tar_bytes = Vec::new();
        for (name, data, kind, link, mode) in entries {
            let mut block = [0u8; 512];
            block[..name.len()].copy_from_slice(name.as_bytes());
            block[100..107].copy_from_slice(format!("{:07o}", mode).as_bytes());
            block[108..115].copy_from_slice(b"0000000");
            block[116..123].copy_from_slice(b"0000000");
            block[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
            block[136..147].copy_from_slice(b"00000000000");
            block[148..156].copy_from_slice(b"        ");
            block[156] = *kind;
            if let Some(link) = link {
                block[157..157 + link.len()].copy_from_slice(link.as_bytes());
            }
            block[257..263].copy_from_slice(b"ustar\0");
            block[263..265].copy_from_slice(b"00");
            let checksum: u32 = block.iter().map(|byte| *byte as u32).sum();
            block[148..155].copy_from_slice(format!("{:06o}\0", checksum).as_bytes());
            block[155] = b' ';
            tar_bytes.extend_from_slice(&block);
            tar_bytes.extend_from_slice(data);
            let padding = (512 - data.len() % 512) % 512;
            tar_bytes.extend(std::iter::repeat_n(0u8, padding));
        }
        tar_bytes.extend(std::iter::repeat_n(0u8, 1024));
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&tar_bytes).expect("gzip");
        encoder.finish().expect("gzip finish")
    }

    fn fake_node_script() -> Vec<u8> {
        format!("#!/bin/sh\necho v{NODE_VERSION}\n").into_bytes()
    }

    fn fake_release() -> Vec<u8> {
        let script = fake_node_script();
        build_tar_gz(&[
            ("node-vX/", b"", b'5', None, 0o755),
            ("node-vX/bin/", b"", b'5', None, 0o755),
            ("node-vX/bin/node", &script, b'0', None, 0o755),
        ])
    }

    fn linux_target() -> NodeTarget {
        NODE_TARGETS[0]
    }

    #[test]
    fn pinned_table_is_complete_and_consistent() {
        assert_eq!(NODE_TARGETS.len(), 6);
        for target in NODE_TARGETS {
            assert_eq!(target.sha256.len(), 64, "{} hash length", target.id);
            assert!(target.sha256.chars().all(|c| c.is_ascii_hexdigit()));
            assert!(
                target
                    .archive
                    .starts_with(&format!("node-v{NODE_VERSION}-{}", target.id)),
                "{} archive must match the pinned version",
                target.id
            );
            assert_eq!(
                target.kind == ArchiveKind::Zip,
                target.id.starts_with("win-"),
                "only Windows ships zip archives"
            );
            assert!(download_url(&target).starts_with("https://nodejs.org/dist/"));
        }
        let ids: std::collections::HashSet<_> = NODE_TARGETS.iter().map(|t| t.id).collect();
        assert_eq!(ids.len(), 6);
        assert!(current_target().is_ok(), "host platform must be supported");
    }

    #[test]
    fn symlink_containment_is_lexical_and_strict() {
        assert!(symlink_stays_inside(
            Path::new("bin/npm"),
            Path::new("../lib/node_modules/npm/bin/npm-cli.js")
        ));
        assert!(!symlink_stays_inside(
            Path::new("bin/evil"),
            Path::new("../../outside")
        ));
        assert!(!symlink_stays_inside(
            Path::new("bin/evil"),
            Path::new("/etc/passwd")
        ));
        assert!(!symlink_stays_inside(Path::new("evil"), Path::new("..")));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn installs_a_verified_archive_and_marks_it_complete() {
        let root = temp_root("ok");
        let archive_bytes = fake_release();
        let archive = root.join("node.tar.gz");
        fs::write(&archive, &archive_bytes).unwrap();
        let final_dir = root.join("node");
        let binary = install_from_archive(
            &archive,
            &linux_target(),
            &sha(&archive_bytes),
            &root,
            &final_dir,
        )
        .await
        .expect("install");
        assert_eq!(binary, final_dir.join("bin/node"));
        assert_eq!(
            managed_node_binary_in(&final_dir, &linux_target()),
            Some(binary)
        );
        let leftovers: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with("node-staging-"))
            .collect();
        assert!(leftovers.is_empty(), "staging must be cleaned");
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn hash_mismatch_is_rejected_and_keeps_the_existing_install() {
        let root = temp_root("hash");
        let good = fake_release();
        let archive = root.join("node.tar.gz");
        fs::write(&archive, &good).unwrap();
        let final_dir = root.join("node");
        install_from_archive(&archive, &linux_target(), &sha(&good), &root, &final_dir)
            .await
            .expect("first install");

        // A tampered archive (hash differs from the pinned one) must not touch the install.
        let mut tampered = good.clone();
        let last = tampered.len() - 5;
        tampered[last] ^= 0xFF;
        fs::write(&archive, &tampered).unwrap();
        let error = install_from_archive(&archive, &linux_target(), &sha(&good), &root, &final_dir)
            .await
            .expect_err("tampered archive");
        assert!(error.to_string().contains("integridade"), "{error}");
        assert!(
            managed_node_binary_in(&final_dir, &linux_target()).is_some(),
            "existing install preserved"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn corrupted_archive_with_matching_hash_fails_without_leftovers() {
        let root = temp_root("corrupt");
        let garbage = b"this is not a gzip stream at all".to_vec();
        let archive = root.join("node.tar.gz");
        fs::write(&archive, &garbage).unwrap();
        let final_dir = root.join("node");
        let error =
            install_from_archive(&archive, &linux_target(), &sha(&garbage), &root, &final_dir)
                .await
                .expect_err("garbage archive");
        assert!(error.to_string().contains("corrompido"), "{error}");
        assert!(!final_dir.exists());
        assert!(
            !fs::read_dir(&root)
                .unwrap()
                .filter_map(Result::ok)
                .any(|e| e.file_name().to_string_lossy().starts_with("node-staging-")),
            "failed install must not leave staging"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn path_traversal_entries_are_rejected() {
        let root = temp_root("traversal");
        let evil = build_tar_gz(&[("node-vX/../../escape.txt", b"pwned", b'0', None, 0o644)]);
        let archive = root.join("node.tar.gz");
        fs::write(&archive, &evil).unwrap();
        let final_dir = root.join("node");
        let error = install_from_archive(&archive, &linux_target(), &sha(&evil), &root, &final_dir)
            .await
            .expect_err("traversal");
        assert!(error.to_string().contains("inseguros"), "{error}");
        assert!(!root.parent().unwrap().join("escape.txt").exists());
        assert!(!root.join("escape.txt").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn symlink_escaping_the_root_and_hard_links_are_rejected() {
        let root = temp_root("symlink");
        for entries in [
            build_tar_gz(&[(
                "node-vX/bin/evil",
                b"",
                b'2',
                Some("../../../etc/passwd"),
                0o777,
            )]),
            build_tar_gz(&[("node-vX/bin/abs", b"", b'2', Some("/etc/passwd"), 0o777)]),
            build_tar_gz(&[(
                "node-vX/bin/hard",
                b"",
                b'1',
                Some("node-vX/bin/node"),
                0o755,
            )]),
        ] {
            let archive = root.join("node.tar.gz");
            fs::write(&archive, &entries).unwrap();
            let final_dir = root.join("node");
            let error =
                install_from_archive(&archive, &linux_target(), &sha(&entries), &root, &final_dir)
                    .await
                    .expect_err("hostile link");
            assert!(error.to_string().contains("inseguros"), "{error}");
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn wrong_version_binary_is_not_activated() {
        let root = temp_root("version");
        let script = b"#!/bin/sh\necho v18.0.0\n".to_vec();
        let archive_bytes = build_tar_gz(&[("node-vX/bin/node", &script, b'0', None, 0o755)]);
        let archive = root.join("node.tar.gz");
        fs::write(&archive, &archive_bytes).unwrap();
        let final_dir = root.join("node");
        let error = install_from_archive(
            &archive,
            &linux_target(),
            &sha(&archive_bytes),
            &root,
            &final_dir,
        )
        .await
        .expect_err("wrong version");
        assert!(error.to_string().contains("versão inesperada"), "{error}");
        assert!(!final_dir.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn incomplete_or_mismatched_markers_are_not_treated_as_installed() {
        let root = temp_root("marker");
        let target = linux_target();
        let dir = root.join("node");
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(dir.join("bin/node"), b"x").unwrap();
        // No marker: interrupted install.
        assert_eq!(managed_node_binary_in(&dir, &target), None);
        for (status, version, platform) in [
            ("downloading", NODE_VERSION, "linux-x64"),
            ("complete", "18.0.0", "linux-x64"),
            ("complete", NODE_VERSION, "darwin-arm64"),
        ] {
            let marker = NodeMarker {
                schema: "toolsondesk-node@1".into(),
                version: version.into(),
                target: platform.into(),
                archive_sha256: String::new(),
                status: status.into(),
            };
            fs::write(dir.join(MARKER_FILE), serde_json::to_vec(&marker).unwrap()).unwrap();
            assert_eq!(
                managed_node_binary_in(&dir, &target),
                None,
                "{status}/{version}/{platform}"
            );
        }
        fs::write(dir.join(MARKER_FILE), b"{not json").unwrap();
        assert_eq!(managed_node_binary_in(&dir, &target), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn stale_staging_directories_are_cleaned_but_recent_ones_and_installs_are_kept() {
        let root = temp_root("stale");
        for name in ["node-staging-old", "node-download-old", "node", "runtime"] {
            fs::create_dir_all(root.join(name)).unwrap();
        }
        // Nothing is old enough yet.
        cleanup_stale_staging(&root, Duration::from_secs(3600));
        assert!(root.join("node-staging-old").exists());
        // Zero age: only staging/download dirs go; the install and unrelated dirs stay.
        cleanup_stale_staging(&root, Duration::ZERO);
        assert!(!root.join("node-staging-old").exists());
        assert!(!root.join("node-download-old").exists());
        assert!(root.join("node").exists());
        assert!(root.join("runtime").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn zip_extraction_strips_the_release_folder_and_rejects_traversal() {
        let root = temp_root("zip");
        let good = root.join("good.zip");
        {
            let mut writer = zip::ZipWriter::new(fs::File::create(&good).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file("node-vX/node.exe", options).unwrap();
            writer.write_all(b"MZ").unwrap();
            writer.finish().unwrap();
        }
        let out = root.join("out");
        fs::create_dir(&out).unwrap();
        extract_zip_safe(&good, &out).expect("extract");
        assert_eq!(fs::read(out.join("node.exe")).unwrap(), b"MZ");

        let evil = root.join("evil.zip");
        {
            let mut writer = zip::ZipWriter::new(fs::File::create(&evil).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            writer
                .start_file("node-vX/../../escape.txt", options)
                .unwrap();
            writer.write_all(b"x").unwrap();
            writer.finish().unwrap();
        }
        let out2 = root.join("out2");
        fs::create_dir(&out2).unwrap();
        assert!(extract_zip_safe(&evil, &out2).is_err());
        assert!(!root.join("escape.txt").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unwritable_app_directory_gives_a_clear_error() {
        use std::os::unix::fs::PermissionsExt;
        let base = temp_root("readonly");
        let locked = base.join("locked");
        fs::create_dir(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        // Privileged users (e.g. root in CI containers) can still write; the check is meaningless there.
        if fs::File::create(locked.join("probe")).is_ok() {
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
            let _ = fs::remove_dir_all(&base);
            return;
        }
        let archive_bytes = fake_release();
        let archive = base.join("node.tar.gz");
        fs::write(&archive, &archive_bytes).unwrap();
        let root = locked.join("motion");
        let error = install_from_archive(
            &archive,
            &linux_target(),
            &sha(&archive_bytes),
            &root,
            &root.join("node"),
        )
        .await
        .expect_err("unwritable");
        assert!(
            error.to_string().contains("Não foi possível criar a pasta"),
            "{error}"
        );
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        let _ = fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn network_failure_is_reported_without_leaving_a_partial_file() {
        let root = temp_root("net");
        let dest = root.join("node.tar.gz");
        // Nothing listens on port 9 of the loopback interface.
        let error = crate::engines::DependencyManager::download_file_with_progress(
            "http://127.0.0.1:9/node.tar.gz",
            &dest,
            Some(NODE_TARGETS[0].sha256),
            MAX_ARCHIVE_BYTES,
            None,
            "motion-studio",
            Arc::new(AtomicBool::new(false)),
        )
        .await
        .expect_err("offline");
        assert!(error.to_string().contains("Falha na conexão"), "{error}");
        assert!(!dest.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn plain_http_downloads_are_refused() {
        let root = temp_root("http");
        let error = crate::engines::DependencyManager::download_file_with_progress(
            "http://nodejs.org/dist/v24.22.3/node.tar.gz",
            &root.join("x"),
            None,
            MAX_ARCHIVE_BYTES,
            None,
            "motion-studio",
            Arc::new(AtomicBool::new(false)),
        )
        .await
        .expect_err("plain http");
        assert!(error.to_string().contains("HTTPS"), "{error}");
        let _ = fs::remove_dir_all(&root);
    }
}
