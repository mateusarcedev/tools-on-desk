use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use toolsondesk_lib::domain::RenderMotionOptions;
use toolsondesk_lib::engines::MotionStudioManager;
use toolsondesk_lib::storage::Db;

fn copy_directory(source: &Path, target: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let destination = target.join(entry.file_name());
        if file_type.is_dir() {
            copy_directory(&entry.path(), &destination)?;
        } else if file_type.is_file() {
            fs::copy(entry.path(), destination)?;
        } else {
            return Err(format!("unsupported artifact type: {}", entry.path().display()).into());
        }
    }
    Ok(())
}

fn find_run_with_output(
    renders_root: &Path,
    output: &Path,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    for entry in fs::read_dir(renders_root)? {
        let run_dir = entry?.path();
        let manifest_path = run_dir.join("render-manifest.json");
        if !manifest_path.is_file() {
            continue;
        }
        let manifest: serde_json::Value = serde_json::from_slice(&fs::read(manifest_path)?)?;
        if manifest
            .pointer("/outputs/video")
            .and_then(serde_json::Value::as_str)
            == Some(&output.to_string_lossy())
        {
            return Ok(run_dir);
        }
    }
    Err("completed MOTION run manifest was not found".into())
}

/// Executes the full Tauri-side adapter with the separately installed, managed MOTION runtime.
#[tokio::test]
#[ignore = "uses app-managed MOTION 1.1.1, Chromium, FFmpeg and writes visible homologation evidence"]
async fn renders_two_seconds_through_motion_cli_and_preserves_editable_sources()
-> Result<(), Box<dyn std::error::Error>> {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("repository root not found")?
        .to_path_buf();
    let export_dir = repo.join("exports/mission_10_3/homologation/tauri-adapter-smoke");
    fs::create_dir_all(&export_dir)?;
    let db_path = std::env::temp_dir().join(format!(
        "toolsondesk-motion-smoke-{}.sqlite",
        uuid::Uuid::new_v4()
    ));
    let db = Db::new(&db_path)?;
    let source: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/motion_adapter_smoke.json"
    ))?;
    let composition_json = serde_json::to_string(
        source
            .get("scene_graph")
            .ok_or("fixture missing scene graph")?,
    )?;
    let output_filename = format!(
        "motion-adapter-tauri-{}.mp4",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    );
    let options = RenderMotionOptions {
        project_id: Some("m103-tauri-adapter-smoke".into()),
        composition_json,
        source_json: Some(serde_json::to_string(&source)?),
        output_filename,
        format: "mp4".into(),
        quality: "high".into(),
        authored_json: None,
    };
    let progress = Arc::new(Mutex::new(Vec::new()));
    let progress_out = progress.clone();
    let output = MotionStudioManager::render_to_mp4(
        &options,
        &export_dir,
        db.clone(),
        None,
        Arc::new(AtomicBool::new(false)),
        move |value| {
            progress_out
                .lock()
                .expect("progress mutex poisoned")
                .push(value)
        },
    )
    .await?;
    let output_path = PathBuf::from(&output);
    if !output_path.is_file() || fs::metadata(&output_path)?.len() == 0 {
        return Err("Tauri MOTION adapter did not create an MP4".into());
    }
    let progress = progress.lock().map_err(|_| "progress mutex poisoned")?;
    if progress.first().copied().unwrap_or_default() <= 0.0 || progress.last().copied() != Some(1.0)
    {
        return Err("render progress did not report actual start and completion".into());
    }
    drop(progress);

    let project_root =
        toolsondesk_lib::platform::PathManager::motion_project_dir("m103-tauri-adapter-smoke");
    let run_dir = find_run_with_output(&project_root.join("renders"), &output_path)?;
    let evidence_target = export_dir.join("source-and-evidence");
    copy_directory(&run_dir, &evidence_target)?;
    for required in [
        "source.json",
        "briefing.md",
        "storyboard.md",
        "scene-graph.json",
        "composition.html",
        "render-manifest.json",
        "evidence/contact-sheet.png",
        "evidence/qa-frames.json",
        "evidence/qa-media.json",
        "evidence/ffprobe.json",
        "evidence/mp4-frame-first.png",
        "evidence/mp4-frame-middle.png",
        "evidence/mp4-frame-last.png",
    ] {
        if !evidence_target.join(required).is_file() {
            return Err(format!("expected MOTION evidence missing: {required}").into());
        }
    }
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(evidence_target.join("render-manifest.json"))?)?;
    if manifest.get("status").and_then(serde_json::Value::as_str) != Some("complete") {
        return Err("MOTION manifest does not report complete".into());
    }
    drop(db);
    let _ = fs::remove_file(db_path);
    Ok(())
}
