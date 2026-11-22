//! M16 — reproducible motion design demonstration through the real app pipeline:
//! fictional briefing (test data, declared below) → Motion Director plan → asset audit → plan →
//! composition (fidelity mapping) → preview HTML → real MP4 export (MOTION CLI frames + FFmpeg).
//!
//! Uses the MOTION runtime already prepared by the app on this machine (symlinked into an isolated
//! data dir, so the user's database, assets and projects are never touched).
//! Run: cargo test --test m16_motion_demo -- --ignored --nocapture
//! Evidence: target/tmp/m16_motion_demo/ (MP4, sampled frames, contact sheet, report.json).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use toolsondesk_lib::domain::{CreativeAsset, MotionComposition, RenderMotionOptions};
use toolsondesk_lib::engines::motion_director::{MotionDirector, MotionDirectorPlan};
use toolsondesk_lib::engines::motion_fidelity::{
    ApprovedAsset, audit_claims, audit_plan_assets, bind_approved_assets,
};
use toolsondesk_lib::engines::{DependencyManager, MotionStudioManager};
use toolsondesk_lib::platform::PathManager;
use toolsondesk_lib::storage::Db;

/// FICTIONAL test briefing. "Café Aurora" is not a real business; every on-screen fact below is
/// defined here and nowhere else (no prices, discounts or promises).
const BRIEFING: &str = "Dados de teste (marca fictícia): Café Aurora. Mensagem: Café coado na hora. \
Diferencial: Grãos torrados na casa. Chamada: Visite a cafeteria.";

const W: u32 = 720;
const H: u32 = 1280;
const FPS: u32 = 30;
const DURATION: f32 = 7.5;

fn evidence_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/tmp/m16_motion_demo")
}

fn real_data_root() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap();
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"))
        .join("ToolsOnDesk")
}

fn layer(
    id: &str,
    kind: &str,
    content: &str,
    start: f32,
    dur: f32,
    t: [f32; 4],
    style: serde_json::Value,
    anim: serde_json::Value,
) -> serde_json::Value {
    serde_json::json!({
        "id": id, "layer_type": kind, "name": id, "content": content, "asset_id": null,
        "start_time": start, "duration_sec": dur,
        "transform": {"x": t[0], "y": t[1], "width": t[2], "height": t[3], "rotation": 0.0, "scale": 1.0, "opacity": 1.0, "anchor_x": 0.5, "anchor_y": 0.5},
        "style": style, "animation": anim, "z_index": 1
    })
}

/// The plan a director would produce for the briefing: only briefing facts on screen, one
/// approved photo, kinetic type, camera moves, transitions and exits.
fn demo_plan() -> MotionDirectorPlan {
    let text = |size: f32, color: &str| serde_json::json!({"color": color, "font_size": size, "font_weight": "700", "text_align": "center"});
    let mut photo = layer(
        "foto",
        "image",
        "",
        0.0,
        2.5,
        [0.1, 0.1, 0.8, 0.45],
        serde_json::json!({"color": "#FFFFFF"}),
        serde_json::json!({"preset": "fade_in", "tracks": [
            {"property": "scale", "keyframes": [{"time": 0.0, "value": 1.0}, {"time": 1.0, "value": 1.18}], "easing": "ease_in_out"},
            {"property": "y", "keyframes": [{"time": 0.0, "value": 0.1}, {"time": 1.0, "value": 0.07}], "easing": "linear"}]}),
    );
    photo["asset_id"] = serde_json::json!("demo-foto");
    photo["z_index"] = serde_json::json!(2);
    let mut photo2 = layer(
        "foto-final",
        "image",
        "",
        0.2,
        2.3,
        [0.3, 0.12, 0.4, 0.22],
        serde_json::json!({"color": "#FFFFFF"}),
        serde_json::json!({"preset": "zoom_in", "tracks": [
            {"property": "rotation", "keyframes": [{"time": 0.0, "value": -6.0}, {"time": 1.0, "value": 4.0}], "easing": "ease_in_out"}]}),
    );
    photo2["asset_id"] = serde_json::json!("demo-foto");
    photo2["z_index"] = serde_json::json!(2);
    let grad = |a: &str, b: &str| serde_json::json!({"color": "#FFFFFF", "gradient": {"type": "linear", "angle": 90.0, "stops": [{"color": a, "position": 0.0}, {"color": b, "position": 1.0}]}});
    let bubble = |id: &str, x: f32, y: f32, delay: f32, color: &str| {
        let mut l = layer(
            id,
            "shape",
            "",
            delay,
            2.5 - delay,
            [x, y, 0.22, 0.124],
            serde_json::json!({"color": color, "background_color": color, "border_radius": 999.0}),
            serde_json::json!({"preset": "spring", "tracks": [
                {"property": "y", "keyframes": [{"time": 0.0, "value": y}, {"time": 0.5, "value": y - 0.03}, {"time": 1.0, "value": y}], "easing": "ease_in_out"}],
                "exit": {"effect": "zoom_out", "duration_sec": 0.35}}),
        );
        l["z_index"] = serde_json::json!(2);
        l
    };
    let blk0 = {
        let mut l = layer(
            "mensagem",
            "text",
            "Café coado na hora",
            0.3,
            2.2,
            [0.08, 0.62, 0.84, 0.2],
            text(64.0, "#FDF6EC"),
            serde_json::json!({"tracks": [], "text_animation": {"mode": "words", "effect": "rise", "stagger_sec": 0.12, "duration_sec": 0.45},
                                       "exit": {"effect": "fade_out", "duration_sec": 0.3}}),
        );
        l["z_index"] = serde_json::json!(3);
        l
    };
    let blk1 = {
        let mut l = layer(
            "diferencial-texto",
            "text",
            "Grãos torrados na casa",
            0.5,
            2.0,
            [0.08, 0.55, 0.84, 0.25],
            text(58.0, "#F5E6C8"),
            serde_json::json!({"tracks": [], "text_animation": {"mode": "chars", "effect": "pop", "stagger_sec": 0.025, "duration_sec": 0.3}}),
        );
        l["z_index"] = serde_json::json!(3);
        l
    };
    let blk2 = {
        let mut l = layer(
            "marca",
            "text",
            "Café Aurora",
            0.4,
            2.1,
            [0.08, 0.42, 0.84, 0.12],
            text(80.0, "#F4C27A"),
            serde_json::json!({"tracks": [], "text_animation": {"mode": "chars", "effect": "rise", "stagger_sec": 0.04, "duration_sec": 0.4}}),
        );
        l["z_index"] = serde_json::json!(3);
        l
    };
    let blk3 = {
        let mut l = layer(
            "cta",
            "text",
            "Visite a cafeteria",
            1.0,
            1.5,
            [0.1, 0.6, 0.8, 0.1],
            text(46.0, "#FDF6EC"),
            serde_json::json!({"tracks": [], "text_animation": {"mode": "words", "effect": "fade", "stagger_sec": 0.15, "duration_sec": 0.4}}),
        );
        l["z_index"] = serde_json::json!(3);
        l
    };
    let scenes = serde_json::json!([
        {"id": "abertura", "order": 1, "title": "Abertura", "duration_sec": 2.5, "start_time": 0.0,
         "description": "Foto aprovada com Ken Burns e mensagem principal", "visual_cue": "", "camera_movement": "push_in",
         "transition_in": {"type": "fade", "duration_sec": 0.4, "easing": "ease_out", "direction": null},
         "transition_out": {"type": "wipe", "duration_sec": 0.45, "easing": "ease_in_out", "direction": "left"},
         "layers": [
            layer("fundo-1", "gradient", "", 0.0, 2.5, [0.0, 0.0, 1.0, 1.0], grad("#2B1A12", "#7C4A2D"), serde_json::Value::Null),
            photo,
            blk0
         ]},
        {"id": "diferencial", "order": 2, "title": "Diferencial", "duration_sec": 2.5, "start_time": 2.5,
         "description": "Grãos em movimento e diferencial", "visual_cue": "", "camera_movement": "pan_right",
         "transition_in": {"type": "slide", "duration_sec": 0.45, "easing": "ease_out", "direction": "left"},
         "transition_out": null,
         "layers": [
            layer("fundo-2", "shape", "", 0.0, 2.5, [0.0, 0.0, 1.0, 1.0], serde_json::json!({"color": "#1F3B2D", "background_color": "#1F3B2D", "border_radius": 0.0}), serde_json::Value::Null),
            bubble("grao-1", 0.1, 0.18, 0.1, "#C98A4B"),
            bubble("grao-2", 0.39, 0.12, 0.25, "#E0B07A"),
            bubble("grao-3", 0.68, 0.2, 0.4, "#8B5A2B"),
            blk1
         ]},
        {"id": "chamada", "order": 3, "title": "Chamada", "duration_sec": 2.5, "start_time": 5.0,
         "description": "Marca e chamada", "visual_cue": "", "camera_movement": "pull_out",
         "transition_in": {"type": "zoom", "duration_sec": 0.4, "easing": "ease_out", "direction": null},
         "transition_out": {"type": "fade", "duration_sec": 0.35, "easing": "ease_in", "direction": null},
         "layers": [
            layer("fundo-3", "gradient", "", 0.0, 2.5, [0.0, 0.0, 1.0, 1.0], grad("#12161C", "#3B2A1E"), serde_json::Value::Null),
            photo2,
            blk2,
            blk3
         ]}
    ]);
    serde_json::from_value(serde_json::json!({
        "project": {"title": "Café Aurora (demo fictícia)", "concept": BRIEFING, "style": "Cinematográfico quente",
                    "width": W, "height": H, "fps": FPS, "duration_sec": DURATION, "background_color": "#0E0B09",
                    "color_palette": ["#2B1A12", "#F4C27A"], "typography": {"primary_font": "Geist", "secondary_font": "Geist Mono", "heading_size": 72.0, "body_size": 24.0, "accent_color": "#F4C27A"}},
        "scenes": scenes,
        "audio": null,
        "metadata": {"created_at": "2026-11-22T00:00:00Z", "generator": "demo_fixture", "skills_used": [], "references_used": [], "version": "1.0"},
        "brief_fidelity": {"facts_used": ["Café Aurora", "Café coado na hora", "Grãos torrados na casa", "Visite a cafeteria"], "suggestions": ["Paleta quente marrom/âmbar"], "open_questions": [], "asset_requests": [], "unverified_claims": []}
    }))
    .unwrap()
}

/// A real, approved picture (procedural "cup" illustration) registered as an app asset.
fn make_photo(path: &Path) {
    let (w, h) = (640u32, 360u32);
    let mut img = image::RgbaImage::new(w, h);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
        let mut c = [
            (60.0 + 120.0 * fx) as u8,
            (30.0 + 60.0 * fy) as u8,
            (20.0 + 30.0 * (1.0 - fx)) as u8,
            255,
        ];
        let (dx, dy) = ((x as f32 - 320.0) / 130.0, (y as f32 - 200.0) / 90.0);
        if dx * dx + dy * dy < 1.0 {
            c = [245, 236, 220, 255]; // cup
        }
        let (ix, iy) = ((x as f32 - 320.0) / 105.0, (y as f32 - 175.0) / 35.0);
        if ix * ix + iy * iy < 1.0 {
            c = [92, 52, 28, 255]; // coffee
        }
        let (hx, hy) = ((x as f32 - 455.0) / 40.0, (y as f32 - 200.0) / 45.0);
        let r = hx * hx + hy * hy;
        if (0.55..1.0).contains(&r) {
            c = [235, 222, 205, 255]; // handle
        }
        *p = image::Rgba(c);
    }
    img.save(path).unwrap();
}

fn ffprobe_json(file: &Path) -> serde_json::Value {
    let out = std::process::Command::new("ffprobe")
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
        .arg(file)
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout).unwrap()
}

fn extract_frame(video: &Path, frame: u32, out: &Path) -> image::RgbImage {
    let status = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(video)
        .args(["-vf", &format!("select=eq(n\\,{frame})"), "-vframes", "1"])
        .arg(out)
        .status()
        .unwrap();
    assert!(status.success());
    image::open(out).unwrap().to_rgb8()
}

fn mean_luma(img: &image::RgbImage) -> f64 {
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
async fn motion_design_demo_through_the_real_pipeline() {
    // Isolated data dir; only the prepared MOTION runtime is shared (read-only use).
    let real = real_data_root();
    assert!(
        real.join("motion/runtime/node_modules/@technomanceer/motion-core")
            .is_dir(),
        "prepare the Motion Studio in the app first"
    );
    let root = evidence_dir();
    let _ = fs::remove_dir_all(&root);
    let data = root.join("data");
    fs::create_dir_all(data.join("ToolsOnDesk")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(real.join("motion"), data.join("ToolsOnDesk/motion")).unwrap();
        // Managed Chromium lives in the cache root.
        let real_cache = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache"))
            .join("ToolsOnDesk/motion");
        fs::create_dir_all(root.join("cache/ToolsOnDesk")).unwrap();
        std::os::unix::fs::symlink(real_cache, root.join("cache/ToolsOnDesk/motion")).unwrap();
    }
    unsafe {
        std::env::set_var("XDG_DATA_HOME", &data);
        std::env::set_var("XDG_CACHE_HOME", root.join("cache"));
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
    }
    assert!(
        DependencyManager::is_motion_studio_installed(),
        "runtime visível pelo app"
    );

    // Approved asset (registered exactly like the app's import).
    let db = Db::new(&root.join("app.sqlite")).expect("db");
    let assets_dir = PathManager::assets_dir();
    fs::create_dir_all(&assets_dir).unwrap();
    let photo = assets_dir.join("xicara-aurora.png");
    make_photo(&photo);
    db.insert_creative_asset(&CreativeAsset {
        id: "demo-foto".into(),
        project_id: None,
        name: "xicara-aurora.png".into(),
        asset_type: "image".into(),
        file_path: photo.to_string_lossy().into_owned(),
        file_size_bytes: fs::metadata(&photo).unwrap().len(),
        width: Some(640),
        height: Some(360),
        duration_sec: None,
        mime_type: Some("image/png".into()),
        created_at: "2026-11-22T00:00:00Z".into(),
    })
    .unwrap();
    let approved: Vec<ApprovedAsset> = db
        .list_creative_assets(None)
        .unwrap()
        .iter()
        .map(ApprovedAsset::from_registered)
        .collect();

    // 1. Plan fidelity + assets.
    let mut plan = demo_plan();
    assert!(
        audit_claims(&plan, BRIEFING).is_empty(),
        "no on-screen claim outside the briefing"
    );
    assert!(
        audit_plan_assets(&plan, &approved).is_empty(),
        "every image layer points to the approved asset"
    );
    bind_approved_assets(&mut plan, &approved);

    // 2. Plan → composition: every creative instruction realized (no unsupported notes).
    let composition: MotionComposition = MotionDirector::new().plan_to_composition(&plan);
    assert!(
        composition.fidelity.iter().all(|n| n.status == "realized"),
        "{:?}",
        composition.fidelity
    );
    assert!(
        composition
            .scenes
            .iter()
            .all(|s| s.camera.is_some() && s.transition_in.is_some())
    );
    let composition_json = serde_json::to_string(&composition).unwrap();
    fs::write(root.join("composition.json"), &composition_json).unwrap();
    let options = RenderMotionOptions {
        project_id: Some("m16-demo".into()),
        composition_json,
        source_json: None,
        output_filename: "cafe-aurora-demo.mp4".into(),
        format: "mp4".into(),
        quality: "high".into(),
        authored_json: None,
    };

    // 3. Preview page (same adapter as export): realised features are in the page.
    let preview = MotionStudioManager::preview_html(&options, &db)
        .await
        .expect("preview");
    for marker in [
        "data-motion-camera=\"abertura\"",
        "data-motion-transition=\"diferencial\"",
        "data-motion-track=",
        "data-motion-exit=",
        "data:image/png;base64,",
    ] {
        assert!(preview.html.contains(marker), "preview sem {marker}");
    }
    fs::write(root.join("preview.html"), &preview.html).unwrap();

    // 4. Real export.
    let export_dir = root.join("export");
    fs::create_dir_all(&export_dir).unwrap();
    let output = MotionStudioManager::render_to_mp4(
        &options,
        &export_dir,
        db.clone(),
        None,
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .await
    .expect("export");
    let video = PathBuf::from(&output);

    // 5. Validate the MP4.
    let probe = ffprobe_json(&video);
    let s = &probe["streams"][0];
    assert_eq!(s["codec_name"], "h264");
    assert_eq!(s["pix_fmt"], "yuv420p");
    assert_eq!(
        (s["width"].as_u64().unwrap(), s["height"].as_u64().unwrap()),
        (W as u64, H as u64)
    );
    assert_eq!(s["r_frame_rate"], "30/1");
    let frames: u32 = s["nb_read_frames"].as_str().unwrap().parse().unwrap();
    assert_eq!(frames, (DURATION * FPS as f32) as u32);
    let duration: f64 = probe["format"]["duration"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        (duration - DURATION as f64).abs() < 0.05,
        "duração {duration}"
    );

    // 6. Frames: change over time, transitions, no unexpected black frames, asset visible.
    let frames_dir = root.join("frames");
    fs::create_dir_all(&frames_dir).unwrap();
    let samples: Vec<u32> = (6..frames - 12).step_by(9).collect(); // skip intentional fade-in/out
    let mut shots = vec![];
    for &f in &samples {
        shots.push((
            f,
            extract_frame(&video, f, &frames_dir.join(format!("{f:04}.png"))),
        ));
    }
    let lumas: Vec<f64> = shots.iter().map(|(_, i)| mean_luma(i)).collect();
    assert!(
        lumas.iter().all(|l| *l > 15.0),
        "frames pretos inesperados: {lumas:?}"
    );
    let changes = shots
        .windows(2)
        .filter(|w| mean_diff(&w[0].1, &w[1].1) > 1.0)
        .count();
    assert!(
        changes as f64 >= 0.85 * (shots.len() - 1) as f64,
        "a imagem evolui ao longo da timeline: {changes}/{}",
        shots.len() - 1
    );
    // Scene boundaries really transition (wipe at 2.5 s, slide at 2.5 s, zoom at 5.0 s).
    let at = |f: u32| extract_frame(&video, f, &frames_dir.join(format!("t{f:04}.png")));
    let (wipe_mid, slide_mid) = (at(70), at(80));
    assert!(mean_diff(&at(60), &wipe_mid) > 5.0, "wipe de saída visível");
    assert!(
        mean_diff(&wipe_mid, &slide_mid) > 5.0,
        "slide de entrada visível"
    );
    assert!(
        mean_diff(&at(148), &at(156)) > 3.0,
        "zoom de entrada visível"
    );
    // The approved photo is on screen in scene 1 (cup colour present in the upper half).
    let first = at(30);
    let cup = first
        .enumerate_pixels()
        .filter(|(_, y, p)| *y < H / 2 && p[0] > 220 && p[1] > 210 && p[2] > 190)
        .count();
    assert!(cup > 2000, "asset aprovado visível ({cup} px)");

    // 7. Contact sheet for the human review.
    let sheet = root.join("contact-sheet.png");
    let status = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(&video)
        .args([
            "-vf",
            "fps=2,scale=180:-2,tile=5x3:margin=6:padding=6:color=0x0B0F10",
            "-frames:v",
            "1",
        ])
        .arg(&sheet)
        .status()
        .unwrap();
    assert!(status.success());
    let report = serde_json::json!({
        "briefing": BRIEFING, "video": video, "contact_sheet": sheet, "ffprobe": probe,
        "sampled_lumas": lumas, "visible_changes": changes, "samples": samples,
        "fidelity": composition_fidelity_summary(&preview.diagnostics),
    });
    fs::write(
        root.join("report.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .unwrap();
    println!(
        "DEMO MP4: {}\nCONTACT SHEET: {}",
        video.display(),
        sheet.display()
    );
}

fn composition_fidelity_summary(diagnostics: &[serde_json::Value]) -> serde_json::Value {
    serde_json::json!({"preview_diagnostics": diagnostics})
}
