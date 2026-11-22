//! M18 — authored composition through the real app pipeline: validate → sandboxed critic →
//! preview → render_to_mp4 (MOTION CLI + FFmpeg) → ffprobe + frame analysis + contact sheet.
//! Uses the homologation example (fictional briefing) — no agent quota.
//! Run: cargo test --test m18_authored_demo -- --ignored --nocapture

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use toolsondesk_lib::domain::{CreativeAsset, RenderMotionOptions};
use toolsondesk_lib::engines::motion_authored::{
    EXAMPLE_ASSET_ID, EXAMPLE_PACKAGE, render_example_asset,
};
use toolsondesk_lib::engines::{DependencyManager, MotionStudioManager};
use toolsondesk_lib::platform::PathManager;
use toolsondesk_lib::storage::Db;

fn luma(img: &image::RgbImage) -> f64 {
    img.pixels()
        .map(|p| 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64)
        .sum::<f64>()
        / (img.width() * img.height()) as f64
}

fn mean_diff(a: &image::RgbImage, b: &image::RgbImage) -> f64 {
    a.pixels()
        .zip(b.pixels())
        .map(|(p, q)| {
            (0..3)
                .map(|i| (p[i] as f64 - q[i] as f64).abs())
                .fold(0.0, f64::max)
        })
        .sum::<f64>()
        / (a.width() * a.height()) as f64
}

#[tokio::test]
#[ignore]
async fn authored_example_renders_through_the_real_pipeline() {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/tmp/m18_authored_demo");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("data/ToolsOnDesk")).unwrap();
    fs::create_dir_all(root.join("cache/ToolsOnDesk")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            home.join(".local/share/ToolsOnDesk/motion"),
            root.join("data/ToolsOnDesk/motion"),
        )
        .unwrap();
        std::os::unix::fs::symlink(
            home.join(".cache/ToolsOnDesk/motion"),
            root.join("cache/ToolsOnDesk/motion"),
        )
        .unwrap();
    }
    unsafe {
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
        std::env::set_var("XDG_CACHE_HOME", root.join("cache"));
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
    }
    assert!(DependencyManager::is_motion_studio_installed());
    let db = Db::new(&root.join("app.sqlite")).expect("db");
    let assets = PathManager::assets_dir();
    fs::create_dir_all(&assets).unwrap();
    let photo = assets.join("exemplo-lua-telescopio.png");
    render_example_asset(&photo).unwrap();
    db.insert_creative_asset(&CreativeAsset {
        id: EXAMPLE_ASSET_ID.into(),
        project_id: None,
        name: "exemplo-lua-telescopio.png".into(),
        asset_type: "image".into(),
        file_path: photo.to_string_lossy().into_owned(),
        file_size_bytes: fs::metadata(&photo).unwrap().len(),
        width: Some(640),
        height: Some(640),
        duration_sec: None,
        mime_type: Some("image/png".into()),
        created_at: "2026-11-22T00:00:00Z".into(),
    })
    .unwrap();

    let package: serde_json::Value = serde_json::from_str(EXAMPLE_PACKAGE).unwrap();
    let stub = serde_json::json!({
        "id": "authored-demo", "title": package["title"], "width": package["width"], "height": package["height"],
        "fps": package["fps"], "duration_sec": package["duration_sec"], "background_color": package["background"],
        "audio_track": null, "scenes": [{"id": "authored", "title": "Composição autoral", "start_time": 0.0, "duration_sec": package["duration_sec"], "layers": []}]
    });
    let source = serde_json::json!({
        "schema_version": 1, "briefing": "Demo fictícia: Observatório Lumen, Noite das Estrelas.", "storyboard": [],
        "scene_graph": stub, "assets": [{"id": EXAMPLE_ASSET_ID, "name": "exemplo-lua-telescopio.png", "file_path": photo.to_string_lossy(), "mime_type": "image/png", "sha256": ""}],
        "agent": {"id": "authored:example", "name": "Exemplo de homologação", "model": null, "skill": "explainer-motion"}
    });
    let options = RenderMotionOptions {
        project_id: Some("m18-authored".into()),
        composition_json: stub.to_string(),
        source_json: Some(source.to_string()),
        output_filename: "noite-das-estrelas.mp4".into(),
        format: "mp4".into(),
        quality: "high".into(),
        authored_json: Some(EXAMPLE_PACKAGE.into()),
    };

    let validation = MotionStudioManager::validate_composition(&options, &db)
        .await
        .expect("validate");
    assert_eq!(validation.status, "PASS", "{:?}", validation.issues);
    let critic = MotionStudioManager::critique_composition(&options, &db)
        .await
        .expect("critic");
    assert_ne!(critic["status"], "FAIL", "{critic}");
    assert_eq!(critic["authored"], true);
    let preview = MotionStudioManager::preview_html(&options, &db)
        .await
        .expect("preview");
    assert!(
        preview.html.contains("Content-Security-Policy")
            && preview.html.contains("data-motion-authored")
    );

    let export = root.join("export");
    fs::create_dir_all(&export).unwrap();
    let output = MotionStudioManager::render_to_mp4(
        &options,
        &export,
        db.clone(),
        None,
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .await
    .expect("render");
    let video = PathBuf::from(&output);
    let probe = std::process::Command::new("ffprobe")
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
    let probe: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
    let s = &probe["streams"][0];
    assert_eq!(
        (s["codec_name"].as_str(), s["pix_fmt"].as_str()),
        (Some("h264"), Some("yuv420p"))
    );
    assert_eq!(
        (s["width"].as_u64(), s["height"].as_u64()),
        (Some(1080), Some(1920))
    );
    assert_eq!(
        (s["r_frame_rate"].as_str(), s["nb_read_frames"].as_str()),
        (Some("30/1"), Some("360"))
    );

    let frames = root.join("frames");
    fs::create_dir_all(&frames).unwrap();
    let grab = |f: u32| {
        let out = frames.join(format!("{f:04}.png"));
        assert!(
            std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-i"])
                .arg(&video)
                .args(["-vf", &format!("select=eq(n\\,{f})"), "-vframes", "1"])
                .arg(&out)
                .status()
                .unwrap()
                .success()
        );
        image::open(&out).unwrap().to_rgb8()
    };
    let shots: Vec<_> = (15..350).step_by(15).map(grab).collect();
    let lumas: Vec<f64> = shots.iter().map(luma).collect();
    assert!(
        lumas.iter().all(|l| *l > 6.0),
        "frames pretos inesperados (cena 3 escura por direção de arte): {lumas:?}"
    );
    let changes = shots
        .windows(2)
        .filter(|w| mean_diff(&w[0], &w[1]) > 0.8)
        .count();
    assert!(
        changes as f64 >= 0.8 * (shots.len() - 1) as f64,
        "{changes}/{}",
        shots.len() - 1
    );
    // The approved photo (moon disc, light grey) is on screen in scene 2.
    let s2 = grab(165);
    let moon = s2
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            *x > 250
                && *x < 830
                && *y > 480
                && *y < 1060
                && p[0] > 120
                && (p[0] as i32 - p[2] as i32).abs() < 40
        })
        .count();
    assert!(moon > 20_000, "foto aprovada visível ({moon} px)");

    let sheet = root.join("contact-sheet.png");
    assert!(
        std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-i"])
            .arg(&video)
            .args([
                "-vf",
                "fps=1.25,scale=200:-2,tile=5x3:margin=4:padding=4:color=0x0B0F10",
                "-frames:v",
                "1"
            ])
            .arg(&sheet)
            .status()
            .unwrap()
            .success()
    );
    println!(
        "M18 AUTHORED MP4: {}\nCONTACT SHEET: {}\nCRITIC: {}",
        video.display(),
        sheet.display(),
        critic["status"]
    );
}
