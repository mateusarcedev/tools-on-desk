use crate::domain::{
    CreateProjectPayload, CreativeAsset, CreativeGenerationHistoryEntry, CreativeProject,
    CreativeSkill, CreativeTemplate, GenerationMetadata, ImageEditOptions, ImageEditResult,
    ImageModelCapabilities, MotionAnimation, MotionComposition, MotionLayer, MotionScene,
    NvidiaImageGenOptions, NvidiaImageGenResult, NvidiaKeyStatus, NvidiaModelInfo,
    NvidiaVideoGenOptions, NvidiaVideoGenResult, OpenCodeStatus, ProcessedReference,
    ReferencePurpose, RenderMotionOptions, TemplateParameter,
};
use crate::domain::{Task, TaskStatus};
use crate::engines::agents::ExecuteAgentPromptPayload;
use crate::engines::{
    AgentInfo, AgentManager, EnhancePromptResult, ImageEngine, MotionBriefing, MotionDirector,
    MotionEngine, MotionStudioManager, NvidiaAIProvider, NvidiaValidationResult, OpenCodeManager,
    ReferenceEngine, SkillManager,
};
use crate::error::AppError;
use crate::storage::Db;
use crate::tasks::{TaskJob, TaskManager};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};

fn get_app_data_path(_app: &AppHandle) -> PathBuf {
    crate::utils::PathManager::app_root_dir()
}

fn get_export_path(app: &AppHandle) -> PathBuf {
    let export_dir = crate::utils::PathManager::default_export_folder(app).join("Creative");
    let _ = std::fs::create_dir_all(&export_dir);
    export_dir
}

// --------------------------------------------------------------------------
// NVIDIA KEY & PROVIDER COMMANDS
// --------------------------------------------------------------------------

#[tauri::command]
pub async fn save_nvidia_key(app: AppHandle, key: String) -> Result<(), AppError> {
    let app_data = get_app_data_path(&app);
    NvidiaAIProvider::save_api_key(&app_data, &key)?;
    Ok(())
}

#[tauri::command]
pub async fn get_nvidia_key_status(app: AppHandle) -> Result<NvidiaKeyStatus, AppError> {
    let app_data = get_app_data_path(&app);
    let status = NvidiaAIProvider::get_key_status(&app_data)?;
    Ok(status)
}

#[tauri::command]
pub async fn validate_nvidia_key(
    app: AppHandle,
    key: Option<String>,
) -> Result<NvidiaValidationResult, AppError> {
    let app_data = get_app_data_path(&app);
    let res = NvidiaAIProvider::validate_key(&app_data, key.as_deref()).await?;
    Ok(res)
}

#[tauri::command]
pub fn list_nvidia_models() -> Result<Vec<NvidiaModelInfo>, AppError> {
    Ok(NvidiaAIProvider::list_available_models())
}

#[tauri::command]
pub async fn generate_ai_image(
    app: AppHandle,
    db: State<'_, Db>,
    options: NvidiaImageGenOptions,
) -> Result<NvidiaImageGenResult, AppError> {
    let app_data = get_app_data_path(&app);
    let output_dir = app_data.join("creative_assets").join("images");
    let _ = std::fs::create_dir_all(&output_dir);

    let res = NvidiaAIProvider::generate_image(&app_data, options.clone(), &output_dir).await?;

    // Record into generation history
    for path in &res.image_paths {
        let entry = CreativeGenerationHistoryEntry {
            id: uuid::Uuid::new_v4().to_string(),
            project_id: None,
            provider: "nvidia".into(),
            model: res.model_id.clone(),
            modality: "image".into(),
            prompt: res.prompt.clone(),
            negative_prompt: options.negative_prompt.clone(),
            parameters_json: Some(serde_json::to_string(&options).unwrap_or_default()),
            output_path: Some(path.clone()),
            duration_ms: res.duration_ms,
            status: "success".into(),
            error: None,
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        let _ = db.insert_generation_history(&entry);

        // Also add to creative assets
        if let Ok(meta) = std::fs::metadata(path) {
            let asset = CreativeAsset {
                id: uuid::Uuid::new_v4().to_string(),
                project_id: None,
                name: Path::new(path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image.png")
                    .into(),
                asset_type: "image".into(),
                file_path: path.clone(),
                file_size_bytes: meta.len(),
                width: Some(options.width),
                height: Some(options.height),
                duration_sec: None,
                mime_type: Some("image/png".into()),
                created_at: chrono::Utc::now().to_rfc3339(),
            };
            let _ = db.insert_creative_asset(&asset);
        }
    }

    Ok(res)
}

#[tauri::command]
pub async fn generate_ai_video(
    app: AppHandle,
    db: State<'_, Db>,
    options: NvidiaVideoGenOptions,
) -> Result<NvidiaVideoGenResult, AppError> {
    let app_data = get_app_data_path(&app);
    let output_dir = app_data.join("creative_assets").join("videos");
    let _ = std::fs::create_dir_all(&output_dir);

    let res = NvidiaAIProvider::generate_video(&app_data, options.clone(), &output_dir).await?;

    let entry = CreativeGenerationHistoryEntry {
        id: uuid::Uuid::new_v4().to_string(),
        project_id: None,
        provider: "nvidia".into(),
        model: res.model_id.clone(),
        modality: "video".into(),
        prompt: options.prompt.clone(),
        negative_prompt: None,
        parameters_json: Some(serde_json::to_string(&options).unwrap_or_default()),
        output_path: Some(res.video_path.clone()),
        duration_ms: (res.duration_sec * 1000) as u64,
        status: "success".into(),
        error: None,
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    let _ = db.insert_generation_history(&entry);

    Ok(res)
}

#[tauri::command]
pub async fn generate_creative_plan(
    app: AppHandle,
    prompt: String,
    project_type: String,
    style: String,
    skill_ids: Vec<String>,
) -> Result<String, AppError> {
    let app_data = get_app_data_path(&app);
    let skill_mgr = SkillManager::new();
    let mut skills = Vec::new();
    for id in &skill_ids {
        if let Some(s) = skill_mgr.get_skill(id) {
            skills.push(s);
        }
    }
    if skills.is_empty() {
        skills = skill_mgr.list_skills(None, None);
    }

    let plan = NvidiaAIProvider::generate_creative_plan(
        &app_data,
        &prompt,
        &project_type,
        &style,
        &skills,
    )
    .await?;
    Ok(plan)
}

// --------------------------------------------------------------------------
// SKILLS & OPENCODE COMMANDS
// --------------------------------------------------------------------------

#[tauri::command]
pub fn get_creative_skills(
    category: Option<String>,
    query: Option<String>,
) -> Result<Vec<CreativeSkill>, AppError> {
    let skill_mgr = SkillManager::new();
    Ok(skill_mgr.list_skills(category.as_deref(), query.as_deref()))
}

#[tauri::command]
pub fn get_creative_skill_by_id(id: String) -> Result<Option<CreativeSkill>, AppError> {
    let skill_mgr = SkillManager::new();
    Ok(skill_mgr.get_skill(&id))
}

#[tauri::command]
pub fn toggle_creative_skill(id: String, enabled: bool) -> Result<bool, AppError> {
    let skill_mgr = SkillManager::new();
    skill_mgr.toggle_skill(&id, enabled)
}

#[tauri::command]
pub async fn get_opencode_status(app: AppHandle) -> Result<OpenCodeStatus, AppError> {
    let app_data = get_app_data_path(&app);
    let status = OpenCodeManager::check_status(&app_data).await;
    Ok(status)
}

// --------------------------------------------------------------------------
// PROJECT WORKSPACE & ASSET CRUD
// --------------------------------------------------------------------------

#[tauri::command]
pub fn create_creative_project(
    db: State<'_, Db>,
    payload: CreateProjectPayload,
) -> Result<CreativeProject, AppError> {
    let now = chrono::Utc::now().to_rfc3339();
    let project = CreativeProject {
        id: uuid::Uuid::new_v4().to_string(),
        title: payload.title,
        project_type: payload.project_type,
        aspect_ratio: payload.aspect_ratio,
        width: payload.width,
        height: payload.height,
        fps: payload.fps,
        duration_sec: payload.duration_sec,
        prompt: payload.prompt,
        style: payload.style,
        model: payload.model,
        skills_used: payload.skills_used,
        data_json: payload.data_json,
        output_path: None,
        thumbnail_path: None,
        status: "draft".into(),
        created_at: now.clone(),
        updated_at: now,
    };
    db.insert_creative_project(&project)?;
    Ok(project)
}

#[tauri::command]
pub fn get_creative_project(
    db: State<'_, Db>,
    id: String,
) -> Result<Option<CreativeProject>, AppError> {
    let project = db.get_creative_project(&id)?;
    Ok(project)
}

#[tauri::command]
pub fn list_creative_projects(
    db: State<'_, Db>,
    project_type: Option<String>,
) -> Result<Vec<CreativeProject>, AppError> {
    let list = db.list_creative_projects(project_type.as_deref())?;
    Ok(list)
}

#[tauri::command]
pub fn update_creative_project(
    db: State<'_, Db>,
    project: CreativeProject,
) -> Result<(), AppError> {
    db.update_creative_project(&project)?;
    Ok(())
}

#[tauri::command]
pub fn delete_creative_project(db: State<'_, Db>, id: String) -> Result<(), AppError> {
    db.delete_creative_project(&id)?;
    Ok(())
}

#[tauri::command]
pub fn list_creative_assets(
    db: State<'_, Db>,
    project_id: Option<String>,
) -> Result<Vec<CreativeAsset>, AppError> {
    let list = db.list_creative_assets(project_id.as_deref())?;
    Ok(list)
}

fn copy_asset_to_root(
    source: &Path,
    asset_root: &Path,
    asset_id: &str,
) -> Result<PathBuf, AppError> {
    if !source.is_file() {
        return Err(AppError::InvalidInput(format!(
            "Arquivo de asset não encontrado: {}",
            source.display()
        )));
    }
    if asset_id.is_empty()
        || !asset_id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-')
    {
        return Err(AppError::InvalidInput(
            "Identificador de asset inválido.".into(),
        ));
    }

    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| {
            !extension.is_empty()
                && extension.len() <= 10
                && extension
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric())
        })
        .map(|extension| format!(".{}", extension.to_ascii_lowercase()))
        .unwrap_or_default();
    std::fs::create_dir_all(asset_root)?;
    let destination = asset_root.join(format!("{}{}", asset_id, extension));
    std::fs::copy(source, &destination).map_err(|error| {
        AppError::Io(std::io::Error::new(
            error.kind(),
            format!(
                "Falha ao copiar asset para o armazenamento do ToolsOnDesk: {}",
                error
            ),
        ))
    })?;
    Ok(destination)
}

fn ensure_managed_asset(source: &Path) -> Result<PathBuf, AppError> {
    let canonical_source = source
        .canonicalize()
        .map_err(|error| AppError::InvalidInput(format!("Asset não encontrado: {}", error)))?;
    let generated_images = crate::platform::PathManager::app_root_dir()
        .join("creative_assets")
        .join("images");
    for root in [crate::platform::PathManager::assets_dir(), generated_images] {
        if let Ok(canonical_root) = root.canonicalize() {
            if canonical_source.starts_with(canonical_root) {
                return Ok(canonical_source);
            }
        }
    }
    copy_asset_to_root(
        &canonical_source,
        &crate::platform::PathManager::assets_dir(),
        &uuid::Uuid::new_v4().to_string(),
    )
}

#[tauri::command]
pub fn import_creative_asset(
    db: State<'_, Db>,
    file_path: String,
    project_id: Option<String>,
) -> Result<CreativeAsset, AppError> {
    let path = Path::new(&file_path);
    if !path.is_file() {
        return Err(AppError::InvalidInput(format!(
            "Arquivo não encontrado: {}",
            file_path
        )));
    }

    let meta = std::fs::metadata(path).map_err(|e| AppError::Io(e))?;

    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("asset")
        .to_string();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let (asset_type, mime) = match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "svg" => ("image", format!("image/{}", ext)),
        "mp4" | "webm" | "mov" | "mkv" => ("video", format!("video/{}", ext)),
        "mp3" | "wav" | "aac" | "m4a" | "flac" | "ogg" => (
            "audio",
            if ext == "m4a" { "audio/mp4".into() } else { format!("audio/{ext}") },
        ),
        "ttf" | "otf" | "woff2" => ("font", "font/ttf".into()),
        _ => ("other", "application/octet-stream".into()),
    };

    let asset_id = uuid::Uuid::new_v4().to_string();
    let managed_path =
        copy_asset_to_root(path, &crate::platform::PathManager::assets_dir(), &asset_id)?;
    let asset = CreativeAsset {
        id: asset_id,
        project_id,
        name,
        asset_type: asset_type.into(),
        file_path: managed_path.to_string_lossy().to_string(),
        file_size_bytes: meta.len(),
        width: None,
        height: None,
        duration_sec: None,
        mime_type: Some(mime),
        created_at: chrono::Utc::now().to_rfc3339(),
    };

    if let Err(error) = db.insert_creative_asset(&asset) {
        let _ = std::fs::remove_file(&managed_path);
        return Err(error);
    }
    Ok(asset)
}

#[tauri::command]
pub fn delete_creative_asset(db: State<'_, Db>, id: String) -> Result<(), AppError> {
    db.delete_creative_asset(&id)?;
    Ok(())
}

// --------------------------------------------------------------------------
// MOTION DESIGN & COMPOSITE RENDERING COMMANDS
// --------------------------------------------------------------------------

#[tauri::command]
pub async fn render_motion_project(
    app: AppHandle,
    db: State<'_, Db>,
    task_mgr: State<'_, TaskManager>,
    options: RenderMotionOptions,
) -> Result<String, AppError> {
    let composition = MotionStudioManager::validate_options(&options)?;
    if !crate::engines::DependencyManager::is_motion_studio_installed() {
        return Err(AppError::Dependency(
            "MOTION Studio 1.1.1 precisa estar instalado e validado no Setup.".into(),
        ));
    }
    let task_id = uuid::Uuid::new_v4().to_string();
    let output_dir = crate::platform::PathManager::default_export_folder(&app).join("Creative");
    let options_json = serde_json::to_string(&options).map_err(|error| {
        AppError::Creative(format!(
            "Não foi possível preservar as opções MOTION: {error}"
        ))
    })?;
    let task = Task {
        id: task_id.clone(),
        name: options.output_filename.clone(),
        op: format!(
            "Renderizar MOTION {}×{} · {:.1}s",
            composition.width, composition.height, composition.duration_sec
        ),
        mod_name: "creative_motion".into(),
        status: TaskStatus::Waiting,
        progress: 0.0,
        source_path: options.project_id.clone(),
        target_path: Some(output_dir.to_string_lossy().into_owned()),
        options_json: Some(options_json),
        error: None,
        size_mb: None,
        speed: None,
        created_at: chrono::Local::now().format("%d %b, %H:%M").to_string(),
        finished_at: None,
    };
    task_mgr.submit_task(task, TaskJob::MotionRender(options))?;
    let _ = db;
    Ok(task_id)
}

/// Returns the authored source saved with the project or recovered from its latest completed
/// render run. A cancelled or failed run is never used as recovery input.
#[tauri::command]
pub fn get_motion_authored_package(project_id: String) -> Result<Option<serde_json::Value>, AppError> {
    MotionStudioManager::recover_saved_authored_package(&project_id)
}

/// Preview page for a composition: the same HTML the exporter renders (see `MotionPreview`).
#[tauri::command]
pub async fn motion_preview_html(
    db: State<'_, Db>,
    options: RenderMotionOptions,
) -> Result<crate::engines::MotionPreview, AppError> {
    MotionStudioManager::preview_html(&options, &db).await
}

/// Pre-render validation (same adapter + Core as preview/export); lists every layer problem.
#[tauri::command]
pub async fn validate_motion_composition(
    db: State<'_, Db>,
    options: RenderMotionOptions,
) -> Result<crate::engines::motion_studio::MotionValidation, AppError> {
    MotionStudioManager::validate_composition(&options, &db).await
}

/// Deterministic critic + bounded safe repairs (proposed composition is returned, not saved).
#[tauri::command]
pub async fn critique_motion_composition(
    db: State<'_, Db>,
    options: RenderMotionOptions,
) -> Result<serde_json::Value, AppError> {
    MotionStudioManager::critique_composition(&options, &db).await
}

#[tauri::command]
pub fn export_remotion_project(composition_json: String) -> Result<String, AppError> {
    let composition: MotionComposition = serde_json::from_str(&composition_json)
        .map_err(|e| AppError::Creative(format!("JSON inválido: {}", e)))?;
    let tsx = MotionEngine::export_to_remotion_tsx(&composition);
    Ok(tsx)
}

#[tauri::command]
pub fn list_creative_templates() -> Result<Vec<CreativeTemplate>, AppError> {
    Ok(get_default_creative_templates())
}

fn get_default_creative_templates() -> Vec<CreativeTemplate> {
    vec![
        // 1. Promoção de Loja
        CreativeTemplate {
            id: "store-promo".into(),
            title: "Promoção de Loja Relâmpago".into(),
            category: "advertising".into(),
            description: "Vídeo vertical de alta conversão para promoções, com selo de desconto animado e chamada de urgência.".into(),
            aspect_ratio: "9:16".into(),
            duration_sec: 15.0,
            thumbnail_preview: "linear-gradient(135deg, #141A1C 0%, #15F5BA 100%)".into(),
            default_composition_json: r##"{"id":"store-promo","title":"Promoção Relâmpago","width":1080,"height":1920,"fps":30,"duration_sec":15.0,"background_color":"#0B0F10","scenes":[{"id":"sc-1","title":"Abertura","start_time":0.0,"duration_sec":5.0,"layers":[{"id":"l-1","layer_type":"text","name":"Título","content":"MEGA OFERTA","start_time":0.5,"duration_sec":4.5,"x":0.1,"y":0.3,"width":0.8,"height":0.15,"opacity":1.0,"scale":1.0,"rotation":0.0,"color":"#15F5BA","font_size":84.0,"animation":{"effect":"slide_up","easing":"spring","duration_sec":0.6,"delay_sec":0.2},"z_index":1}]}]}"##.into(),
            editable_parameters: vec![
                TemplateParameter {
                    id: "promo_title".into(),
                    label: "Título Principal".into(),
                    param_type: "text".into(),
                    default_value: "MEGA OFERTA".into(),
                    current_value: "MEGA OFERTA".into(),
                    options: None,
                    target_layer_id: "l-1".into(),
                },
                TemplateParameter {
                    id: "accent_color".into(),
                    label: "Cor de Destaque".into(),
                    param_type: "color".into(),
                    default_value: "#15F5BA".into(),
                    current_value: "#15F5BA".into(),
                    options: None,
                    target_layer_id: "l-1".into(),
                },
            ],
        },

        // 2. Anúncio de Produto
        CreativeTemplate {
            id: "product-launch".into(),
            title: "Lançamento de Produto".into(),
            category: "product".into(),
            description: "Apresentação cinematográfica horizontal 16:9 de novos produtos com especificações e iluminação elegante.".into(),
            aspect_ratio: "16:9".into(),
            duration_sec: 10.0,
            thumbnail_preview: "linear-gradient(135deg, #0B0F10 0%, #1E293B 100%)".into(),
            default_composition_json: r##"{"id":"product-launch","title":"Lançamento de Produto","width":1920,"height":1080,"fps":30,"duration_sec":10.0,"background_color":"#0B0F10","scenes":[{"id":"sc-1","title":"Cena Principal","start_time":0.0,"duration_sec":10.0,"layers":[{"id":"l-1","layer_type":"text","name":"Nome do Produto","content":"NOVA COLEÇÃO 2026","start_time":0.5,"duration_sec":9.0,"x":0.1,"y":0.2,"width":0.8,"height":0.12,"opacity":1.0,"scale":1.0,"rotation":0.0,"color":"#FFFFFF","font_size":72.0,"animation":{"effect":"fade_in","easing":"ease_in_out","duration_sec":0.8,"delay_sec":0.3},"z_index":1}]}]}"##.into(),
            editable_parameters: vec![
                TemplateParameter {
                    id: "product_name".into(),
                    label: "Nome do Produto".into(),
                    param_type: "text".into(),
                    default_value: "NOVA COLEÇÃO 2026".into(),
                    current_value: "NOVA COLEÇÃO 2026".into(),
                    options: None,
                    target_layer_id: "l-1".into(),
                },
            ],
        },

        // 3. Apresentação de Marca
        CreativeTemplate {
            id: "brand-reveal".into(),
            title: "Apresentação de Marca Institucional".into(),
            category: "brand".into(),
            description: "Vídeo 1:1 quadrado para feed com introdução minimalista, slogan e transições harmônicas.".into(),
            aspect_ratio: "1:1".into(),
            duration_sec: 8.0,
            thumbnail_preview: "linear-gradient(135deg, #141A1C 0%, #0F172A 100%)".into(),
            default_composition_json: r##"{"id":"brand-reveal","title":"Apresentação de Marca","width":1080,"height":1080,"fps":30,"duration_sec":8.0,"background_color":"#0B0F10","scenes":[{"id":"sc-1","title":"Reveal","start_time":0.0,"duration_sec":8.0,"layers":[{"id":"l-1","layer_type":"text","name":"Slogan","content":"TRANSFORME SEU FUTURO","start_time":1.0,"duration_sec":6.5,"x":0.15,"y":0.45,"width":0.7,"height":0.1,"opacity":1.0,"scale":1.0,"rotation":0.0,"color":"#15F5BA","font_size":56.0,"animation":{"effect":"zoom_in","easing":"spring","duration_sec":0.7,"delay_sec":0.5},"z_index":1}]}]}"##.into(),
            editable_parameters: vec![
                TemplateParameter {
                    id: "brand_slogan".into(),
                    label: "Slogan".into(),
                    param_type: "text".into(),
                    default_value: "TRANSFORME SEU FUTURO".into(),
                    current_value: "TRANSFORME SEU FUTURO".into(),
                    options: None,
                    target_layer_id: "l-1".into(),
                },
            ],
        },

        // 4. Animação de Logotipo
        CreativeTemplate {
            id: "logo-glow".into(),
            title: "Animação de Logotipo com Brilho Mint".into(),
            category: "motion".into(),
            description: "Entrada em escala elástica com feixe de luz passando sobre a marca e assinatura sonora.".into(),
            aspect_ratio: "1:1".into(),
            duration_sec: 5.0,
            thumbnail_preview: "linear-gradient(135deg, #0B0F10 0%, #15F5BA 100%)".into(),
            default_composition_json: r##"{"id":"logo-glow","title":"Logo Glow","width":1080,"height":1080,"fps":60,"duration_sec":5.0,"background_color":"#0B0F10","scenes":[{"id":"sc-1","title":"Logo Entrada","start_time":0.0,"duration_sec":5.0,"layers":[{"id":"l-1","layer_type":"text","name":"Marca","content":"ARCE TOOLS","start_time":0.5,"duration_sec":4.0,"x":0.2,"y":0.4,"width":0.6,"height":0.2,"opacity":1.0,"scale":1.0,"rotation":0.0,"color":"#15F5BA","font_size":76.0,"animation":{"effect":"glow","easing":"spring","duration_sec":0.8,"delay_sec":0.2},"z_index":1}]}]}"##.into(),
            editable_parameters: vec![
                TemplateParameter {
                    id: "logo_text".into(),
                    label: "Texto da Marca".into(),
                    param_type: "text".into(),
                    default_value: "ARCE TOOLS".into(),
                    current_value: "ARCE TOOLS".into(),
                    options: None,
                    target_layer_id: "l-1".into(),
                },
            ],
        },

        // 5. Reels de 15 Segundos
        CreativeTemplate {
            id: "reels-15s".into(),
            title: "Reels / TikTok em 3 Atos".into(),
            category: "social".into(),
            description: "Estrutura testada de 15s para viralização: Gancho nos 3s iniciais, Proposta nos 7s seguintes e CTA final.".into(),
            aspect_ratio: "9:16".into(),
            duration_sec: 15.0,
            thumbnail_preview: "linear-gradient(135deg, #141A1C 0%, #064E3B 100%)".into(),
            default_composition_json: r##"{"id":"reels-15s","title":"Reels 15s","width":1080,"height":1920,"fps":30,"duration_sec":15.0,"background_color":"#0B0F10","scenes":[{"id":"sc-1","title":"Ato 1 - Gancho","start_time":0.0,"duration_sec":4.0,"layers":[{"id":"l-1","layer_type":"text","name":"Gancho","content":"PARE DE PERDER TEMPO!","start_time":0.2,"duration_sec":3.5,"x":0.1,"y":0.35,"width":0.8,"height":0.15,"opacity":1.0,"scale":1.0,"rotation":0.0,"color":"#FFFFFF","font_size":78.0,"animation":{"effect":"bounce","easing":"spring","duration_sec":0.5,"delay_sec":0.1},"z_index":1}]}]}"##.into(),
            editable_parameters: vec![
                TemplateParameter {
                    id: "hook_text".into(),
                    label: "Gancho Inicial".into(),
                    param_type: "text".into(),
                    default_value: "PARE DE PERDER TEMPO!".into(),
                    current_value: "PARE DE PERDER TEMPO!".into(),
                    options: None,
                    target_layer_id: "l-1".into(),
                },
            ],
        },

        // 6. Story Publicitário
        CreativeTemplate {
            id: "story-ad".into(),
            title: "Story Publicitário com Botão Animado".into(),
            category: "advertising".into(),
            description: "Formato vertical para stories com indicador animado de clique e sensação de urgência.".into(),
            aspect_ratio: "9:16".into(),
            duration_sec: 12.0,
            thumbnail_preview: "linear-gradient(135deg, #15F5BA 0%, #0F172A 100%)".into(),
            default_composition_json: r##"{"id":"story-ad","title":"Story Ad","width":1080,"height":1920,"fps":30,"duration_sec":12.0,"background_color":"#0B0F10","scenes":[{"id":"sc-1","title":"Oferta","start_time":0.0,"duration_sec":12.0,"layers":[{"id":"l-1","layer_type":"text","name":"Chamada","content":"DISPONÍVEL AGORA","start_time":0.5,"duration_sec":11.0,"x":0.1,"y":0.25,"width":0.8,"height":0.12,"opacity":1.0,"scale":1.0,"rotation":0.0,"color":"#15F5BA","font_size":72.0,"animation":{"effect":"slide_up","easing":"ease_in_out","duration_sec":0.6,"delay_sec":0.2},"z_index":1}]}]}"##.into(),
            editable_parameters: vec![
                TemplateParameter {
                    id: "story_title".into(),
                    label: "Chamada do Story".into(),
                    param_type: "text".into(),
                    default_value: "DISPONÍVEL AGORA".into(),
                    current_value: "DISPONÍVEL AGORA".into(),
                    options: None,
                    target_layer_id: "l-1".into(),
                },
            ],
        },

        // 7. Thumbnail
        CreativeTemplate {
            id: "youtube-thumb".into(),
            title: "Thumbnail de Alto CTR".into(),
            category: "social".into(),
            description: "Layout 16:9 de alto impacto com tipografia gigante e cores contrastantes para capas de vídeos.".into(),
            aspect_ratio: "16:9".into(),
            duration_sec: 5.0,
            thumbnail_preview: "linear-gradient(135deg, #141A1C 0%, #22C55E 100%)".into(),
            default_composition_json: r##"{"id":"youtube-thumb","title":"Thumbnail CTR","width":1920,"height":1080,"fps":30,"duration_sec":5.0,"background_color":"#0B0F10","scenes":[{"id":"sc-1","title":"Capa","start_time":0.0,"duration_sec":5.0,"layers":[{"id":"l-1","layer_type":"text","name":"Título da Capa","content":"O SEGREDO REVELADO!","start_time":0.0,"duration_sec":5.0,"x":0.08,"y":0.35,"width":0.85,"height":0.2,"opacity":1.0,"scale":1.0,"rotation":0.0,"color":"#15F5BA","font_size":96.0,"animation":{"effect":"zoom_in","easing":"spring","duration_sec":0.5,"delay_sec":0.0},"z_index":1}]}]}"##.into(),
            editable_parameters: vec![
                TemplateParameter {
                    id: "thumb_text".into(),
                    label: "Texto da Thumbnail".into(),
                    param_type: "text".into(),
                    default_value: "O SEGREDO REVELADO!".into(),
                    current_value: "O SEGREDO REVELADO!".into(),
                    options: None,
                    target_layer_id: "l-1".into(),
                },
            ],
        },

        // 8. Abertura de Vídeo
        CreativeTemplate {
            id: "video-opener".into(),
            title: "Abertura Cinemática de 5 Segundos".into(),
            category: "motion".into(),
            description: "Intro impactante para canais, cursos e transmissões ao vivo com transição limpa para o conteúdo.".into(),
            aspect_ratio: "16:9".into(),
            duration_sec: 5.0,
            thumbnail_preview: "linear-gradient(135deg, #0B0F10 0%, #0369A1 100%)".into(),
            default_composition_json: r##"{"id":"video-opener","title":"Abertura Cinemática","width":1920,"height":1080,"fps":60,"duration_sec":5.0,"background_color":"#0B0F10","scenes":[{"id":"sc-1","title":"Intro","start_time":0.0,"duration_sec":5.0,"layers":[{"id":"l-1","layer_type":"text","name":"Título do Canal","content":"ARCE STUDIO","start_time":0.4,"duration_sec":4.2,"x":0.15,"y":0.4,"width":0.7,"height":0.2,"opacity":1.0,"scale":1.0,"rotation":0.0,"color":"#FFFFFF","font_size":88.0,"animation":{"effect":"fade_in","easing":"ease_in_out","duration_sec":0.7,"delay_sec":0.2},"z_index":1}]}]}"##.into(),
            editable_parameters: vec![
                TemplateParameter {
                    id: "channel_title".into(),
                    label: "Título do Canal / Projeto".into(),
                    param_type: "text".into(),
                    default_value: "ARCE STUDIO".into(),
                    current_value: "ARCE STUDIO".into(),
                    options: None,
                    target_layer_id: "l-1".into(),
                },
            ],
        },

        // 9. Oferta com Preço Animado
        CreativeTemplate {
            id: "animated-price".into(),
            title: "Preço Animado com Efeito Pop".into(),
            category: "advertising".into(),
            description: "Preço anterior riscado com o novo valor surgindo em destaque mint com física de mola (spring).".into(),
            aspect_ratio: "1:1".into(),
            duration_sec: 7.0,
            thumbnail_preview: "linear-gradient(135deg, #141A1C 0%, #15F5BA 100%)".into(),
            default_composition_json: r##"{"id":"animated-price","title":"Preço Animado","width":1080,"height":1080,"fps":60,"duration_sec":7.0,"background_color":"#0B0F10","scenes":[{"id":"sc-1","title":"Preço","start_time":0.0,"duration_sec":7.0,"layers":[{"id":"l-1","layer_type":"text","name":"Valor","content":"R$ 97,00","start_time":0.8,"duration_sec":5.8,"x":0.2,"y":0.45,"width":0.6,"height":0.15,"opacity":1.0,"scale":1.0,"rotation":0.0,"color":"#15F5BA","font_size":84.0,"animation":{"effect":"bounce","easing":"spring","duration_sec":0.6,"delay_sec":0.4},"z_index":1}]}]}"##.into(),
            editable_parameters: vec![
                TemplateParameter {
                    id: "price_value".into(),
                    label: "Valor Promocional".into(),
                    param_type: "text".into(),
                    default_value: "R$ 97,00".into(),
                    current_value: "R$ 97,00".into(),
                    options: None,
                    target_layer_id: "l-1".into(),
                },
            ],
        },

        // 10. Antes e Depois
        CreativeTemplate {
            id: "before-after".into(),
            title: "Transformação Antes e Depois".into(),
            category: "product".into(),
            description: "Divisão comparativa com transição vertical ou wipe horizontal mostrando o resultado de forma irrefutável.".into(),
            aspect_ratio: "1:1".into(),
            duration_sec: 8.0,
            thumbnail_preview: "linear-gradient(135deg, #334155 0%, #15F5BA 100%)".into(),
            default_composition_json: r##"{"id":"before-after","title":"Antes e Depois","width":1080,"height":1080,"fps":30,"duration_sec":8.0,"background_color":"#0B0F10","scenes":[{"id":"sc-1","title":"Comparativo","start_time":0.0,"duration_sec":8.0,"layers":[{"id":"l-1","layer_type":"text","name":"Legenda","content":"ANTES vs DEPOIS","start_time":0.5,"duration_sec":7.0,"x":0.1,"y":0.1,"width":0.8,"height":0.1,"opacity":1.0,"scale":1.0,"rotation":0.0,"color":"#15F5BA","font_size":60.0,"animation":{"effect":"fade_in","easing":"ease_in_out","duration_sec":0.6,"delay_sec":0.2},"z_index":1}]}]}"##.into(),
            editable_parameters: vec![
                TemplateParameter {
                    id: "comparison_label".into(),
                    label: "Legenda".into(),
                    param_type: "text".into(),
                    default_value: "ANTES vs DEPOIS".into(),
                    current_value: "ANTES vs DEPOIS".into(),
                    options: None,
                    target_layer_id: "l-1".into(),
                },
            ],
        },
    ]
}

#[cfg(test)]
mod creative_asset_storage_tests {
    use super::copy_asset_to_root;
    use std::fs;
    use uuid::Uuid;

    #[test]
    fn imported_asset_is_copied_into_managed_asset_storage()
    -> Result<(), Box<dyn std::error::Error>> {
        let sandbox =
            std::env::temp_dir().join(format!("toolsondesk-asset-copy-{}", Uuid::new_v4()));
        let source_dir = sandbox.join("source");
        let managed_root = sandbox.join("data").join("assets");
        fs::create_dir_all(&source_dir)?;
        let source = source_dir.join("user-selected.png");
        fs::write(&source, b"asset bytes")?;

        let managed = copy_asset_to_root(&source, &managed_root, &Uuid::new_v4().to_string())?;
        assert!(managed.starts_with(&managed_root));
        assert_ne!(managed, source);
        assert_eq!(fs::read(&managed)?, b"asset bytes");

        fs::remove_dir_all(sandbox)?;
        Ok(())
    }
}

// --------------------------------------------------------------------------
// SUBSCRIPTION AGENT ENGINES & IMAGE STUDIO 2.0 COMMANDS
// --------------------------------------------------------------------------

#[tauri::command]
pub async fn list_agent_engines() -> Result<Vec<AgentInfo>, AppError> {
    let mut all = AgentManager::list_agents().await;
    all.extend(AgentManager::api_providers());
    Ok(all)
}

#[tauri::command]
pub async fn get_agent_engine_status(agent_id: String) -> Result<AgentInfo, AppError> {
    AgentManager::get_agent_status(&agent_id).await
}

#[tauri::command]
pub async fn execute_agent_prompt(
    app: AppHandle,
    payload: ExecuteAgentPromptPayload,
) -> Result<String, AppError> {
    use tauri::Emitter;
    let mut req = crate::engines::agents::RunRequest::new(
        &payload.prompt,
        payload.model.as_deref(),
        payload.system_instruction.as_deref(),
    );
    req.timeout = crate::engines::agents::runner::clamp_timeout(payload.timeout_secs);
    let emit = move |ev: crate::engines::agents::AgentRunEvent| {
        let _ = app.emit("agent-run-event", ev);
    };
    AgentManager::execute(&payload.agent_id, req, payload.run_id.as_deref(), &emit).await
}

/// Cancela uma execução de agente ativa (encerra a árvore de processos).
#[tauri::command]
pub fn cancel_agent_run(run_id: String) -> Result<bool, AppError> {
    Ok(crate::engines::agents::runner::cancel_run(&run_id))
}

/// Define (ou limpa, com `path = null`) o executável de um agente, validado.
#[tauri::command]
pub fn set_agent_binary_override(agent_id: String, path: Option<String>) -> Result<(), AppError> {
    AgentManager::set_binary_override(&agent_id, path.as_deref())
}

#[tauri::command]
pub async fn enhance_image_prompt(
    agent_id: String,
    model: Option<String>,
    prompt: String,
    style: Option<String>,
    aspect_ratio: Option<String>,
    references: Option<Vec<ProcessedReference>>,
) -> Result<EnhancePromptResult, AppError> {
    let refs = references.unwrap_or_default();
    AgentManager::enhance_image_prompt(
        &agent_id,
        model.as_deref(),
        &prompt,
        style.as_deref(),
        aspect_ratio.as_deref(),
        &refs,
    )
    .await
}

#[tauri::command]
pub fn inspect_reference_file(
    file_path: String,
    purpose: Option<String>,
    agent_id: Option<String>,
    model_id: Option<String>,
) -> Result<ProcessedReference, AppError> {
    let path = Path::new(&file_path);
    let purp = match purpose.as_deref() {
        Some("style") => ReferencePurpose::Style,
        Some("composition") => ReferencePurpose::Composition,
        Some("lighting") => ReferencePurpose::Lighting,
        Some("character") => ReferencePurpose::Character,
        Some("brand_identity") => ReferencePurpose::BrandIdentity,
        Some("instructions") => ReferencePurpose::Instructions,
        Some("additional_context") => ReferencePurpose::AdditionalContext,
        _ => ReferencePurpose::Product,
    };

    let agent = agent_id.as_deref().unwrap_or("codex");
    let model = model_id
        .as_deref()
        .unwrap_or("black-forest-labs/flux.1-schnell");

    ReferenceEngine::inspect_reference_file(path, purp, agent, model)
}

#[tauri::command]
pub fn inspect_reference_files_batch(
    items: Vec<(String, Option<String>)>,
    agent_id: Option<String>,
    model_id: Option<String>,
) -> Result<Vec<ProcessedReference>, AppError> {
    let agent = agent_id.as_deref().unwrap_or("codex");
    let model = model_id
        .as_deref()
        .unwrap_or("black-forest-labs/flux.1-schnell");

    let mapped: Vec<(String, ReferencePurpose)> = items
        .into_iter()
        .map(|(p, purp_str)| {
            let purp = match purp_str.as_deref() {
                Some("style") => ReferencePurpose::Style,
                Some("composition") => ReferencePurpose::Composition,
                Some("lighting") => ReferencePurpose::Lighting,
                Some("character") => ReferencePurpose::Character,
                Some("brand_identity") => ReferencePurpose::BrandIdentity,
                Some("instructions") => ReferencePurpose::Instructions,
                Some("additional_context") => ReferencePurpose::AdditionalContext,
                _ => ReferencePurpose::Product,
            };
            (p, purp)
        })
        .collect();

    ReferenceEngine::inspect_multiple(&mapped, agent, model)
}

#[tauri::command]
pub fn get_generation_metadata_by_output(
    db: State<'_, Db>,
    output_path: String,
) -> Result<Option<GenerationMetadata>, AppError> {
    let history = db.list_generation_history(Some("image"), Some(100))?;
    for entry in history {
        if entry.output_path.as_deref() == Some(&output_path) {
            let mut enhanced_prompt = None;
            let mut agent_used = None;
            let mut references = Vec::new();
            let mut operation = "Síntese Text-to-Image".to_string();

            if let Some(param_str) = &entry.parameters_json {
                if let Ok(opts) = serde_json::from_str::<NvidiaImageGenOptions>(param_str) {
                    if let Some(refs) = opts.references {
                        if !refs.is_empty() {
                            operation =
                                "Síntese Visual Guiada por Referências Multimodais".to_string();
                        }
                        references = refs;
                    }
                }
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(param_str) {
                    if let Some(agent) = val.get("agent_id").and_then(|v| v.as_str()) {
                        agent_used = Some(agent.to_string());
                    }
                    if let Some(enh) = val.get("enhanced_prompt").and_then(|v| v.as_str()) {
                        enhanced_prompt = Some(enh.to_string());
                    }
                }
            }

            return Ok(Some(GenerationMetadata {
                id: entry.id,
                project_id: entry.project_id,
                provider: entry.provider,
                model: entry.model,
                modality: entry.modality,
                prompt: entry.prompt,
                enhanced_prompt,
                agent_used,
                negative_prompt: entry.negative_prompt,
                operation,
                parameters_json: entry.parameters_json,
                output_path: entry.output_path,
                references,
                duration_ms: entry.duration_ms,
                status: entry.status,
                created_at: entry.created_at,
            }));
        }
    }
    Ok(None)
}

#[tauri::command]
pub fn list_image_model_capabilities() -> Result<Vec<ImageModelCapabilities>, AppError> {
    Ok(NvidiaAIProvider::list_image_capabilities())
}

#[tauri::command]
pub async fn edit_image_asset(
    app: AppHandle,
    db: State<'_, Db>,
    mut options: ImageEditOptions,
) -> Result<ImageEditResult, AppError> {
    let app_data = get_app_data_path(&app);
    let output_dir = app_data.join("creative_assets").join("images");
    let _ = std::fs::create_dir_all(&output_dir);

    if options.output_path.is_none() {
        let src_p = Path::new(&options.source_path);
        let stem = src_p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("edited");
        let ext = options.output_format.as_deref().unwrap_or("png");
        let filename = format!(
            "{}_edited_{}.{}",
            stem,
            chrono::Utc::now().timestamp_millis(),
            ext
        );
        options.output_path = Some(output_dir.join(filename).to_string_lossy().to_string());
    }

    let result = ImageEngine::edit_image(options)?;

    // Register into database creative_assets
    let asset = CreativeAsset {
        id: uuid::Uuid::new_v4().to_string(),
        project_id: None,
        name: Path::new(&result.output_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("edited_image.png")
            .into(),
        asset_type: "image".into(),
        file_path: result.output_path.clone(),
        file_size_bytes: result.file_size_bytes,
        width: Some(result.width),
        height: Some(result.height),
        duration_sec: None,
        mime_type: Some(
            if result.output_path.ends_with(".jpg") || result.output_path.ends_with(".jpeg") {
                "image/jpeg".into()
            } else {
                "image/png".into()
            },
        ),
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    let _ = db.insert_creative_asset(&asset);

    Ok(result)
}

#[tauri::command]
pub fn add_asset_to_motion_composition(
    composition_json: String,
    asset_path: String,
    animation_effect: Option<String>,
) -> Result<String, AppError> {
    let mut comp: MotionComposition = serde_json::from_str(&composition_json)
        .map_err(|e| AppError::InvalidInput(format!("Composição inválida: {}", e)))?;

    let managed_asset = ensure_managed_asset(Path::new(&asset_path))?;
    let file_name = managed_asset
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("imagem");

    let layer = MotionLayer {
        id: format!("layer-img-{}", uuid::Uuid::new_v4().simple()),
        layer_type: "image".into(),
        name: format!("Imagem: {}", file_name),
        content: managed_asset.to_string_lossy().to_string(),
        start_time: 0.0,
        duration_sec: comp.duration_sec,
        x: 0.5,
        y: 0.5,
        width: 0.8,
        height: 0.8,
        opacity: 1.0,
        scale: 1.0,
        rotation: 0.0,
        color: "#ffffff".into(),
        asset_id: None,
        font_size: None,
        font_family: None,
        font_weight: None,
        text_align: None,
        animation: Some(MotionAnimation {
            effect: animation_effect.unwrap_or_else(|| "zoom_in".into()),
            easing: "ease_in_out".into(),
            duration_sec: 1.0,
            delay_sec: 0.2,
        }),
        z_index: 0,
        background_color: None,
        border_radius: None,
        component_type: None,
        border_width: None,
        border_color: None,
        gradient: None,
        shadow: None,
        component_data: None,
        tracks: vec![],
        exit: None,
        text_animation: None,
    };

    if comp.scenes.is_empty() {
        comp.scenes.push(MotionScene {
            id: format!("scene-{}", uuid::Uuid::new_v4().simple()),
            title: "Cena Principal".into(),
            start_time: 0.0,
            duration_sec: comp.duration_sec,
            layers: vec![layer],
            transition_in: None,
            transition_out: None,
            camera: None,
        });
    } else {
        comp.scenes[0].layers.push(layer);
    }

    serde_json::to_string(&comp).map_err(|e| {
        AppError::Internal(format!("Falha ao serializar composição atualizada: {}", e))
    })
}

// --------------------------------------------------------------------------
// MOTION DIRECTOR COMMANDS (Mission 10)
// --------------------------------------------------------------------------

#[tauri::command]
pub async fn generate_motion_plan(
    _app: AppHandle,
    db: State<'_, Db>,
    briefing: MotionBriefing,
) -> Result<String, AppError> {
    let mut briefing = briefing;
    // Only assets really registered in the app storage may be referenced by the planner.
    briefing.approved_assets = approved_motion_assets(&db)?;
    let app_data_dir = crate::utils::PathManager::app_root_dir();
    let director = MotionDirector::new();
    let plan = director.generate_plan(&app_data_dir, &briefing).await?;
    serde_json::to_string(&plan)
        .map_err(|e| AppError::Internal(format!("Failed to serialize plan: {}", e)))
}

/// Approved assets the planner/composer may reference (registered in the app storage).
fn approved_motion_assets(
    db: &Db,
) -> Result<Vec<crate::engines::motion_fidelity::ApprovedAsset>, AppError> {
    Ok(db
        .list_creative_assets(None)?
        .iter()
        .filter(|a| matches!(a.asset_type.as_str(), "image" | "audio" | "video"))
        .map(crate::engines::motion_fidelity::ApprovedAsset::from_registered)
        .collect())
}

#[derive(serde::Serialize)]
pub struct MotionAssetAudit {
    pub pendencies: Vec<crate::engines::motion_fidelity::AssetPendency>,
    pub approved: Vec<crate::engines::motion_fidelity::ApprovedAsset>,
}

/// Lists layers/audio that need an approved asset before the composition can be built.
#[tauri::command]
pub fn audit_motion_plan_assets(
    db: State<'_, Db>,
    plan_json: String,
) -> Result<MotionAssetAudit, AppError> {
    let plan: crate::engines::motion_director::MotionDirectorPlan =
        serde_json::from_str(&plan_json)
            .map_err(|e| AppError::InvalidInput(format!("Invalid plan JSON: {}", e)))?;
    let approved = approved_motion_assets(&db)?;
    Ok(MotionAssetAudit {
        pendencies: crate::engines::motion_fidelity::audit_plan_assets(&plan, &approved),
        approved,
    })
}

/// Builds the editable composition. Refuses (`[ASSET_PENDING]`) while any required asset is
/// missing, so a composition never claims an image/audio that is not really there.
#[tauri::command]
pub fn convert_plan_to_composition(
    db: State<'_, Db>,
    plan_json: String,
) -> Result<String, AppError> {
    let mut plan: crate::engines::motion_director::MotionDirectorPlan =
        serde_json::from_str(&plan_json)
            .map_err(|e| AppError::InvalidInput(format!("Invalid plan JSON: {}", e)))?;
    let approved = approved_motion_assets(&db)?;
    let pending = crate::engines::motion_fidelity::audit_plan_assets(&plan, &approved);
    if !pending.is_empty() {
        let names = pending
            .iter()
            .map(|p| format!("{} ({})", p.layer_name, p.reason))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(AppError::Creative(format!(
            "[ASSET_PENDING] {} pendência(s) de asset antes da composição: {names}",
            pending.len()
        )));
    }
    crate::engines::motion_fidelity::bind_approved_assets(&mut plan, &approved);
    let director = MotionDirector::new();
    let composition = director.plan_to_composition(&plan);
    serde_json::to_string(&composition)
        .map_err(|e| AppError::Internal(format!("Failed to serialize composition: {}", e)))
}

#[derive(serde::Serialize)]
pub struct MotionSkillStatus {
    pub available: bool,
    pub name: String,
    pub version: Option<String>,
    pub sha256: Option<String>,
    pub package: Option<String>,
}

/// Which official MOTION Studio Skill the planner really uses (hash-verified in the runtime).
#[tauri::command]
pub fn motion_studio_skill_status() -> Result<MotionSkillStatus, AppError> {
    let guidance = crate::engines::motion_skills::director_guidance();
    Ok(MotionSkillStatus {
        available: guidance.is_some(),
        name: "motion-director".into(),
        version: guidance.as_ref().map(|g| g.version.clone()),
        sha256: guidance.as_ref().map(|g| g.sha256.clone()),
        package: guidance
            .as_ref()
            .map(|_| format!("{}@1.1.1", crate::engines::motion_skills::SKILLS_PACKAGE)),
    })
}

/// Runs the producer agent for an authored composition. Consumes the user's agent quota; the UI
/// only calls it after an explicit confirmation. The returned package is NOT executed here.
#[tauri::command]
pub async fn generate_authored_composition(
    db: State<'_, Db>,
    briefing: MotionBriefing,
    agent_id: String,
    producer_skill: Option<String>,
    run_id: Option<String>,
) -> Result<crate::engines::motion_authored::AuthoredGeneration, AppError> {
    let approved = approved_motion_assets(&db)?;
    let producer = producer_skill.unwrap_or_else(|| {
        crate::engines::motion_authored::default_producer_for(
            &briefing.project_type,
            &briefing.aspect_ratio,
        )
        .to_string()
    });
    crate::engines::motion_authored::generate(
        &briefing,
        &agent_id,
        &producer,
        &approved,
        run_id.as_deref(),
    )
    .await
}

#[derive(serde::Serialize)]
pub struct ProducerSkillInfo {
    pub name: String,
    pub available: bool,
    pub version: Option<String>,
    pub sha256: Option<String>,
}

/// Producer Skills of the managed MOTION Studio package (hash-verified).
#[tauri::command]
pub fn list_producer_skills() -> Result<Vec<ProducerSkillInfo>, AppError> {
    Ok(crate::engines::motion_authored::PRODUCER_SKILLS
        .iter()
        .map(|name| {
            let g = crate::engines::motion_skills::skill_guidance(name, 1);
            ProducerSkillInfo {
                name: (*name).into(),
                available: g.is_some(),
                version: g.as_ref().map(|g| g.version.clone()),
                sha256: g.map(|g| g.sha256),
            }
        })
        .collect())
}

#[derive(serde::Serialize)]
pub struct AuthoredExample {
    pub package: serde_json::Value,
    pub asset_id: String,
    pub briefing: String,
}

/// Loads the fictional homologation example and registers its procedural image as an approved
/// asset (only when missing). Lets the authored path be tested without spending agent quota.
#[tauri::command]
pub fn load_authored_example(db: State<'_, Db>) -> Result<AuthoredExample, AppError> {
    use crate::engines::motion_authored::{
        EXAMPLE_ASSET_ID, EXAMPLE_PACKAGE, render_example_asset,
    };
    let package: serde_json::Value = serde_json::from_str(EXAMPLE_PACKAGE)
        .map_err(|e| AppError::Internal(format!("Exemplo autoral inválido: {e}")))?;
    let existing = db.list_creative_assets(None)?;
    let present = existing
        .iter()
        .any(|a| a.id == EXAMPLE_ASSET_ID && std::path::Path::new(&a.file_path).is_file());
    if !present {
        let dir = crate::platform::PathManager::assets_dir();
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("exemplo-lua-telescopio.png");
        render_example_asset(&path)?;
        if existing.iter().any(|a| a.id == EXAMPLE_ASSET_ID) {
            db.delete_creative_asset(EXAMPLE_ASSET_ID)?;
        }
        db.insert_creative_asset(&CreativeAsset {
            id: EXAMPLE_ASSET_ID.into(),
            project_id: None,
            name: "exemplo-lua-telescopio.png".into(),
            asset_type: "image".into(),
            file_path: path.to_string_lossy().to_string(),
            file_size_bytes: std::fs::metadata(&path)?.len(),
            width: Some(640),
            height: Some(640),
            duration_sec: None,
            mime_type: Some("image/png".into()),
            created_at: chrono::Utc::now().to_rfc3339(),
        })?;
    }
    Ok(AuthoredExample {
        package,
        asset_id: EXAMPLE_ASSET_ID.into(),
        briefing: "Dados de teste (organização fictícia): Observatório Lumen. Evento: Noite das Estrelas. Quando: sábado, 20h. Onde: Praça Central. Entrada gratuita. Chamada: Traga sua família.".into(),
    })
}
