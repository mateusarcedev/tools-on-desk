use crate::domain::{
    CreativeSkill, ImageModelCapabilities, NvidiaImageGenOptions, NvidiaImageGenResult,
    NvidiaKeyStatus, NvidiaModelInfo, NvidiaVideoGenOptions, NvidiaVideoGenResult,
};
use crate::error::{AppError, AppResult};
use crate::utils::sanitizer::sanitize_error_text;
use crate::utils::vault::SecureVault;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{Duration, Instant};

pub const NVIDIA_KEY_SECRET_NAME: &str = "NVIDIA_API_KEY";
pub const NVIDIA_CHAT_BASE_URL: &str = "https://integrate.api.nvidia.com/v1";
pub const NVIDIA_GENAI_BASE_URL: &str = "https://ai.api.nvidia.com/v1/genai";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NvidiaValidationResult {
    pub valid: bool,
    pub message: String,
    pub available_models: Vec<String>,
}

pub struct NvidiaAIProvider;

impl NvidiaAIProvider {
    pub fn save_api_key(app_data_dir: &Path, raw_key: &str) -> AppResult<()> {
        let trimmed = raw_key.trim();
        if trimmed.is_empty() {
            SecureVault::delete_secret(app_data_dir, NVIDIA_KEY_SECRET_NAME)?;
            return Ok(());
        }

        if !trimmed.starts_with("nvapi-") && trimmed.len() < 20 {
            return Err(AppError::InvalidInput(
                "A chave de API da NVIDIA geralmente inicia com 'nvapi-' e possui mais de 20 caracteres.".into(),
            ));
        }

        SecureVault::store_secret(app_data_dir, NVIDIA_KEY_SECRET_NAME, trimmed)?;
        Ok(())
    }

    pub fn get_key_status(app_data_dir: &Path) -> AppResult<NvidiaKeyStatus> {
        let key_opt = SecureVault::get_secret(app_data_dir, NVIDIA_KEY_SECRET_NAME)?;
        if let Some(key) = key_opt {
            let masked = SecureVault::mask_key(&key);
            Ok(NvidiaKeyStatus {
                has_key: true,
                masked_key: Some(masked),
                validated: true,
                last_validated_at: None,
            })
        } else {
            Ok(NvidiaKeyStatus {
                has_key: false,
                masked_key: None,
                validated: false,
                last_validated_at: None,
            })
        }
    }

    pub async fn validate_key(
        app_data_dir: &Path,
        override_key: Option<&str>,
    ) -> AppResult<NvidiaValidationResult> {
        let key = if let Some(k) = override_key {
            k.to_string()
        } else {
            SecureVault::get_secret(app_data_dir, NVIDIA_KEY_SECRET_NAME)?.ok_or_else(|| {
                AppError::Nvidia("Nenhuma chave de API da NVIDIA configurada.".into())
            })?
        };

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|e| AppError::Internal(format!("Falha ao inicializar cliente HTTP: {}", e)))?;

        let url = format!("{}/models", NVIDIA_CHAT_BASE_URL);
        let resp = client
            .get(&url)
            .header(AUTHORIZATION, format!("Bearer {}", key))
            .header(CONTENT_TYPE, "application/json")
            .send()
            .await;

        match resp {
            Ok(r) => {
                let status = r.status();
                if status.is_success() {
                    let body: serde_json::Value = r.json().await.unwrap_or_default();
                    let mut models = Vec::new();
                    if let Some(arr) = body.get("data").and_then(|d| d.as_array()) {
                        for item in arr.iter().take(20) {
                            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                                models.push(id.to_string());
                            }
                        }
                    }
                    Ok(NvidiaValidationResult {
                        valid: true,
                        message: "Chave NVIDIA validada com sucesso!".into(),
                        available_models: models,
                    })
                } else if status.as_u16() == 401 {
                    Err(AppError::Nvidia(
                        "Chave de API NVIDIA inválida ou não autorizada (HTTP 401). Verifique sua chave no portal build.nvidia.com".into(),
                    ))
                } else if status.as_u16() == 429 {
                    Err(AppError::Nvidia(
                        "Limite de requisições excedido temporariamente (HTTP 429). Aguarde alguns instantes.".into(),
                    ))
                } else {
                    let err_txt = r.text().await.unwrap_or_default();
                    Err(AppError::Nvidia(format!(
                        "NVIDIA API retornou status HTTP {}: {}",
                        status.as_u16(),
                        sanitize_error_text(&err_txt)
                    )))
                }
            }
            Err(e) => Err(AppError::Nvidia(format!(
                "Falha na conexão com NVIDIA API: {}",
                sanitize_error_text(&e.to_string())
            ))),
        }
    }

    pub fn list_available_models() -> Vec<NvidiaModelInfo> {
        vec![
            // 1. LLM & Planning
            NvidiaModelInfo {
                id: "nvidia/llama-3.1-nemotron-70b-instruct".into(),
                name: "Llama 3.1 Nemotron 70B Instruct".into(),
                category: "llm".into(),
                provider: "NVIDIA / Meta".into(),
                description: "Modelo ideal para roteiros, planejamento de animações, direção de arte e storyboards.".into(),
                context_length: Some(128000),
                supports_streaming: true,
                cost_tier: "free_tier".into(),
            },
            NvidiaModelInfo {
                id: "nvidia/nemotron-4-340b-instruct".into(),
                name: "Nemotron-4 340B Instruct".into(),
                category: "llm".into(),
                provider: "NVIDIA".into(),
                description: "Modelo de raciocínio de alta capacidade para direção criativa e composições complexas.".into(),
                context_length: Some(4096),
                supports_streaming: true,
                cost_tier: "free_tier".into(),
            },
            NvidiaModelInfo {
                id: "mistralai/mistral-large-2-instruct".into(),
                name: "Mistral Large 2 Instruct".into(),
                category: "llm".into(),
                provider: "Mistral AI / NVIDIA".into(),
                description: "Modelo de alto desempenho com 128k de contexto para redação publicitária e legendas dinâmicas.".into(),
                context_length: Some(128000),
                supports_streaming: true,
                cost_tier: "free_tier".into(),
            },
            NvidiaModelInfo {
                id: "meta/llama-3.2-90b-vision-instruct".into(),
                name: "Llama 3.2 90B Vision Instruct".into(),
                category: "llm".into(),
                provider: "Meta / NVIDIA".into(),
                description: "Modelo multimodal avançado para análise e geração conceitual de cenas visuais.".into(),
                context_length: Some(128000),
                supports_streaming: true,
                cost_tier: "free_tier".into(),
            },
            NvidiaModelInfo {
                id: "deepseek-ai/deepseek-r1".into(),
                name: "DeepSeek R1 Reasoning".into(),
                category: "llm".into(),
                provider: "DeepSeek / NVIDIA".into(),
                description: "Modelo avançado de raciocínio passo-a-passo para montagem de cenas e lógica temporal.".into(),
                context_length: Some(64000),
                supports_streaming: true,
                cost_tier: "free_tier".into(),
            },

            // 2. Image Generation & Editing
            NvidiaModelInfo {
                id: "black-forest-labs/flux.1-schnell".into(),
                name: "FLUX.1 [schnell]".into(),
                category: "image".into(),
                provider: "Black Forest Labs / NVIDIA".into(),
                description: "Geração ultra-rápida (1-4 passos) de alta fidelidade para anúncios e redes sociais.".into(),
                context_length: None,
                supports_streaming: false,
                cost_tier: "free_tier".into(),
            },
            NvidiaModelInfo {
                id: "black-forest-labs/flux.1-dev".into(),
                name: "FLUX.1 [dev]".into(),
                category: "image".into(),
                provider: "Black Forest Labs / NVIDIA".into(),
                description: "Máxima fidelidade visual, tipografia embutida e realismo fotográfico.".into(),
                context_length: None,
                supports_streaming: false,
                cost_tier: "standard".into(),
            },
            NvidiaModelInfo {
                id: "stabilityai/stable-diffusion-3.5-large".into(),
                name: "Stable Diffusion 3.5 Large".into(),
                category: "image".into(),
                provider: "Stability AI / NVIDIA".into(),
                description: "Excelente renderização de objetos, estética cinematográfica e iluminação de produtos.".into(),
                context_length: None,
                supports_streaming: false,
                cost_tier: "standard".into(),
            },

            // 3. Video Generation
            NvidiaModelInfo {
                id: "nvidia/cosmos-nemotron-34b".into(),
                name: "NVIDIA Cosmos Nemotron".into(),
                category: "video".into(),
                provider: "NVIDIA".into(),
                description: "Geração e simulação de dinâmica física e vídeo para mídias imersivas.".into(),
                context_length: None,
                supports_streaming: false,
                cost_tier: "standard".into(),
            },
            NvidiaModelInfo {
                id: "stabilityai/stable-video-diffusion".into(),
                name: "Stable Video Diffusion (SVD)".into(),
                category: "video".into(),
                provider: "Stability AI / NVIDIA".into(),
                description: "Geração de vídeo a partir de imagem com movimento suave de câmera e parallax.".into(),
                context_length: None,
                supports_streaming: false,
                cost_tier: "standard".into(),
            },
        ]
    }

    /// Validates the requested guidance against the model capability; `None` means the model
    /// default. Non-finite values are rejected instead of being silently replaced.
    pub fn resolve_cfg_scale(model_id: &str, requested: Option<f32>) -> AppResult<f32> {
        let caps = Self::list_image_capabilities();
        let cap = caps.iter().find(|c| c.model_id == model_id);
        match (cap, requested) {
            (Some(c), None) => Ok(c.default_cfg),
            (Some(c), Some(v)) if v.is_finite() => Ok(v.clamp(c.min_cfg, c.max_cfg)),
            (None, None) => Ok(3.5),
            (None, Some(v)) if v.is_finite() => Ok(v),
            _ => Err(AppError::InvalidInput(
                "Escala de guidance (CFG) inválida: informe um número finito.".into(),
            )),
        }
    }

    pub fn list_image_capabilities() -> Vec<ImageModelCapabilities> {
        vec![
            ImageModelCapabilities {
                model_id: "black-forest-labs/flux.1-schnell".into(),
                name: "FLUX.1 [schnell]".into(),
                provider: "Black Forest Labs / NVIDIA NIM".into(),
                supported_aspect_ratios: vec![
                    "1:1".into(),
                    "16:9".into(),
                    "9:16".into(),
                    "4:3".into(),
                    "3:4".into(),
                ],
                supports_dimensions: false,
                min_steps: 1,
                max_steps: 4,
                default_steps: 4,
                min_cfg: 1.0,
                max_cfg: 5.0,
                default_cfg: 1.0,
                supports_negative_prompt: false,
                supports_reference_image: false,
                reference_mode: "none".into(),
            },
            ImageModelCapabilities {
                model_id: "black-forest-labs/flux.1-dev".into(),
                name: "FLUX.1 [dev]".into(),
                provider: "Black Forest Labs / NVIDIA NIM".into(),
                supported_aspect_ratios: vec![
                    "1:1".into(),
                    "16:9".into(),
                    "9:16".into(),
                    "4:3".into(),
                    "3:4".into(),
                ],
                supports_dimensions: false,
                min_steps: 20,
                max_steps: 50,
                default_steps: 28,
                min_cfg: 1.0,
                max_cfg: 10.0,
                default_cfg: 3.5,
                supports_negative_prompt: false,
                supports_reference_image: false,
                reference_mode: "none".into(),
            },
            ImageModelCapabilities {
                model_id: "stabilityai/stable-diffusion-3.5-large".into(),
                name: "Stable Diffusion 3.5 Large".into(),
                provider: "Stability AI / NVIDIA NIM".into(),
                supported_aspect_ratios: vec![
                    "1:1".into(),
                    "16:9".into(),
                    "9:16".into(),
                    "4:3".into(),
                    "3:4".into(),
                ],
                supports_dimensions: false,
                min_steps: 20,
                max_steps: 50,
                default_steps: 25,
                min_cfg: 1.0,
                max_cfg: 15.0,
                default_cfg: 4.5,
                supports_negative_prompt: true,
                supports_reference_image: false,
                reference_mode: "none".into(),
            },
        ]
    }

    pub async fn generate_image(
        app_data_dir: &Path,
        options: NvidiaImageGenOptions,
        output_dir: &Path,
    ) -> AppResult<NvidiaImageGenResult> {
        let start_time = Instant::now();
        let key =
            SecureVault::get_secret(app_data_dir, NVIDIA_KEY_SECRET_NAME)?.ok_or_else(|| {
                AppError::Nvidia(
                    "Chave NVIDIA não configurada. Insira sua chave em Configurações > NVIDIA AI."
                        .into(),
                )
            })?;

        let model_id = options
            .model_id
            .clone()
            .unwrap_or_else(|| "black-forest-labs/flux.1-schnell".into());
        let endpoint = format!("{}/{}", NVIDIA_GENAI_BASE_URL, model_id);

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(90))
            .build()
            .map_err(|e| AppError::Internal(format!("Erro ao criar cliente HTTP: {}", e)))?;

        // Enhance prompt with style preset if specified
        let mut final_prompt = options.prompt.clone();
        if let Some(style) = &options.style_preset {
            let enhancement = match style.to_lowercase().as_str() {
                "publicitário" | "advertising" => {
                    ", commercial advertising photography, professional studio lighting, 8k, sharp focus, award-winning ad"
                }
                "fotográfico" | "photographic" => {
                    ", 35mm photograph, realistic texture, cinematic depth of field, natural lighting, high dynamic range"
                }
                "cinematográfico" | "cinematic" => {
                    ", cinematic lighting, dramatic atmosphere, anamorphic lens, 8k resolution, color graded"
                }
                "minimalista" | "minimalist" => {
                    ", minimalist design, clean composition, soft ambient lighting, elegant, negative space"
                }
                "editorial" => {
                    ", high fashion editorial, vogue style, studio softbox, sophisticated color palette"
                }
                "ilustração" | "illustration" => {
                    ", high quality digital vector art, vibrant colors, clean contours, modern illustration"
                }
                "3d" => {
                    ", 3D octane render, raytracing, subsurface scattering, ambient occlusion, hyper-detailed"
                }
                "produto" | "product" => {
                    ", product photography, hero shot, clean background, reflections, soft studio light"
                }
                "social media" => {
                    ", eye-catching social media aesthetic, vibrant contrast, high engagement, punchy colors"
                }
                _ => "",
            };
            final_prompt.push_str(enhancement);
        }

        let seed = options.seed.unwrap_or_else(|| rand_seed());

        // Validate and clamp steps based on model constraints
        let steps = match model_id.as_str() {
            "black-forest-labs/flux.1-schnell" => options.steps.unwrap_or(4).clamp(1, 4),
            "black-forest-labs/flux.1-dev" => options.steps.unwrap_or(28).clamp(20, 50),
            "stabilityai/stable-diffusion-3.5-large" => options.steps.unwrap_or(25).clamp(20, 50),
            _ => options.steps.unwrap_or(4).clamp(1, 50),
        };

        // Guidance comes from the same capability table the UI shows (single source of truth).
        let cfg_scale = Self::resolve_cfg_scale(&model_id, options.cfg_scale)?;

        let mut payload = serde_json::json!({
            "prompt": final_prompt,
            "width": options.width,
            "height": options.height,
            "steps": steps,
            "cfg_scale": cfg_scale,
            "seed": seed,
            "samples": options.samples.max(1).min(4)
        });

        // Add negative_prompt for models that support it
        if let Some(neg) = &options.negative_prompt {
            if !neg.trim().is_empty() && model_id.contains("stable-diffusion") {
                payload["negative_prompt"] = serde_json::Value::String(neg.clone());
            }
        }

        let resp = client
            .post(&endpoint)
            .header(AUTHORIZATION, format!("Bearer {}", key))
            .header(CONTENT_TYPE, "application/json")
            .json(&payload)
            .send()
            .await
            .map_err(|e| {
                AppError::Nvidia(format!(
                    "Erro ao contatar API de imagem NVIDIA: {}",
                    sanitize_error_text(&e.to_string())
                ))
            })?;

        let status = resp.status();
        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_default();
            let sanitized = sanitize_error_text(&err_body);
            if status.as_u16() == 401 {
                return Err(AppError::Nvidia(
                    "Chave NVIDIA inválida ou sem permissão para modelos visuais (HTTP 401)."
                        .into(),
                ));
            } else if status.as_u16() == 402 || status.as_u16() == 403 {
                return Err(AppError::Nvidia(format!(
                    "Acesso negado ou créditos insuficientes para o modelo '{}' na sua conta NVIDIA. O modelo requer cota ativa.",
                    model_id
                )));
            } else if status.as_u16() == 429 {
                return Err(AppError::Nvidia("Limite de geração por minuto da NVIDIA atingido. Tente novamente em alguns segundos.".into()));
            } else {
                return Err(AppError::Nvidia(format!(
                    "Falha na geração NVIDIA (HTTP {}): {}",
                    status.as_u16(),
                    sanitized
                )));
            }
        }

        let body_json: serde_json::Value = resp.json().await.map_err(|e| {
            AppError::Nvidia(format!("Resposta inválida do serviço de imagem: {}", e))
        })?;

        let _ = std::fs::create_dir_all(output_dir);
        let mut saved_paths = Vec::new();

        // Support NVIDIA NIM artifacts format: { "artifacts": [ { "base64": "..." } ] }
        if let Some(artifacts) = body_json.get("artifacts").and_then(|a| a.as_array()) {
            for (idx, artifact) in artifacts.iter().enumerate() {
                if let Some(b64) = artifact.get("base64").and_then(|b| b.as_str()) {
                    let image_bytes =
                        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64)
                            .map_err(|e| {
                                AppError::Image(format!(
                                    "Falha ao decodificar imagem base64: {}",
                                    e
                                ))
                            })?;

                    let filename = format!(
                        "nvidia_gen_{}_{}_{}.png",
                        chrono::Utc::now().timestamp_millis(),
                        seed,
                        idx
                    );
                    let target_path = output_dir.join(&filename);

                    if !target_path.starts_with(output_dir) {
                        return Err(AppError::InvalidInput(
                            "Violação de caminho de segurança ao salvar imagem".into(),
                        ));
                    }

                    std::fs::write(&target_path, &image_bytes)?;
                    saved_paths.push(target_path.to_string_lossy().to_string());
                }
            }
        }

        // Support OpenAI-compatible format: { "data": [ { "b64_json": "..." } ] }
        if saved_paths.is_empty() {
            if let Some(data_arr) = body_json.get("data").and_then(|d| d.as_array()) {
                for (idx, item) in data_arr.iter().enumerate() {
                    if let Some(b64) = item
                        .get("b64_json")
                        .or_else(|| item.get("base64"))
                        .and_then(|b| b.as_str())
                    {
                        let image_bytes =
                            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64)
                                .map_err(|e| {
                                    AppError::Image(format!(
                                        "Falha ao decodificar imagem base64: {}",
                                        e
                                    ))
                                })?;

                        let filename = format!(
                            "nvidia_gen_{}_{}_{}.png",
                            chrono::Utc::now().timestamp_millis(),
                            seed,
                            idx
                        );
                        let target_path = output_dir.join(&filename);

                        if !target_path.starts_with(output_dir) {
                            return Err(AppError::InvalidInput(
                                "Violação de caminho de segurança ao salvar imagem".into(),
                            ));
                        }

                        std::fs::write(&target_path, &image_bytes)?;
                        saved_paths.push(target_path.to_string_lossy().to_string());
                    }
                }
            }
        }

        // Support single image field format: { "image": "..." }
        if saved_paths.is_empty() {
            if let Some(b64) = body_json.get("image").and_then(|i| i.as_str()) {
                let image_bytes =
                    base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64)
                        .map_err(|e| {
                            AppError::Image(format!("Falha ao decodificar imagem base64: {}", e))
                        })?;

                let filename = format!(
                    "nvidia_gen_{}_{}_0.png",
                    chrono::Utc::now().timestamp_millis(),
                    seed
                );
                let target_path = output_dir.join(&filename);

                if !target_path.starts_with(output_dir) {
                    return Err(AppError::InvalidInput(
                        "Violação de caminho de segurança ao salvar imagem".into(),
                    ));
                }

                std::fs::write(&target_path, &image_bytes)?;
                saved_paths.push(target_path.to_string_lossy().to_string());
            }
        }

        if saved_paths.is_empty() {
            return Err(AppError::Nvidia(
                "Nenhuma imagem gerada foi retornada pela API da NVIDIA.".into(),
            ));
        }

        let duration_ms = start_time.elapsed().as_millis() as u64;
        Ok(NvidiaImageGenResult {
            image_paths: saved_paths,
            prompt: final_prompt,
            seed,
            model_id,
            duration_ms,
        })
    }

    fn generate_local_plan(
        user_prompt: &str,
        project_type: &str,
        style: &str,
        skills_summary: &str,
    ) -> String {
        format!(
            r#"# 🎬 Plano de Motion Design & Direção Criativa (ToolsOnDesk Engine)

## 1. Resumo do Conceito & Narrativa
- **Briefing**: {user_prompt}
- **Tipo de Projeto**: {project_type}
- **Estilo Visual**: {style}
- **Conceito**: Peça de alto impacto visual com hierarquia tipográfica clara e transições fluidas.

## 2. Direção de Arte & Especificações
- **Paleta de Cores**: #15F5BA (Acento Menta), #0B0F10 (Fundo Dark), #141A1C (Superfície)
- **Tipografia**: Geist Sans Bold para chamadas principais, Geist Mono para métricas
- **Iluminação & Foco**: Realce central com gradiente volumétrico suave

## 3. Estrutura Temporal & Cenas
- **Cena 01 (0.0s - 3.0s)**: Abertura cinética com animação Bounce e aceleração Spring. Revelação da chamada principal.
- **Cena 02 (3.0s - 8.0s)**: Fixação da mensagem, transição de escala suave e fechamento com logotipo e chamada de ação.

## 4. Skills Ativas no Estúdio
{skills_summary}
"#,
            user_prompt = user_prompt,
            project_type = project_type,
            style = style,
            skills_summary = if skills_summary.is_empty() {
                "Nenhuma skill específica selecionada"
            } else {
                skills_summary
            },
        )
    }

    pub async fn generate_creative_plan(
        app_data_dir: &Path,
        user_prompt: &str,
        project_type: &str,
        style: &str,
        skills: &[CreativeSkill],
    ) -> AppResult<String> {
        let mut skills_summary = String::new();
        for s in skills.iter().filter(|s| s.enabled) {
            skills_summary.push_str(&format!("- **{}**: {}\n", s.name, s.description));
        }

        let key_opt = SecureVault::get_secret(app_data_dir, NVIDIA_KEY_SECRET_NAME)?;

        if let Some(key) = key_opt {
            let trimmed_key = key.trim();
            if !trimmed_key.is_empty() {
                let client = reqwest::Client::builder()
                    .timeout(Duration::from_secs(45))
                    .build()
                    .map_err(|e| {
                        AppError::Internal(format!("Erro ao criar cliente HTTP: {}", e))
                    })?;

                let system_instructions = format!(
                    r#"Você é o Diretor Criativo e Engenheiro de Motion Design do ToolsOnDesk Creative Studio.
O usuário é um criador ou profissional de negócios que NÃO sabe programar.
Sua missão é interpretar a ideia do usuário e produzir uma resposta estruturada de alto padrão, contendo:
1. Resumo do conceito visual e narrativa
2. Direção de arte recomendada (paleta de cores hexadecimais, tipografia, iluminação)
3. Estrutura de cenas com timing exato em segundos
4. Roteiro de texto para cada cena (títulos, subtítulos, call to action)
5. Efeitos de motion design (fade, zoom, spring, kinetic typography)

Skills ativas no estúdio:
{}

Tipo de projeto: {}
Estilo visual desejado: {}
Responda de forma clara, profissional e motivadora em Português do Brasil."#,
                    skills_summary, project_type, style
                );

                let candidate_models = [
                    "nvidia/llama-3.1-nemotron-70b-instruct",
                    "nvidia/nemotron-4-340b-instruct",
                    "mistralai/mistral-large-2-instruct",
                    "meta/llama-3.2-90b-vision-instruct",
                ];

                let endpoint = format!("{}/chat/completions", NVIDIA_CHAT_BASE_URL);
                let mut last_error = None;

                for model_id in candidate_models {
                    let payload = serde_json::json!({
                        "model": model_id,
                        "messages": [
                            {"role": "system", "content": &system_instructions},
                            {"role": "user", "content": user_prompt}
                        ],
                        "temperature": 0.7,
                        "max_tokens": 1500
                    });

                    let resp = client
                        .post(&endpoint)
                        .header(AUTHORIZATION, format!("Bearer {}", trimmed_key))
                        .header(CONTENT_TYPE, "application/json")
                        .json(&payload)
                        .send()
                        .await;

                    match resp {
                        Ok(r) => {
                            let status = r.status();
                            if status.is_success() {
                                let body: serde_json::Value = r.json().await.map_err(|e| {
                                    AppError::Nvidia(format!(
                                        "Resposta inválida do chat NVIDIA: {}",
                                        e
                                    ))
                                })?;

                                if let Some(content) = body
                                    .get("choices")
                                    .and_then(|c| c.get(0))
                                    .and_then(|c| c.get("message"))
                                    .and_then(|m| m.get("content"))
                                    .and_then(|v| v.as_str())
                                {
                                    if !content.trim().is_empty() {
                                        return Ok(content.to_string());
                                    }
                                }
                            } else if status.as_u16() == 410 || status.as_u16() == 404 {
                                // Model reached end-of-life or is unavailable on endpoint, try next candidate
                                let err_txt = r.text().await.unwrap_or_default();
                                last_error = Some(format!(
                                    "Modelo {} indisponível (HTTP {}): {}",
                                    model_id,
                                    status.as_u16(),
                                    sanitize_error_text(&err_txt)
                                ));
                                continue;
                            } else if status.as_u16() == 401 {
                                return Err(AppError::Nvidia(
                                    "Chave de API NVIDIA inválida ou não autorizada (HTTP 401). Verifique sua chave nas configurações.".into()
                                ));
                            } else {
                                let err_txt = r.text().await.unwrap_or_default();
                                last_error = Some(format!(
                                    "Falha no planejamento com modelo {} (HTTP {}): {}",
                                    model_id,
                                    status.as_u16(),
                                    sanitize_error_text(&err_txt)
                                ));
                            }
                        }
                        Err(e) => {
                            last_error = Some(format!(
                                "Erro de conexão com NVIDIA API ({}): {}",
                                model_id,
                                sanitize_error_text(&e.to_string())
                            ));
                        }
                    }
                }

                if let Some(err) = last_error {
                    eprintln!(
                        "[ToolsOnDesk Warning] NVIDIA NIM não respondeu com sucesso: {}. Utilizando gerador nativo.",
                        err
                    );
                }
            }
        }

        // Native offline-first fallback
        Ok(Self::generate_local_plan(
            user_prompt,
            project_type,
            style,
            &skills_summary,
        ))
    }

    pub async fn generate_video(
        app_data_dir: &Path,
        options: NvidiaVideoGenOptions,
        output_dir: &Path,
    ) -> AppResult<NvidiaVideoGenResult> {
        let key = SecureVault::get_secret(app_data_dir, NVIDIA_KEY_SECRET_NAME)?
            .ok_or_else(|| AppError::Nvidia("Chave NVIDIA não configurada.".into()))?;

        let model_id = options
            .model_id
            .unwrap_or_else(|| "stabilityai/stable-video-diffusion".into());

        // Real check: If calling external video generative model
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| AppError::Internal(format!("Erro ao criar cliente HTTP: {}", e)))?;

        let endpoint = format!("{}/{}", NVIDIA_GENAI_BASE_URL, model_id);
        let payload = serde_json::json!({
            "prompt": options.prompt,
            "duration": options.duration_sec,
            "aspect_ratio": options.aspect_ratio
        });

        let resp = client
            .post(&endpoint)
            .header(AUTHORIZATION, format!("Bearer {}", key))
            .header(CONTENT_TYPE, "application/json")
            .json(&payload)
            .send()
            .await;

        match resp {
            Ok(r) => {
                let status = r.status();
                if status.is_success() {
                    // Generative video returned
                    let body: serde_json::Value = r.json().await.unwrap_or_default();
                    let filename =
                        format!("nvidia_video_{}.mp4", chrono::Utc::now().timestamp_millis());
                    let out_path = output_dir.join(&filename);
                    if let Some(b64) = body.get("video_base64").and_then(|v| v.as_str()) {
                        let bytes =
                            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64)
                                .map_err(|e| {
                                    AppError::Creative(format!("Falha ao decodificar vídeo: {}", e))
                                })?;
                        std::fs::write(&out_path, bytes)?;
                        return Ok(NvidiaVideoGenResult {
                            video_path: out_path.to_string_lossy().to_string(),
                            duration_sec: options.duration_sec,
                            model_id,
                        });
                    }
                }

                // If cloud video model is not authorized or quota exceeded:
                Err(AppError::Nvidia(format!(
                    "O modelo generativo de vídeo na nuvem '{}' não está liberado para sua chave NVIDIA ou requer créditos dedicados de inferência NVCF. Utilize o Modo Vídeo Composto (offline com FFmpeg) para renderizar vídeos completos com transições, música e legendas diretamente no seu computador.",
                    model_id
                )))
            }
            Err(e) => Err(AppError::Nvidia(format!(
                "Falha na chamada ao modelo de vídeo: {}",
                sanitize_error_text(&e.to_string())
            ))),
        }
    }
}

fn rand_seed() -> u64 {
    use std::time::SystemTime;
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(42)
}

#[cfg(test)]
mod capability_contract_tests {
    use super::NvidiaAIProvider;

    /// Keys read by the frontend (`ImageModelCapabilities` in src/types/creative.ts). Missing keys
    /// on the wire made `cfgScale` undefined and crashed the Image Studio.
    const FRONTEND_KEYS: &[&str] = &[
        "id",
        "display_name",
        "provider",
        "supports_dimensions",
        "min_steps",
        "max_steps",
        "default_steps",
        "min_cfg",
        "max_cfg",
        "default_cfg",
        "supports_negative_prompt",
        "supported_aspect_ratios",
    ];

    #[test]
    fn serialized_capabilities_match_frontend_contract() {
        let json = serde_json::to_value(NvidiaAIProvider::list_image_capabilities()).unwrap();
        for cap in json.as_array().unwrap() {
            for key in FRONTEND_KEYS {
                assert!(cap.get(*key).is_some(), "chave {key} ausente em {cap}");
            }
            let n = |k: &str| cap[k].as_f64().unwrap();
            assert!(n("min_cfg") <= n("default_cfg") && n("default_cfg") <= n("max_cfg"));
            assert!(n("min_steps") <= n("default_steps") && n("default_steps") <= n("max_steps"));
        }
    }

    #[test]
    fn cfg_scale_is_validated_against_the_model() {
        let dev = "black-forest-labs/flux.1-dev";
        assert_eq!(NvidiaAIProvider::resolve_cfg_scale(dev, None).unwrap(), 3.5);
        assert_eq!(
            NvidiaAIProvider::resolve_cfg_scale(dev, Some(50.0)).unwrap(),
            10.0
        );
        assert_eq!(
            NvidiaAIProvider::resolve_cfg_scale(dev, Some(0.1)).unwrap(),
            1.0
        );
        assert!(NvidiaAIProvider::resolve_cfg_scale(dev, Some(f32::NAN)).is_err());
        assert_eq!(
            NvidiaAIProvider::resolve_cfg_scale("black-forest-labs/flux.1-schnell", None).unwrap(),
            1.0
        );
    }
}
