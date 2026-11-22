use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use toolsondesk_lib::domain::{CreativeAsset, RenderMotionOptions};
use toolsondesk_lib::engines::MotionStudioManager;
use toolsondesk_lib::platform::PathManager;
use toolsondesk_lib::storage::Db;

fn copy_directory(source: &Path, target: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let target_path = target.join(entry.file_name());
        if file_type.is_dir() {
            copy_directory(&entry.path(), &target_path)?;
        } else if file_type.is_file() {
            fs::copy(entry.path(), target_path)?;
        } else {
            return Err(format!("unsupported render artifact: {}", entry.path().display()).into());
        }
    }
    Ok(())
}

fn copy_completed_run(
    project_id: &str,
    output: &Path,
    export_dir: &Path,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let renders_dir = PathManager::motion_project_dir(project_id).join("renders");
    for entry in fs::read_dir(&renders_dir)? {
        let run_dir = entry?.path();
        let manifest_path = run_dir.join("render-manifest.json");
        if !manifest_path.is_file() {
            continue;
        }
        let manifest: serde_json::Value = serde_json::from_slice(&fs::read(&manifest_path)?)?;
        if manifest
            .pointer("/outputs/video")
            .and_then(serde_json::Value::as_str)
            == Some(output.to_string_lossy().as_ref())
        {
            let target = export_dir.join("source-and-evidence");
            copy_directory(&run_dir, &target)?;
            return Ok(target);
        }
    }
    Err(format!("MOTION render manifest missing for {}", output.display()).into())
}

fn register_asset(
    db: &Db,
    source: &Path,
    id: &str,
    name: &str,
    mime_type: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let asset_root = PathManager::assets_dir();
    fs::create_dir_all(&asset_root)?;
    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("bin");
    let managed_path = asset_root.join(format!("{id}.{extension}"));
    fs::copy(source, &managed_path)?;
    let metadata = fs::metadata(&managed_path)?;
    db.insert_creative_asset(&CreativeAsset {
        id: id.into(),
        project_id: None,
        name: name.into(),
        asset_type: "image".into(),
        file_path: managed_path.to_string_lossy().into_owned(),
        file_size_bytes: metadata.len(),
        width: None,
        height: None,
        duration_sec: None,
        mime_type: Some(mime_type.into()),
        created_at: chrono::Utc::now().to_rfc3339(),
    })?;
    Ok(())
}

async fn render_source_file(
    repo: &Path,
    source_file: &str,
    project_id: &str,
    output_filename: &str,
    output_folder: &str,
    db: Db,
) -> Result<(PathBuf, PathBuf), Box<dyn std::error::Error>> {
    let source_path = repo.join("exports/mission_10_3/sources").join(source_file);
    let source_bytes = fs::read(&source_path)?;
    let source: serde_json::Value = serde_json::from_slice(&source_bytes)?;
    let composition_json = serde_json::to_string(
        source
            .get("scene_graph")
            .ok_or("source misses scene_graph")?,
    )?;
    let options = RenderMotionOptions {
        project_id: Some(project_id.into()),
        composition_json,
        source_json: Some(String::from_utf8(source_bytes)?),
        output_filename: output_filename.into(),
        format: "mp4".into(),
        quality: "high".into(),
        authored_json: None,
    };
    let export_dir = repo
        .join("exports/mission_10_3/homologation")
        .join(output_folder);
    fs::create_dir_all(&export_dir)?;
    let output = MotionStudioManager::render_to_mp4(
        &options,
        &export_dir,
        db,
        None,
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .await?;
    let manager_output_path = PathBuf::from(output);
    if !manager_output_path.is_file() || fs::metadata(&manager_output_path)?.len() == 0 {
        return Err(format!("empty MOTION video: {}", manager_output_path.display()).into());
    }
    let evidence_dir = copy_completed_run(project_id, &manager_output_path, &export_dir)?;
    let stable_output_path = export_dir.join(output_filename);
    if manager_output_path != stable_output_path {
        fs::copy(&manager_output_path, &stable_output_path)?;
        let manifest_path = evidence_dir.join("render-manifest.json");
        let mut manifest: serde_json::Value = serde_json::from_slice(&fs::read(&manifest_path)?)?;
        if let Some(outputs) = manifest
            .get_mut("outputs")
            .and_then(serde_json::Value::as_object_mut)
        {
            outputs.insert(
                "video".into(),
                serde_json::Value::String(stable_output_path.to_string_lossy().into_owned()),
            );
        }
        fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest)?)?;
    }
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(evidence_dir.join("render-manifest.json"))?)?;
    if manifest.get("status").and_then(serde_json::Value::as_str) != Some("complete") {
        return Err(format!("MOTION render manifest incomplete: {project_id}").into());
    }
    let qa_media: serde_json::Value =
        serde_json::from_slice(&fs::read(evidence_dir.join("evidence/qa-media.json"))?)?;
    if matches!(
        qa_media.get("status").and_then(serde_json::Value::as_str),
        Some("FAIL" | "BLOCKED")
    ) {
        return Err(format!(
            "MOTION media QA failed: {}",
            qa_media.get("status").unwrap_or(&serde_json::Value::Null)
        )
        .into());
    }
    let qa_frames: serde_json::Value =
        serde_json::from_slice(&fs::read(evidence_dir.join("evidence/qa-frames.json"))?)?;
    if matches!(
        qa_frames.get("status").and_then(serde_json::Value::as_str),
        Some("FAIL" | "BLOCKED")
    ) {
        return Err(format!(
            "MOTION frame QA failed: {}",
            qa_frames.get("status").unwrap_or(&serde_json::Value::Null)
        )
        .into());
    }
    for required in [
        "briefing.md",
        "storyboard.md",
        "source.json",
        "scene-graph.json",
        "composition.html",
        "adapter-manifest.json",
        "evidence/contact-sheet.png",
        "evidence/ffprobe.json",
        "evidence/scene-context.json",
        "evidence/qa-frames.json",
        "evidence/qa-media.json",
        "evidence/mp4-frame-first.png",
        "evidence/mp4-frame-middle.png",
        "evidence/mp4-frame-last.png",
    ] {
        if !evidence_dir.join(required).is_file() {
            return Err(format!("expected MOTION evidence missing: {required}").into());
        }
    }
    Ok((stable_output_path, evidence_dir))
}

/// Creates both acceptance videos through the same MOTION 1.1.1 manager used by Tauri.
#[tokio::test]
#[ignore = "renders 2,400 real Chromium frames with the app-managed MOTION 1.1.1 runtime"]
async fn renders_big_o_and_toolsondesk_commercial_with_editable_sources()
-> Result<(), Box<dyn std::error::Error>> {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("repository root not found")?
        .to_path_buf();
    let db_file = std::env::temp_dir().join(format!(
        "toolsondesk-m103-assets-{}.sqlite",
        uuid::Uuid::new_v4()
    ));
    let db = Db::new(&db_file)?;
    let assets_dir = repo.join("exports/mission_10_3/assets");
    register_asset(
        &db,
        &assets_dir.join("logo-toolsondesk.svg"),
        "m103-toolsondesk-logo",
        "Logo ToolsOnDesk",
        "image/svg+xml",
    )?;
    register_asset(
        &db,
        &assets_dir.join("creative-studio-overview.png"),
        "m103-creative-overview",
        "Screenshot real · Creative Studio",
        "image/png",
    )?;
    register_asset(
        &db,
        &assets_dir.join("creative-studio-motion.png"),
        "m103-creative-motion",
        "Screenshot real · Motion Design",
        "image/png",
    )?;

    let (big_o, _) = render_source_file(
        &repo,
        "big-o-60s.json",
        "m103-big-o-60s",
        "big-o-visual-guide-60s.mp4",
        "big-o",
        db.clone(),
    )
    .await?;
    let (commercial, _) = render_source_file(
        &repo,
        "toolsondesk-ad-20s.json",
        "m103-toolsondesk-ad-20s",
        "toolsondesk-commercial-20s.mp4",
        "toolsondesk-commercial",
        db.clone(),
    )
    .await?;

    let big_o_probe: serde_json::Value = serde_json::from_slice(&fs::read(repo.join(
        "exports/mission_10_3/homologation/big-o/source-and-evidence/evidence/ffprobe.json",
    ))?)?;
    let commercial_probe: serde_json::Value = serde_json::from_slice(&fs::read(
        repo.join("exports/mission_10_3/homologation/toolsondesk-commercial/source-and-evidence/evidence/ffprobe.json"),
    )?)?;
    let is_expected = |probe: &serde_json::Value, width, height, frames| {
        let stream = probe
            .get("streams")
            .and_then(serde_json::Value::as_array)
            .and_then(|streams| {
                streams.iter().find(|value| {
                    value.get("codec_type").and_then(serde_json::Value::as_str) == Some("video")
                })
            });
        stream.is_some_and(|stream| {
            stream.get("width").and_then(serde_json::Value::as_u64) == Some(width)
                && stream.get("height").and_then(serde_json::Value::as_u64) == Some(height)
                && stream
                    .get("nb_frames")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|value| value.parse::<u64>().ok())
                    == Some(frames)
        })
    };
    if !is_expected(&big_o_probe, 1080, 1920, 1800)
        || !is_expected(&commercial_probe, 1920, 1080, 600)
    {
        return Err(
            "FFprobe dimensions or frame counts do not match the two approved deliverables".into(),
        );
    }
    if !big_o.is_file() || !commercial.is_file() {
        return Err("one of the required MP4s is missing".into());
    }
    drop(db);
    let _ = fs::remove_file(db_file);
    Ok(())
}

/// Final visual-review rerender after fitting the O(n²) grid to the vertical safe area.
#[tokio::test]
#[ignore = "renders 1,800 real Chromium frames after visual review of the Big O contact sheet"]
async fn rerenders_big_o_after_visual_review() -> Result<(), Box<dyn std::error::Error>> {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("repository root not found")?
        .to_path_buf();
    let db_file = std::env::temp_dir().join(format!(
        "toolsondesk-m103-big-o-final-{}.sqlite",
        uuid::Uuid::new_v4()
    ));
    let db = Db::new(&db_file)?;
    let (video, evidence) = render_source_file(
        &repo,
        "big-o-60s.json",
        "m103-big-o-60s-final",
        "big-o-visual-guide-60s-final.mp4",
        "big-o-final",
        db.clone(),
    )
    .await?;
    let probe: serde_json::Value =
        serde_json::from_slice(&fs::read(evidence.join("evidence/ffprobe.json"))?)?;
    let stream = probe
        .get("streams")
        .and_then(serde_json::Value::as_array)
        .and_then(|streams| {
            streams.iter().find(|value| {
                value.get("codec_type").and_then(serde_json::Value::as_str) == Some("video")
            })
        })
        .ok_or("final Big O MP4 has no video stream")?;
    if stream.get("width").and_then(serde_json::Value::as_u64) != Some(1080)
        || stream.get("height").and_then(serde_json::Value::as_u64) != Some(1920)
        || stream
            .get("nb_frames")
            .and_then(serde_json::Value::as_str)
            .and_then(|value| value.parse::<u64>().ok())
            != Some(1800)
    {
        return Err("final Big O MP4 does not match 1080x1920 / 1800 frames".into());
    }
    if !video.is_file() {
        return Err("final visually reviewed Big O MP4 is missing".into());
    }
    drop(db);
    let _ = fs::remove_file(db_file);
    Ok(())
}
