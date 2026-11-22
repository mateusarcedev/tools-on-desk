//! Shared, defensive archive extraction and install locking for app-managed downloads
//! (Node.js, FFmpeg, Chromium).
//!
//! Guarantees: every entry stays inside the destination (no `..`, absolute or prefixed paths),
//! symlinks must be relative and resolve inside the destination, hard links/devices/FIFOs are
//! rejected, entry count and extracted size are capped, and executable bits are preserved.

use crate::error::{AppError, AppResult};
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const MAX_ENTRIES: usize = 60_000;

pub fn sha256_of_file(path: &Path) -> AppResult<String> {
    use sha2::{Digest, Sha256};
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(hex::encode(hasher.finalize()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    TarGz,
    TarXz,
    Zip,
}

/// Maps an archive entry (after stripping leading components) to a destination path relative to
/// the extraction root, or `None` to skip it.
pub type EntryFilter<'a> = &'a dyn Fn(&Path) -> Option<PathBuf>;

pub fn unsafe_archive() -> AppError {
    AppError::Dependency("O arquivo baixado contém caminhos inseguros e foi rejeitado.".into())
}

fn corrupt(error: impl std::fmt::Display) -> AppError {
    AppError::Dependency(format!(
        "O arquivo baixado está corrompido e não pôde ser extraído: {error}"
    ))
}

/// Strips `strip` leading components and rejects anything that could escape the root.
/// Returns `None` when nothing is left (the stripped directory itself).
pub fn safe_relative(path: &Path, strip: usize) -> AppResult<Option<PathBuf>> {
    let mut components = path.components().peekable();
    let mut skipped = 0;
    while skipped < strip {
        match components.next() {
            Some(Component::Normal(_)) => skipped += 1,
            Some(Component::CurDir) => {}
            None => return Ok(None),
            _ => return Err(unsafe_archive()),
        }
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

/// A symlink is accepted only when its relative target stays inside the extraction root.
pub fn symlink_stays_inside(link_relative: &Path, target: &Path) -> bool {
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

#[cfg(unix)]
fn make_symlink(target: &Path, link: &Path) -> AppResult<()> {
    if fs::symlink_metadata(link).is_ok() {
        let _ = fs::remove_file(link);
    }
    std::os::unix::fs::symlink(target, link)?;
    Ok(())
}

#[cfg(not(unix))]
fn make_symlink(_target: &Path, _link: &Path) -> AppResult<()> {
    // Windows archives do not carry symlinks; ignoring one is safer than creating it.
    Ok(())
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    // Keep only permission bits; never setuid/setgid/sticky from an archive.
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o777));
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) {}

/// Extracts `archive` into `dest`.
///
/// `strip` removes that many leading path components from every entry. When `filter` is given
/// only entries it maps to `Some(path)` are extracted (the returned relative path is used).
/// Returns the number of extracted files.
pub fn extract_archive(
    archive: &Path,
    format: ArchiveFormat,
    dest: &Path,
    strip: usize,
    filter: Option<EntryFilter<'_>>,
    max_extracted_bytes: u64,
) -> AppResult<usize> {
    match format {
        ArchiveFormat::TarGz => {
            let file = fs::File::open(archive)?;
            extract_tar(
                flate2::read::GzDecoder::new(file),
                dest,
                strip,
                filter,
                max_extracted_bytes,
            )
        }
        ArchiveFormat::TarXz => {
            let file = fs::File::open(archive)?;
            extract_tar(
                xz2::read::XzDecoder::new(file),
                dest,
                strip,
                filter,
                max_extracted_bytes,
            )
        }
        ArchiveFormat::Zip => extract_zip(archive, dest, strip, filter, max_extracted_bytes),
    }
}

fn extract_tar<R: Read>(
    reader: R,
    dest: &Path,
    strip: usize,
    filter: Option<EntryFilter<'_>>,
    max_bytes: u64,
) -> AppResult<usize> {
    let mut tar = tar::Archive::new(reader);
    let mut entries = 0usize;
    let mut total = 0u64;
    let mut files = 0usize;
    for entry in tar.entries().map_err(corrupt)? {
        let mut entry = entry.map_err(corrupt)?;
        entries += 1;
        if entries > MAX_ENTRIES {
            return Err(unsafe_archive());
        }
        let raw = entry.path().map_err(corrupt)?.into_owned();
        // Safety checks run on every entry, even ones the filter later skips.
        let Some(relative) = safe_relative(&raw, strip)? else {
            continue;
        };
        let kind = entry.header().entry_type();
        let symlink_target = if kind.is_symlink() {
            let link = entry
                .link_name()
                .map_err(corrupt)?
                .ok_or_else(unsafe_archive)?
                .into_owned();
            if !symlink_stays_inside(&relative, &link) {
                return Err(unsafe_archive());
            }
            Some(link)
        } else {
            None
        };
        if !(kind.is_dir() || kind.is_file() || kind.is_symlink()) {
            // Hard links, devices, FIFOs...: never expected in these releases.
            return Err(unsafe_archive());
        }
        let Some(destination) = (match filter {
            Some(f) => f(&relative),
            None => Some(relative.clone()),
        }) else {
            continue;
        };
        let destination = safe_relative(&destination, 0)?.ok_or_else(unsafe_archive)?;
        let target = dest.join(&destination);
        if kind.is_dir() {
            fs::create_dir_all(&target)?;
        } else if let Some(link) = symlink_target {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            make_symlink(&link, &target)?;
        } else {
            total += entry.header().size().map_err(corrupt)?;
            if total > max_bytes {
                return Err(unsafe_archive());
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mode = entry.header().mode().unwrap_or(0o644);
            let mut output = fs::File::create(&target)?;
            std::io::copy(&mut entry, &mut output).map_err(corrupt)?;
            output.flush()?;
            drop(output);
            set_mode(&target, mode);
            files += 1;
        }
    }
    Ok(files)
}

fn extract_zip(
    archive: &Path,
    dest: &Path,
    strip: usize,
    filter: Option<EntryFilter<'_>>,
    max_bytes: u64,
) -> AppResult<usize> {
    let file = fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file).map_err(corrupt)?;
    if zip.len() > MAX_ENTRIES {
        return Err(unsafe_archive());
    }
    let mut total = 0u64;
    let mut files = 0usize;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(corrupt)?;
        let enclosed = entry.enclosed_name().ok_or_else(unsafe_archive)?;
        let Some(relative) = safe_relative(&enclosed, strip)? else {
            continue;
        };
        let unix_mode = entry.unix_mode();
        let is_symlink = unix_mode.is_some_and(|mode| mode & 0o170000 == 0o120000);
        let symlink_target = if is_symlink {
            let mut text = String::new();
            entry
                .by_ref()
                .take(4096)
                .read_to_string(&mut text)
                .map_err(corrupt)?;
            let link = PathBuf::from(text.trim());
            if !symlink_stays_inside(&relative, &link) {
                return Err(unsafe_archive());
            }
            Some(link)
        } else {
            None
        };
        let Some(destination) = (match filter {
            Some(f) => f(&relative),
            None => Some(relative.clone()),
        }) else {
            continue;
        };
        let destination = safe_relative(&destination, 0)?.ok_or_else(unsafe_archive)?;
        let target = dest.join(&destination);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(link) = symlink_target {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            make_symlink(&link, &target)?;
            continue;
        }
        total += entry.size();
        if total > max_bytes {
            return Err(unsafe_archive());
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut output = fs::File::create(&target)?;
        std::io::copy(&mut entry, &mut output).map_err(corrupt)?;
        output.flush()?;
        drop(output);
        if let Some(mode) = unix_mode {
            set_mode(&target, mode);
        }
        files += 1;
    }
    Ok(files)
}

/// Removes directories in `root` whose names start with one of `prefixes` and are older than
/// `min_age` (leftovers of interrupted installs). Anything else is left alone.
pub fn cleanup_stale(root: &Path, prefixes: &[&str], min_age: Duration) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !prefixes.iter().any(|prefix| name.starts_with(prefix)) {
            continue;
        }
        let old_enough = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| SystemTime::now().duration_since(modified).ok())
            .is_some_and(|age| age >= min_age);
        if old_enough {
            let path = entry.path();
            if path.is_dir() {
                let _ = fs::remove_dir_all(&path);
            } else {
                let _ = fs::remove_file(&path);
            }
        }
    }
}

/// Cross-process install lock: a file created with `create_new`. A lock older than `STALE` is
/// considered abandoned (crashed installer) and taken over. Released on drop.
pub struct InstallLock {
    path: PathBuf,
}

const STALE_LOCK: Duration = Duration::from_secs(2 * 3600);

impl InstallLock {
    pub fn acquire(dir: &Path, name: &str) -> AppResult<Self> {
        fs::create_dir_all(dir).map_err(|error| {
            AppError::Dependency(format!(
                "Não foi possível criar a pasta do aplicativo ({}): {error}",
                dir.display()
            ))
        })?;
        let path = dir.join(format!(".{name}.install.lock"));
        for _ in 0..2 {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut file) => {
                    let _ = writeln!(file, "{}", std::process::id());
                    return Ok(Self { path });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    let stale = fs::metadata(&path)
                        .and_then(|meta| meta.modified())
                        .ok()
                        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
                        .is_some_and(|age| age >= STALE_LOCK);
                    if stale {
                        let _ = fs::remove_file(&path);
                        continue;
                    }
                    return Err(AppError::Dependency(
                        "Outra preparação deste componente já está em andamento. Aguarde ela terminar e tente novamente.".into(),
                    ));
                }
                Err(error) => {
                    return Err(AppError::Dependency(format!(
                        "Não foi possível iniciar a preparação (sem permissão de escrita em {}): {error}",
                        dir.display()
                    )));
                }
            }
        }
        Err(AppError::Dependency(
            "Não foi possível obter o bloqueio de instalação.".into(),
        ))
    }
}

impl Drop for InstallLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tod_arch_{tag}_{}_{}",
            std::process::id(),
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn build_zip(entries: &[(&str, &[u8], Option<u32>)]) -> Vec<u8> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            for (name, data, mode) in entries {
                let mut options = zip::write::SimpleFileOptions::default();
                if let Some(mode) = mode {
                    options = options.unix_permissions(*mode);
                }
                writer.start_file(*name, options).unwrap();
                writer.write_all(data).unwrap();
            }
            writer.finish().unwrap();
        }
        buffer.into_inner()
    }

    #[test]
    fn filter_extracts_only_selected_entries_and_keeps_exec_bits() {
        let root = temp("filter");
        let archive = root.join("a.zip");
        fs::write(
            &archive,
            build_zip(&[
                ("rel/bin/ffmpeg", b"#!/bin/sh\n", Some(0o755)),
                ("rel/bin/ffplay", b"unwanted", Some(0o755)),
                ("rel/LICENSE.txt", b"GPL", Some(0o644)),
            ]),
        )
        .unwrap();
        let out = root.join("out");
        fs::create_dir(&out).unwrap();
        let keep = |relative: &Path| -> Option<PathBuf> {
            match relative.to_str()? {
                "bin/ffmpeg" => Some(PathBuf::from("ffmpeg")),
                "LICENSE.txt" => Some(PathBuf::from("LICENSE.txt")),
                _ => None,
            }
        };
        let count =
            extract_archive(&archive, ArchiveFormat::Zip, &out, 1, Some(&keep), 1 << 20).unwrap();
        assert_eq!(count, 2);
        assert!(out.join("ffmpeg").is_file());
        assert!(!out.join("ffplay").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(out.join("ffmpeg"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o755
            );
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn traversal_is_rejected_even_for_entries_the_filter_would_skip() {
        let root = temp("trav");
        let archive = root.join("evil.zip");
        fs::write(&archive, build_zip(&[("rel/../../escape", b"x", None)])).unwrap();
        let out = root.join("out");
        fs::create_dir(&out).unwrap();
        let skip_all = |_: &Path| -> Option<PathBuf> { None };
        assert!(
            extract_archive(
                &archive,
                ArchiveFormat::Zip,
                &out,
                1,
                Some(&skip_all),
                1 << 20
            )
            .is_err()
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn size_cap_blocks_zip_bombs() {
        let root = temp("bomb");
        let archive = root.join("big.zip");
        fs::write(
            &archive,
            build_zip(&[("rel/big.bin", &vec![0u8; 4096], None)]),
        )
        .unwrap();
        let out = root.join("out");
        fs::create_dir(&out).unwrap();
        assert!(extract_archive(&archive, ArchiveFormat::Zip, &out, 1, None, 1024).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn zip_symlinks_are_kept_only_when_they_stay_inside() {
        // macOS Chromium .app bundles rely on symlinks inside the zip.
        let root = temp("zlink");
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file("app/Versions/A/lib", options).unwrap();
            writer.write_all(b"lib").unwrap();
            writer
                .add_symlink("app/Versions/Current", "A", options)
                .unwrap();
            writer.finish().unwrap();
        }
        let archive = root.join("ok.zip");
        fs::write(&archive, buffer.into_inner()).unwrap();
        let out = root.join("out");
        fs::create_dir(&out).unwrap();
        extract_archive(&archive, ArchiveFormat::Zip, &out, 1, None, 1 << 20).unwrap();
        assert_eq!(
            fs::read_link(out.join("Versions/Current")).unwrap(),
            PathBuf::from("A")
        );
        assert_eq!(fs::read(out.join("Versions/Current/lib")).unwrap(), b"lib");

        let mut evil = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut evil);
            let options = zip::write::SimpleFileOptions::default();
            writer
                .add_symlink("app/escape", "../../../etc", options)
                .unwrap();
            writer.finish().unwrap();
        }
        let evil_archive = root.join("evil.zip");
        fs::write(&evil_archive, evil.into_inner()).unwrap();
        let out2 = root.join("out2");
        fs::create_dir(&out2).unwrap();
        assert!(
            extract_archive(&evil_archive, ArchiveFormat::Zip, &out2, 1, None, 1 << 20).is_err()
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn tar_xz_round_trip_with_filter() {
        let root = temp("xz");
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            for (name, data, mode) in [
                ("rel/bin/ffprobe", &b"probe"[..], 0o755),
                ("rel/doc/readme", &b"doc"[..], 0o644),
            ] {
                let mut header = tar::Header::new_gnu();
                header.set_size(data.len() as u64);
                header.set_mode(mode);
                header.set_cksum();
                builder.append_data(&mut header, name, data).unwrap();
            }
            builder.finish().unwrap();
        }
        let mut encoder = xz2::write::XzEncoder::new(Vec::new(), 1);
        encoder.write_all(&tar_bytes).unwrap();
        let archive = root.join("a.tar.xz");
        fs::write(&archive, encoder.finish().unwrap()).unwrap();
        let out = root.join("out");
        fs::create_dir(&out).unwrap();
        let keep = |relative: &Path| {
            (relative == Path::new("bin/ffprobe")).then(|| PathBuf::from("ffprobe"))
        };
        let count = extract_archive(
            &archive,
            ArchiveFormat::TarXz,
            &out,
            1,
            Some(&keep),
            1 << 20,
        )
        .unwrap();
        assert_eq!(count, 1);
        assert_eq!(fs::read(out.join("ffprobe")).unwrap(), b"probe");
        assert!(!out.join("readme").exists());
        // Truncated xz is reported as corrupt, not silently accepted.
        let bytes = fs::read(&archive).unwrap();
        fs::write(&archive, &bytes[..bytes.len() / 2]).unwrap();
        assert!(
            extract_archive(
                &archive,
                ArchiveFormat::TarXz,
                &root.join("out2"),
                1,
                None,
                1 << 20
            )
            .is_err()
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn install_lock_is_exclusive_released_on_drop_and_stale_locks_are_taken_over() {
        let root = temp("lock");
        let first = InstallLock::acquire(&root, "ffmpeg").unwrap();
        let second = InstallLock::acquire(&root, "ffmpeg");
        assert!(second.is_err(), "second installer must be refused");
        assert!(
            InstallLock::acquire(&root, "chromium").is_ok(),
            "locks are per component"
        );
        drop(first);
        let third = InstallLock::acquire(&root, "ffmpeg");
        assert!(third.is_ok(), "released on drop");
        drop(third);

        // Abandoned lock from a crashed installer: backdate its mtime.
        let lock_path = root.join(".ffmpeg.install.lock");
        fs::write(&lock_path, "999999").unwrap();
        let old = SystemTime::now() - Duration::from_secs(3 * 3600);
        fs::File::options()
            .write(true)
            .open(&lock_path)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert!(
            InstallLock::acquire(&root, "ffmpeg").is_ok(),
            "stale lock taken over"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cleanup_stale_only_touches_matching_old_entries() {
        let root = temp("stale");
        for name in ["ffmpeg-staging-1", "keep-me"] {
            fs::create_dir_all(root.join(name)).unwrap();
        }
        cleanup_stale(&root, &["ffmpeg-staging-"], Duration::from_secs(3600));
        assert!(
            root.join("ffmpeg-staging-1").exists(),
            "recent staging may belong to a live install"
        );
        cleanup_stale(&root, &["ffmpeg-staging-"], Duration::ZERO);
        assert!(!root.join("ffmpeg-staging-1").exists());
        assert!(root.join("keep-me").exists());
        let _ = fs::remove_dir_all(&root);
    }
}
