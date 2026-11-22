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
const CRITIC_MODULE: &str = include_str!("../../../scripts/motion_critic.mjs");
const AUTHORED_MODULE: &str = include_str!("../../../scripts/motion_authored.mjs");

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

#[derive(Debug)]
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

/// One pre-render problem found by the adapter's `validate` action (same rules as preview/export).
#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
pub struct MotionValidationIssue {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub scene_id: Option<String>,
    #[serde(default)]
    pub layer_id: Option<String>,
    /// generate_svg | replace_with_asset | remove_layer
    #[serde(default)]
    pub recovery: Vec<String>,
    /// Deterministic generator suggested for a broken SVG layer (user confirms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_generator: Option<String>,
    /// `lucide:<name>` suggested for an icon given without the pack prefix (user confirms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_icon: Option<String>,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
pub struct MotionValidation {
    /// "PASS" | "FAIL"
    pub status: String,
    pub issues: Vec<MotionValidationIssue>,
}

/// Audio input for the export assembly.
#[derive(Debug, Clone, Copy)]
pub struct AudioMix<'a> {
    pub path: &'a Path,
    /// 0.0..=1.0 linear gain.
    pub volume: f32,
    pub loop_audio: bool,
    pub start_sec: f32,
    pub duration_sec: Option<f32>,
    pub fade_in_sec: f32,
    pub fade_out_sec: f32,
}

pub struct MotionStudioManager;

impl MotionStudioManager {
    /// Recover an authored composition from the newest completed render for a project. Older
    /// project records did not persist authored HTML in their source envelope, but the exact
    /// validated adapter input is retained with each render run.
    pub fn recover_saved_authored_package(project_id: &str) -> AppResult<Option<serde_json::Value>> {
        if !Self::valid_project_id(project_id) {
            return Err(AppError::InvalidInput("ID do projeto MOTION inválido.".into()));
        }
        let project_dir = crate::platform::PathManager::motion_project_dir(project_id);
        Self::recover_authored_package_from_runs(&project_dir, project_id)
    }

    fn recover_authored_package_from_runs(
        project_dir: &Path,
        project_id: &str,
    ) -> AppResult<Option<serde_json::Value>> {
        if !project_dir.is_dir() {
            return Ok(None);
        }
        let managed_root = fs::canonicalize(project_dir)?;
        let renders_dir = project_dir.join("renders");
        let entries = match fs::read_dir(&renders_dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let mut candidates = Vec::new();
        for entry in entries.flatten() {
            let run_dir = entry.path();
            if !run_dir.is_dir() {
                continue;
            }
            let Ok(canonical_run) = fs::canonicalize(&run_dir) else {
                continue;
            };
            if !canonical_run.starts_with(&managed_root) {
                continue;
            }
            let manifest_path = canonical_run.join("render-manifest.json");
            let Ok(manifest_bytes) = fs::read(manifest_path) else {
                continue;
            };
            let Ok(manifest) = serde_json::from_slice::<serde_json::Value>(&manifest_bytes) else {
                continue;
            };
            if manifest["status"].as_str() != Some("complete")
                || manifest["project_id"].as_str() != Some(project_id)
            {
                continue;
            }
            let created_at = manifest["created_at"].as_str().unwrap_or_default().to_owned();
            candidates.push((created_at, canonical_run));
        }
        candidates.sort_by(|a, b| b.0.cmp(&a.0));

        for (_, run_dir) in candidates {
            let input_path = run_dir.join("adapter-input.json");
            let Ok(input_bytes) = fs::read(input_path) else {
                continue;
            };
            let Ok(input) = serde_json::from_slice::<serde_json::Value>(&input_bytes) else {
                continue;
            };
            let package = &input["authored"];
            if package["schema"].as_str() == Some("toolsondesk-authored@1") {
                return Ok(Some(package.clone()));
            }
        }
        Ok(None)
    }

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

    /// FFmpeg arguments that assemble the numbered PNG frames (`0000.png`, `0001.png`, ...) into
    /// the H.264 MP4 the app delivers. Same encoding contract the MOTION assembler used (CFR at
    /// `fps`, libx264 CRF, yuv420p, faststart, AAC 192k when there is audio), now run by the
    /// managed FFmpeg without Python. `dimensions` are the frame size; odd sizes are reduced to
    /// even because yuv420p requires it.
    pub fn assemble_mp4_args(
        frames_dir: &Path,
        output: &Path,
        fps: u32,
        crf: u8,
        audio: Option<&Path>,
        dimensions: (u32, u32),
    ) -> Vec<OsString> {
        Self::assemble_mp4_args_mixed(
            frames_dir,
            output,
            fps,
            crf,
            audio.map(|path| AudioMix {
                path,
                volume: 1.0,
                loop_audio: false,
                start_sec: 0.0,
                duration_sec: None,
                fade_in_sec: 0.0,
                fade_out_sec: 0.0,
            }),
            dimensions,
        )
    }

    /// Assembly with the audio mix applied by the managed FFmpeg (the MOTION CLI 1.1.1 has no
    /// volume/loop controls, so this is done here, after the frames, for export only):
    /// `-stream_loop -1` before the audio input loops it, `-shortest` cuts it at the video end,
    /// `-af volume=V` scales it (omitted at 1.0 so the default output stays byte-identical).
    pub fn assemble_mp4_args_mixed(
        frames_dir: &Path,
        output: &Path,
        fps: u32,
        crf: u8,
        audio: Option<AudioMix<'_>>,
        dimensions: (u32, u32),
    ) -> Vec<OsString> {
        let (width, height) = (
            dimensions.0 - dimensions.0 % 2,
            dimensions.1 - dimensions.1 % 2,
        );
        let filter = if (width, height) != dimensions {
            format!("scale={width}:{height}:flags=lanczos,fps={fps}")
        } else {
            format!("fps={fps}")
        };
        let mut args: Vec<OsString> = vec![
            "-v".into(),
            "error".into(),
            "-nostats".into(),
            "-progress".into(),
            "pipe:1".into(),
            "-y".into(),
            "-framerate".into(),
            fps.to_string().into(),
            "-start_number".into(),
            "0".into(),
            "-i".into(),
            frames_dir.join("%04d.png").into_os_string(),
        ];
        if let Some(mix) = audio.as_ref() {
            if mix.loop_audio {
                args.push("-stream_loop".into());
                args.push("-1".into());
            }
            args.push("-i".into());
            args.push(mix.path.as_os_str().to_owned());
        }
        args.extend(
            [
                "-vf".to_string(),
                filter,
                "-c:v".into(),
                "libx264".into(),
                "-crf".into(),
                crf.to_string(),
                "-pix_fmt".into(),
                "yuv420p".into(),
            ]
            .into_iter()
            .map(OsString::from),
        );
        if let Some(mix) = audio.as_ref() {
            if (mix.volume - 1.0).abs() > f32::EPSILON {
                args.push("-af".into());
                args.push(format!("volume={:.3}", mix.volume).into());
            }
            args.extend(["-c:a", "aac", "-b:a", "192k", "-shortest"].map(OsString::from));
        } else {
            args.push("-an".into());
        }
        args.extend(["-movflags", "+faststart"].map(OsString::from));
        args.push(output.as_os_str().to_owned());
        args
    }

    /// Mixes independently timed narration, music, and SFX inputs after the deterministic frame
    /// render. FFmpeg receives argv directly through ProcessManager; no shell parses the filter.
    pub fn assemble_mp4_args_with_tracks(
        frames_dir: &Path,
        output: &Path,
        fps: u32,
        crf: u8,
        tracks: &[AudioMix<'_>],
        dimensions: (u32, u32),
    ) -> Vec<OsString> {
        if tracks.is_empty() {
            return Self::assemble_mp4_args_mixed(frames_dir, output, fps, crf, None, dimensions);
        }
        if tracks.len() == 1 {
            let track = tracks[0];
            if track.start_sec <= 0.0
                && track.duration_sec.is_none()
                && track.fade_in_sec <= 0.0
                && track.fade_out_sec <= 0.0
            {
                return Self::assemble_mp4_args_mixed(
                    frames_dir,
                    output,
                    fps,
                    crf,
                    Some(track),
                    dimensions,
                );
            }
        }

        let (width, height) = (
            dimensions.0 - dimensions.0 % 2,
            dimensions.1 - dimensions.1 % 2,
        );
        let video_filter = if (width, height) != dimensions {
            format!("scale={width}:{height}:flags=lanczos,fps={fps}")
        } else {
            format!("fps={fps}")
        };
        let mut args: Vec<OsString> = vec![
            "-v".into(),
            "error".into(),
            "-nostats".into(),
            "-progress".into(),
            "pipe:1".into(),
            "-y".into(),
            "-framerate".into(),
            fps.to_string().into(),
            "-start_number".into(),
            "0".into(),
            "-i".into(),
            frames_dir.join("%04d.png").into_os_string(),
        ];
        for track in tracks {
            if track.loop_audio {
                args.extend(["-stream_loop", "-1"].map(OsString::from));
            }
            if track.start_sec > 0.0 {
                args.push("-itsoffset".into());
                args.push(format!("{:.3}", track.start_sec).into());
            }
            if let Some(duration) = track.duration_sec {
                args.push("-t".into());
                args.push(format!("{duration:.3}").into());
            }
            args.push("-i".into());
            args.push(track.path.as_os_str().to_owned());
        }
        args.extend(
            [
                "-vf".to_string(),
                video_filter,
                "-c:v".into(),
                "libx264".into(),
                "-crf".into(),
                crf.to_string(),
                "-pix_fmt".into(),
                "yuv420p".into(),
            ]
            .into_iter()
            .map(OsString::from),
        );
        let mut filters = Vec::new();
        let mut mix_inputs = String::new();
        for (index, track) in tracks.iter().enumerate() {
            let input_index = index + 1;
            let label = format!("a{index}");
            let mut chain = format!("[{input_index}:a]volume={:.3}", track.volume);
            if track.fade_in_sec > 0.0 {
                chain.push_str(&format!(",afade=t=in:st=0:d={:.3}", track.fade_in_sec));
            }
            if track.fade_out_sec > 0.0 {
                if let Some(duration) = track.duration_sec {
                    let start = (duration - track.fade_out_sec).max(0.0);
                    chain.push_str(&format!(",afade=t=out:st={start:.3}:d={:.3}", track.fade_out_sec));
                }
            }
            chain.push_str(&format!("[{label}]"));
            filters.push(chain);
            mix_inputs.push_str(&format!("[{label}]"));
        }
        filters.push(format!(
            "{mix_inputs}amix=inputs={}:duration=longest:dropout_transition=0:normalize=0[aout]",
            tracks.len()
        ));
        args.extend(["-filter_complex".into(), filters.join(";").into()]);
        args.extend(
            [
                "-map".to_string(),
                "0:v:0".into(),
                "-map".into(),
                "[aout]".into(),
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "192k".into(),
                "-shortest".into(),
                "-movflags".into(),
                "+faststart".into(),
            ]
            .into_iter()
            .map(OsString::from),
        );
        args.push(output.as_os_str().to_owned());
        args
    }

    /// Contact sheet of the sampled frames (`0000.png`...), tiled with the managed FFmpeg.
    pub fn contact_sheet_args(samples_dir: &Path, output: &Path, count: u32) -> Vec<OsString> {
        let columns = count.clamp(1, 6);
        let rows = count.max(1).div_ceil(columns);
        vec![
            "-v".into(),
            "error".into(),
            "-y".into(),
            "-framerate".into(),
            "1".into(),
            "-start_number".into(),
            "0".into(),
            "-i".into(),
            samples_dir.join("%04d.png").into_os_string(),
            "-vf".into(),
            format!("scale=320:-2,tile={columns}x{rows}:margin=8:padding=8:color=0x0B0F10").into(),
            "-frames:v".into(),
            "1".into(),
            output.as_os_str().to_owned(),
        ]
    }

    /// Size of the first frame, read from the PNG header (no decoding).
    pub fn frame_dimensions(frames_dir: &Path) -> AppResult<(u32, u32)> {
        image::image_dimensions(frames_dir.join("0000.png")).map_err(|error| {
            AppError::Creative(format!(
                "Não foi possível ler as dimensões do primeiro frame: {error}"
            ))
        })
    }

    /// Parses `frame=N` lines of `ffmpeg -progress pipe:1`.
    pub fn parse_ffmpeg_progress_frame(line: &str) -> Option<u32> {
        line.trim().strip_prefix("frame=")?.trim().parse().ok()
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
        let audio_tracks = composition
            .audio_track
            .iter()
            .chain(composition.audio_tracks.iter());
        for audio in audio_tracks {
            let available_audio_duration = composition.duration_sec - audio.start_time;
            let effective_audio_duration = audio.duration_sec.unwrap_or(available_audio_duration);
            if audio.file_path.trim().is_empty()
                || !audio.volume.is_finite()
                || !(0.0..=1.0).contains(&audio.volume)
                || !matches!(audio.kind.as_str(), "narration" | "music" | "sfx")
                || !audio.start_time.is_finite()
                || audio.start_time < 0.0
                || audio.start_time >= composition.duration_sec
                || audio.duration_sec.is_some_and(|duration| {
                    !duration.is_finite() || duration <= 0.0 || duration > available_audio_duration
                })
                || !audio.fade_in_sec.is_finite()
                || audio.fade_in_sec < 0.0
                || audio.fade_in_sec > effective_audio_duration
                || !audio.fade_out_sec.is_finite()
                || audio.fade_out_sec < 0.0
                || audio.fade_out_sec > effective_audio_duration
            {
                return Err(AppError::InvalidInput(
                    "Faixa de áudio MOTION inválida.".into(),
                ));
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

    /// Renders the composition to an MP4. Whatever fails, the run directory ends with a
    /// `render-manifest.json` whose status is `failed` or `cancelled` plus the sanitized reason,
    /// so there is always something to diagnose (frames are kept on failure, see `cleanup_partial`).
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
        let run_id = Uuid::new_v4().to_string();
        let result =
            Self::render_to_mp4_run(options, output_dir, db, app, cancel, progress, &run_id).await;
        if let Err(error) = &result {
            Self::record_run_failure(options, &run_id, error);
        }
        result
    }

    /// Makes sure a failed or cancelled run is recorded in its manifest (never overwrites a more
    /// detailed `failed`/`cancelled` record the run already wrote).
    fn record_run_failure(options: &RenderMotionOptions, run_id: &str, error: &AppError) {
        let project_id = options
            .project_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .unwrap_or("local-motion-project");
        if !Self::valid_project_id(project_id) {
            return;
        }
        let run_dir = crate::platform::PathManager::motion_project_dir(project_id)
            .join("renders")
            .join(run_id);
        if !run_dir.is_dir() {
            return;
        }
        let manifest_path = run_dir.join("render-manifest.json");
        let mut value: serde_json::Value = fs::read(&manifest_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_else(|| {
                serde_json::json!({
                    "schema": "toolsondesk-motion-render@1",
                    "project_id": project_id,
                    "run_id": run_id,
                    "notes": [],
                })
            });
        if matches!(value["status"].as_str(), Some("failed") | Some("cancelled")) {
            return;
        }
        value["status"] = if matches!(error, AppError::Canceled) {
            "cancelled".into()
        } else {
            "failed".into()
        };
        if !value["notes"].is_array() {
            value["notes"] = serde_json::json!([]);
        }
        if let Some(notes) = value["notes"].as_array_mut() {
            notes.push(serde_json::Value::String(
                crate::utils::sanitize_error_text(&error.to_string()),
            ));
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(&value) {
            let _ = fs::write(manifest_path, bytes);
        }
    }

    async fn render_to_mp4_run<F>(
        options: &RenderMotionOptions,
        output_dir: &Path,
        db: Db,
        app: Option<AppHandle>,
        cancel: Arc<AtomicBool>,
        progress: F,
        run_id: &str,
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

        let run_id = run_id.to_string();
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
        let adapter_input = Self::with_authored(adapter_input, options)?;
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
        let audio = Self::prepare_audio_tracks(&render_source, &assets_dir)?;
        let crf = match options.quality.as_str() {
            "standard" => 23,
            "high" => 18,
            "ultra" => 15,
            _ => 23,
        };
        let frame_dimensions = Self::frame_dimensions(&frames_dir)?;
        let audio_mixes = audio
            .iter()
            .map(|(path, track)| AudioMix {
                path,
                volume: track.volume,
                loop_audio: track.loop_audio,
                start_sec: track.start_time,
                duration_sec: track.duration_sec,
                fade_in_sec: track.fade_in_sec,
                fade_out_sec: track.fade_out_sec,
            })
            .collect::<Vec<_>>();
        let assembly_args = Self::assemble_mp4_args_with_tracks(
            &frames_dir,
            &temporary_video,
            composition.fps,
            crf,
            &audio_mixes,
            frame_dimensions,
        );
        commands.push(Self::command_evidence(&ffmpeg, &assembly_args));
        let assembly_progress = progress.clone();
        let app_assembly = app.clone();
        let project_for_assembly = project_id.to_string();
        let run_for_assembly = run_id.clone();
        if let Err(error) = Self::run_process(
            &ffmpeg,
            &assembly_args,
            &run_dir,
            None,
            Some(ffmpeg.parent().unwrap_or(Path::new("/"))),
            &cancel,
            "assembly",
            move |line| {
                if let Some(frame) = Self::parse_ffmpeg_progress_frame(line) {
                    let current = frame.min(frame_total);
                    let ratio = f64::from(current) / f64::from(frame_total.max(1));
                    assembly_progress(0.80 + ratio * 0.08);
                    Self::emit_progress(
                        &app_assembly,
                        &project_for_assembly,
                        &run_for_assembly,
                        "assembly",
                        80.0 + ratio * 8.0,
                        current,
                        frame_total,
                        "Montando MP4 H.264 com o FFmpeg gerenciado...",
                    );
                }
            },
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
            !audio.is_empty(),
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
        let contact_sheet_count = Self::contact_sheet_sample_indices(frame_total).len() as u32;
        let contact_sheet_args =
            Self::contact_sheet_args(&contact_sheet_frames, &contact_sheet, contact_sheet_count);
        commands.push(Self::command_evidence(&ffmpeg, &contact_sheet_args));
        Self::run_process(
            &ffmpeg,
            &contact_sheet_args,
            &run_dir,
            None,
            None,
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
                original_prompt: None,
                storyboard: Vec::new(),
                scene_graph: composition.clone(),
                assets: Vec::new(),
                agent: MotionAgentSource {
                    id: "toolsondesk".into(),
                    name: "ToolsOnDesk".into(),
                    model: None,
                    skill: "explainer-motion".into(),
                },
                authored: None,
            });
        }
        Ok(MotionProjectSource {
            schema_version: 1,
            briefing: composition.title.clone(),
            original_prompt: None,
            storyboard: Vec::new(),
            scene_graph: composition.clone(),
            assets: Vec::new(),
            agent: MotionAgentSource {
                id: "toolsondesk".into(),
                name: "ToolsOnDesk".into(),
                model: None,
                skill: "explainer-motion".into(),
            },
            authored: None,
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
        for audio in &composition.audio_tracks {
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
            for audio in &mut source.scene_graph.audio_tracks {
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

    fn prepare_audio_tracks(
        source: &MotionProjectSource,
        assets_dir: &Path,
    ) -> AppResult<Vec<(PathBuf, crate::domain::MotionAudioTrack)>> {
        let composition = &source.scene_graph;
        let mut requested = composition
            .audio_track
            .iter()
            .chain(composition.audio_tracks.iter())
            .cloned()
            .collect::<Vec<_>>();
        if requested.is_empty() {
            return Ok(vec![]);
        }
        let managed_assets = fs::canonicalize(assets_dir)?;
        let mut prepared = Vec::with_capacity(requested.len());
        for mut audio in requested.drain(..) {
            let audio_path = PathBuf::from(&audio.file_path);
            let canonical_audio = fs::canonicalize(&audio_path)?;
            if !canonical_audio.starts_with(&managed_assets) || !canonical_audio.is_file() {
                return Err(AppError::InvalidInput(
                    "Uma faixa de áudio não foi copiada para os assets locais deste render.".into(),
                ));
            }
            if audio.duration_sec.is_none() {
                audio.duration_sec = Some((composition.duration_sec - audio.start_time).max(0.01));
            }
            prepared.push((canonical_audio, audio));
        }
        Ok(prepared)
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

    /// Validates a composition with the managed adapter + MOTION Core (`validate` action): every
    /// layer problem is collected with its code, layer and recovery. Nothing is rendered; the
    /// preview and the export run the same checks, so a composition that passes here passes there.
    pub async fn validate_composition(
        options: &RenderMotionOptions,
        db: &Db,
    ) -> AppResult<MotionValidation> {
        let composition = match Self::validate_options(options) {
            Ok(c) => c,
            Err(error) => {
                return Ok(MotionValidation {
                    status: "FAIL".into(),
                    issues: vec![MotionValidationIssue {
                        code: "INVALID_COMPOSITION".into(),
                        message: error.to_string(),
                        scene_id: None,
                        layer_id: None,
                        recovery: vec![],
                        suggested_generator: None,
                        suggested_icon: None,
                    }],
                });
            }
        };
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
        let root = crate::platform::PathManager::cache_dir().join("motion-validate");
        fs::create_dir_all(&root)?;
        let work_dir = root.join(Uuid::new_v4().to_string());
        let assets_dir = work_dir.join("assets");
        fs::create_dir_all(&assets_dir)?;
        let result = async {
            let source = Self::load_project_source(options, &composition, project_id, db).await?;
            let mut render_source = source.clone();
            let registered = db.list_creative_assets(None)?;
            if let Err(error) = Self::copy_approved_assets(
                &composition,
                &mut render_source,
                &registered,
                &assets_dir,
            )
            .await
            {
                return Ok(MotionValidation {
                    status: "FAIL".into(),
                    issues: vec![MotionValidationIssue {
                        code: "ASSET_NOT_MAPPED".into(),
                        message: error.to_string(),
                        scene_id: None,
                        layer_id: None,
                        recovery: vec!["replace_with_asset".into(), "remove_layer".into()],
                        suggested_generator: None,
                        suggested_icon: None,
                    }],
                });
            }
            let adapter_dir = runtime_dir.join(".toolsondesk-adapter");
            Self::write_adapter_runtime(&adapter_dir)?;
            let input_path = work_dir.join("adapter-input.json");
            let adapter_input = serde_json::json!({
                "source": render_source.clone(),
                "assets": render_source.assets.clone(),
                "asset_roots": [assets_dir.to_string_lossy()],
            });
            let adapter_input = Self::with_authored(adapter_input, options)?;
            Self::write_new_file(&input_path, &Self::serialize_json(&adapter_input)?)?;
            let args = vec![
                adapter_dir.join("motion_adapter_cli.mjs").into_os_string(),
                "validate".into(),
                runtime_dir.as_os_str().to_owned(),
                input_path.as_os_str().to_owned(),
            ];
            let output = Self::run_process(
                &node,
                &args,
                &runtime_dir,
                None,
                None,
                &Arc::new(AtomicBool::new(false)),
                "validate",
                |_| {},
            )
            .await?;
            let mut report = output
                .stdout
                .iter()
                .rev()
                .find_map(|line| serde_json::from_str::<MotionValidation>(line.trim()).ok())
                .ok_or_else(|| {
                    AppError::Creative(
                        "[VALIDATION_ERROR] O validador MOTION não retornou um resultado.".into(),
                    )
                })?;
            for issue in &mut report.issues {
                if issue.recovery.iter().any(|r| r == "generate_svg") {
                    if let Some(layer) = composition
                        .scenes
                        .iter()
                        .flat_map(|s| &s.layers)
                        .find(|l| Some(&l.id) == issue.layer_id.as_ref())
                    {
                        issue.suggested_generator =
                            Some(crate::engines::motion_fidelity::suggest_svg_generator_for(
                                &layer.name,
                                &layer.content,
                            ));
                    }
                }
            }
            Ok(report)
        }
        .await;
        let _ = fs::remove_dir_all(&work_dir);
        result
    }

    /// Deterministic critic (geometry, legibility, timing, icons) in the managed Chromium plus the
    /// bounded safe repairs. Returns the adapter JSON as is: `{status, issues, applied,
    /// composition, note}`. It is not an aesthetic score.
    pub async fn critique_composition(
        options: &RenderMotionOptions,
        db: &Db,
    ) -> AppResult<serde_json::Value> {
        let composition = Self::validate_options(options)?;
        if !DependencyManager::is_motion_studio_installed() {
            return Err(AppError::Dependency(
                "[MOTION_RUNTIME_UNAVAILABLE] O Motion Studio ainda não foi preparado. Abra o Setup e use \"Preparar Motion Studio\".".into(),
            ));
        }
        let runtime_dir = crate::platform::PathManager::motion_runtime_dir();
        let browser_dir = crate::platform::PathManager::motion_browser_dir();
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
        let root = crate::platform::PathManager::cache_dir().join("motion-critic");
        fs::create_dir_all(&root)?;
        let work_dir = root.join(Uuid::new_v4().to_string());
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
            let input_path = work_dir.join("critic-input.json");
            let adapter_input = serde_json::json!({
                "source": render_source.clone(),
                "assets": render_source.assets.clone(),
                "asset_roots": [assets_dir.to_string_lossy()],
            });
            let adapter_input = Self::with_authored(adapter_input, options)?;
            Self::write_new_file(&input_path, &Self::serialize_json(&adapter_input)?)?;
            let args = vec![
                adapter_dir.join("motion_adapter_cli.mjs").into_os_string(),
                "critique".into(),
                runtime_dir.as_os_str().to_owned(),
                input_path.as_os_str().to_owned(),
            ];
            let output = Self::run_process(
                &node,
                &args,
                &runtime_dir,
                Some(&browser_dir),
                None,
                &Arc::new(AtomicBool::new(false)),
                "critique",
                |_| {},
            )
            .await?;
            output
                .stdout
                .iter()
                .rev()
                .find_map(|line| serde_json::from_str::<serde_json::Value>(line.trim()).ok())
                .ok_or_else(|| {
                    AppError::Creative("[CRITIC_ERROR] O crítico não retornou resultado.".into())
                })
        }
        .await;
        let _ = fs::remove_dir_all(&work_dir);
        result
    }

    /// Adds the authored package (if any) to the adapter input; every adapter action (preview,
    /// validate, critique, composition) then builds the page from it instead of the Scene Graph.
    fn with_authored(
        mut input: serde_json::Value,
        options: &RenderMotionOptions,
    ) -> AppResult<serde_json::Value> {
        if let Some(raw) = options.authored_json.as_deref() {
            let package: serde_json::Value = serde_json::from_str(raw).map_err(|error| {
                AppError::InvalidInput(format!(
                    "[AUTHORED_INVALID] Pacote autoral não é JSON válido: {error}"
                ))
            })?;
            input["authored"] = package;
        }
        Ok(input)
    }

    /// The preview page is silent; the audio mix (volume/loop) only exists in the exported MP4.
    /// Stated explicitly so preview and export do not silently diverge.
    pub fn preview_audio_note(composition: &MotionComposition) -> Option<serde_json::Value> {
        let tracks = composition
            .audio_track
            .iter()
            .chain(composition.audio_tracks.iter())
            .collect::<Vec<_>>();
        if tracks.is_empty() {
            return None;
        }
        let narration = tracks.iter().filter(|track| track.kind == "narration").count();
        let music = tracks.iter().filter(|track| track.kind == "music").count();
        let sfx = tracks.iter().filter(|track| track.kind == "sfx").count();
        Some(serde_json::json!({
            "kind": "audio_export_only",
            "message": format!("A prévia é silenciosa. O MP4 mixará {narration} faixa(s) de narração, {music} trilha(s) musical(is) e {sfx} efeito(s) sonoro(s)."),
        }))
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
            let adapter_input = Self::with_authored(adapter_input, options)?;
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
                diagnostics: {
                    let mut items = report["diagnostics"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    if let Some(note) = Self::preview_audio_note(&composition) {
                        items.push(note);
                    }
                    items
                },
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
        fs::write(adapter_dir.join("motion_critic.mjs"), CRITIC_MODULE)?;
        fs::write(adapter_dir.join("motion_authored.mjs"), AUTHORED_MODULE)?;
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
        // The whole grid must exist: a gap would silently shorten the video and desync animations.
        for frame in 0..expected {
            if !frames_dir.join(format!("{frame:04}.png")).is_file() {
                return Err(AppError::Creative(format!(
                    "Grade de frames incompleta: o frame {frame} não existe."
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

    #[test]
    fn authored_recovery_uses_latest_completed_run_and_ignores_cancelled_runs() {
        let root = std::env::temp_dir().join(format!("mission20-recovery-{}", Uuid::new_v4()));
        let older = root.join("renders/older");
        let cancelled = root.join("renders/cancelled");
        let newer = root.join("renders/newer");
        for dir in [&older, &cancelled, &newer] {
            fs::create_dir_all(dir).unwrap();
        }
        for (dir, status, run_id, package_title) in [
            (&older, "complete", "older", "Old"),
            (&cancelled, "cancelled", "cancelled", "Cancelled"),
            (&newer, "complete", "newer", "Latest"),
        ] {
            fs::write(
                dir.join("render-manifest.json"),
                serde_json::json!({
                    "status": status,
                    "project_id": "project-20",
                    "run_id": run_id,
                    "created_at": if run_id == "newer" { "2026-11-22T12:00:00Z" } else { "2026-11-21T12:00:00Z" },
                }).to_string(),
            )
            .unwrap();
            fs::write(
                dir.join("adapter-input.json"),
                serde_json::json!({
                    "authored": { "schema": "toolsondesk-authored@1", "title": package_title }
                }).to_string(),
            )
            .unwrap();
        }

        let recovered = MotionStudioManager::recover_authored_package_from_runs(&root, "project-20")
            .unwrap();

        assert_eq!(recovered.unwrap()["title"], "Latest");
        fs::remove_dir_all(root).unwrap();
    }

    // --- assembly without Python -------------------------------------------------------------

    fn strings(args: &[OsString]) -> Vec<String> {
        args.iter()
            .map(|a| a.to_string_lossy().to_string())
            .collect()
    }

    #[test]
    fn assemble_args_keep_the_h264_contract_and_use_no_shell_or_python() {
        let args = strings(&MotionStudioManager::assemble_mp4_args(
            Path::new("/work/frames"),
            Path::new("/work/render.mp4"),
            30,
            18,
            None,
            (640, 360),
        ));
        let joined = args.join(" ");
        for expected in [
            "-framerate 30",
            "-start_number 0",
            "/work/frames/%04d.png",
            "-vf fps=30",
            "-c:v libx264",
            "-crf 18",
            "-pix_fmt yuv420p",
            "-an",
            "-movflags +faststart",
            "/work/render.mp4",
        ] {
            assert!(joined.contains(expected), "missing {expected}: {joined}");
        }
        assert!(!joined.contains("aac") && !joined.contains("python") && !joined.contains("&&"));

        let with_audio = strings(&MotionStudioManager::assemble_mp4_args(
            Path::new("f"),
            Path::new("o.mp4"),
            25,
            23,
            Some(Path::new("/a/track.m4a")),
            (641, 361),
        ))
        .join(" ");
        assert!(with_audio.contains("-i /a/track.m4a"));
        assert!(with_audio.contains("-c:a aac -b:a 192k -shortest"));
        assert!(
            with_audio.contains("scale=640:360:flags=lanczos,fps=25"),
            "odd sizes become even"
        );
        assert!(!with_audio.contains(" -an "));
    }

    #[test]
    fn audio_tracks_are_synchronized_and_mixed_with_volume_fades_and_looping() {
        let tracks = [
            AudioMix {
                path: Path::new("/managed/narracao.wav"),
                volume: 1.0,
                loop_audio: false,
                start_sec: 0.0,
                duration_sec: Some(28.0),
                fade_in_sec: 0.2,
                fade_out_sec: 0.4,
            },
            AudioMix {
                path: Path::new("/managed/trilha.mp3"),
                volume: 0.25,
                loop_audio: true,
                start_sec: 0.5,
                duration_sec: None,
                fade_in_sec: 0.8,
                fade_out_sec: 0.0,
            },
        ];
        let args = strings(&MotionStudioManager::assemble_mp4_args_with_tracks(
            Path::new("/work/frames"),
            Path::new("/work/final.mp4"),
            30,
            18,
            &tracks,
            (1080, 1920),
        ));
        let joined = args.join(" ");
        assert!(joined.contains("-i /managed/narracao.wav"));
        assert!(joined.contains("-stream_loop -1 -itsoffset 0.500 -i /managed/trilha.mp3"));
        assert!(joined.contains("[1:a]volume=1.000,afade=t=in:st=0:d=0.200,afade=t=out:st=27.600:d=0.400[a0]"));
        assert!(joined.contains("[2:a]volume=0.250,afade=t=in:st=0:d=0.800[a1]"));
        assert!(joined.contains("[a0][a1]amix=inputs=2:duration=longest:dropout_transition=0:normalize=0[aout]"));
        assert!(joined.contains("-map 0:v:0 -map [aout] -c:a aac -b:a 192k -shortest"));
        assert!(!joined.contains("-an"));
    }

    #[test]
    fn contact_sheet_args_tile_the_samples() {
        let args = strings(&MotionStudioManager::contact_sheet_args(
            Path::new("s"),
            Path::new("o.png"),
            48,
        ))
        .join(" ");
        assert!(args.contains("tile=6x8"), "{args}");
        assert!(
            strings(&MotionStudioManager::contact_sheet_args(
                Path::new("s"),
                Path::new("o.png"),
                3
            ))
            .join(" ")
            .contains("tile=3x1")
        );
        assert!(
            strings(&MotionStudioManager::contact_sheet_args(
                Path::new("s"),
                Path::new("o.png"),
                0
            ))
            .join(" ")
            .contains("tile=1x1")
        );
    }

    #[test]
    fn ffmpeg_progress_lines_are_parsed() {
        assert_eq!(
            MotionStudioManager::parse_ffmpeg_progress_frame("frame=42"),
            Some(42)
        );
        assert_eq!(
            MotionStudioManager::parse_ffmpeg_progress_frame(" frame=7 "),
            Some(7)
        );
        assert_eq!(
            MotionStudioManager::parse_ffmpeg_progress_frame("fps=30.0"),
            None
        );
        assert_eq!(
            MotionStudioManager::parse_ffmpeg_progress_frame("progress=end"),
            None
        );
    }

    #[test]
    fn frame_grid_must_be_complete_and_ordered() {
        let dir = std::env::temp_dir().join(format!("tod_grid_{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        for i in 0..5 {
            fs::write(dir.join(format!("{i:04}.png")), b"x").unwrap();
        }
        assert!(MotionStudioManager::verify_frame_set(&dir, 5).is_ok());
        assert!(
            MotionStudioManager::verify_frame_set(&dir, 6).is_err(),
            "count mismatch"
        );
        fs::remove_file(dir.join("0002.png")).unwrap();
        fs::write(dir.join("0009.png"), b"x").unwrap();
        let error = MotionStudioManager::verify_frame_set(&dir, 5)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("frame 2"),
            "a gap hidden by an extra file is caught: {error}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// Real FFmpeg/ffprobe (managed pair or any usable one); skipped when none is available.
    async fn real_media_tools() -> Option<(PathBuf, PathBuf)> {
        crate::engines::ffmpeg_manager::usable_pair().await
    }

    async fn make_frames(ffmpeg: &Path, dir: &Path, size: &str, count: u32) {
        fs::create_dir_all(dir).unwrap();
        let output = Command::new(ffmpeg)
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg(format!("testsrc=size={size}:rate=25:duration=10"))
            .args(["-frames:v", &count.to_string(), "-start_number", "0"])
            .arg(dir.join("%04d.png"))
            .output()
            .await
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    async fn probe(ffprobe: &Path, video: &Path) -> serde_json::Value {
        let output = Command::new(ffprobe)
            .args(["-v", "error", "-count_frames", "-select_streams", "v:0", "-show_entries",
                   "stream=codec_name,pix_fmt,width,height,r_frame_rate,nb_read_frames:format=duration", "-of", "json"])
            .arg(video)
            .output()
            .await
            .unwrap();
        serde_json::from_slice(&output.stdout).unwrap()
    }

    #[tokio::test]
    async fn real_assembly_produces_a_valid_mp4_with_exact_frames_fps_and_even_size_in_unicode_paths()
     {
        let Some((ffmpeg, ffprobe)) = real_media_tools().await else {
            eprintln!("no usable ffmpeg: skipping");
            return;
        };
        let root = std::env::temp_dir()
            .join(format!("tod_asm_{}", Uuid::new_v4().simple()))
            .join("pasta com espaço ñ 日本");
        for (size, expected) in [("320x180", (320, 180)), ("321x181", (320, 180))] {
            let frames = root.join(format!("frames-{size}"));
            make_frames(&ffmpeg, &frames, size, 25).await;
            let dims = MotionStudioManager::frame_dimensions(&frames).unwrap();
            assert_eq!(format!("{}x{}", dims.0, dims.1), size);
            let out = root.join(format!("saída-{size}.mp4"));
            let args = MotionStudioManager::assemble_mp4_args(&frames, &out, 25, 23, None, dims);
            let seen = Arc::new(parking_lot::Mutex::new(Vec::new()));
            let seen_cb = seen.clone();
            let result = MotionStudioManager::run_process(
                &ffmpeg,
                &args,
                &root,
                None,
                ffmpeg.parent(),
                &Arc::new(AtomicBool::new(false)),
                "assembly",
                move |line| {
                    if let Some(f) = MotionStudioManager::parse_ffmpeg_progress_frame(line) {
                        seen_cb.lock().push(f);
                    }
                },
            )
            .await;
            result.expect("assembly");
            let data = probe(&ffprobe, &out).await;
            let stream = &data["streams"][0];
            assert_eq!(stream["codec_name"], "h264");
            assert_eq!(stream["pix_fmt"], "yuv420p");
            assert_eq!(stream["r_frame_rate"], "25/1");
            assert_eq!(stream["nb_read_frames"], "25");
            assert_eq!(
                (
                    stream["width"].as_u64().unwrap() as u32,
                    stream["height"].as_u64().unwrap() as u32
                ),
                expected
            );
            let duration: f64 = data["format"]["duration"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap();
            assert!((duration - 1.0).abs() < 0.05, "{duration}");
            assert_eq!(
                seen.lock().last().copied(),
                Some(25),
                "progress reaches the last frame"
            );
        }
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[tokio::test]
    async fn assembly_failures_are_reported_and_leave_no_output() {
        let Some((ffmpeg, _)) = real_media_tools().await else {
            return;
        };
        let root = std::env::temp_dir().join(format!("tod_asm_fail_{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&root).unwrap();
        // No frames at all.
        let out = root.join("never.mp4");
        let args = MotionStudioManager::assemble_mp4_args(
            &root.join("missing"),
            &out,
            25,
            23,
            None,
            (320, 180),
        );
        let error = MotionStudioManager::run_process(
            &ffmpeg,
            &args,
            &root,
            None,
            None,
            &Arc::new(AtomicBool::new(false)),
            "assembly",
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(!matches!(error, AppError::Canceled), "{error}");
        assert!(
            !out.exists() || fs::metadata(&out).unwrap().len() == 0,
            "no valid output may remain"
        );
        // Unreadable "audio" track: the encode fails instead of producing a silent half-result.
        let frames = root.join("frames");
        make_frames(&ffmpeg, &frames, "64x64", 5).await;
        let bad_audio = root.join("audio.m4a");
        fs::write(&bad_audio, b"not audio").unwrap();
        let out2 = root.join("bad-audio.mp4");
        let args = MotionStudioManager::assemble_mp4_args(
            &frames,
            &out2,
            25,
            23,
            Some(&bad_audio),
            (64, 64),
        );
        assert!(
            MotionStudioManager::run_process(
                &ffmpeg,
                &args,
                &root,
                None,
                None,
                &Arc::new(AtomicBool::new(false)),
                "assembly",
                |_| {}
            )
            .await
            .is_err()
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn cancelling_an_assembly_stops_ffmpeg_and_leaves_no_child_behind() {
        let Some((ffmpeg, _)) = real_media_tools().await else {
            return;
        };
        let marker = format!("{}x{}", 301 + (std::process::id() % 50), 203);
        let args: Vec<OsString> = ["-v", "error", "-f", "lavfi", "-i"]
            .iter()
            .map(OsString::from)
            .chain([
                OsString::from(format!("testsrc=size={marker}:rate=30:duration=3600")),
                "-f".into(),
                "null".into(),
                "-".into(),
            ])
            .collect();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(700)).await;
            flag.store(true, Ordering::SeqCst);
        });
        let started = std::time::Instant::now();
        let result = MotionStudioManager::run_process(
            &ffmpeg,
            &args,
            Path::new("/"),
            None,
            None,
            &cancel,
            "assembly",
            |_| {},
        )
        .await;
        assert!(matches!(result, Err(AppError::Canceled)), "{result:?}");
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let alive = fs::read_dir("/proc")
            .unwrap()
            .filter_map(Result::ok)
            .any(|entry| {
                fs::read(entry.path().join("cmdline"))
                    .map(|bytes| String::from_utf8_lossy(&bytes).contains(&marker))
                    .unwrap_or(false)
            });
        assert!(!alive, "ffmpeg must not survive the cancellation");
    }

    #[tokio::test]
    async fn real_contact_sheet_is_a_png_grid_made_by_ffmpeg() {
        let Some((ffmpeg, _)) = real_media_tools().await else {
            return;
        };
        let root = std::env::temp_dir().join(format!("tod_cs_{}", Uuid::new_v4().simple()));
        let samples = root.join("amostras");
        make_frames(&ffmpeg, &samples, "160x90", 7).await;
        let out = root.join("contact-sheet.png");
        let args = MotionStudioManager::contact_sheet_args(&samples, &out, 7);
        MotionStudioManager::run_process(
            &ffmpeg,
            &args,
            &root,
            None,
            None,
            &Arc::new(AtomicBool::new(false)),
            "contact-sheet",
            |_| {},
        )
        .await
        .expect("contact sheet");
        let (w, h) = image::image_dimensions(&out).unwrap();
        assert!(
            w > 6 * 320 && h > 2 * 180,
            "{w}x{h}: 6 columns, 2 rows of 320px thumbs"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn assembly_with_audio_produces_h264_plus_aac_trimmed_to_the_video() {
        let Some((ffmpeg, ffprobe)) = real_media_tools().await else {
            return;
        };
        let root = std::env::temp_dir().join(format!("tod_audio_{}", Uuid::new_v4().simple()));
        let frames = root.join("frames");
        make_frames(&ffmpeg, &frames, "160x90", 25).await;
        let audio = root.join("faixa.m4a");
        let made = Command::new(&ffmpeg)
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=5",
                "-c:a",
                "aac",
            ])
            .arg(&audio)
            .output()
            .await
            .unwrap();
        assert!(made.status.success());
        let out = root.join("com-áudio.mp4");
        let args =
            MotionStudioManager::assemble_mp4_args(&frames, &out, 25, 23, Some(&audio), (160, 90));
        MotionStudioManager::run_process(
            &ffmpeg,
            &args,
            &root,
            None,
            None,
            &Arc::new(AtomicBool::new(false)),
            "assembly",
            |_| {},
        )
        .await
        .expect("assembly with audio");
        let streams = Command::new(&ffprobe)
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type,codec_name:format=duration",
                "-of",
                "json",
            ])
            .arg(&out)
            .output()
            .await
            .unwrap();
        let data: serde_json::Value = serde_json::from_slice(&streams.stdout).unwrap();
        let kinds: Vec<String> = data["streams"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                format!(
                    "{}:{}",
                    s["codec_type"].as_str().unwrap(),
                    s["codec_name"].as_str().unwrap()
                )
            })
            .collect();
        assert!(
            kinds.contains(&"video:h264".to_string()) && kinds.contains(&"audio:aac".to_string()),
            "{kinds:?}"
        );
        let duration: f64 = data["format"]["duration"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        assert!(
            (duration - 1.0).abs() < 0.15,
            "-shortest trims the 5 s track to the 1 s video: {duration}"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn audio_mix_args_volume_and_loop_contract() {
        let frames = Path::new("/f");
        let out = Path::new("/o.mp4");
        let a = Path::new("/a.m4a");
        let plain = strings(&MotionStudioManager::assemble_mp4_args(
            frames,
            out,
            30,
            23,
            Some(a),
            (100, 100),
        ));
        assert!(
            !plain.contains(&"-stream_loop".to_string()) && !plain.contains(&"-af".to_string())
        );
        let mixed = strings(&MotionStudioManager::assemble_mp4_args_mixed(
            frames,
            out,
            30,
            23,
            Some(AudioMix {
                path: a,
                volume: 0.5,
                loop_audio: true,
                start_sec: 0.0,
                duration_sec: None,
                fade_in_sec: 0.0,
                fade_out_sec: 0.0,
            }),
            (100, 100),
        ));
        let loop_at = mixed.iter().position(|x| x == "-stream_loop").unwrap();
        assert_eq!(mixed[loop_at + 1], "-1");
        assert_eq!(mixed[loop_at + 2], "-i");
        assert_eq!(
            mixed[loop_at + 3],
            "/a.m4a",
            "-stream_loop applies to the audio input only"
        );
        let af = mixed.iter().position(|x| x == "-af").unwrap();
        assert_eq!(mixed[af + 1], "volume=0.500");
        assert!(mixed.contains(&"-shortest".to_string()));
    }

    #[test]
    fn preview_validation_accepts_volume_and_loop_but_rejects_out_of_range() {
        let make = |volume: f32, looped: bool, duration_sec: Option<f32>, fade_in_sec: f32| {
            RenderMotionOptions {
            project_id: None,
            composition_json: serde_json::json!({
                "id": "c", "title": "t", "width": 640, "height": 360, "fps": 30, "duration_sec": 1.0,
                "background_color": "#000000", "scenes": [],
                "audio_track": {"file_path": "/x/a.m4a", "volume": volume, "loop_audio": looped, "duration_sec": duration_sec, "fade_in_sec": fade_in_sec}
            })
            .to_string(),
            source_json: None,
            output_filename: "a.mp4".into(),
            format: "mp4".into(),
            quality: "standard".into(),
            authored_json: None,
        }
        };
        assert!(MotionStudioManager::validate_options(&make(0.8, true, Some(0.8), 0.2)).is_ok());
        assert!(MotionStudioManager::validate_options(&make(1.5, false, None, 0.0)).is_err());
        assert!(MotionStudioManager::validate_options(&make(-0.1, false, None, 0.0)).is_err());
        assert!(MotionStudioManager::validate_options(&make(0.8, false, Some(1.1), 0.0)).is_err());
        assert!(MotionStudioManager::validate_options(&make(0.8, false, Some(0.5), 0.6)).is_err());
    }

    async fn mean_volume_db(ffmpeg: &Path, file: &Path) -> f64 {
        let out = Command::new(ffmpeg)
            .args(["-hide_banner", "-nostats", "-i"])
            .arg(file)
            .args(["-af", "volumedetect", "-vn", "-f", "null", "-"])
            .output()
            .await
            .unwrap();
        let text = String::from_utf8_lossy(&out.stderr).to_string();
        let line = text
            .lines()
            .find(|l| l.contains("mean_volume:"))
            .expect("volumedetect");
        line.split("mean_volume:")
            .nth(1)
            .unwrap()
            .trim()
            .trim_end_matches(" dB")
            .parse()
            .unwrap()
    }

    #[tokio::test]
    async fn real_assembly_applies_volume_and_loops_short_audio() {
        let Some((ffmpeg, ffprobe)) = real_media_tools().await else {
            return;
        };
        let root = std::env::temp_dir().join(format!("tod_mix_{}", Uuid::new_v4().simple()));
        let frames = root.join("frames");
        make_frames(&ffmpeg, &frames, "160x90", 50).await; // 2 s at 25 fps
        let audio = root.join("curta.m4a");
        let made = Command::new(&ffmpeg)
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.5",
                "-c:a",
                "aac",
            ])
            .arg(&audio)
            .output()
            .await
            .unwrap();
        assert!(made.status.success());
        let mut levels = vec![];
        for (name, volume) in [("full.mp4", 1.0f32), ("half.mp4", 0.5f32)] {
            let out = root.join(name);
            let args = MotionStudioManager::assemble_mp4_args_mixed(
                &frames,
                &out,
                25,
                23,
                Some(AudioMix {
                    path: &audio,
                    volume,
                    loop_audio: true,
                    start_sec: 0.0,
                    duration_sec: None,
                    fade_in_sec: 0.0,
                    fade_out_sec: 0.0,
                }),
                (160, 90),
            );
            MotionStudioManager::run_process(
                &ffmpeg,
                &args,
                &root,
                None,
                None,
                &Arc::new(AtomicBool::new(false)),
                "assembly",
                |_| {},
            )
            .await
            .expect("assembly");
            let probe = Command::new(&ffprobe)
                .args([
                    "-v",
                    "error",
                    "-select_streams",
                    "a:0",
                    "-show_entries",
                    "stream=duration",
                    "-of",
                    "csv=p=0",
                ])
                .arg(&out)
                .output()
                .await
                .unwrap();
            let audio_duration: f64 = String::from_utf8_lossy(&probe.stdout)
                .trim()
                .parse()
                .unwrap();
            assert!(
                audio_duration > 1.8,
                "0.5 s track looped to cover the 2 s video: {audio_duration}"
            );
            levels.push(mean_volume_db(&ffmpeg, &out).await);
        }
        eprintln!("mean_volume full/half: {levels:?}");
        let drop = levels[0] - levels[1];
        assert!(
            (drop - 6.0).abs() < 1.0,
            "volume=0.5 ≈ -6 dB, got {drop:.2} dB ({levels:?})"
        );
        let _ = fs::remove_dir_all(&root);
    }
}
