//! Hermetic end-to-end export through the same Rust entry points the Tauri commands use
//! (`install_motion_studio`, `motion_preview_html`, `render_to_mp4`), with NO Python, Node.js, npm
//! or FFmpeg reachable: `PATH` is empty and HOME/XDG directories point to a temp dir, so anything
//! that is not a managed, absolutely-addressed tool fails to start.
//!
//! Needs network (~500 MB: managed Node, npm packages, Chromium, FFmpeg). Linux-only checks use /proc.
//! Run: cargo test --test m14_export_e2e -- --ignored --nocapture
//! Evidence (video hash, ffprobe) is written under target/tmp, never into the repository.

use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use toolsondesk_lib::domain::{CreativeAsset, RenderMotionOptions};
use toolsondesk_lib::engines::{
    DependencyManager, MotionStudioManager, ffmpeg_manager, motion_readiness,
};
use toolsondesk_lib::platform::PathManager;
use toolsondesk_lib::storage::Db;

fn root() -> PathBuf {
    let base = option_env!("CARGO_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(format!("m14_export_e2e_{}", std::process::id()))
}

fn composition(title: &str, duration: f32, layers: serde_json::Value) -> String {
    serde_json::json!({
        "id": format!("m14-{title}"), "title": title, "width": 640, "height": 360, "fps": 25,
        "duration_sec": duration, "background_color": "#0B0F10", "audio_track": null,
        "scenes": [{ "id": "scene-1", "title": "Cena", "start_time": 0.0, "duration_sec": duration, "layers": layers }]
    })
    .to_string()
}

fn layer(id: &str, kind: &str, duration: f32, extra: serde_json::Value) -> serde_json::Value {
    let mut base = serde_json::json!({
        "id": id, "layer_type": kind, "name": id, "content": "", "start_time": 0.0, "duration_sec": duration,
        "x": 0.05, "y": 0.08, "width": 0.9, "height": 0.84, "opacity": 1.0, "scale": 1.0, "rotation": 0.0,
        "color": "#15F5BA", "z_index": 1
    });
    base.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    base
}

fn options(project: &str, composition_json: String, filename: &str) -> RenderMotionOptions {
    RenderMotionOptions {
        project_id: Some(project.into()),
        composition_json,
        source_json: None,
        output_filename: filename.into(),
        format: "mp4".into(),
        quality: "high".into(),
        authored_json: None,
    }
}

fn run_dirs(project: &str) -> Vec<PathBuf> {
    let renders = PathManager::motion_project_dir(project).join("renders");
    let mut dirs: Vec<PathBuf> = fs::read_dir(renders)
        .map(|entries| entries.filter_map(Result::ok).map(|e| e.path()).collect())
        .unwrap_or_default();
    dirs.sort_by_key(|dir| fs::metadata(dir).and_then(|m| m.modified()).ok());
    dirs
}

fn manifest(run_dir: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(run_dir.join("render-manifest.json")).expect("manifest"))
        .unwrap()
}

#[cfg(target_os = "linux")]
fn processes_mentioning(needle: &str) -> usize {
    fs::read_dir("/proc")
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            fs::read(entry.path().join("cmdline"))
                .map(|bytes| String::from_utf8_lossy(&bytes).contains(needle))
                .unwrap_or(false)
        })
        .count()
}

#[tokio::test]
#[ignore = "network (~500 MB): full managed install + real export in an isolated app dir with an empty PATH"]
async fn exports_a_real_video_without_python_node_or_ffmpeg_on_path() {
    let root = root();
    let _ = fs::remove_dir_all(&root);
    for dir in ["data", "cache", "config", "home"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    // SAFETY: single test in this binary; set before any other thread reads the environment.
    unsafe {
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
        std::env::set_var("XDG_CACHE_HOME", root.join("cache"));
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("HOME", root.join("home"));
        std::env::set_var("PATH", "");
        // The machine running this test has a system FFmpeg in /usr/bin: ignore system locations too.
        std::env::set_var("TOOLSONDESK_MANAGED_TOOLS_ONLY", "1");
        std::env::remove_var("CHROME_PATH");
        std::env::remove_var("KEEP_FRAMES");
    }
    assert!(
        PathManager::app_root_dir().starts_with(&root),
        "app data must be isolated"
    );

    // Hermetic: none of the tools the old pipeline needed can be started by name.
    for tool in [
        "python3", "python", "py", "node", "npm", "npx", "ffmpeg", "ffprobe",
    ] {
        let started = std::process::Command::new(tool).arg("--version").output();
        assert!(
            started.is_err(),
            "{tool} must not be reachable (PATH is empty)"
        );
    }

    // Before preparation the readiness report must say it is not ready.
    let before = motion_readiness::check_motion_readiness().await;
    assert!(!before.ready, "{:?}", before.components);

    // 1. Preparation: managed Node, npm packages (lockfile), Chromium, FFmpeg/ffprobe.
    DependencyManager::install_motion_studio(None, Arc::new(AtomicBool::new(false)))
        .await
        .expect("managed Motion Studio preparation");
    let after = motion_readiness::check_motion_readiness().await;
    assert!(after.ready, "{:#?}", after.components);
    for id in ["node", "ffmpeg", "ffprobe"] {
        let component = after.components.iter().find(|c| c.id == id).unwrap();
        assert!(
            component.detail.contains("gerenciado"),
            "{id} must be the managed one: {}",
            component.detail
        );
    }
    let (ffmpeg, ffprobe) = ffmpeg_manager::managed_pair().expect("managed FFmpeg pair");
    assert!(ffmpeg.starts_with(&root) && ffprobe.starts_with(&root));
    let probe = motion_readiness::probe_render_capability().await;
    assert!(probe.passed, "{}", probe.message);

    // 2. Project with a MOTION Core component and an approved image.
    let db = Db::new(&root.join("app.sqlite")).expect("db");
    let assets_dir = PathManager::assets_dir();
    fs::create_dir_all(&assets_dir).unwrap();
    let image_path = assets_dir.join("gradiente ñ 日本.png");
    let mut gradient = image::RgbaImage::new(96, 96);
    for (x, y, pixel) in gradient.enumerate_pixels_mut() {
        *pixel = image::Rgba([
            (x * 255 / 96) as u8,
            (y * 255 / 96) as u8,
            ((x ^ y) * 4) as u8,
            255,
        ]);
    }
    gradient.save(&image_path).unwrap();
    db.insert_creative_asset(&CreativeAsset {
        id: "img1".into(),
        project_id: None,
        name: "gradiente.png".into(),
        asset_type: "image".into(),
        file_path: image_path.to_string_lossy().into_owned(),
        file_size_bytes: fs::metadata(&image_path).unwrap().len(),
        width: Some(96),
        height: Some(96),
        duration_sec: None,
        mime_type: Some("image/png".into()),
        created_at: "2026-11-21T00:00:00Z".into(),
    })
    .unwrap();
    let layers = serde_json::json!([
        layer(
            "fundo",
            "shape",
            2.0,
            serde_json::json!({ "background_color": "#141A1C", "border_radius": 16.0 })
        ),
        layer(
            "contador",
            "component",
            2.0,
            serde_json::json!({
            "component_type": "animated-counter",
            "component_data": { "label": "Requisições", "from": 0, "value": 128, "suffix": " ms" },
            "x": 0.05, "y": 0.08, "width": 0.9, "height": 0.4, "z_index": 2 })
        ),
        layer(
            "imagem",
            "component",
            2.0,
            serde_json::json!({
            "component_type": "image-reveal", "component_data": { "alt": "Gradiente" }, "asset_id": "img1",
            "x": 0.05, "y": 0.5, "width": 0.9, "height": 0.42, "z_index": 3 })
        ),
    ]);
    let project = "m14-e2e-ok";
    let export_dir = root.join("exports with spaces ñ");
    fs::create_dir_all(&export_dir).unwrap();
    let ok_options = options(project, composition("ok", 2.0, layers), "vídeo e2e.mp4");

    // 3. Preview: the exporter page, built by the managed Node.
    let preview = MotionStudioManager::preview_html(&ok_options, &db)
        .await
        .expect("preview");
    assert_eq!(preview.components, vec!["animated-counter", "image-reveal"]);
    assert!(
        preview
            .html
            .contains("data-motion-component=\"animated-counter\"")
    );
    assert!(
        preview.html.contains("data:image/png;base64,"),
        "approved asset embedded"
    );

    // 4. Real export with progress.
    let progress = Arc::new(Mutex::new(Vec::<f64>::new()));
    let progress_out = progress.clone();
    let output = MotionStudioManager::render_to_mp4(
        &ok_options,
        &export_dir,
        db.clone(),
        None,
        Arc::new(AtomicBool::new(false)),
        move |value| progress_out.lock().unwrap().push(value),
    )
    .await
    .expect("export");
    let video = PathBuf::from(&output);
    assert!(
        video.starts_with(&export_dir)
            && video.is_file()
            && fs::metadata(&video).unwrap().len() > 1000,
        "{output}"
    );
    let steps = progress.lock().unwrap().clone();
    assert!(
        steps.first().copied().unwrap_or(0.0) > 0.0 && steps.last().copied() == Some(1.0),
        "{steps:?}"
    );
    assert!(
        steps.windows(2).all(|pair| pair[1] >= pair[0] - 1e-9),
        "progress never goes backwards: {steps:?}"
    );

    // 5. ffprobe (managed) validates the file: codec, pixel format, size, fps, frame count, duration.
    let probe_out = std::process::Command::new(&ffprobe)
        .args([
            "-v",
            "error",
            "-count_frames",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,pix_fmt,width,height,r_frame_rate,nb_read_frames:format=duration",
            "-of",
            "json",
        ])
        .arg(&video)
        .output()
        .unwrap();
    let data: serde_json::Value = serde_json::from_slice(&probe_out.stdout).unwrap();
    let stream = &data["streams"][0];
    assert_eq!(stream["codec_name"], "h264");
    assert_eq!(stream["pix_fmt"], "yuv420p");
    assert_eq!(
        (stream["width"].as_u64(), stream["height"].as_u64()),
        (Some(640), Some(360))
    );
    assert_eq!(stream["r_frame_rate"], "25/1");
    assert_eq!(stream["nb_read_frames"], "50");
    let duration: f64 = data["format"]["duration"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((duration - 2.0).abs() < 0.05, "{duration}");
    let sha = hex::encode(Sha256::digest(fs::read(&video).unwrap()));

    // 6. Run evidence: no Python anywhere, assembly done by the managed FFmpeg, frames cleaned.
    let run = run_dirs(project).pop().expect("run dir");
    let run_manifest = manifest(&run);
    assert_eq!(run_manifest["status"], "complete");
    let commands = serde_json::to_string(&run_manifest["commands"]).unwrap();
    assert!(!commands.contains("python"), "{commands}");
    assert!(
        commands.contains(&ffmpeg.to_string_lossy().to_string()),
        "assembly uses the managed FFmpeg"
    );
    assert!(
        !run.join("frames").exists(),
        "frames are removed after a validated success"
    );
    for evidence in [
        "evidence/contact-sheet.png",
        "evidence/qa-media.json",
        "evidence/ffprobe.json",
        "composition.html",
        "source.json",
    ] {
        assert!(run.join(evidence).is_file(), "missing {evidence}");
    }
    assert!(
        image::image_dimensions(run.join("evidence/contact-sheet.png")).is_ok(),
        "contact sheet is a real PNG"
    );

    // 7. Controlled failure: unknown component -> structured error, no video, run marked failed.
    let bad = options(
        "m14-e2e-bad",
        composition(
            "bad",
            1.0,
            serde_json::json!([layer(
                "x",
                "component",
                1.0,
                serde_json::json!({ "component_type": "invented-widget", "component_data": {} })
            )]),
        ),
        "falha.mp4",
    );
    let failure = MotionStudioManager::render_to_mp4(
        &bad,
        &export_dir,
        db.clone(),
        None,
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .await
    .expect_err("unknown component must fail");
    assert!(
        failure.to_string().contains("invented-widget")
            || failure.to_string().to_lowercase().contains("componente"),
        "{failure}"
    );
    assert!(!export_dir.join("falha.mp4").exists());
    assert_eq!(
        manifest(&run_dirs("m14-e2e-bad").pop().unwrap())["status"],
        "failed"
    );

    // 8. Cancellation mid-render: Canceled, no final video, frames kept for diagnosis, no orphan process.
    let long = options(
        "m14-e2e-cancel",
        composition(
            "cancel",
            8.0,
            serde_json::json!([layer(
                "c",
                "component",
                8.0,
                serde_json::json!({ "component_type": "animated-counter", "component_data": { "label": "x", "from": 0, "value": 9 } })
            )]),
        ),
        "cancelado.mp4",
    );
    let cancel = Arc::new(AtomicBool::new(false));
    let watcher = cancel.clone();
    let project_for_watch = "m14-e2e-cancel".to_string();
    let watch = tokio::spawn(async move {
        for _ in 0..600 {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if let Some(run) = run_dirs(&project_for_watch).pop() {
                let count = fs::read_dir(run.join("frames"))
                    .map(|d| d.count())
                    .unwrap_or(0);
                if count >= 8 {
                    watcher.store(true, Ordering::SeqCst);
                    return;
                }
            }
        }
    });
    let cancelled =
        MotionStudioManager::render_to_mp4(&long, &export_dir, db.clone(), None, cancel, |_| {})
            .await;
    watch.abort();
    assert!(
        matches!(cancelled, Err(toolsondesk_lib::error::AppError::Canceled)),
        "{cancelled:?}"
    );
    assert!(
        !export_dir.join("cancelado.mp4").exists(),
        "no incomplete file may be presented as finished"
    );
    let cancelled_run = run_dirs("m14-e2e-cancel").pop().unwrap();
    assert_eq!(manifest(&cancelled_run)["status"], "cancelled");
    assert!(
        cancelled_run.join("frames").is_dir(),
        "frames are kept for diagnosis after cancellation"
    );
    #[cfg(target_os = "linux")]
    {
        tokio::time::sleep(Duration::from_millis(800)).await;
        let needle = cancelled_run.to_string_lossy().to_string();
        assert_eq!(
            processes_mentioning(&needle),
            0,
            "no node/chromium/ffmpeg may outlive the cancellation"
        );
    }

    // Evidence for the report (outside the repository).
    let evidence = serde_json::json!({
        "video": video, "sha256": sha, "ffprobe": data, "progress_points": steps.len(),
        "ffmpeg": ffmpeg, "ffprobe_bin": ffprobe, "run_dir": run,
    });
    fs::write(
        root.join("evidence.json"),
        serde_json::to_vec_pretty(&evidence).unwrap(),
    )
    .unwrap();
    println!(
        "E2E evidence: {}",
        serde_json::to_string_pretty(&evidence).unwrap()
    );
    // Keep the temp tree only on failure (assertions above panic before this line).
    let _ = fs::remove_dir_all(&root);
}
