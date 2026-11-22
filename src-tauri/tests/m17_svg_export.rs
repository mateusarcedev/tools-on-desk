//! M17 — SVG layers through the real app pipeline (validate → preview → render_to_mp4 → ffprobe).
//! The broken layer is the reduced fixture of the real project (`s1_grid` with prose content).
//! Uses the MOTION runtime already prepared on this machine, symlinked into an isolated data dir.
//! Run: cargo test --test m17_svg_export -- --ignored --nocapture

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use toolsondesk_lib::domain::RenderMotionOptions;
use toolsondesk_lib::engines::{DependencyManager, MotionStudioManager};
use toolsondesk_lib::storage::Db;

const S1_GRID_TEXT: &str = "Perspective neon grid floor: thin cyan lines receding to a central vanishing point, fading toward the horizon";

fn composition(grid: serde_json::Value) -> String {
    serde_json::json!({
        "id": "m17-svg", "title": "SVG", "width": 480, "height": 854, "fps": 24, "duration_sec": 2.0,
        "background_color": "#0B0F10", "audio_track": null,
        "scenes": [{ "id": "s1", "title": "S1", "start_time": 0.0, "duration_sec": 2.0, "layers": [
            {"id": "titulo", "layer_type": "text", "name": "Título", "content": "Grade", "start_time": 0.0, "duration_sec": 2.0,
             "x": 0.1, "y": 0.1, "width": 0.8, "height": 0.1, "opacity": 1.0, "scale": 1.0, "rotation": 0.0, "color": "#F3F4F6", "font_size": 48.0, "z_index": 2},
            grid
        ]}]
    })
    .to_string()
}

fn grid_layer(content: &str, generator: bool) -> serde_json::Value {
    let mut l = serde_json::json!({
        "id": "s1_grid", "layer_type": "svg", "name": "Grid 3D em perspectiva", "content": content,
        "start_time": 0.0, "duration_sec": 2.0, "x": 0.0, "y": 0.55, "width": 1.0, "height": 0.45,
        "opacity": 0.9, "scale": 1.0, "rotation": 0.0, "color": "#00D1FF", "z_index": 1,
        "animation": {"effect": "fade_in", "easing": "ease_out", "duration_sec": 0.5, "delay_sec": 0.0},
        "tracks": [{"property": "y", "keyframes": [{"time": 0.0, "value": 0.6}, {"time": 1.0, "value": 0.55}], "easing": "ease_out"}]
    });
    if generator {
        l["component_data"] = serde_json::json!({"svg_generator": {"kind": "perspective_grid", "color": "#00D1FF", "stroke_width": 4}});
    }
    l
}

fn options(composition_json: String) -> RenderMotionOptions {
    RenderMotionOptions {
        project_id: Some("m17-svg".into()),
        composition_json,
        source_json: None,
        output_filename: "grade-svg.mp4".into(),
        format: "mp4".into(),
        quality: "standard".into(),
        authored_json: None,
    }
}

#[tokio::test]
#[ignore]
async fn svg_layers_validate_preview_and_export_through_the_real_pipeline() {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let real_data = home.join(".local/share/ToolsOnDesk");
    let real_cache = home.join(".cache/ToolsOnDesk/motion");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/tmp/m17_svg_export");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("data/ToolsOnDesk")).unwrap();
    fs::create_dir_all(root.join("cache/ToolsOnDesk")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            real_data.join("motion"),
            root.join("data/ToolsOnDesk/motion"),
        )
        .unwrap();
        std::os::unix::fs::symlink(&real_cache, root.join("cache/ToolsOnDesk/motion")).unwrap();
    }
    unsafe {
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
        std::env::set_var("XDG_CACHE_HOME", root.join("cache"));
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
    }
    assert!(DependencyManager::is_motion_studio_installed());
    let db = Db::new(&root.join("app.sqlite")).expect("db");
    let export_dir = root.join("export");
    fs::create_dir_all(&export_dir).unwrap();

    // 1. The real failing shape: diagnosed before rendering, with layer + recovery.
    let broken = options(composition(grid_layer(S1_GRID_TEXT, false)));
    let report = MotionStudioManager::validate_composition(&broken, &db)
        .await
        .expect("validate");
    assert_eq!(report.status, "FAIL");
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].code, "SVG_NOT_MARKUP");
    assert_eq!(report.issues[0].layer_id.as_deref(), Some("s1_grid"));
    assert_eq!(
        report.issues[0].suggested_generator.as_deref(),
        Some("perspective_grid")
    );
    let preview_err = MotionStudioManager::preview_html(&broken, &db)
        .await
        .unwrap_err()
        .to_string();
    assert!(
        preview_err.contains("[SVG_NOT_MARKUP]") && !preview_err.contains("UNSAFE_SVG"),
        "{preview_err}"
    );
    let render_err = MotionStudioManager::render_to_mp4(
        &broken,
        &export_dir,
        db.clone(),
        None,
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(render_err.contains("[SVG_NOT_MARKUP]"), "{render_err}");
    assert!(
        fs::read_dir(&export_dir).unwrap().next().is_none(),
        "no partial video after a validation failure"
    );

    // 2. Repaired with the deterministic generator (same geometry/animation): validate, preview, export.
    let fixed = options(composition(grid_layer("", true)));
    let report = MotionStudioManager::validate_composition(&fixed, &db)
        .await
        .expect("validate");
    assert_eq!(report.status, "PASS", "{:?}", report.issues);
    let preview = MotionStudioManager::preview_html(&fixed, &db)
        .await
        .expect("preview");
    assert!(preview.html.contains("data-inline-svg=\"s1_grid\""));
    let output = MotionStudioManager::render_to_mp4(
        &fixed,
        &export_dir,
        db.clone(),
        None,
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .await
    .expect("export");
    let video = PathBuf::from(&output);
    let probe = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-count_frames",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,pix_fmt,width,height,nb_read_frames:format=duration",
            "-of",
            "json",
        ])
        .arg(&video)
        .output()
        .unwrap();
    let probe: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
    let s = &probe["streams"][0];
    assert_eq!(s["codec_name"], "h264");
    assert_eq!(s["pix_fmt"], "yuv420p");
    assert_eq!(
        (s["width"].as_u64(), s["height"].as_u64()),
        (Some(480), Some(854))
    );
    assert_eq!(s["nb_read_frames"], "48");
    let duration: f64 = probe["format"]["duration"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((duration - 2.0).abs() < 0.05);

    // 3. The grid is visible in the exported video (cyan lines in the lower half).
    let frame = root.join("frame.png");
    assert!(
        std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-i"])
            .arg(&video)
            .args(["-vf", "select=eq(n\\,36)", "-vframes", "1"])
            .arg(&frame)
            .status()
            .unwrap()
            .success()
    );
    let img = image::open(&frame).unwrap().to_rgb8();
    let cyan = img
        .enumerate_pixels()
        .filter(|(_, y, p)| *y > 854 / 2 && p[0] < 90 && p[1] > 140 && p[2] > 170)
        .count();
    assert!(
        cyan > 800,
        "perspective grid visible in the MP4 ({cyan} px)"
    );
    println!("M17 MP4: {} ({cyan} cyan px at frame 36)", video.display());
}
