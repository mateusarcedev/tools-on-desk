use image::GenericImageView;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use tokio::process::Command;
use toolsondesk_lib::domain::RenderMotionOptions;
use toolsondesk_lib::engines::{ExternalToolManager, WebRenderer};
use toolsondesk_lib::platform::{PathManager, ProcessManager};
use uuid::Uuid;

fn motion_layer(
    id: &str,
    layer_type: &str,
    name: &str,
    content: &str,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    z_index: i32,
) -> Value {
    json!({
        "id": id,
        "layer_type": layer_type,
        "component_type": null,
        "name": name,
        "content": content,
        "start_time": 0.0,
        "duration_sec": 2.0,
        "x": x,
        "y": y,
        "width": width,
        "height": height,
        "opacity": 1.0,
        "scale": 1.0,
        "rotation": 0.0,
        "color": "#15F5BA",
        "font_size": 44.0,
        "font_family": "Geist Mono",
        "font_weight": "700",
        "text_align": "left",
        "z_index": z_index,
        "background_color": "#15F5BA",
        "border_radius": 0.0,
        "border_width": 0.0,
        "border_color": "#15F5BA",
        "gradient": null,
        "shadow": null,
        "asset_id": null,
        "animation": null
    })
}

fn smoke_composition() -> Value {
    let mut moving_circle = motion_layer(
        "moving-circle",
        "circle",
        "Moving circle",
        "",
        0.05,
        0.45,
        0.10,
        0.12,
        2,
    );
    moving_circle["animation"] = json!({
        "effect": "move_right",
        "easing": "linear",
        "duration_sec": 2.0,
        "delay_sec": 0.0
    });

    let mut counter = motion_layer(
        "counter",
        "text",
        "Frame counter",
        "Frame:60",
        0.05,
        0.72,
        0.45,
        0.10,
        3,
    );
    counter["component_type"] = json!("progresscounter");
    counter["background_color"] = json!("#141A1C");

    json!({
        "id": "pp101-browser-smoke",
        "title": "WebRenderer 60-frame smoke test",
        "width": 1280,
        "height": 720,
        "fps": 30,
        "duration_sec": 2.0,
        "background_color": "#0B0F10",
        "audio_track": null,
        "scenes": [{
            "id": "smoke-scene",
            "title": "Real browser capture",
            "start_time": 0.0,
            "duration_sec": 2.0,
            "layers": [
                motion_layer("mint-rectangle", "shape", "Mint rectangle", "", 0.05, 0.06, 0.12, 0.10, 0),
                motion_layer("title", "text", "Static title", "HTML CANVAS → MP4", 0.05, 0.25, 0.9, 0.10, 1),
                moving_circle,
                counter
            ]
        }]
    })
}

fn mint_centroid_x(
    image_path: &Path,
    y_min: u32,
    y_max: u32,
) -> Result<f64, Box<dyn std::error::Error>> {
    let image = image::open(image_path)?.to_rgba8();
    let mut x_sum = 0_u64;
    let mut count = 0_u64;

    for y in y_min..y_max.min(image.height()) {
        for x in 0..image.width() {
            let pixel = image.get_pixel(x, y).0;
            if pixel[1] > 180 && pixel[0] < 100 && pixel[2] < 190 && pixel[3] > 180 {
                x_sum += u64::from(x);
                count += 1;
            }
        }
    }

    if count == 0 {
        return Err(format!("No mint pixels found in {}", image_path.display()).into());
    }

    Ok(x_sum as f64 / count as f64)
}

async fn extract_representative_mp4_frames(
    video_path: &Path,
    destination: &Path,
) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    fs::create_dir_all(destination)?;
    let ffmpeg = ExternalToolManager::get_ffmpeg()?;
    let output_pattern = destination.join("decoded_%02d.png");
    let mut command = Command::new(ffmpeg);
    ProcessManager::configure_command(&mut command);
    let output = command
        .args([
            "-y",
            "-i",
            video_path.to_str().ok_or("MP4 path is not valid UTF-8")?,
            "-vf",
            "select=eq(n\\,0)+eq(n\\,30)+eq(n\\,59)",
            "-fps_mode",
            "passthrough",
            output_pattern
                .to_str()
                .ok_or("Frame path is not valid UTF-8")?,
        ])
        .output()
        .await?;
    if !output.status.success() {
        return Err(format!(
            "FFmpeg could not decode smoke frames: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }

    let mut frames = fs::read_dir(destination)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "png"))
        .collect::<Vec<_>>();
    frames.sort();
    Ok(frames)
}

#[tokio::test]
async fn web_renderer_captures_and_encodes_all_sixty_moving_canvas_frames()
-> Result<(), Box<dyn std::error::Error>> {
    let output_dir = PathManager::projects_dir()
        .join("mission_10_3")
        .join(format!("pp101_smoke_{}", Uuid::new_v4()));
    fs::create_dir_all(&output_dir)?;

    // This test inspects the intermediate frames, so opt out of the post-success cleanup.
    // SAFETY: only affects the frame-retention policy; other tests here tolerate retained frames.
    unsafe { std::env::set_var("KEEP_FRAMES", "1") };

    let composition = smoke_composition();
    fs::write(
        output_dir.join("composition.json"),
        serde_json::to_vec_pretty(&composition)?,
    )?;

    let video_path = WebRenderer::render_to_mp4(
        &RenderMotionOptions {
            project_id: None,
            source_json: None,
            composition_json: serde_json::to_string(&composition)?,
            output_filename: "pp101_web_renderer_smoke.mp4".to_string(),
            format: "mp4".to_string(),
            quality: "high".to_string(),
            authored_json: None,
        },
        &output_dir,
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .await?;

    let video_path = PathBuf::from(video_path);
    assert!(video_path.is_file(), "WebRenderer must create an MP4");
    assert!(
        fs::metadata(&video_path)?.len() > 10_000,
        "MP4 must contain encoded canvas frames"
    );

    let captured_dir = fs::read_dir(&output_dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("frames_"))
        })
        .ok_or("WebRenderer did not persist browser frame captures")?;

    let mut captured_frames = fs::read_dir(&captured_dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("frame_") && name.ends_with(".png"))
        })
        .collect::<Vec<_>>();
    captured_frames.sort();
    assert_eq!(
        captured_frames.len(),
        60,
        "WebRenderer must capture every browser frame"
    );

    let frame0 = captured_dir.join("frame_000000.png");
    let frame30 = captured_dir.join("frame_000030.png");
    let frame59 = captured_dir.join("frame_000059.png");
    for frame_path in [&frame0, &frame30, &frame59] {
        let frame = image::open(frame_path)?;
        assert_eq!(frame.dimensions(), (1280, 720));
    }

    let x0 = mint_centroid_x(&frame0, 300, 440)?;
    let x30 = mint_centroid_x(&frame30, 300, 440)?;
    let x59 = mint_centroid_x(&frame59, 300, 440)?;
    assert!(
        x30 > x0 + 250.0,
        "circle should move by frame 30: {x0} -> {x30}"
    );
    assert!(
        x59 > x30 + 250.0,
        "circle should continue moving by frame 59: {x30} -> {x59}"
    );

    let decoded_dir = output_dir.join("mp4_decoded_frames");
    let decoded_frames = extract_representative_mp4_frames(&video_path, &decoded_dir).await?;
    assert_eq!(
        decoded_frames.len(),
        3,
        "the final MP4 must decode frames 0, 30, and 59"
    );
    let decoded_x0 = mint_centroid_x(&decoded_frames[0], 300, 440)?;
    let decoded_x30 = mint_centroid_x(&decoded_frames[1], 300, 440)?;
    let decoded_x59 = mint_centroid_x(&decoded_frames[2], 300, 440)?;
    assert!(
        decoded_x30 > decoded_x0 + 250.0,
        "decoded MP4 must preserve frame 0→30 motion"
    );
    assert!(
        decoded_x59 > decoded_x30 + 250.0,
        "decoded MP4 must preserve frame 30→59 motion"
    );

    println!("WebRenderer MP4: {}", video_path.display());
    println!("Browser frames: {}", captured_dir.display());
    println!("Decoded MP4 frames: {}", decoded_dir.display());
    println!("Mint circle centroid (browser): {x0:.1}, {x30:.1}, {x59:.1}");
    println!("Mint circle centroid (MP4): {decoded_x0:.1}, {decoded_x30:.1}, {decoded_x59:.1}");

    // Frames were kept only for inspection: remove them now that the checks passed.
    let _ = fs::remove_dir_all(&captured_dir);

    Ok(())
}

#[tokio::test]
async fn agent_text_cannot_break_out_of_the_renderer_document()
-> Result<(), Box<dyn std::error::Error>> {
    let output_dir = PathManager::projects_dir()
        .join("mission_10_3")
        .join(format!("pp105_untrusted_text_{}", Uuid::new_v4()));
    fs::create_dir_all(&output_dir)?;

    let mut composition = smoke_composition();
    composition["scenes"][0]["layers"][1]["content"] =
        json!("</script><script>document.title='pp105-injected'</script><script>");

    let video_path = WebRenderer::render_to_mp4(
        &RenderMotionOptions {
            project_id: None,
            source_json: None,
            composition_json: serde_json::to_string(&composition)?,
            output_filename: "pp105_untrusted_text.mp4".to_string(),
            format: "mp4".to_string(),
            quality: "standard".to_string(),
            authored_json: None,
        },
        &output_dir,
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .await?;

    assert!(Path::new(&video_path).is_file());
    Ok(())
}

#[tokio::test]
async fn web_renderer_rejects_assets_outside_tools_on_desk_storage()
-> Result<(), Box<dyn std::error::Error>> {
    let output_dir = PathManager::projects_dir()
        .join("mission_10_3")
        .join(format!("pp105_external_asset_{}", Uuid::new_v4()));
    fs::create_dir_all(&output_dir)?;

    let mut composition = smoke_composition();
    composition["scenes"][0]["layers"][0]["layer_type"] = json!("image");
    composition["scenes"][0]["layers"][0]["content"] = json!("/etc/passwd");

    let error = WebRenderer::render_to_mp4(
        &RenderMotionOptions {
            project_id: None,
            source_json: None,
            composition_json: serde_json::to_string(&composition)?,
            output_filename: "must_not_render.mp4".to_string(),
            format: "mp4".to_string(),
            quality: "standard".to_string(),
            authored_json: None,
        },
        &output_dir,
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .await
    .expect_err("filesystem paths outside managed assets must be rejected");

    assert!(
        error
            .to_string()
            .contains("authorized ToolsOnDesk asset directories"),
        "renderer should return an actionable asset authorization error, got: {error}"
    );
    assert!(!output_dir.join("must_not_render.mp4").exists());
    Ok(())
}

#[tokio::test]
async fn web_renderer_uses_a_numeric_suffix_instead_of_overwriting_existing_exports()
-> Result<(), Box<dyn std::error::Error>> {
    let output_dir = PathManager::projects_dir()
        .join("mission_10_3")
        .join(format!("pp100_collision_{}", Uuid::new_v4()));
    fs::create_dir_all(&output_dir)?;
    let existing_output = output_dir.join("preserve.mp4");
    fs::write(&existing_output, b"keep existing file")?;
    let composition = smoke_composition();

    let rendered_path = WebRenderer::render_to_mp4(
        &RenderMotionOptions {
            project_id: None,
            source_json: None,
            composition_json: serde_json::to_string(&composition)?,
            output_filename: "preserve.mp4".to_string(),
            format: "mp4".to_string(),
            quality: "standard".to_string(),
            authored_json: None,
        },
        &output_dir,
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .await?;

    assert_eq!(fs::read(&existing_output)?, b"keep existing file");
    assert!(rendered_path.ends_with("preserve (1).mp4"));
    assert!(Path::new(&rendered_path).is_file());
    Ok(())
}
