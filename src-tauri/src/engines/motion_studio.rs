use crate::domain::{
    CreativeAsset, MotionAgentSource, MotionComposition, MotionProjectSource, MotionSourceAsset,
    MotionStoryboardScene, RenderMotionOptions,
};
use crate::engines::{DependencyManager, ExternalToolManager};
use crate::error::{AppError, AppResult};
use crate::storage::Db;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use uuid::Uuid;

const MOTION_VERSION: &str = "1.1.1";
const ADAPTER_MODULE: &str = include_str!("../../../scripts/motion_composition_adapter.mjs");
const FRAME_CONTRACT: &str = include_str!("../../../scripts/motion_frame_contract.mjs");
const ADAPTER_CLI: &str = include_str!("../../../scripts/motion_adapter_cli.mjs");

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ExecutedCommand {
    executable: String,
    args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RenderEvidenceManifest {
    schema: String,
    status: String,
    project_id: String,
    run_id: String,
    created_at: String,
    agent: MotionAgentSource,
    package_versions: HashMap<String, String>,
    dimensions: MotionDimensions,
    commands: Vec<ExecutedCommand>,
    outputs: HashMap<String, String>,
    asset_hashes: Vec<MotionSourceAsset>,
    notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MotionDimensions {
    width: u32,
    height: u32,
    fps: u32,
    duration_sec: f32,
    frames: u32,
}

struct ProcessOutput {
    status: std::process::ExitStatus,
    stdout: Vec<String>,
    stderr: Vec<String>,
}

/// Result of [`MotionStudioManager::preview_html`]: the very HTML the exporter would render,
/// with the Core modules embedded so the app webview can show it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionPreview {
    pub html: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_sec: f32,
    /// MOTION Core component ids used by the composition.
    pub components: Vec<String>,
    /// Non-fatal adapter notes (for example a legacy component id rendered natively).
    pub diagnostics: Vec<serde_json::Value>,
}

pub struct MotionStudioManager;

impl MotionStudioManager {
    pub fn render_frames_args(
        html: &Path,
        frames_dir: &Path,
        frames: u32,
        fps: u32,
        width: u32,
        height: u32,
        seed: u64,
    ) -> Vec<OsString> {
        vec![
            "render".into(),
            "frames".into(),
            html.as_os_str().to_owned(),
            frames_dir.as_os_str().to_owned(),
            format!("--frames={frames}").into(),
            format!("--fps={fps}").into(),
            format!("--width={width}").into(),
            format!("--height={height}").into(),
            format!("--seed={seed}").into(),
        ]
    }

    pub fn render_video_args(
        frames_dir: &Path,
        output: &Path,
        fps: u32,
        crf: u8,
        audio: Option<&Path>,
    ) -> Vec<OsString> {
        let mut args = vec![
            "render".into(),
            "video".into(),
            frames_dir.as_os_str().to_owned(),
            output.as_os_str().to_owned(),
            format!("--fps={fps}").into(),
            format!("--crf={crf}").into(),
        ];
        if let Some(audio) = audio {
            args.push(format!("--audio={}", audio.to_string_lossy()).into());
        }
        args
    }

    pub fn parse_rendered_frame(line: &str) -> Option<u32> {
        let marker = "[render_frames] Frame ";
        let rest = line.trim().strip_prefix(marker)?;
        rest.split_whitespace().next()?.parse().ok()
    }

    pub fn validate_options(options: &RenderMotionOptions) -> AppResult<MotionComposition> {
        if options.format != "mp4" {
            return Err(AppError::InvalidInput(
                "O MOTION Studio 1.1.1 exporta MP4 nesta integração; selecione MP4.".into(),
            ));
        }
        if !["standard", "high", "ultra"].contains(&options.quality.as_str()) {
            return Err(AppError::InvalidInput(
                "Qualidade de renderização MOTION inválida.".into(),
            ));
        }
        let composition: MotionComposition = serde_json::from_str(&options.composition_json)
            .map_err(|error| AppError::Creative(format!("Scene Graph inválido: {error}")))?;
        if let Some(audio) = composition.audio_track.as_ref() {
            if audio.file_path.trim().is_empty()
                || !audio.volume.is_finite()
                || !(0.0..=1.0).contains(&audio.volume)
            {
                return Err(AppError::InvalidInput(
                    "Faixa de áudio MOTION inválida.".into(),
                ));
            }
            if audio.volume != 1.0 || audio.loop_audio {
                return Err(AppError::InvalidInput("MOTION CLI 1.1.1 não expõe controle de volume ou loop de áudio; use uma faixa com volume 1.0 e loop desativado.".into()));
            }
        }
        let frames = composition.duration_sec * composition.fps as f32;
        if composition.width < 320
            || composition.width > 3840
            || composition.height < 240
            || composition.height > 3840
            || !(15..=60).contains(&composition.fps)
            || !composition.duration_sec.is_finite()
            || !(0.1..=180.0).contains(&composition.duration_sec)
            || !frames.is_finite()
            || (frames - frames.round()).abs() > 0.0001
            || frames < 1.0
            || frames > 10_800.0
            || u64::from(composition.width) * u64::from(composition.height) * frames as u64
                > 5_000_000_000
        {
            return Err(AppError::InvalidInput(
                "Resolução, FPS, duração ou número de frames está fora dos limites do MOTION Studio.".into(),
            ));
        }
        let filename = options.output_filename.trim();
        if filename.is_empty()
            || filename == "."
            || filename == ".."
            || filename.contains('/')
            || filename.contains('\\')
            || Path::new(filename)
                .extension()
                .is_some_and(|extension| !extension.eq_ignore_ascii_case("mp4"))
        {
            return Err(AppError::InvalidInput(
                "Informe apenas um nome de arquivo terminado em .mp4.".into(),
            ));
        }
        Ok(composition)
    }

    pub async fn render_to_mp4<F>(
        options: &RenderMotionOptions,
        output_dir: &Path,
        db: Db,
        app: Option<AppHandle>,
        cancel: Arc<AtomicBool>,
        progress: F,
    ) -> AppResult<String>
    where
        F: Fn(f64) + Send + Sync + 'static,
    {
        let composition = Self::validate_options(options)?;
        if !DependencyManager::is_motion_studio_installed() {
            return Err(AppError::Dependency(
                "Instale e valide MOTION Studio 1.1.1 no Setup antes de renderizar.".into(),
            ));
        }
        let runtime_dir = crate::platform::PathManager::motion_runtime_dir();
        let browser_dir = crate::platform::PathManager::motion_browser_dir();
        let node = DependencyManager::motion_node_binary()?;
        let cli = runtime_dir.join("node_modules/@technomanceer/motion-cli/bin/motion.mjs");
        if !cli.is_file() {
            return Err(AppError::Dependency(
                "MOTION CLI 1.1.1 não está na instalação gerenciada.".into(),
            ));
        }
        let ffmpeg = ExternalToolManager::get_ffmpeg()?;
        let ffprobe = ExternalToolManager::get_ffprobe()?;
        let project_id = options
            .project_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .unwrap_or("local-motion-project");
        if !Self::valid_project_id(project_id) {
            return Err(AppError::InvalidInput(
                "ID do projeto MOTION inválido.".into(),
            ));
        }
        let project_dir = crate::platform::PathManager::motion_project_dir(project_id);
        let projects_root = crate::platform::PathManager::projects_dir().join("motion");
        fs::create_dir_all(&projects_root)?;
        fs::create_dir_all(&project_dir)?;
        Self::assert_managed_child(&project_dir, &projects_root)?;

        let run_id = Uuid::new_v4().to_string();
        let run_dir = project_dir.join("renders").join(&run_id);
        fs::create_dir_all(&run_dir)?;
        Self::assert_managed_child(&run_dir, &project_dir)?;
        let evidence_dir = run_dir.join("evidence");
        let assets_dir = run_dir.join("assets");
        let frames_dir = run_dir.join("frames");
        fs::create_dir_all(&evidence_dir)?;
        fs::create_dir_all(&assets_dir)?;
        fs::create_dir_all(&frames_dir)?;

        let progress = Arc::new(progress);
        let progress_cb = progress.clone();
        let mut manifest = RenderEvidenceManifest {
            schema: "toolsondesk-motion-render@1".into(),
            status: "preparing".into(),
            project_id: project_id.into(),
            run_id: run_id.clone(),
            created_at: chrono::Utc::now().to_rfc3339(),
            agent: MotionAgentSource {
                id: "toolsondesk".into(),
                name: "ToolsOnDesk".into(),
                model: None,
                skill: "explainer-motion".into(),
            },
            package_versions: [
                ("@technomanceer/motion-core".into(), MOTION_VERSION.into()),
                ("@technomanceer/motion-cli".into(), MOTION_VERSION.into()),
                ("@technomanceer/motion-studio".into(), MOTION_VERSION.into()),
                (
                    "@technomanceer/motion-studio-skills".into(),
                    MOTION_VERSION.into(),
                ),
            ]
            .into_iter()
            .collect(),
            dimensions: MotionDimensions {
                width: composition.width,
                height: composition.height,
                fps: composition.fps,
                duration_sec: composition.duration_sec,
                frames: (composition.duration_sec * composition.fps as f32).round() as u32,
            },
            commands: Vec::new(),
            outputs: HashMap::new(),
            asset_hashes: Vec::new(),
            notes: Vec::new(),
        };

        let source_result = Self::load_project_source(options, &composition, project_id, &db).await;
        let source = match source_result {
            Ok(source) => source,
            Err(error) => {
                manifest.status = "failed".into();
                manifest.notes.push(error.to_string());
                let _ = Self::write_json(&run_dir.join("render-manifest.json"), &manifest);
                return Err(error);
            }
        };
        manifest.agent = source.agent.clone();
        let source_json = Self::serialize_json(&source)?;
        let mut render_source = source.clone();
        let asset_records = db.list_creative_assets(None)?;
        let copy_result = Self::copy_approved_assets(
            &composition,
            &mut render_source,
            &asset_records,
            &assets_dir,
        )
        .await;
        if let Err(error) = copy_result {
            manifest.status = "failed".into();
            manifest.notes.push(error.to_string());
            let _ = Self::write_new_file(&run_dir.join("source.json"), &source_json);
            let _ = Self::write_json(&run_dir.join("render-manifest.json"), &manifest);
            return Err(error);
        }
        manifest.asset_hashes = render_source.assets.clone();

        let source_path = run_dir.join("source.json");
        Self::write_new_file(&source_path, &source_json)?;
        Self::write_text(
            &project_dir.join("source.json"),
            std::str::from_utf8(&source_json).map_err(|error| {
                AppError::Creative(format!("Fonte MOTION com UTF-8 inválido: {error}"))
            })?,
        )?;
        let scene_graph_path = run_dir.join("scene-graph.json");
        Self::write_new_file(&scene_graph_path, &Self::serialize_json(&composition)?)?;
        Self::write_text_new(&run_dir.join("briefing.md"), &source.briefing)?;
        Self::write_text_new(
            &run_dir.join("storyboard.md"),
            &Self::storyboard_markdown(&source.storyboard),
        )?;
        Self::write_text(&project_dir.join("briefing.md"), &source.briefing)?;
        Self::write_text(
            &project_dir.join("storyboard.md"),
            &Self::storyboard_markdown(&source.storyboard),
        )?;
        let qa_context_path = evidence_dir.join("scene-context.json");
        let qa_context = Self::qa_scene_context(&composition);
        Self::write_new_file(&qa_context_path, &Self::serialize_json(&qa_context)?)?;
        let adapter_dir = runtime_dir.join(".toolsondesk-adapter");
        Self::write_adapter_runtime(&adapter_dir)?;
        let adapter_input_path = run_dir.join("adapter-input.json");
        let asset_roots = vec![assets_dir.to_string_lossy().to_string()];
        let adapter_input = serde_json::json!({ "source": render_source.clone(), "assets": render_source.assets.clone(), "asset_roots": asset_roots });
        Self::write_new_file(&adapter_input_path, &Self::serialize_json(&adapter_input)?)?;
        let composition_html = run_dir.join("composition.html");
        let adapter_manifest = run_dir.join("adapter-manifest.json");
        let adapter_cli = adapter_dir.join("motion_adapter_cli.mjs");

        let mut commands = Vec::new();
        let mut last_diagnostics = VecDeque::new();
        (progress_cb)(0.02);
        Self::emit_progress(
            &app,
            project_id,
            &run_id,
            "source",
            2.0,
            0,
            manifest.dimensions.frames,
            "Validando briefing, storyboard, assets e Scene Graph...",
        );

        let version_args = vec![cli.as_os_str().to_owned(), "--version".into()];
        let node_version_args = vec!["-p".into(), "process.versions.node".into()];
        commands.push(Self::command_evidence(&node, &node_version_args));
        let node_version = Self::run_process(
            &node,
            &node_version_args,
            &runtime_dir,
            Some(&browser_dir),
            Some(ffmpeg.parent().unwrap_or(Path::new("/"))),
            &cancel,
            "validating-node",
            |_| {},
        )
        .await?;
        let node_version_text = node_version.stdout.join("").trim().to_string();
        let node_major = node_version_text
            .split('.')
            .next()
            .and_then(|major| major.parse::<u32>().ok())
            .unwrap_or_default();
        if node_major < 20 {
            return Err(AppError::Dependency(format!(
                "MOTION Studio 1.1.1 requer Node.js >=20; runtime atual: {node_version_text}."
            )));
        }
        commands.push(ExecutedCommand {
            executable: node.to_string_lossy().into(),
            args: version_args
                .iter()
                .map(|arg| arg.to_string_lossy().into())
                .collect(),
        });
        let version_output = Self::run_process(
            &node,
            &version_args,
            &runtime_dir,
            Some(&browser_dir),
            Some(ffmpeg.parent().unwrap_or(Path::new("/"))),
            &cancel,
            "validating",
            |_| {},
        )
        .await?;
        if !version_output
            .stdout
            .iter()
            .chain(version_output.stderr.iter())
            .any(|line| line.contains(MOTION_VERSION))
        {
            return Err(AppError::Dependency(
                "A versão executada do MOTION CLI não é 1.1.1.".into(),
            ));
        }

        let adapter_args = vec![
            adapter_cli.as_os_str().to_owned(),
            "composition".into(),
            runtime_dir.as_os_str().to_owned(),
            adapter_input_path.as_os_str().to_owned(),
            composition_html.as_os_str().to_owned(),
            adapter_manifest.as_os_str().to_owned(),
            assets_dir.as_os_str().to_owned(),
        ];
        commands.push(Self::command_evidence(&node, &adapter_args));
        Self::run_process(
            &node,
            &adapter_args,
            &runtime_dir,
            Some(&browser_dir),
            Some(ffmpeg.parent().unwrap_or(Path::new("/"))),
            &cancel,
            "source",
            |_| {},
        )
        .await?;

        if let Some(project_id) = options.project_id.as_deref() {
            if let Ok(Some(mut project)) = db.get_creative_project(project_id) {
                project.data_json = String::from_utf8_lossy(&source_json).into_owned();
                project.status = "rendering".into();
                let _ = db.update_creative_project(&project);
            }
        }
        (progress_cb)(0.08);
        manifest.commands = commands.clone();
        manifest.status = "rendering-frames".into();
        Self::write_json(&run_dir.join("render-manifest.json"), &manifest)?;
        Self::emit_progress(
            &app,
            project_id,
            &run_id,
            "frames",
            8.0,
            0,
            manifest.dimensions.frames,
            "MOTION Playwright/Chromium iniciou a captura determinística dos frames...",
        );

        let render_frame_args = Self::render_frames_args(
            &composition_html,
            &frames_dir,
            manifest.dimensions.frames,
            composition.fps,
            composition.width,
            composition.height,
            1,
        );
        let mut motion_frame_args = vec![cli.as_os_str().to_owned()];
        motion_frame_args.extend(render_frame_args.clone());
        commands.push(Self::command_evidence(&node, &motion_frame_args));
        let frame_total = manifest.dimensions.frames;
        let frame_progress = progress.clone();
        let app_progress = app.clone();
        let project_for_progress = project_id.to_string();
        let run_for_progress = run_id.clone();
        let frame_output = Self::run_process(
            &node,
            &motion_frame_args,
            &runtime_dir,
            Some(&browser_dir),
            Some(ffmpeg.parent().unwrap_or(Path::new("/"))),
            &cancel,
            "frames",
            move |line| {
                if let Some(frame) = Self::parse_rendered_frame(line) {
                    let current = frame.saturating_add(1).min(frame_total);
                    let ratio = f64::from(current) / f64::from(frame_total.max(1));
                    frame_progress(0.08 + ratio * 0.70);
                    Self::emit_progress(
                        &app_progress,
                        &project_for_progress,
                        &run_for_progress,
                        "frames",
                        8.0 + ratio * 70.0,
                        current,
                        frame_total,
                        line,
                    );
                }
            },
        )
        .await;
        match frame_output {
            Ok(output) => {
                last_diagnostics.extend(
                    output
                        .stderr
                        .into_iter()
                        .filter(|line| !line.trim().is_empty())
                        .take(20),
                );
            }
            Err(error) => {
                Self::cleanup_partial(&frames_dir, None);
                Self::mark_project_failed(&db, options.project_id.as_deref(), &source);
                manifest.status = if matches!(error, AppError::Canceled) {
                    "cancelled"
                } else {
                    "failed"
                }
                .into();
                manifest
                    .notes
                    .push(crate::utils::sanitize_error_text(&error.to_string()));
                manifest.commands = commands;
                let _ = Self::write_json(&run_dir.join("render-manifest.json"), &manifest);
                return Err(error);
            }
        }
        Self::verify_frame_set(&frames_dir, manifest.dimensions.frames)?;
        let frame_qa_path = evidence_dir.join("qa-frames.json");
        let frame_qa_args = Self::qa_frames_args(
            &cli,
            &frames_dir,
            manifest.dimensions.frames,
            composition.fps,
            &qa_context_path,
        );
        commands.push(Self::command_evidence(&node, &frame_qa_args));
        let frame_qa = Self::run_process(
            &node,
            &frame_qa_args,
            &runtime_dir,
            Some(&browser_dir),
            Some(ffmpeg.parent().unwrap_or(Path::new("/"))),
            &cancel,
            "qa-frames",
            |_| {},
        )
        .await?;
        Self::write_text_new(&frame_qa_path, &frame_qa.stdout.join("\n"))?;
        (progress_cb)(0.80);
        Self::emit_progress(
            &app,
            project_id,
            &run_id,
            "assembly",
            80.0,
            frame_total,
            frame_total,
            "MOTION confirmou a grade completa; montando MP4 H.264 com FFmpeg...",
        );

        let temporary_video = run_dir.join("render.mp4");
        let audio = Self::prepare_audio_track(&render_source, &assets_dir)?;
        let crf = match options.quality.as_str() {
            "standard" => 23,
            "high" => 18,
            "ultra" => 15,
            _ => 23,
        };
        let assembly_args = Self::render_video_args(
            &frames_dir,
            &temporary_video,
            composition.fps,
            crf,
            audio.as_deref(),
        );
        let mut motion_assembly_args = vec![cli.as_os_str().to_owned()];
        motion_assembly_args.extend(assembly_args.clone());
        commands.push(Self::command_evidence(&node, &motion_assembly_args));
        if let Err(error) = Self::run_process(
            &node,
            &motion_assembly_args,
            &runtime_dir,
            Some(&browser_dir),
            Some(ffmpeg.parent().unwrap_or(Path::new("/"))),
            &cancel,
            "assembly",
            |_| {},
        )
        .await
        {
            Self::cleanup_partial(&frames_dir, Some(&temporary_video));
            Self::mark_project_failed(&db, options.project_id.as_deref(), &source);
            manifest.status = if matches!(error, AppError::Canceled) {
                "cancelled"
            } else {
                "failed"
            }
            .into();
            manifest
                .notes
                .push(crate::utils::sanitize_error_text(&error.to_string()));
            manifest.commands = commands;
            let _ = Self::write_json(&run_dir.join("render-manifest.json"), &manifest);
            return Err(error);
        }
        if !temporary_video.is_file() || fs::metadata(&temporary_video)?.len() == 0 {
            Self::cleanup_partial(&frames_dir, Some(&temporary_video));
            return Err(AppError::Creative(
                "MOTION terminou sem produzir um MP4 válido.".into(),
            ));
        }
        (progress_cb)(0.88);
        Self::emit_progress(
            &app,
            project_id,
            &run_id,
            "qa-media",
            88.0,
            frame_total,
            frame_total,
            "FFmpeg terminou; verificando codecs, duração, dimensões e CFR com FFprobe...",
        );

        let media_qa_path = evidence_dir.join("qa-media.json");
        let media_qa_args = Self::qa_media_args(
            &cli,
            &temporary_video,
            &manifest.dimensions,
            audio.is_some(),
            &qa_context_path,
        );
        commands.push(Self::command_evidence(&node, &media_qa_args));
        let media_qa = Self::run_process(
            &node,
            &media_qa_args,
            &runtime_dir,
            Some(&browser_dir),
            Some(ffmpeg.parent().unwrap_or(Path::new("/"))),
            &cancel,
            "qa-media",
            |_| {},
        )
        .await?;
        Self::write_text_new(&media_qa_path, &media_qa.stdout.join("\n"))?;
        let ffprobe_output_path = evidence_dir.join("ffprobe.json");
        let ffprobe_args = Self::ffprobe_args(&temporary_video);
        let ffprobe_result = Self::run_process(
            &ffprobe,
            &ffprobe_args,
            &run_dir,
            None,
            None,
            &cancel,
            "ffprobe",
            |_| {},
        )
        .await?;
        let ffprobe_json = ffprobe_result.stdout.join("\n");
        let ffprobe_data: serde_json::Value =
            serde_json::from_str(&ffprobe_json).map_err(|error| {
                AppError::Creative(format!("FFprobe retornou JSON inválido: {error}"))
            })?;
        Self::verify_media_metadata(&ffprobe_data, &manifest.dimensions)?;
        Self::write_text_new(&ffprobe_output_path, &ffprobe_json)?;
        commands.push(Self::command_evidence(&ffprobe, &ffprobe_args));

        let contact_sheet = evidence_dir.join("contact-sheet.png");
        let contact_sheet_frames = evidence_dir.join("contact-sheet-frames");
        Self::write_contact_sheet_samples(&frames_dir, &contact_sheet_frames, frame_total)?;
        let contact_sheet_args = vec![
            adapter_cli.as_os_str().to_owned(),
            "contact-sheet".into(),
            runtime_dir.as_os_str().to_owned(),
            contact_sheet_frames.as_os_str().to_owned(),
            contact_sheet.as_os_str().to_owned(),
        ];
        commands.push(Self::command_evidence(&node, &contact_sheet_args));
        Self::run_process(
            &node,
            &contact_sheet_args,
            &runtime_dir,
            Some(&browser_dir),
            Some(ffmpeg.parent().unwrap_or(Path::new("/"))),
            &cancel,
            "contact-sheet",
            |_| {},
        )
        .await?;

        let sample_frames = [0_u32, frame_total / 2, frame_total.saturating_sub(1)];
        for (index, frame) in sample_frames.iter().enumerate() {
            let source_frame = frames_dir.join(format!("{frame:04}.png"));
            let target_frame = evidence_dir.join(format!(
                "motion-frame-{}.png",
                ["first", "middle", "last"][index]
            ));
            fs::copy(&source_frame, &target_frame)?;
            let seconds = *frame as f64 / composition.fps as f64;
            let decoded = evidence_dir.join(format!(
                "mp4-frame-{}.png",
                ["first", "middle", "last"][index]
            ));
            let decode_args = Self::decode_still_args(&temporary_video, &decoded, seconds);
            commands.push(Self::command_evidence(&ffmpeg, &decode_args));
            Self::run_process(
                &ffmpeg,
                &decode_args,
                &run_dir,
                None,
                None,
                &cancel,
                "decode-still",
                |_| {},
            )
            .await?;
        }

        let export_dir = output_dir;
        fs::create_dir_all(export_dir)?;
        let normalized_filename = if Path::new(&options.output_filename).extension().is_some() {
            options.output_filename.clone()
        } else {
            format!("{}.mp4", options.output_filename)
        };
        let export_path = Self::reserve_unique_output_path(export_dir, &normalized_filename)?;
        if let Err(error) = fs::copy(&temporary_video, &export_path) {
            let _ = fs::remove_file(&export_path);
            Self::cleanup_partial(&frames_dir, Some(&temporary_video));
            return Err(AppError::Io(error));
        }
        Self::write_text(
            &project_dir.join("scene-graph.json"),
            &serde_json::to_string_pretty(&composition).map_err(|error| {
                AppError::Creative(format!("Falha ao serializar Scene Graph: {error}"))
            })?,
        )?;
        fs::copy(&temporary_video, run_dir.join("video.mp4"))?;
        let frame_hashes = sample_frames
            .iter()
            .map(|frame| Self::sha256_file(&frames_dir.join(format!("{frame:04}.png"))))
            .collect::<AppResult<Vec<_>>>()?;
        manifest.status = "complete".into();
        manifest.commands = commands;
        manifest
            .outputs
            .insert("video".into(), export_path.to_string_lossy().into_owned());
        manifest
            .outputs
            .insert("source".into(), source_path.to_string_lossy().into_owned());
        manifest.outputs.insert(
            "briefing".into(),
            run_dir.join("briefing.md").to_string_lossy().into_owned(),
        );
        manifest.outputs.insert(
            "storyboard".into(),
            run_dir.join("storyboard.md").to_string_lossy().into_owned(),
        );
        manifest.outputs.insert(
            "scene_graph".into(),
            scene_graph_path.to_string_lossy().into_owned(),
        );
        manifest.outputs.insert(
            "composition_html".into(),
            composition_html.to_string_lossy().into_owned(),
        );
        manifest.outputs.insert(
            "adapter_manifest".into(),
            adapter_manifest.to_string_lossy().into_owned(),
        );
        manifest.outputs.insert(
            "contact_sheet".into(),
            contact_sheet.to_string_lossy().into_owned(),
        );
        manifest.outputs.insert(
            "ffprobe".into(),
            ffprobe_output_path.to_string_lossy().into_owned(),
        );
        manifest.outputs.insert(
            "scene_context".into(),
            qa_context_path.to_string_lossy().into_owned(),
        );
        manifest.outputs.insert(
            "representative_frame_sha256".into(),
            serde_json::to_string(&frame_hashes).map_err(|error| {
                AppError::Creative(format!("Falha ao serializar hashes: {error}"))
            })?,
        );
        manifest.outputs.insert(
            "media_qa".into(),
            media_qa_path.to_string_lossy().into_owned(),
        );
        if !last_diagnostics.is_empty() {
            manifest.notes.push(format!(
                "Render frames: {}",
                crate::utils::sanitize_error_text(
                    &last_diagnostics
                        .iter()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" | ")
                )
            ));
        }
        Self::write_json(&run_dir.join("render-manifest.json"), &manifest)?;
        Self::write_json(&project_dir.join("render-manifest.json"), &manifest)?;

        if let Some(project_id) = options.project_id.as_deref() {
            if let Ok(Some(mut project)) = db.get_creative_project(project_id) {
                project.data_json = String::from_utf8_lossy(&source_json).into_owned();
                project.output_path = Some(export_path.to_string_lossy().into_owned());
                project.status = "completed".into();
                let _ = db.update_creative_project(&project);
            }
        }
        // Render validated and manifest written: frames are regenerable; KEEP_FRAMES=1 preserves them.
        crate::engines::renderer::cleanup_frames_if_output_valid(&frames_dir, &export_path);
        (progress_cb)(1.0);
        Self::emit_progress(
            &app,
            project_id,
            &run_id,
            "completed",
            100.0,
            frame_total,
            frame_total,
            "MP4, fontes editáveis e evidências MOTION foram salvos.",
        );
        if let Some(app) = app.as_ref() {
            let _ = app.emit(
                "motion-render-completed",
                serde_json::json!({
                    "project_id": project_id,
                    "run_id": run_id,
                    "output_path": export_path.to_string_lossy(),
                }),
            );
        }
        Ok(export_path.to_string_lossy().into_owned())
    }

    async fn load_project_source(
        options: &RenderMotionOptions,
        composition: &MotionComposition,
        project_id: &str,
        db: &Db,
    ) -> AppResult<MotionProjectSource> {
        if let Some(source_json) = options
            .source_json
            .as_deref()
            .filter(|source| !source.trim().is_empty())
        {
            let source: MotionProjectSource =
                serde_json::from_str(source_json).map_err(|error| {
                    AppError::InvalidInput(format!(
                        "Fonte editável do projeto MOTION inválida: {error}"
                    ))
                })?;
            Self::validate_source_composition(&source, composition)?;
            return Ok(source);
        }
        if let Ok(Some(project)) = db.get_creative_project(project_id) {
            if let Ok(source) = serde_json::from_str::<MotionProjectSource>(&project.data_json) {
                Self::validate_source_composition(&source, composition)?;
                return Ok(source);
            }
            return Ok(MotionProjectSource {
                schema_version: 1,
                briefing: project.prompt.unwrap_or_else(|| project.title.clone()),
                storyboard: Vec::new(),
                scene_graph: composition.clone(),
                assets: Vec::new(),
                agent: MotionAgentSource {
                    id: "toolsondesk".into(),
                    name: "ToolsOnDesk".into(),
                    model: None,
                    skill: "explainer-motion".into(),
                },
            });
        }
        Ok(MotionProjectSource {
            schema_version: 1,
            briefing: composition.title.clone(),
            storyboard: Vec::new(),
            scene_graph: composition.clone(),
            assets: Vec::new(),
            agent: MotionAgentSource {
                id: "toolsondesk".into(),
                name: "ToolsOnDesk".into(),
                model: None,
                skill: "explainer-motion".into(),
            },
        })
    }

    fn validate_source_composition(
        source: &MotionProjectSource,
        composition: &MotionComposition,
    ) -> AppResult<()> {
        if source.schema_version != 1 {
            return Err(AppError::InvalidInput(format!(
                "Versão de fonte MOTION não suportada: {}.",
                source.schema_version
            )));
        }
        let expected = serde_json::to_value(composition)
            .map_err(|error| AppError::Creative(format!("Falha ao validar composição: {error}")))?;
        let source_graph = serde_json::to_value(&source.scene_graph).map_err(|error| {
            AppError::Creative(format!("Falha ao validar Scene Graph: {error}"))
        })?;
        if expected != source_graph {
            return Err(AppError::InvalidInput("composition_json e source_json divergem; regenere a prévia a partir da mesma fonte editável.".into()));
        }
        if source.agent.skill != "explainer-motion" {
            return Err(AppError::InvalidInput(
                "A fonte do projeto precisa identificar a Skill oficial explainer-motion.".into(),
            ));
        }
        Ok(())
    }

    async fn copy_approved_assets(
        composition: &MotionComposition,
        source: &mut MotionProjectSource,
        registered: &[CreativeAsset],
        target_dir: &Path,
    ) -> AppResult<()> {
        let mut requested_ids = source
            .assets
            .iter()
            .map(|asset| asset.id.clone())
            .collect::<HashSet<_>>();
        let mut requested_paths = HashSet::new();
        for layer in composition.scenes.iter().flat_map(|scene| &scene.layers) {
            if let Some(asset_id) = &layer.asset_id {
                requested_ids.insert(asset_id.clone());
            }
            if layer.asset_id.is_none()
                && matches!(layer.layer_type.as_str(), "image" | "screenshot")
                && !layer.content.is_empty()
            {
                requested_paths.insert(PathBuf::from(&layer.content));
            }
        }
        if let Some(audio) = composition.audio_track.as_ref() {
            requested_paths.insert(PathBuf::from(&audio.file_path));
        }
        let allowed_roots = [
            crate::platform::PathManager::assets_dir(),
            crate::platform::PathManager::app_root_dir()
                .join("creative_assets")
                .join("images"),
        ]
        .into_iter()
        .filter_map(|root| fs::canonicalize(root).ok())
        .collect::<Vec<_>>();
        let mut candidates = registered
            .iter()
            .filter(|asset| {
                requested_ids.contains(&asset.id)
                    || requested_paths.contains(Path::new(&asset.file_path))
            })
            .cloned()
            .collect::<Vec<_>>();
        let found = candidates
            .iter()
            .map(|asset| asset.id.clone())
            .collect::<HashSet<_>>();
        if requested_ids.difference(&found).next().is_some() {
            let missing = requested_ids
                .difference(&found)
                .cloned()
                .collect::<Vec<_>>();
            return Err(AppError::Creative(format!(
                "Assets do Scene Graph não estão cadastrados no armazenamento do ToolsOnDesk: {}",
                missing.join(", ")
            )));
        }
        for requested_path in requested_paths {
            if !candidates
                .iter()
                .any(|asset| Path::new(&asset.file_path) == requested_path)
            {
                return Err(AppError::Creative(format!(
                    "O caminho do asset não está registrado: {}",
                    requested_path.display()
                )));
            }
        }
        candidates.sort_by(|left, right| left.id.cmp(&right.id));
        candidates.dedup_by(|left, right| left.id == right.id);
        let mut mapped = HashMap::new();
        for asset in candidates {
            let original = PathBuf::from(&asset.file_path);
            let canonical = fs::canonicalize(&original).map_err(|error| {
                AppError::InvalidInput(format!("Asset {} não encontrado: {error}", asset.id))
            })?;
            if original != canonical
                || !allowed_roots.iter().any(|root| canonical.starts_with(root))
            {
                return Err(AppError::InvalidInput(format!(
                    "Asset {} não reside em uma pasta gerenciada do ToolsOnDesk.",
                    asset.id
                )));
            }
            let extension = canonical
                .extension()
                .and_then(|value| value.to_str())
                .filter(|value| {
                    value.len() <= 10
                        && value
                            .chars()
                            .all(|character| character.is_ascii_alphanumeric())
                })
                .unwrap_or("bin");
            let target =
                target_dir.join(format!("{}.{}", asset.id, extension.to_ascii_lowercase()));
            let bytes = fs::read(&canonical)?;
            let hash = format!("{:x}", Sha256::digest(&bytes));
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)?;
            file.write_all(&bytes)?;
            if let Some(audio) = source.scene_graph.audio_track.as_mut() {
                if Path::new(&audio.file_path) == original {
                    audio.file_path = target.to_string_lossy().into_owned();
                }
            }
            mapped.insert(
                asset.id.clone(),
                MotionSourceAsset {
                    id: asset.id,
                    name: asset.name,
                    file_path: target.to_string_lossy().into_owned(),
                    mime_type: asset
                        .mime_type
                        .unwrap_or_else(|| "application/octet-stream".into()),
                    sha256: hash,
                },
            );
        }
        source.assets = mapped.into_values().collect();
        source.assets.sort_by(|left, right| left.id.cmp(&right.id));
        Ok(())
    }

    fn prepare_audio_track(
        source: &MotionProjectSource,
        assets_dir: &Path,
    ) -> AppResult<Option<PathBuf>> {
        let Some(audio) = source.scene_graph.audio_track.as_ref() else {
            return Ok(None);
        };
        let audio_path = PathBuf::from(&audio.file_path);
        let managed_assets = fs::canonicalize(assets_dir)?;
        let canonical_audio = fs::canonicalize(&audio_path)?;
        if !canonical_audio.starts_with(&managed_assets) || !canonical_audio.is_file() {
            return Err(AppError::InvalidInput(
                "A faixa de áudio não foi copiada para os assets locais deste render.".into(),
            ));
        }
        Ok(Some(canonical_audio))
    }

    fn storyboard_markdown(scenes: &[MotionStoryboardScene]) -> String {
        let mut out = String::from("# Storyboard\n\n");
        for scene in scenes {
            out.push_str(&format!(
                "## {} · {:.2}s–{:.2}s\n\n{}\n\n",
                scene.title,
                scene.start_time,
                scene.start_time + scene.duration_sec,
                scene.visual_description
            ));
            if let Some(narration) = &scene.narration {
                out.push_str(&format!("Narração: {narration}\n\n"));
            }
        }
        out
    }

    /// Builds the preview page for a composition with the same adapter, Core runtime and approved
    /// assets as [`Self::render_to_mp4`], without rendering anything. The error text starts with the
    /// adapter's structured code in brackets, e.g. `[UNSUPPORTED_COMPONENT] ...`.
    pub async fn preview_html(options: &RenderMotionOptions, db: &Db) -> AppResult<MotionPreview> {
        let composition = Self::validate_options(options)?;
        if !DependencyManager::is_motion_studio_installed() {
            return Err(AppError::Dependency(
                "[MOTION_RUNTIME_UNAVAILABLE] O Motion Studio ainda não foi preparado. Abra o Setup e use \"Preparar Motion Studio\".".into(),
            ));
        }
        let runtime_dir = crate::platform::PathManager::motion_runtime_dir();
        let node = DependencyManager::motion_node_binary()?;
        let project_id = options
            .project_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .unwrap_or("local-motion-project");
        if !Self::valid_project_id(project_id) {
            return Err(AppError::InvalidInput(
                "ID do projeto MOTION inválido.".into(),
            ));
        }
        let preview_root = crate::platform::PathManager::cache_dir().join("motion-preview");
        fs::create_dir_all(&preview_root)?;
        let work_dir = preview_root.join(Uuid::new_v4().to_string());
        let assets_dir = work_dir.join("assets");
        fs::create_dir_all(&assets_dir)?;
        let result = async {
            let source = Self::load_project_source(options, &composition, project_id, db).await?;
            let mut render_source = source.clone();
            let registered = db.list_creative_assets(None)?;
            Self::copy_approved_assets(&composition, &mut render_source, &registered, &assets_dir)
                .await?;
            let adapter_dir = runtime_dir.join(".toolsondesk-adapter");
            Self::write_adapter_runtime(&adapter_dir)?;
            let input_path = work_dir.join("adapter-input.json");
            let output_path = work_dir.join("preview.html");
            let adapter_input = serde_json::json!({
                "source": render_source.clone(),
                "assets": render_source.assets.clone(),
                "asset_roots": [assets_dir.to_string_lossy()],
            });
            Self::write_new_file(&input_path, &Self::serialize_json(&adapter_input)?)?;
            let args = vec![
                adapter_dir.join("motion_adapter_cli.mjs").into_os_string(),
                "preview".into(),
                runtime_dir.as_os_str().to_owned(),
                input_path.as_os_str().to_owned(),
                output_path.as_os_str().to_owned(),
            ];
            let cancel = Arc::new(AtomicBool::new(false));
            let output = Self::run_process(
                &node,
                &args,
                &runtime_dir,
                None,
                None,
                &cancel,
                "preview",
                |_| {},
            )
            .await?;
            let report: serde_json::Value = output
                .stdout
                .iter()
                .rev()
                .find_map(|line| serde_json::from_str(line.trim()).ok())
                .ok_or_else(|| {
                    AppError::Creative(
                        "[PREVIEW_ERROR] O gerador de prévia não retornou um resultado.".into(),
                    )
                })?;
            if report["status"] != "PASS" {
                let code = report["code"].as_str().unwrap_or("PREVIEW_ERROR");
                let message = report["message"].as_str().unwrap_or("Falha desconhecida.");
                return Err(AppError::Creative(format!("[{code}] {message}")));
            }
            let html = fs::read_to_string(&output_path)?;
            Ok(MotionPreview {
                html,
                width: composition.width,
                height: composition.height,
                fps: composition.fps,
                duration_sec: composition.duration_sec,
                components: report["components"]
                    .as_array()
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default(),
                diagnostics: report["diagnostics"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default(),
            })
        }
        .await;
        let _ = fs::remove_dir_all(&work_dir);
        result
    }

    fn write_adapter_runtime(adapter_dir: &Path) -> AppResult<()> {
        if let Ok(metadata) = fs::symlink_metadata(adapter_dir) {
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(AppError::Dependency(
                    "Diretório gerenciado do adaptador MOTION inválido.".into(),
                ));
            }
        }
        fs::create_dir_all(adapter_dir)?;
        fs::write(
            adapter_dir.join("motion_composition_adapter.mjs"),
            ADAPTER_MODULE,
        )?;
        fs::write(
            adapter_dir.join("motion_frame_contract.mjs"),
            FRAME_CONTRACT,
        )?;
        fs::write(adapter_dir.join("motion_adapter_cli.mjs"), ADAPTER_CLI)?;
        Ok(())
    }

    async fn run_process<F>(
        executable: &Path,
        args: &[OsString],
        working_dir: &Path,
        browser_dir: Option<&Path>,
        ffmpeg_dir: Option<&Path>,
        cancel: &Arc<AtomicBool>,
        phase: &str,
        mut on_line: F,
    ) -> AppResult<ProcessOutput>
    where
        F: FnMut(&str) + Send + 'static,
    {
        if cancel.load(Ordering::SeqCst) {
            return Err(AppError::Canceled);
        }
        let mut command = Command::new(executable);
        command
            .args(args)
            .current_dir(working_dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        if let Some(browser_dir) = browser_dir {
            command.env("PLAYWRIGHT_BROWSERS_PATH", browser_dir);
            command.env("MOTION_DISABLE_SYSTEM_BROWSERS", "1");
        }
        // Child tools of MOTION may spawn `node`/`ffmpeg` by name: expose the app-managed ones first,
        // even when the machine has no Node.js (or no PATH at all).
        let mut extra_dirs: Vec<PathBuf> = Vec::new();
        if let Some(node_dir) = executable.parent().filter(|_| {
            executable
                .file_stem()
                .is_some_and(|stem| stem.eq_ignore_ascii_case("node"))
        }) {
            extra_dirs.push(node_dir.to_path_buf());
        }
        if let Some(ffmpeg_dir) = ffmpeg_dir {
            extra_dirs.push(ffmpeg_dir.to_path_buf());
        }
        if !extra_dirs.is_empty() {
            crate::engines::motion_node::prepend_to_path(&mut command, &extra_dirs);
        }
        crate::platform::ProcessManager::configure_command(&mut command);
        let mut child = command.spawn().map_err(|error| {
            AppError::Creative(format!("Falha ao iniciar MOTION ({phase}): {error}"))
        })?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::Internal("stdout do processo MOTION indisponível".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| AppError::Internal("stderr do processo MOTION indisponível".into()))?;
        let (tx, mut rx) = mpsc::unbounded_channel::<(bool, String)>();
        let stdout_tx = tx.clone();
        let stdout_task = tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if stdout_tx.send((true, line)).is_err() {
                    break;
                }
            }
        });
        let stderr_tx = tx.clone();
        let stderr_task = tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if stderr_tx.send((false, line)).is_err() {
                    break;
                }
            }
        });
        drop(tx);
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut child_status = None;
        let mut output_closed = false;
        loop {
            if cancel.load(Ordering::SeqCst) {
                let _ = crate::platform::ProcessManager::terminate_process_tree(&mut child).await;
                stdout_task.abort();
                stderr_task.abort();
                return Err(AppError::Canceled);
            }
            if child_status.is_some() && output_closed {
                break;
            }
            tokio::select! {
                line = rx.recv(), if !output_closed => match line {
                    Some((is_stdout, line)) => {
                        on_line(&line);
                        if is_stdout { out.push(line); } else { err.push(line); }
                    }
                    None => output_closed = true,
                },
                status = child.wait(), if child_status.is_none() => {
                    child_status = Some(status.map_err(|error| AppError::Creative(format!("Falha ao aguardar MOTION ({phase}): {error}")))?);
                },
                _ = tokio::time::sleep(std::time::Duration::from_millis(100)) => {},
            }
        }
        let _ = stdout_task.await;
        let _ = stderr_task.await;
        let status = child_status.ok_or_else(|| {
            AppError::Internal(format!("Processo MOTION {phase} terminou sem status."))
        })?;
        if !status.success() {
            let details = err
                .iter()
                .rev()
                .take(12)
                .cloned()
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n");
            return Err(AppError::Creative(format!(
                "MOTION falhou na etapa {phase} ({status}): {}",
                crate::utils::sanitize_error_text(&details)
            )));
        }
        Ok(ProcessOutput {
            status,
            stdout: out,
            stderr: err,
        })
    }

    fn verify_frame_set(frames_dir: &Path, expected: u32) -> AppResult<()> {
        let actual = fs::read_dir(frames_dir)?
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
            })
            .count() as u32;
        if actual != expected {
            return Err(AppError::Creative(format!(
                "MOTION produziu {actual} frames; esperados {expected}."
            )));
        }
        for frame in [0, expected / 2, expected.saturating_sub(1)] {
            if !frames_dir.join(format!("{frame:04}.png")).is_file() {
                return Err(AppError::Creative(format!(
                    "Frame MOTION {frame} não existe."
                )));
            }
        }
        Ok(())
    }

    fn write_contact_sheet_samples(
        frames_dir: &Path,
        samples_dir: &Path,
        total_frames: u32,
    ) -> AppResult<()> {
        fs::create_dir_all(samples_dir)?;
        for (sample_index, frame_index) in Self::contact_sheet_sample_indices(total_frames)
            .into_iter()
            .enumerate()
        {
            let source = frames_dir.join(format!("{frame_index:04}.png"));
            let target = samples_dir.join(format!("{sample_index:04}.png"));
            fs::copy(source, target)?;
        }
        Ok(())
    }

    fn contact_sheet_sample_indices(total_frames: u32) -> Vec<u32> {
        const MAX_SAMPLES: u32 = 48;
        if total_frames <= MAX_SAMPLES {
            return (0..total_frames).collect();
        }
        let intervals = u64::from(MAX_SAMPLES - 1);
        let last_frame = u64::from(total_frames - 1);
        (0..MAX_SAMPLES)
            .map(|sample| ((u64::from(sample) * last_frame + intervals / 2) / intervals) as u32)
            .collect()
    }

    fn verify_media_metadata(
        probe: &serde_json::Value,
        expected: &MotionDimensions,
    ) -> AppResult<()> {
        let video = probe
            .get("streams")
            .and_then(serde_json::Value::as_array)
            .and_then(|streams| {
                streams.iter().find(|stream| {
                    stream.get("codec_type").and_then(serde_json::Value::as_str) == Some("video")
                })
            })
            .ok_or_else(|| {
                AppError::Creative("FFprobe não encontrou uma stream de vídeo.".into())
            })?;
        let width = video
            .get("width")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or_default() as u32;
        let height = video
            .get("height")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or_default() as u32;
        let codec = video
            .get("codec_name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let fps = video
            .get("avg_frame_rate")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let rate = fps
            .split_once('/')
            .and_then(|(numerator, denominator)| {
                numerator
                    .parse::<f64>()
                    .ok()
                    .zip(denominator.parse::<f64>().ok())
            })
            .map(|(num, den)| if den > 0.0 { num / den } else { 0.0 })
            .unwrap_or_default();
        let duration = video
            .get("duration")
            .and_then(serde_json::Value::as_str)
            .and_then(|value| value.parse::<f64>().ok())
            .or_else(|| {
                probe
                    .get("format")
                    .and_then(|format| format.get("duration"))
                    .and_then(serde_json::Value::as_str)
                    .and_then(|value| value.parse::<f64>().ok())
            })
            .unwrap_or_default();
        let frame_count = video
            .get("nb_frames")
            .and_then(serde_json::Value::as_str)
            .and_then(|value| value.parse::<u32>().ok());
        let duration_tolerance = (1.0 / f64::from(expected.fps)).max(0.02);
        if width != expected.width
            || height != expected.height
            || codec != "h264"
            || (rate - expected.fps as f64).abs() > 0.001
            || (duration - f64::from(expected.duration_sec)).abs() > duration_tolerance
            || frame_count.is_some_and(|frames| frames.abs_diff(expected.frames) > 1)
        {
            return Err(AppError::Creative(format!(
                "FFprobe encontrou {codec} {width}x{height} a {fps}, {duration:.3}s e {} frames; esperado H.264 {}x{} a {} fps, {:.3}s e {} frames.",
                frame_count
                    .map(|frames| frames.to_string())
                    .unwrap_or_else(|| "contagem ausente".into()),
                expected.width,
                expected.height,
                expected.fps,
                expected.duration_sec,
                expected.frames
            )));
        }
        Ok(())
    }

    fn qa_frames_args(
        cli: &Path,
        frames_dir: &Path,
        expected: u32,
        fps: u32,
        context: &Path,
    ) -> Vec<OsString> {
        vec![
            cli.as_os_str().to_owned(),
            "qa".into(),
            "frames".into(),
            frames_dir.as_os_str().to_owned(),
            format!("--expected={expected}").into(),
            format!("--fps={fps}").into(),
            "--json".into(),
            format!("--context={}", context.to_string_lossy()).into(),
        ]
    }

    fn qa_media_args(
        cli: &Path,
        video: &Path,
        expected: &MotionDimensions,
        audio: bool,
        context: &Path,
    ) -> Vec<OsString> {
        let mut args = vec![
            cli.as_os_str().to_owned(),
            "qa".into(),
            "media".into(),
            video.as_os_str().to_owned(),
            format!("--width={}", expected.width).into(),
            format!("--height={}", expected.height).into(),
            format!("--fps={}", expected.fps).into(),
            format!("--duration={}", expected.duration_sec).into(),
            "--codec=h264".into(),
            "--json".into(),
            format!("--context={}", context.to_string_lossy()).into(),
        ];
        if audio {
            args.push("--audio".into());
        }
        args
    }

    fn qa_scene_context(composition: &MotionComposition) -> serde_json::Value {
        serde_json::json!({
            "fps": composition.fps,
            "scenes": composition.scenes.iter().map(|scene| serde_json::json!({
                "id": scene.id,
                "title": scene.title,
                "startSec": scene.start_time,
                "endSec": scene.start_time + scene.duration_sec,
                "intent": "dark-background",
                "visualDescription": scene.title,
            })).collect::<Vec<_>>(),
        })
    }

    fn ffprobe_args(video: &Path) -> Vec<OsString> {
        vec![
            "-v".into(),
            "error".into(),
            "-show_streams".into(),
            "-show_format".into(),
            "-of".into(),
            "json".into(),
            video.as_os_str().to_owned(),
        ]
    }

    fn decode_still_args(video: &Path, output: &Path, seconds: f64) -> Vec<OsString> {
        vec![
            "-y".into(),
            "-ss".into(),
            format!("{seconds:.6}").into(),
            "-i".into(),
            video.as_os_str().to_owned(),
            "-frames:v".into(),
            "1".into(),
            output.as_os_str().to_owned(),
        ]
    }

    fn command_evidence(executable: &Path, args: &[OsString]) -> ExecutedCommand {
        ExecutedCommand {
            executable: executable.to_string_lossy().into_owned(),
            args: args
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect(),
        }
    }

    fn sha256_file(path: &Path) -> AppResult<String> {
        let bytes = fs::read(path)?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }

    fn valid_project_id(id: &str) -> bool {
        !id.is_empty()
            && id.len() <= 100
            && id.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '-' | '_')
            })
    }

    fn assert_managed_child(child: &Path, root: &Path) -> AppResult<()> {
        let root = fs::canonicalize(root)?;
        let child = fs::canonicalize(child)?;
        if !child.starts_with(root) {
            return Err(AppError::InvalidInput(
                "Caminho do projeto MOTION saiu do diretório gerenciado.".into(),
            ));
        }
        Ok(())
    }

    fn write_json<T: Serialize>(path: &Path, value: &T) -> AppResult<()> {
        fs::write(path, Self::serialize_json(value)?)?;
        Ok(())
    }

    fn serialize_json<T: Serialize>(value: &T) -> AppResult<Vec<u8>> {
        serde_json::to_vec_pretty(value).map_err(|error| {
            AppError::Creative(format!("Falha ao serializar fonte MOTION: {error}"))
        })
    }

    fn write_new_file(path: &Path, contents: &[u8]) -> AppResult<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        file.write_all(contents)?;
        Ok(())
    }

    fn write_text_new(path: &Path, contents: &str) -> AppResult<()> {
        Self::write_new_file(path, contents.as_bytes())
    }

    fn write_text(path: &Path, contents: &str) -> AppResult<()> {
        fs::write(path, contents)?;
        Ok(())
    }

    /// Failure path: frames are preserved for investigation; only the partial video is removed.
    fn cleanup_partial(_frames_dir: &Path, video: Option<&Path>) {
        if let Some(video) = video {
            let _ = fs::remove_file(video);
        }
    }

    fn reserve_unique_output_path(output_dir: &Path, filename: &str) -> AppResult<PathBuf> {
        let requested = Path::new(filename);
        let stem = requested
            .file_stem()
            .and_then(|value| value.to_str())
            .ok_or_else(|| AppError::InvalidInput("Nome de exportação inválido.".into()))?;
        let extension = requested
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("mp4");
        for suffix in 0..10_000_u32 {
            let name = if suffix == 0 {
                format!("{stem}.{extension}")
            } else {
                format!("{stem} ({suffix}).{extension}")
            };
            let target = output_dir.join(name);
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
            {
                Ok(file) => {
                    drop(file);
                    return Ok(target);
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(AppError::Io(error)),
            }
        }
        Err(AppError::Creative(
            "Não foi possível reservar um nome de exportação exclusivo.".into(),
        ))
    }

    fn mark_project_failed(db: &Db, project_id: Option<&str>, _source: &MotionProjectSource) {
        if let Some(id) = project_id {
            if let Ok(Some(mut project)) = db.get_creative_project(id) {
                project.status = "failed".into();
                let _ = db.update_creative_project(&project);
            }
        }
    }

    fn emit_progress(
        app: &Option<AppHandle>,
        project_id: &str,
        run_id: &str,
        phase: &str,
        percentage: f64,
        frame: u32,
        total_frames: u32,
        message: &str,
    ) {
        if let Some(app) = app {
            let _ = app.emit("motion-render-progress", serde_json::json!({
                "project_id": project_id, "run_id": run_id, "phase": phase,
                "percentage": percentage.clamp(0.0, 100.0), "frame": frame,
                "total_frames": total_frames, "message": crate::utils::sanitize_error_text(message),
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_frame_command_calls_managed_motions_public_cli_without_shell() {
        let args = MotionStudioManager::render_frames_args(
            Path::new("composition.html"),
            Path::new("frames"),
            60,
            30,
            640,
            360,
            73,
        );
        assert_eq!(
            args.iter()
                .map(|value| value.to_string_lossy().to_string())
                .collect::<Vec<_>>(),
            vec![
                "render",
                "frames",
                "composition.html",
                "frames",
                "--frames=60",
                "--fps=30",
                "--width=640",
                "--height=360",
                "--seed=73",
            ]
        );
        assert!(
            !args
                .iter()
                .any(|value| value.to_string_lossy().contains("&&")
                    || value.to_string_lossy().contains(";"))
        );
    }

    #[test]
    fn frame_progress_parser_reads_real_cli_frames_and_ignores_other_output() {
        assert_eq!(
            MotionStudioManager::parse_rendered_frame("[render_frames] Frame 60 (20.1 fps)\r"),
            Some(60)
        );
        assert_eq!(
            MotionStudioManager::parse_rendered_frame("noise Frame 60"),
            None
        );
    }

    #[test]
    fn contact_sheet_sampling_is_bounded_and_spans_the_full_render() {
        let indices = MotionStudioManager::contact_sheet_sample_indices(1800);
        assert_eq!(indices.len(), 48);
        assert_eq!(indices.first(), Some(&0));
        assert_eq!(indices.last(), Some(&1799));
        assert!(indices.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn contact_sheet_sampling_keeps_every_frame_for_short_renders() {
        assert_eq!(
            MotionStudioManager::contact_sheet_sample_indices(3),
            vec![0, 1, 2]
        );
        assert!(MotionStudioManager::contact_sheet_sample_indices(0).is_empty());
    }
}
