use crate::domain::{MotionComposition, RenderMotionOptions};
use crate::engines::ExternalToolManager;
use crate::error::{AppError, AppResult};
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub struct WebRenderer;

/// `KEEP_FRAMES=1` (or `true`) preserves intermediate frames for debugging.
pub(crate) fn keep_frames_requested() -> bool {
    matches!(
        std::env::var("KEEP_FRAMES").as_deref(),
        Ok("1") | Ok("true") | Ok("TRUE")
    )
}

/// Removes the intermediate frames directory after a validated successful render,
/// unless `KEEP_FRAMES` is set. Never called on failure paths.
///
/// Safety: only removes a real (non-symlink) directory whose name starts with `frames`.
/// A cleanup failure never invalidates the finished render; it is reported on stderr.
pub(crate) fn cleanup_frames_after_success(frames_dir: &Path) {
    if keep_frames_requested() {
        return;
    }
    let is_frames_name = frames_dir
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("frames"));
    let is_real_dir = std::fs::symlink_metadata(frames_dir)
        .map(|meta| meta.is_dir() && !meta.file_type().is_symlink())
        .unwrap_or(false);
    if !is_frames_name || !is_real_dir {
        eprintln!(
            "[renderer] cleanup ignorado: {} não é um diretório de frames temporários.",
            frames_dir.display()
        );
        return;
    }
    if let Err(error) = std::fs::remove_dir_all(frames_dir) {
        eprintln!(
            "[renderer] aviso: falha ao limpar frames em {}: {}",
            frames_dir.display(),
            error
        );
    }
}

/// Cleans frames only when the final render exists and is non-empty.
/// Returns `true` when the frames directory was removed.
pub(crate) fn cleanup_frames_if_output_valid(frames_dir: &Path, final_output: &Path) -> bool {
    let output_ok = std::fs::metadata(final_output)
        .map(|meta| meta.is_file() && meta.len() > 0)
        .unwrap_or(false);
    if !output_ok {
        return false;
    }
    cleanup_frames_after_success(frames_dir);
    !frames_dir.exists()
}

fn reserve_unique_output_path(output_dir: &Path, filename: &str) -> AppResult<PathBuf> {
    let requested = Path::new(filename);
    let stem = requested
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or_else(|| AppError::InvalidInput("Nome de exportação inválido.".into()))?;
    let extension = requested
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("mp4");

    for suffix in 0..10_000_u32 {
        let candidate_name = if suffix == 0 {
            format!("{}.{}", stem, extension)
        } else {
            format!("{} ({}).{}", stem, suffix, extension)
        };
        let candidate = output_dir.join(candidate_name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                drop(file);
                return Ok(candidate);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(AppError::Io(error)),
        }
    }

    Err(AppError::Creative(
        "Não foi possível reservar um nome de exportação exclusivo.".into(),
    ))
}

impl WebRenderer {
    /// Renders a MotionComposition to MP4 using the real deterministic HTML/Canvas headless engine
    pub async fn render_to_mp4<F>(
        options: &RenderMotionOptions,
        output_dir: &Path,
        cancel_token: Arc<AtomicBool>,
        progress_cb: F,
    ) -> AppResult<String>
    where
        F: Fn(f64) + Send + Sync + 'static,
    {
        // 1. Validate composition JSON
        let composition: MotionComposition = serde_json::from_str(&options.composition_json)
            .map_err(|e| AppError::Creative(format!("Composição Motion JSON inválida: {}", e)))?;

        if options.format != "mp4" {
            return Err(AppError::InvalidInput(
                "WebRenderer HTML/Canvas exporta MP4; selecione o backend legado para outro formato.".into(),
            ));
        }
        if !["draft", "standard", "high", "ultra"].contains(&options.quality.as_str()) {
            return Err(AppError::InvalidInput(
                "Qualidade de renderização inválida.".into(),
            ));
        }
        if composition.width < 320
            || composition.width > 3840
            || composition.height < 240
            || composition.height > 2160
            || !(15..=60).contains(&composition.fps)
            || !composition.duration_sec.is_finite()
            || !(0.5..=180.0).contains(&composition.duration_sec)
        {
            return Err(AppError::InvalidInput(
                "Resolução, FPS ou duração da composição está fora dos limites do WebRenderer."
                    .into(),
            ));
        }
        let expected_frames = (composition.duration_sec * composition.fps as f32).round() as u32;
        if expected_frames == 0
            || expected_frames > 10_800
            || (composition.duration_sec - expected_frames as f32 / composition.fps as f32).abs()
                > 0.5 / composition.fps as f32
            || u64::from(composition.width)
                * u64::from(composition.height)
                * u64::from(expected_frames)
                > 5_000_000_000
        {
            return Err(AppError::InvalidInput(
                "A composição excede o limite de frames/pixels ou não corresponde ao FPS.".into(),
            ));
        }

        let requested_filename = options.output_filename.trim();
        if requested_filename.is_empty()
            || requested_filename.contains('/')
            || requested_filename.contains('\\')
            || requested_filename == "."
            || requested_filename == ".."
        {
            return Err(AppError::InvalidInput(
                "Nome de exportação inválido; informe apenas o nome do arquivo.".into(),
            ));
        }
        if Path::new(requested_filename)
            .extension()
            .is_some_and(|extension| !extension.eq_ignore_ascii_case("mp4"))
        {
            return Err(AppError::InvalidInput(
                "O nome de exportação precisa terminar em .mp4.".into(),
            ));
        }

        std::fs::create_dir_all(output_dir)
            .map_err(|e| AppError::Creative(format!("Falha ao criar diretório de saída: {}", e)))?;

        // 2. Locate tools
        let node_path = ExternalToolManager::find_executable("node").ok_or_else(|| {
            AppError::Internal(
                "Runtime Node.js não foi encontrado no sistema para renderização HTML/Canvas."
                    .into(),
            )
        })?;

        let ffmpeg_path = ExternalToolManager::get_ffmpeg()?;

        let script_path = Self::find_motion_renderer_script().ok_or_else(|| {
            AppError::Internal(
                "Script do renderizador headless (scripts/motion_renderer.mjs) não foi localizado."
                    .into(),
            )
        })?;

        let normalized_filename = if Path::new(requested_filename).extension().is_some() {
            requested_filename.to_string()
        } else {
            format!("{}.mp4", requested_filename)
        };
        let target_path = reserve_unique_output_path(output_dir, &normalized_filename)?;

        // 3. Write validated composition to temporary file
        let run_id = uuid::Uuid::new_v4().to_string();
        let temp_comp_path = output_dir.join(format!("comp_{}.json", run_id));
        if let Err(error) = std::fs::write(&temp_comp_path, &options.composition_json) {
            let _ = std::fs::remove_file(&target_path);
            return Err(AppError::Creative(format!(
                "Falha ao salvar manifesto temporário da composição: {}",
                error
            )));
        }

        let frames_dir = output_dir.join(format!("frames_{}", run_id));
        if let Err(error) = std::fs::create_dir_all(&frames_dir) {
            let _ = std::fs::remove_file(&target_path);
            let _ = std::fs::remove_file(&temp_comp_path);
            return Err(AppError::Creative(format!(
                "Falha ao criar diretório temporário de frames: {}",
                error
            )));
        }

        let fps = composition.fps;

        let mut args = vec![
            script_path.to_string_lossy().to_string(),
            "--composition".to_string(),
            temp_comp_path.to_string_lossy().to_string(),
            "--output".to_string(),
            target_path.to_string_lossy().to_string(),
            "--frames-dir".to_string(),
            frames_dir.to_string_lossy().to_string(),
            "--fps".to_string(),
            fps.to_string(),
            "--quality".to_string(),
            options.quality.clone(),
            "--ffmpeg".to_string(),
            ffmpeg_path.to_string_lossy().to_string(),
        ];

        for asset_root in [
            crate::platform::PathManager::assets_dir(),
            crate::platform::PathManager::app_root_dir()
                .join("creative_assets")
                .join("images"),
        ] {
            args.push("--asset-root".to_string());
            args.push(asset_root.to_string_lossy().to_string());
        }

        let progress_ref = Arc::new(progress_cb);
        let progress_runner = progress_ref.clone();
        let diagnostics = Arc::new(Mutex::new(VecDeque::<String>::new()));
        let diagnostics_runner = diagnostics.clone();

        // 4. Run headless rendering with cancellation
        let run_res = ExternalToolManager::run_with_cancellation(
            &node_path,
            &args,
            cancel_token.clone(),
            move |line| {
                if line.starts_with("PROGRESS:") {
                    let json_part = &line["PROGRESS:".len()..];
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(json_part) {
                        if let Some(p) = v.get("progress").and_then(|val| val.as_f64()) {
                            progress_runner(p.clamp(0.0, 0.99));
                        }
                    }
                } else if !line.trim().is_empty() {
                    let sanitized = crate::utils::sanitize_error_text(line.trim());
                    let mut recent = diagnostics_runner.lock();
                    if recent.len() == 12 {
                        recent.pop_front();
                    }
                    recent.push_back(sanitized.chars().take(1000).collect());
                }
            },
        )
        .await;

        // Cleanup temporary composition file
        let _ = std::fs::remove_file(&temp_comp_path);

        if let Err(e) = run_res {
            // Frames are kept on failure for investigation; only the partial MP4 is removed.
            if target_path.exists() {
                let _ = std::fs::remove_file(&target_path);
            }
            let details = diagnostics
                .lock()
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n");
            let reason = if details.is_empty() {
                e.to_string()
            } else {
                format!("{}\n{}", e, details)
            };
            return Err(AppError::Creative(format!(
                "WebRenderer HTML/Canvas falhou. Verifique o runtime Playwright Chromium e os assets autorizados. {}",
                crate::utils::sanitize_error_text(&reason)
            )));
        }

        // 5. Verify target file
        if !target_path.is_file() {
            return Err(AppError::Creative(
                "Renderização finalizada mas arquivo MP4 não foi encontrado no disco.".into(),
            ));
        }

        let meta = std::fs::metadata(&target_path)?;
        if meta.len() == 0 {
            let _ = std::fs::remove_file(&target_path);
            return Err(AppError::Creative(
                "Renderização gerou um arquivo vazio corrompido.".into(),
            ));
        }

        let captured_frames = std::fs::read_dir(&frames_dir)
            .map_err(|e| {
                AppError::Creative(format!(
                    "Não foi possível validar os frames capturados: {}",
                    e
                ))
            })?
            .filter_map(Result::ok)
            .filter(|entry| {
                entry.file_name().to_string_lossy().starts_with("frame_")
                    && entry.file_name().to_string_lossy().ends_with(".png")
            })
            .count();
        if captured_frames != expected_frames as usize {
            let _ = std::fs::remove_file(&target_path);
            return Err(AppError::Creative(format!(
                "Captura HTML incompleta: esperado {} frames reais, recebidos {}.",
                expected_frames, captured_frames
            )));
        }

        // MP4 validated: frames are regenerable intermediates. Keep them only with KEEP_FRAMES=1.
        cleanup_frames_if_output_valid(&frames_dir, &target_path);

        progress_ref(1.0);
        Ok(target_path.to_string_lossy().to_string())
    }

    fn find_motion_renderer_script() -> Option<PathBuf> {
        // 1. Check current directory and parent
        if let Ok(cur) = std::env::current_dir() {
            let p = cur.join("scripts").join("motion_renderer.mjs");
            if p.is_file() {
                return Some(p);
            }
            if let Some(parent) = cur.parent() {
                let p = parent.join("scripts").join("motion_renderer.mjs");
                if p.is_file() {
                    return Some(p);
                }
            }
        }

        // 2. CARGO_MANIFEST_DIR (in tests or dev)
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        if let Some(parent) = manifest_dir.parent() {
            let p = parent.join("scripts").join("motion_renderer.mjs");
            if p.is_file() {
                return Some(p);
            }
        }
        let p_manifest = manifest_dir.join("scripts").join("motion_renderer.mjs");
        if p_manifest.is_file() {
            return Some(p_manifest);
        }

        // 3. Fallback relative to executable
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(parent) = exe_path.parent() {
                let p = parent.join("scripts").join("motion_renderer.mjs");
                if p.is_file() {
                    return Some(p);
                }
                if let Some(grandparent) = parent.parent() {
                    let p = grandparent.join("scripts").join("motion_renderer.mjs");
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }

        None
    }

    pub fn export_to_remotion_tsx(composition: &MotionComposition) -> String {
        format!(
            r#"// Generated by ToolsOnDesk Creative Studio
// Remotion Interoperability Export
import React from 'react';
import {{ Composition, Sequence, interpolate, useCurrentFrame, useVideoConfig }} from 'remotion';

export const ArceMotionComposition: React.FC = () => {{
  const frame = useCurrentFrame();
  const {{ fps, durationInFrames, width, height }} = useVideoConfig();

  return (
    <div style={{{{ flex: 1, backgroundColor: '{bg}', width, height, position: 'relative', overflow: 'hidden' }}}}>
      {{/* Scenes rendered as Remotion Sequences */}}
    </div>
  );
}};

export const RemotionRoot: React.FC = () => {{
  return (
    <Composition
      id="{id}"
      component={{ArceMotionComposition}}
      durationInFrames={{{duration_frames}}}
      fps={{{fps}}}
      width={{{width}}}
      height={{{height}}}
    />
  );
}};
"#,
            bg = composition.background_color,
            id = composition.id,
            duration_frames = (composition.duration_sec * composition.fps as f32) as u32,
            fps = composition.fps,
            width = composition.width,
            height = composition.height
        )
    }
}

#[cfg(test)]
mod frames_cleanup_tests {
    use super::{cleanup_frames_after_success, cleanup_frames_if_output_valid};
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    // KEEP_FRAMES is process-global: serialize every test that reads or writes it.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn sandbox(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tod_frames_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create sandbox");
        dir
    }

    fn make_frames(parent: &Path, name: &str) -> PathBuf {
        let frames = parent.join(name);
        std::fs::create_dir_all(&frames).expect("create frames dir");
        std::fs::write(frames.join("frame_000001.png"), b"x").expect("write frame");
        frames
    }

    fn make_output(parent: &Path, bytes: &[u8]) -> PathBuf {
        let out = parent.join("final.mp4");
        std::fs::write(&out, bytes).expect("write output");
        out
    }

    #[test]
    fn valid_output_removes_frames() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe { std::env::remove_var("KEEP_FRAMES") };
        let base = sandbox("ok");
        let frames = make_frames(&base, "frames_run1");
        let out = make_output(&base, b"video");
        assert!(cleanup_frames_if_output_valid(&frames, &out));
        assert!(!frames.exists());
        assert!(out.exists(), "final output must be preserved");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn keep_frames_preserves() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = sandbox("keep");
        let frames = make_frames(&base, "frames_run1");
        let out = make_output(&base, b"video");
        unsafe { std::env::set_var("KEEP_FRAMES", "1") };
        let removed = cleanup_frames_if_output_valid(&frames, &out);
        unsafe { std::env::remove_var("KEEP_FRAMES") };
        assert!(!removed);
        assert!(frames.exists(), "KEEP_FRAMES=1 must preserve frames");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn missing_or_empty_output_preserves_frames() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe { std::env::remove_var("KEEP_FRAMES") };
        let base = sandbox("noout");
        let frames = make_frames(&base, "frames_run1");

        // Failure path: no final output was produced.
        assert!(!cleanup_frames_if_output_valid(
            &frames,
            &base.join("final.mp4")
        ));
        assert!(frames.exists(), "missing output must preserve frames");

        let empty = make_output(&base, b"");
        assert!(!cleanup_frames_if_output_valid(&frames, &empty));
        assert!(frames.exists(), "empty output must preserve frames");

        // A directory is not a valid final file either.
        assert!(!cleanup_frames_if_output_valid(&frames, &base));
        assert!(frames.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn non_frames_directory_is_refused() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe { std::env::remove_var("KEEP_FRAMES") };
        let base = sandbox("guard");
        let other = make_frames(&base, "exports_final");
        cleanup_frames_after_success(&other);
        assert!(other.join("frame_000001.png").exists());
        // Nonexistent path must not panic.
        cleanup_frames_after_success(&base.join("frames_missing"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_is_refused_and_target_untouched() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe { std::env::remove_var("KEEP_FRAMES") };
        let base = sandbox("symlink");
        let real = make_frames(&base, "precious");
        let link = base.join("frames_link");
        std::os::unix::fs::symlink(&real, &link).expect("symlink");
        cleanup_frames_after_success(&link);
        assert!(
            real.join("frame_000001.png").exists(),
            "symlink target must survive"
        );
        assert!(link.exists(), "symlink itself must be left alone");
        let _ = std::fs::remove_dir_all(&base);
    }
}
