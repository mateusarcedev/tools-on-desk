use crate::domain::{
    AudioConvertOptions, AudioTrimOptions, DownloadOptions, ErrorLogEntry, HistoryEntry,
    ImageConvertOptions, ImagesToPdfOptions, PdfCompressOptions, PdfMergeOptions,
    PdfOrganizeOptions, PdfSplitOptions, PdfToDocxOptions, PosterOptions, RenderMotionOptions,
    Task, TaskStatus, VideoCompressOptions, VideoConvertOptions, VideoExtractAudioOptions,
    VideoExtractFrameOptions, VideoTrimOptions, WordToPdfOptions,
};
use crate::engines::{
    AudioEngine, DocumentEngine, DownloadEngine, ImageEngine, MotionStudioManager, PosterEngine,
    VideoEngine,
};
use crate::error::{AppError, AppResult};
use crate::storage::Db;
use chrono::{Local, Utc};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tauri::{AppHandle, Emitter};
use tokio::sync::{Semaphore, mpsc};
use uuid::Uuid;

pub enum TaskJob {
    Poster(PosterOptions),
    ConvertImages(ImageConvertOptions),
    ImagesToPdf(ImagesToPdfOptions),
    AudioConvert(AudioConvertOptions),
    AudioTrim(AudioTrimOptions),
    VideoConvert(VideoConvertOptions),
    VideoCompress(VideoCompressOptions),
    VideoTrim(VideoTrimOptions),
    VideoExtractAudio(VideoExtractAudioOptions),
    VideoExtractFrame(VideoExtractFrameOptions),
    DownloadMedia(DownloadOptions),
    // Document Jobs
    PdfMerge(PdfMergeOptions),
    PdfSplit(PdfSplitOptions),
    PdfOrganize(PdfOrganizeOptions),
    PdfCompress(PdfCompressOptions),
    WordToPdf(WordToPdfOptions),
    PdfToDocx(PdfToDocxOptions),
    MotionRender(RenderMotionOptions),
}

#[derive(Clone)]
pub struct TaskManager {
    db: Db,
    app_handle: Option<AppHandle>,
    cancel_tokens: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    concurrency_limit: Arc<AtomicUsize>,
    job_tx: mpsc::UnboundedSender<(Task, TaskJob)>,
}

impl TaskManager {
    pub fn new(db: Db, app_handle: Option<AppHandle>) -> Self {
        let (job_tx, mut job_rx) = mpsc::unbounded_channel::<(Task, TaskJob)>();
        let cancel_tokens = Arc::new(Mutex::new(HashMap::new()));
        let concurrency_limit = Arc::new(AtomicUsize::new(2));

        let db_clone = db.clone();
        let app_handle_clone = app_handle.clone();
        let cancel_tokens_clone = cancel_tokens.clone();
        let concurrency_clone = concurrency_limit.clone();

        // Background worker loop
        tauri::async_runtime::spawn(async move {
            let semaphore = Arc::new(Semaphore::new(concurrency_clone.load(Ordering::SeqCst)));

            while let Some((task, job)) = job_rx.recv().await {
                let permit = match semaphore.clone().acquire_owned().await {
                    Ok(p) => p,
                    Err(_) => break,
                };

                let db = db_clone.clone();
                let app = app_handle_clone.clone();
                let tokens = cancel_tokens_clone.clone();
                let task_id = task.id.clone();

                let cancel_flag = Arc::new(AtomicBool::new(false));
                {
                    tokens.lock().insert(task_id.clone(), cancel_flag.clone());
                }

                tauri::async_runtime::spawn(async move {
                    let _permit = permit;

                    // Update status to processing
                    let _ =
                        db.update_task_status(&task_id, TaskStatus::Processing, 0.0, None, None);
                    if let Some(ref a) = app {
                        let _ = a.emit(
                            "task-status-changed",
                            serde_json::json!({
                                "id": task_id,
                                "status": "processing",
                                "progress": 0.0
                            }),
                        );
                    }

                    let task_id_for_prog = task_id.clone();
                    let db_for_prog = db.clone();
                    let app_for_prog = app.clone();
                    let cancel_check = cancel_flag.clone();

                    let progress_cb = move |p: f64| {
                        let _ = db_for_prog.update_task_progress(&task_id_for_prog, p);
                        if let Some(ref a) = app_for_prog {
                            let _ = a.emit(
                                "task-progress",
                                serde_json::json!({
                                    "id": task_id_for_prog,
                                    "progress": p
                                }),
                            );
                        }
                    };

                    // Run the actual job
                    let result: AppResult<String> = match job {
                        TaskJob::Poster(opts) => {
                            if cancel_check.load(Ordering::SeqCst) {
                                Err(AppError::Canceled)
                            } else {
                                tauri::async_runtime::spawn_blocking(move || {
                                    PosterEngine::generate_pdf(&opts, progress_cb)
                                })
                                .await
                                .map_err(|e| AppError::Internal(e.to_string()))
                                .and_then(|r| r)
                            }
                        }
                        TaskJob::ConvertImages(opts) => {
                            if cancel_check.load(Ordering::SeqCst) {
                                Err(AppError::Canceled)
                            } else {
                                tauri::async_runtime::spawn_blocking(move || {
                                    let res = ImageEngine::convert_batch(&opts, progress_cb)?;
                                    Ok(format!("{} imagens convertidas", res.len()))
                                })
                                .await
                                .map_err(|e| AppError::Internal(e.to_string()))
                                .and_then(|r| r)
                            }
                        }
                        TaskJob::ImagesToPdf(opts) => {
                            if cancel_check.load(Ordering::SeqCst) {
                                Err(AppError::Canceled)
                            } else {
                                tauri::async_runtime::spawn_blocking(move || {
                                    ImageEngine::images_to_pdf(&opts, progress_cb)
                                })
                                .await
                                .map_err(|e| AppError::Internal(e.to_string()))
                                .and_then(|r| r)
                            }
                        }
                        TaskJob::AudioConvert(opts) => {
                            AudioEngine::convert(&opts, cancel_check.clone(), progress_cb).await
                        }
                        TaskJob::AudioTrim(opts) => {
                            AudioEngine::trim(&opts, cancel_check.clone(), progress_cb).await
                        }
                        TaskJob::VideoConvert(opts) => {
                            VideoEngine::convert(&opts, cancel_check.clone(), progress_cb).await
                        }
                        TaskJob::VideoCompress(opts) => {
                            VideoEngine::compress(&opts, cancel_check.clone(), progress_cb).await
                        }
                        TaskJob::VideoTrim(opts) => {
                            VideoEngine::trim(&opts, cancel_check.clone(), progress_cb).await
                        }
                        TaskJob::VideoExtractAudio(opts) => {
                            AudioEngine::extract_audio_from_video(
                                &opts,
                                cancel_check.clone(),
                                progress_cb,
                            )
                            .await
                        }
                        TaskJob::VideoExtractFrame(opts) => VideoEngine::extract_frame(&opts).await,
                        TaskJob::DownloadMedia(opts) => {
                            DownloadEngine::download(&opts, cancel_check.clone(), progress_cb).await
                        }
                        TaskJob::PdfMerge(opts) => {
                            if cancel_check.load(Ordering::SeqCst) {
                                Err(AppError::Canceled)
                            } else {
                                tauri::async_runtime::spawn_blocking(move || {
                                    let res = DocumentEngine::merge_pdfs(&opts)?;
                                    Ok(res.output_path)
                                })
                                .await
                                .map_err(|e| AppError::Internal(e.to_string()))
                                .and_then(|r| r)
                            }
                        }
                        TaskJob::PdfSplit(opts) => {
                            if cancel_check.load(Ordering::SeqCst) {
                                Err(AppError::Canceled)
                            } else {
                                tauri::async_runtime::spawn_blocking(move || {
                                    let files = DocumentEngine::split_pdf(&opts)?;
                                    Ok(format!("{} arquivo(s) gerado(s)", files.len()))
                                })
                                .await
                                .map_err(|e| AppError::Internal(e.to_string()))
                                .and_then(|r| r)
                            }
                        }
                        TaskJob::PdfOrganize(opts) => {
                            if cancel_check.load(Ordering::SeqCst) {
                                Err(AppError::Canceled)
                            } else {
                                tauri::async_runtime::spawn_blocking(move || {
                                    let res = DocumentEngine::organize_pdf(&opts)?;
                                    Ok(res.output_path)
                                })
                                .await
                                .map_err(|e| AppError::Internal(e.to_string()))
                                .and_then(|r| r)
                            }
                        }
                        TaskJob::PdfCompress(opts) => {
                            if cancel_check.load(Ordering::SeqCst) {
                                Err(AppError::Canceled)
                            } else {
                                tauri::async_runtime::spawn_blocking(move || {
                                    let res = DocumentEngine::compress_pdf(&opts)?;
                                    Ok(res.output_path)
                                })
                                .await
                                .map_err(|e| AppError::Internal(e.to_string()))
                                .and_then(|r| r)
                            }
                        }
                        TaskJob::WordToPdf(opts) => {
                            if cancel_check.load(Ordering::SeqCst) {
                                Err(AppError::Canceled)
                            } else {
                                tauri::async_runtime::spawn_blocking(move || {
                                    let res = DocumentEngine::convert_word_to_pdf(&opts)?;
                                    Ok(res.output_path)
                                })
                                .await
                                .map_err(|e| AppError::Internal(e.to_string()))
                                .and_then(|r| r)
                            }
                        }
                        TaskJob::PdfToDocx(opts) => {
                            if cancel_check.load(Ordering::SeqCst) {
                                Err(AppError::Canceled)
                            } else {
                                tauri::async_runtime::spawn_blocking(move || {
                                    let res = DocumentEngine::convert_pdf_to_docx(&opts)?;
                                    Ok(res.output_path)
                                })
                                .await
                                .map_err(|e| AppError::Internal(e.to_string()))
                                .and_then(|r| r)
                            }
                        }
                        TaskJob::MotionRender(opts) => {
                            let output_dir = task
                                .target_path
                                .as_deref()
                                .map(std::path::PathBuf::from)
                                .unwrap_or_else(|| {
                                    crate::platform::PathManager::projects_dir()
                                        .join("motion-exports")
                                });
                            MotionStudioManager::render_to_mp4(
                                &opts,
                                &output_dir,
                                db.clone(),
                                app.clone(),
                                cancel_check.clone(),
                                progress_cb,
                            )
                            .await
                        }
                    };

                    let now = Local::now().format("%d %b, %H:%M").to_string();

                    match result {
                        Ok(target_file) => {
                            let _ = db.update_task_status(
                                &task_id,
                                TaskStatus::Done,
                                1.0,
                                None,
                                Some(&now),
                            );

                            let size_str = if let Ok(metadata) = std::fs::metadata(&target_file) {
                                format!("{:.1} MB", metadata.len() as f64 / (1024.0 * 1024.0))
                            } else {
                                task.size_mb
                                    .map(|s| format!("{:.1} MB", s))
                                    .unwrap_or_else(|| "—".into())
                            };

                            let history_entry = HistoryEntry {
                                id: task_id.clone(),
                                name: task.name.clone(),
                                op: task.op.clone(),
                                mod_name: task.mod_name.clone(),
                                status: "Concluído".to_string(),
                                date: now,
                                size: size_str,
                                file_path: Some(target_file),
                                error: None,
                            };
                            let _ = db.insert_history(&history_entry);

                            if let Some(ref a) = app {
                                let _ = a.emit(
                                    "task-completed",
                                    serde_json::json!({
                                        "id": task_id,
                                        "status": "done",
                                        "progress": 1.0
                                    }),
                                );
                            }
                        }
                        Err(AppError::Canceled) => {
                            let _ = db.update_task_status(
                                &task_id,
                                TaskStatus::Canceled,
                                0.0,
                                Some("Cancelado pelo usuário"),
                                Some(&now),
                            );
                            if let Some(ref a) = app {
                                let _ = a.emit(
                                    "task-status-changed",
                                    serde_json::json!({
                                        "id": task_id,
                                        "status": "canceled",
                                        "error": "Cancelado pelo usuário"
                                    }),
                                );
                            }
                        }
                        Err(err) => {
                            let err_msg = err.to_string();
                            let err_code = err.error_code();
                            let user_msg = err.user_friendly_message();

                            let _ = db.update_task_status(
                                &task_id,
                                TaskStatus::Failed,
                                0.0,
                                Some(&err_msg),
                                Some(&now),
                            );

                            let history_entry = HistoryEntry {
                                id: task_id.clone(),
                                name: task.name.clone(),
                                op: task.op.clone(),
                                mod_name: task.mod_name.clone(),
                                status: "Erro".to_string(),
                                date: now,
                                size: "—".to_string(),
                                file_path: None,
                                error: Some(err_msg.clone()),
                            };
                            let _ = db.insert_history(&history_entry);

                            // Persistent registration in Central de Erros e Diagnósticos
                            let error_entry = ErrorLogEntry {
                                id: format!(
                                    "ERR-{}",
                                    Uuid::new_v4().to_string()[..8].to_uppercase()
                                ),
                                created_at: Utc::now().to_rfc3339(),
                                severity: "ERROR".to_string(),
                                source: "TASK".to_string(),
                                module: task.mod_name.clone(),
                                operation: task.op.clone(),
                                task_id: Some(task_id.clone()),
                                error_code: err_code.to_string(),
                                user_message: user_msg,
                                technical_details: Some(err_msg.clone()),
                                sanitized_stack: None,
                                status: "UNRESOLVED".to_string(),
                                app_version: env!("CARGO_PKG_VERSION").to_string(),
                                resolved_at: None,
                            };
                            let _ = db.insert_error_log(&error_entry);

                            if let Some(ref a) = app {
                                let _ = a.emit("error-log-created", &error_entry);
                                let _ = a.emit(
                                    "task-status-changed",
                                    serde_json::json!({
                                        "id": task_id,
                                        "status": "failed",
                                        "error": err_msg
                                    }),
                                );
                            }
                        }
                    }

                    tokens.lock().remove(&task_id);
                });
            }
        });

        Self {
            db,
            app_handle,
            cancel_tokens,
            concurrency_limit,
            job_tx,
        }
    }

    pub fn set_app_handle(&mut self, app_handle: AppHandle) {
        self.app_handle = Some(app_handle);
    }

    pub fn enqueue_task(&self, task: Task, job: TaskJob) -> AppResult<()> {
        self.db.insert_task(&task)?;

        if let Some(ref a) = self.app_handle {
            let _ = a.emit("task-created", &task);
        }

        self.job_tx
            .send((task, job))
            .map_err(|_| AppError::Internal("Fila de processamento encerrada".into()))?;

        Ok(())
    }

    pub fn submit_task(&self, task: Task, job: TaskJob) -> AppResult<()> {
        self.enqueue_task(task, job)
    }

    pub fn cancel_task(&self, id: &str) -> AppResult<()> {
        if let Some(token) = self.cancel_tokens.lock().get(id) {
            token.store(true, Ordering::SeqCst);
        }

        let now = Local::now().format("%d %b, %H:%M").to_string();
        self.db.update_task_status(
            id,
            TaskStatus::Canceled,
            0.0,
            Some("Cancelado pelo usuário"),
            Some(&now),
        )?;

        if let Some(ref a) = self.app_handle {
            let _ = a.emit(
                "task-status-changed",
                serde_json::json!({
                    "id": id,
                    "status": "canceled",
                    "error": "Cancelado pelo usuário"
                }),
            );
        }

        Ok(())
    }

    pub fn retry_task(&self, id: &str) -> AppResult<()> {
        let task_opt = self.db.get_task(id)?;
        if let Some(task) = task_opt {
            let options_json = task.options_json.clone().unwrap_or_default();
            let job = match task.mod_name.as_str() {
                "posters" => {
                    let opts: PosterOptions = serde_json::from_str(&options_json)
                        .map_err(|e| AppError::InvalidInput(format!("Opções inválidas: {}", e)))?;
                    TaskJob::Poster(opts)
                }
                "images" => {
                    if task.op.contains("PDF") {
                        let opts: ImagesToPdfOptions = serde_json::from_str(&options_json)
                            .map_err(|e| {
                                AppError::InvalidInput(format!("Opções inválidas: {}", e))
                            })?;
                        TaskJob::ImagesToPdf(opts)
                    } else {
                        let opts: ImageConvertOptions = serde_json::from_str(&options_json)
                            .map_err(|e| {
                                AppError::InvalidInput(format!("Opções inválidas: {}", e))
                            })?;
                        TaskJob::ConvertImages(opts)
                    }
                }
                "audio" => {
                    if task.op.contains("Corte") {
                        let opts: AudioTrimOptions =
                            serde_json::from_str(&options_json).map_err(|e| {
                                AppError::InvalidInput(format!("Opções inválidas: {}", e))
                            })?;
                        TaskJob::AudioTrim(opts)
                    } else {
                        let opts: AudioConvertOptions = serde_json::from_str(&options_json)
                            .map_err(|e| {
                                AppError::InvalidInput(format!("Opções inválidas: {}", e))
                            })?;
                        TaskJob::AudioConvert(opts)
                    }
                }
                "video" => {
                    if task.op.contains("Comprimir") {
                        let opts: VideoCompressOptions = serde_json::from_str(&options_json)
                            .map_err(|e| {
                                AppError::InvalidInput(format!("Opções inválidas: {}", e))
                            })?;
                        TaskJob::VideoCompress(opts)
                    } else if task.op.contains("Corte") {
                        let opts: VideoTrimOptions =
                            serde_json::from_str(&options_json).map_err(|e| {
                                AppError::InvalidInput(format!("Opções inválidas: {}", e))
                            })?;
                        TaskJob::VideoTrim(opts)
                    } else if task.op.contains("Extrair áudio") {
                        let opts: VideoExtractAudioOptions = serde_json::from_str(&options_json)
                            .map_err(|e| {
                                AppError::InvalidInput(format!("Opções inválidas: {}", e))
                            })?;
                        TaskJob::VideoExtractAudio(opts)
                    } else {
                        let opts: VideoConvertOptions = serde_json::from_str(&options_json)
                            .map_err(|e| {
                                AppError::InvalidInput(format!("Opções inválidas: {}", e))
                            })?;
                        TaskJob::VideoConvert(opts)
                    }
                }
                "downloads" => {
                    let opts: DownloadOptions = serde_json::from_str(&options_json)
                        .map_err(|e| AppError::InvalidInput(format!("Opções inválidas: {}", e)))?;
                    TaskJob::DownloadMedia(opts)
                }
                "documents" => {
                    if task.op.contains("Unir") {
                        let opts: PdfMergeOptions =
                            serde_json::from_str(&options_json).map_err(|e| {
                                AppError::InvalidInput(format!("Opções inválidas: {}", e))
                            })?;
                        TaskJob::PdfMerge(opts)
                    } else if task.op.contains("Dividir") {
                        let opts: PdfSplitOptions =
                            serde_json::from_str(&options_json).map_err(|e| {
                                AppError::InvalidInput(format!("Opções inválidas: {}", e))
                            })?;
                        TaskJob::PdfSplit(opts)
                    } else if task.op.contains("Organizar") {
                        let opts: PdfOrganizeOptions = serde_json::from_str(&options_json)
                            .map_err(|e| {
                                AppError::InvalidInput(format!("Opções inválidas: {}", e))
                            })?;
                        TaskJob::PdfOrganize(opts)
                    } else if task.op.contains("Comprimir") {
                        let opts: PdfCompressOptions = serde_json::from_str(&options_json)
                            .map_err(|e| {
                                AppError::InvalidInput(format!("Opções inválidas: {}", e))
                            })?;
                        TaskJob::PdfCompress(opts)
                    } else if task.op.contains("Word para PDF") {
                        let opts: WordToPdfOptions =
                            serde_json::from_str(&options_json).map_err(|e| {
                                AppError::InvalidInput(format!("Opções inválidas: {}", e))
                            })?;
                        TaskJob::WordToPdf(opts)
                    } else if task.op.contains("PDF para Word") {
                        let opts: PdfToDocxOptions =
                            serde_json::from_str(&options_json).map_err(|e| {
                                AppError::InvalidInput(format!("Opções inválidas: {}", e))
                            })?;
                        TaskJob::PdfToDocx(opts)
                    } else {
                        return Err(AppError::InvalidInput(
                            "Operação de documento não suportada para repetição".into(),
                        ));
                    }
                }
                "creative_motion" => {
                    let opts: RenderMotionOptions =
                        serde_json::from_str(&options_json).map_err(|e| {
                            AppError::InvalidInput(format!("Opções MOTION inválidas: {e}"))
                        })?;
                    TaskJob::MotionRender(opts)
                }
                _ => {
                    return Err(AppError::InvalidInput(
                        "Tipo de tarefa não suportado para repetição".into(),
                    ));
                }
            };

            let updated_task = Task {
                status: TaskStatus::Waiting,
                progress: 0.0,
                error: None,
                ..task
            };

            let _ = self
                .db
                .update_task_status(id, TaskStatus::Waiting, 0.0, None, None);
            if let Some(ref a) = self.app_handle {
                let _ = a.emit(
                    "task-status-changed",
                    serde_json::json!({
                        "id": id,
                        "status": "waiting",
                        "progress": 0.0
                    }),
                );
            }

            self.job_tx
                .send((updated_task, job))
                .map_err(|_| AppError::Internal("Fila de processamento encerrada".into()))?;
        }

        Ok(())
    }
}
