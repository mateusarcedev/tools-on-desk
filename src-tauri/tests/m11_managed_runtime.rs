//! Real end-to-end check of the app-managed runtime, with NO system Node.js on PATH.
//!
//! Downloads the pinned Node.js archive (~58 MB, SHA-256 verified), installs it with the same
//! code the app uses, runs `npm ci` from the embedded lockfile (integrity verified) and then
//! executes the real MOTION adapter tests with the managed Node. Needs network access.
//! Run: cargo test --test m11_managed_runtime -- --ignored --nocapture
//! Everything lives in a temp directory under target/ and is removed at the end.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use tokio::process::Command;
use toolsondesk_lib::engines::DependencyManager;
use toolsondesk_lib::engines::motion_node;

fn workdir() -> PathBuf {
    let base = option_env!("CARGO_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(format!("m11_managed_runtime_{}", std::process::id()))
}

/// Runs a managed-node command with a scrubbed environment: only the managed Node on PATH.
async fn run_clean(
    node: &Path,
    args: &[&std::ffi::OsStr],
    cwd: &Path,
    extra: &[(&str, &Path)],
) -> (bool, String) {
    let mut command = Command::new(node);
    command
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", node.parent().expect("node dir"))
        .env("HOME", cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in extra {
        command.env(key, value);
    }
    let output = command.output().await.expect("spawn managed node");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.success(), text)
}

#[tokio::test]
#[ignore = "network: downloads the pinned Node.js archive (~58 MB) and the pinned MOTION npm packages (~85 MB)"]
async fn managed_node_installs_pinned_packages_and_runs_the_adapter_without_system_node() {
    let root = workdir();
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("workdir");
    let target = motion_node::current_target().expect("supported platform");

    // 1. Download + verify + install the managed Node.js.
    let download = root.join("download");
    std::fs::create_dir_all(&download).unwrap();
    let archive = download.join(target.archive);
    DependencyManager::download_file_mapped(
        &motion_node::download_url(target),
        &archive,
        Some(target.sha256),
        200 * 1024 * 1024,
        None,
        "motion-studio",
        Arc::new(AtomicBool::new(false)),
        Some((0.0, 100.0)),
        "Baixando Node.js...",
    )
    .await
    .expect("verified download");
    let node_root = root.join("motion");
    let node_dir = node_root.join("node");
    let node =
        motion_node::install_from_archive(&archive, target, target.sha256, &node_root, &node_dir)
            .await
            .expect("install managed node");
    assert_eq!(
        motion_node::managed_node_binary_in(&node_dir, target),
        Some(node.clone())
    );

    let (ok, version) = run_clean(&node, &[std::ffi::OsStr::new("--version")], &root, &[]).await;
    assert!(ok, "{version}");
    assert_eq!(version.trim(), format!("v{}", motion_node::NODE_VERSION));

    // 2. npm ci from the embedded lockfile, using the npm bundled with the managed Node.
    let runtime = node_root.join("runtime");
    std::fs::create_dir_all(&runtime).unwrap();
    DependencyManager::write_motion_runtime_manifest(&runtime).unwrap();
    let npm_cli = DependencyManager::resolve_npm_cli(&node).expect("npm bundled with managed node");
    assert!(
        npm_cli.starts_with(&node_dir),
        "npm must come from the managed Node, not the system: {}",
        npm_cli.display()
    );
    let mut args: Vec<std::ffi::OsString> = vec![npm_cli.into_os_string()];
    args.extend(DependencyManager::motion_npm_install_args(&runtime));
    let arg_refs: Vec<&std::ffi::OsStr> = args.iter().map(|a| a.as_os_str()).collect();
    let cache = root.join("npm-cache");
    let (ok, log) = run_clean(
        &node,
        &arg_refs,
        &runtime,
        &[("npm_config_cache", cache.as_path())],
    )
    .await;
    assert!(ok, "npm ci failed:\n{log}");
    for package in [
        "motion-core",
        "motion-cli",
        "motion-studio",
        "motion-studio-skills",
    ] {
        let manifest = std::fs::read_to_string(
            runtime
                .join("node_modules/@technomanceer")
                .join(package)
                .join("package.json"),
        )
        .expect("package installed");
        assert!(manifest.contains("\"version\": \"1.1.1\""), "{package}");
    }
    assert!(
        runtime
            .join("node_modules/playwright-core/cli.js")
            .is_file()
    );

    // 3. The real adapter tests with the managed Node and the freshly installed runtime.
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root");
    let (ok, log) = run_clean(
        &node,
        &[
            std::ffi::OsStr::new("--test"),
            std::ffi::OsStr::new("tests/motion_composition_adapter.test.mjs"),
        ],
        repo,
        &[
            ("MOTION_RUNTIME_DIR", runtime.as_path()),
            ("MOTION_RUNTIME_REQUIRED", Path::new("1")),
        ],
    )
    .await;
    println!("{log}");
    assert!(ok, "adapter tests failed with the managed runtime:\n{log}");
    assert!(log.contains("fail 0") || log.contains("ℹ fail 0"), "{log}");

    let _ = std::fs::remove_dir_all(&root);
}
