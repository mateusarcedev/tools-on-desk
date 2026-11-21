//! Real proof of the managed media runtime on the current OS/arch, with a scrubbed environment:
//! pinned FFmpeg/ffprobe (SHA-256 verified, real libx264 encode), pinned Chromium (SHA-256
//! verified, Playwright layout, Linux library check, real headless launch through the pinned
//! `playwright-core`) and the managed Node. Needs network (~420 MB) unless a local download cache
//! is provided through `TOD_TEST_DOWNLOAD_CACHE` (files are re-verified against the pinned hashes).
//!
//! Run: cargo test --test m12_media_runtime -- --ignored --nocapture
//! Everything lives under target/tmp and is removed at the end.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use tokio::process::Command;
use toolsondesk_lib::engines::{
    DependencyManager, chromium_manager, ffmpeg_manager, ffmpeg_manager::Validation, motion_node,
};

fn workdir() -> PathBuf {
    let base = option_env!("CARGO_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(format!("m12_media_runtime_{}", std::process::id()))
}

/// Downloads `url` (or reuses a verified copy from the optional local cache) and checks the pin.
async fn fetch(url: &str, sha256: &str, max: u64, name: &str, into: &Path) -> PathBuf {
    let dest = into.join(name);
    if let Ok(cache) = std::env::var("TOD_TEST_DOWNLOAD_CACHE") {
        let cached = Path::new(&cache).join(name);
        if cached.is_file()
            && motion_node::sha256_of_file(&cached)
                .map(|h| h == sha256)
                .unwrap_or(false)
        {
            std::fs::copy(&cached, &dest).expect("copy cached download");
            return dest;
        }
    }
    DependencyManager::download_file_mapped(
        url,
        &dest,
        Some(sha256),
        max,
        None,
        "motion-studio",
        Arc::new(AtomicBool::new(false)),
        None,
        "Baixando...",
    )
    .await
    .unwrap_or_else(|error| panic!("download {url}: {error}"));
    dest
}

async fn run_clean(
    binary: &Path,
    args: &[&std::ffi::OsStr],
    cwd: &Path,
    extra: &[(&str, &Path)],
) -> (bool, String) {
    let mut command = Command::new(binary);
    command
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", binary.parent().expect("binary dir"))
        .env("HOME", cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in extra {
        command.env(key, value);
    }
    let output = command.output().await.expect("spawn");
    (
        output.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

#[tokio::test]
#[ignore = "network (~420 MB, or a local TOD_TEST_DOWNLOAD_CACHE): real FFmpeg, Chromium and Node installs"]
async fn managed_ffmpeg_chromium_and_node_work_together_with_a_scrubbed_environment() {
    let root = workdir();
    let _ = std::fs::remove_dir_all(&root);
    let downloads = root.join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();

    // 1. FFmpeg + ffprobe: verified download, real libx264 encode, then run with an empty PATH.
    let platform = ffmpeg_manager::current_platform().expect("supported platform");
    let mut archives = Vec::new();
    for (index, artifact) in platform.artifacts.iter().enumerate() {
        archives.push(
            fetch(
                artifact.url,
                artifact.sha256,
                artifact.max_bytes,
                &format!("ffmpeg-{index}.bin"),
                &downloads,
            )
            .await,
        );
    }
    let binaries = root.join("binaries with spaces ñ");
    ffmpeg_manager::install_from_archives(platform, &archives, &binaries, Validation::Encode)
        .await
        .expect("install pinned FFmpeg");
    let (ffmpeg, ffprobe) =
        ffmpeg_manager::managed_pair_in(&binaries, platform).expect("complete manifest");
    for tool in [&ffmpeg, &ffprobe] {
        let (ok, out) = run_clean(tool, &[std::ffi::OsStr::new("-version")], &root, &[]).await;
        assert!(ok && out.contains("version"), "{out}");
    }
    assert!(binaries.join("FFMPEG-NOTICE.txt").is_file());

    // 2. Small smoke video through the managed pair, validated with ffprobe (resolution + frames).
    let video = root.join("smoke-720p.mp4");
    let (ok, log) = run_clean(
        &ffmpeg,
        &[
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=1280x720:rate=30:duration=1",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            video.to_str().unwrap(),
        ]
        .map(std::ffi::OsStr::new),
        &root,
        &[],
    )
    .await;
    assert!(ok, "{log}");
    let (ok, probe) = run_clean(
        &ffprobe,
        &[
            "-v",
            "error",
            "-count_frames",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,width,height,nb_read_frames",
            "-of",
            "csv=p=0",
            video.to_str().unwrap(),
        ]
        .map(std::ffi::OsStr::new),
        &root,
        &[],
    )
    .await;
    assert!(ok, "{probe}");
    assert_eq!(probe.trim(), "h264,1280,720,30");

    // 3. Chromium: verified download, Playwright layout, install manifest matches the pin.
    let chromium = chromium_manager::current_platform().expect("supported platform");
    let archive = fetch(
        chromium.url,
        chromium.sha256,
        300 * 1024 * 1024,
        "chromium.zip",
        &downloads,
    )
    .await;
    let browsers = root.join("playwright-browsers");
    let executable = tokio::task::spawn_blocking({
        let (archive, browsers) = (archive.clone(), browsers.clone());
        move || {
            chromium_manager::install_from_archive(chromium, &archive, chromium.sha256, &browsers)
        }
    })
    .await
    .unwrap()
    .expect("install pinned Chromium");
    assert_eq!(
        chromium_manager::installed_executable(&browsers, chromium),
        Some(executable.clone())
    );

    // 4. Linux: the library check runs `ldd` (never sudo) and must be clean on a supported host.
    #[cfg(target_os = "linux")]
    {
        let report = chromium_manager::check_linux_libraries(&executable)
            .await
            .expect("ldd");
        println!(
            "distro: {:?}; supported: {}",
            report.distro, report.supported_distro
        );
        assert!(
            report.missing_libraries.is_empty(),
            "{:?}\n{:?}",
            report.missing_libraries,
            report.install_hint
        );
    }

    // 5. Node + packages from the embedded lockfile, then a real headless launch through the
    //    pinned playwright-core with the managed Node.
    let target = motion_node::current_target().expect("node platform");
    let node_archive = fetch(
        &motion_node::download_url(target),
        target.sha256,
        200 * 1024 * 1024,
        target.archive,
        &downloads,
    )
    .await;
    let node_root = root.join("motion");
    let node_dir = node_root.join("node");
    let node = motion_node::install_from_archive(
        &node_archive,
        target,
        target.sha256,
        &node_root,
        &node_dir,
    )
    .await
    .expect("managed node");
    let runtime = node_root.join("runtime");
    std::fs::create_dir_all(&runtime).unwrap();
    DependencyManager::write_motion_runtime_manifest(&runtime).unwrap();
    let npm_cli = DependencyManager::resolve_npm_cli(&node).expect("npm");
    let mut args: Vec<std::ffi::OsString> = vec![npm_cli.into_os_string()];
    args.extend(DependencyManager::motion_npm_install_args(&runtime));
    let refs: Vec<&std::ffi::OsStr> = args.iter().map(|a| a.as_os_str()).collect();
    let cache = root.join("npm-cache");
    let (ok, log) = run_clean(
        &node,
        &refs,
        &runtime,
        &[("npm_config_cache", cache.as_path())],
    )
    .await;
    assert!(ok, "npm ci failed:\n{log}");
    chromium_manager::verify_playwright_pin(&runtime).expect("lockfile and Chromium pin agree");

    let user_agent = chromium_manager::launch_smoke_test(&node, &runtime, &browsers, &executable)
        .await
        .expect("real headless Chromium launch");
    println!("Chromium user agent: {user_agent}");
    assert!(
        user_agent.contains(
            chromium_manager::CHROMIUM_VERSION
                .split('.')
                .next()
                .unwrap()
        ),
        "{user_agent}"
    );

    let _ = std::fs::remove_dir_all(&root);
}
