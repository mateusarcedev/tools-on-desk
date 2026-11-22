pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod discovery;
pub mod opencode;
pub mod runner;
pub mod types;

pub use antigravity::AntigravityDriver;
pub use claude::ClaudeCodeDriver;
pub use codex::CodexDriver;
pub use opencode::OpenCodeDriver;
pub use types::*;

use crate::error::{AppError, AppResult};
use discovery::Located;
use serde::Serialize;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Pedido de execução normalizado, independente da CLI.
#[derive(Debug, Clone)]
pub struct RunRequest {
    pub prompt: String,
    pub model: Option<String>,
    pub system_instruction: Option<String>,
    pub images: Vec<String>,
    pub timeout: Duration,
}

impl RunRequest {
    pub fn new(prompt: &str, model: Option<&str>, system: Option<&str>) -> Self {
        Self {
            prompt: prompt.to_string(),
            model: model.map(|m| m.to_string()),
            system_instruction: system.map(|s| s.to_string()),
            images: vec![],
            timeout: runner::clamp_timeout(None),
        }
    }

    pub fn full_prompt(&self) -> String {
        match &self.system_instruction {
            Some(sys) if !sys.trim().is_empty() => format!("{sys}\n\n---\n\n{}", self.prompt),
            _ => self.prompt.clone(),
        }
    }
}

/// Evento de progresso emitido ao frontend (`agent-run-event`). Nunca contém credenciais.
#[derive(Debug, Clone, Serialize)]
pub struct AgentRunEvent {
    pub run_id: String,
    /// started | progress | message | completed | failed | canceled
    pub kind: String,
    pub text: Option<String>,
    pub elapsed_ms: u64,
}

/// Modelo seguro para virar argumento de CLI (sem espaços, sem prefixo `-`).
pub fn valid_model(m: &str) -> bool {
    !m.is_empty()
        && m.len() <= 100
        && !m.starts_with('-')
        && m.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '/' | '[' | ']')
        })
}

/// Resolve o binário ou devolve o `AgentInfo` final para NotFound/OtherEnvironment.
pub(crate) fn prelude(
    id: &str,
    name: &str,
    integration: &str,
    located: Located,
) -> Result<(AgentInfo, PathBuf), AgentInfo> {
    let mut info = AgentInfo::blank(id, name);
    info.integration = Some(integration.to_string());
    match located {
        Located::Found { path, environment } => {
            info.binary_path = Some(path.to_string_lossy().to_string());
            info.environment = Some(environment);
            Ok((info, path))
        }
        Located::OtherEnvironment { path, environment } => {
            info.environment = Some(discovery::current_environment_label());
            info.other_environment_path = Some(path);
            info.detail = Some(format!(
                "Detectado em outro ambiente ({environment}), mas não neste ({}). Instale a CLI neste ambiente ou informe o executável manualmente em 'Definir caminho'.",
                discovery::current_environment_label()
            ));
            info.set_availability(AgentAvailability::OtherEnvironment);
            Err(info)
        }
        Located::NotFound => {
            info.environment = Some(discovery::current_environment_label());
            info.detail = Some(
                "Executável não encontrado no PATH nem em diretórios de instalação conhecidos."
                    .into(),
            );
            info.set_availability(AgentAvailability::NotFound);
            Err(info)
        }
    }
}

pub struct AgentManager;

impl AgentManager {
    pub async fn list_agents() -> Vec<AgentInfo> {
        let (codex, agy, claude, opencode) = tokio::join!(
            CodexDriver::detect(),
            AntigravityDriver::detect(),
            ClaudeCodeDriver::detect(),
            OpenCodeDriver::detect()
        );

        vec![claude, codex, agy, opencode]
    }

    /// Provedores por API (separados dos agentes locais). Só informa se há chave salva.
    pub fn api_providers() -> Vec<AgentInfo> {
        let mut nv = AgentInfo::blank("nvidia", "NVIDIA NIM");
        nv.kind = AgentKind::Api;
        nv.integration = Some("API HTTPS (build.nvidia.com) com chave no cofre".into());
        nv.environment = Some("Nuvem".into());
        nv.auth_method = Some("api_key".into());
        let app_dir = crate::utils::PathManager::app_root_dir();
        let has_key = matches!(
            crate::utils::vault::SecureVault::get_secret(
                &app_dir,
                crate::engines::nvidia::NVIDIA_KEY_SECRET_NAME
            ),
            Ok(Some(k)) if !k.trim().is_empty()
        );
        if has_key {
            nv.account_info = Some("Chave de API salva no cofre".into());
            nv.detail = Some(
                "Chave presente; a validade só é confirmada ao validar/usar (Creative Studio)."
                    .into(),
            );
            nv.set_availability(AgentAvailability::AuthUnverified);
        } else {
            nv.detail = Some(
                "Nenhuma chave salva. Configure em Creative Studio → Configurações IA.".into(),
            );
            nv.set_availability(AgentAvailability::Unauthenticated);
        }
        vec![nv]
    }

    pub async fn get_agent_status(agent_id: &str) -> AppResult<AgentInfo> {
        match agent_id {
            "codex" => Ok(CodexDriver::detect().await),
            "antigravity" => Ok(AntigravityDriver::detect().await),
            "claude_code" | "claude" => Ok(ClaudeCodeDriver::detect().await),
            "opencode" => Ok(OpenCodeDriver::detect().await),
            "nvidia" => Ok(Self::api_providers().remove(0)),
            other => Err(AppError::InvalidInput(format!(
                "Agente desconhecido: {}",
                other
            ))),
        }
    }

    /// Define/limpa o executável de um agente (override explícito do usuário).
    pub fn set_binary_override(agent_id: &str, path: Option<&str>) -> AppResult<()> {
        let spec = discovery::spec_for(agent_id)
            .ok_or_else(|| AppError::InvalidInput(format!("Agente desconhecido: {agent_id}")))?;
        discovery::set_override(spec, path.map(std::path::Path::new))
    }

    async fn locate_binary(agent_id: &str) -> AppResult<PathBuf> {
        let spec = discovery::spec_for(agent_id).ok_or_else(|| {
            AppError::InvalidInput(format!(
                "Agente desconhecido ou não executável localmente: {agent_id}"
            ))
        })?;
        match discovery::locate(spec).await {
            Located::Found { path, .. } => Ok(path),
            Located::OtherEnvironment { environment, .. } => Err(AppError::Internal(format!(
                "A CLI foi encontrada apenas em outro ambiente ({environment}). Instale-a neste ambiente ou defina o caminho manualmente."
            ))),
            Located::NotFound => Err(AppError::Internal(format!(
                "Executável do agente '{agent_id}' não encontrado."
            ))),
        }
    }

    /// Execução completa com timeout, cancelamento e eventos de progresso.
    pub async fn execute(
        agent_id: &str,
        req: RunRequest,
        run_id: Option<&str>,
        emit: &(dyn Fn(AgentRunEvent) + Send + Sync),
    ) -> AppResult<String> {
        runner::validate_prompt(&req.prompt)?;
        let id = match agent_id {
            "claude" => "claude_code",
            other => other,
        };
        if id == "nvidia" {
            return Err(AppError::InvalidInput(
                "NVIDIA é um provedor por API: é usado diretamente pelas ferramentas nativas, não como agente local.".into(),
            ));
        }
        let bin = Self::locate_binary(id).await?;
        let spec = match id {
            "claude_code" => ClaudeCodeDriver::build_spec(bin, &req)?,
            "codex" => CodexDriver::build_spec(bin, &req)?,
            "antigravity" => AntigravityDriver::build_spec(bin, &req)?,
            "opencode" => OpenCodeDriver::build_spec(bin, &req)?,
            other => {
                return Err(AppError::InvalidInput(format!(
                    "Agente desconhecido: {other}"
                )));
            }
        };

        let guard = match run_id {
            Some(r) => Some(runner::RunGuard::register(r)?),
            None => None,
        };
        let rid = run_id.unwrap_or("").to_string();
        let started = Instant::now();
        let ev = |kind: &str, text: Option<String>| {
            if !rid.is_empty() {
                emit(AgentRunEvent {
                    run_id: rid.clone(),
                    kind: kind.into(),
                    text,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                });
            }
        };
        ev("started", Some(format!("Executando via {id}")));

        let cancel = guard.as_ref().map(|g| g.cancel.clone());
        let is_codex = id == "codex";
        let result = runner::run_bounded(&spec, cancel, |line| {
            if is_codex {
                if let Some(msg) = codex::message_from_line(line) {
                    ev("message", Some(msg));
                    return;
                }
            }
            ev("progress", None);
        })
        .await;

        let out = match result {
            Ok(o) => o,
            Err(AppError::Canceled) => {
                ev("canceled", None);
                return Err(AppError::Canceled);
            }
            Err(e) => {
                ev("failed", Some(e.to_string()));
                return Err(e);
            }
        };

        let parsed = match id {
            "claude_code" => claude::parse_result(&out.stdout),
            "codex" => codex::parse_jsonl(&out.stdout),
            "antigravity" => antigravity::parse_output(&out.stdout),
            _ => OpenCodeDriver::parse_output(&out.stdout),
        };
        match parsed {
            Ok(text) => {
                ev("completed", None);
                Ok(text)
            }
            Err(e) => {
                let detail = if out.exit_code != Some(0) {
                    format!(
                        "{} (código {:?}; stderr: {})",
                        e,
                        out.exit_code,
                        runner::safe_snippet(&out.stderr, 240)
                    )
                } else {
                    e.to_string()
                };
                ev("failed", Some(detail.clone()));
                Err(AppError::Internal(detail))
            }
        }
    }

    pub async fn execute_prompt(
        agent_id: &str,
        prompt: &str,
        model: Option<&str>,
        system_instruction: Option<&str>,
    ) -> AppResult<String> {
        Self::execute(
            agent_id,
            RunRequest::new(prompt, model, system_instruction),
            None,
            &|_| {},
        )
        .await
    }

    pub async fn enhance_image_prompt(
        agent_id: &str,
        model: Option<&str>,
        raw_prompt: &str,
        style_hint: Option<&str>,
        aspect_ratio: Option<&str>,
        references: &[crate::domain::ProcessedReference],
    ) -> AppResult<EnhancePromptResult> {
        let sys_prompt = r#"Você é um Diretor de Arte Sênior e Especialista em Engenharia de Prompt para IA Generativa Visual (FLUX.1 e Stable Diffusion 3.5).
Sua tarefa é analisar o briefing do usuário, considerando rigorosamente os documentos e imagens de referência fornecidos, para gerar uma direção de arte cinematográfica e publicitária de alto nível.

Regras Obrigatórias:
1. Responda em formato estruturado claro com:
[ENHANCED_PROMPT]: Um prompt descritivo em inglês otimizado para o modelo visual (iluminação, texturas 8k, lente fotográfica, ângulo, composição, atmosfera, integrando elementos das referências).
[REASONING]: Uma explicação concisa (em português) de 2 frases sobre suas escolhas estéticas, fidelidade aos documentos de instrução e detalhes visuais das imagens de referência.
[RECOMMENDED_STYLE]: O estilo ideal (ex: Publicitário, Fotográfico, Cinematográfico, 3D, Minimalista).
[RECOMMENDED_RATIO]: A proporção recomendada (ex: 1:1, 16:9, 9:16, 4:3).

Não inclua textos fora dessa estrutura."#;

        let mut user_prompt = format!(
            "Ideia de imagem: \"{}\"\nEstilo desejado: {}\nProporção pretendida: {}",
            raw_prompt,
            style_hint.unwrap_or("Não especificado"),
            aspect_ratio.unwrap_or("1:1")
        );

        let mut image_paths = Vec::new();

        if !references.is_empty() {
            user_prompt.push_str("\n\n=== ARQUIVOS DE REFERÊNCIA FORNECIDOS PELO USUÁRIO ===\n");
            for ref_item in references {
                user_prompt.push_str(&format!(
                    "\n[Arquivo: {} | Finalidade declarada: {} | Tipo: {:?}]\n",
                    ref_item.file_name,
                    ref_item.purpose.display_label(),
                    ref_item.file_type
                ));

                if let Some(text) = &ref_item.extracted_text {
                    user_prompt.push_str(&format!(
                        "--- Conteúdo extraído do documento ---\n{}\n--------------------------------------\n",
                        text
                    ));
                }

                if ref_item.file_type == crate::domain::ReferenceFileType::Image {
                    if std::path::Path::new(&ref_item.file_path).exists() {
                        image_paths.push(ref_item.file_path.clone());
                    }
                    user_prompt.push_str(&format!(
                        "Dimensões: {}x{}px | Status visual: {}\n",
                        ref_item.width.unwrap_or(0),
                        ref_item.height.unwrap_or(0),
                        ref_item.compatibility.notes
                    ));
                }
            }
            user_prompt.push_str("\nDiretriz: Integre as características de produto, estilo ou texto dos documentos e imagens acima no prompt de geração visual.\n");
        }

        let mut req = RunRequest::new(&user_prompt, model, Some(sys_prompt));
        req.images = image_paths;
        let response = Self::execute(agent_id, req, None, &|_| {}).await?;

        // Parse structured tags
        let mut enhanced_prompt = raw_prompt.to_string();
        let mut reasoning = None;
        let mut recommended_style = None;
        let mut recommended_ratio = None;

        if let Some(pos) = response.find("[ENHANCED_PROMPT]:") {
            let rest = &response[pos + 18..];
            let end_pos = rest.find('[').unwrap_or(rest.len());
            let clean = rest[..end_pos].trim();
            if !clean.is_empty() {
                enhanced_prompt = clean.to_string();
            }
        } else if !response.trim().is_empty() {
            enhanced_prompt = response.trim().to_string();
        }

        if let Some(pos) = response.find("[REASONING]:") {
            let rest = &response[pos + 12..];
            let end_pos = rest.find('[').unwrap_or(rest.len());
            let clean = rest[..end_pos].trim();
            if !clean.is_empty() {
                reasoning = Some(clean.to_string());
            }
        }

        if let Some(pos) = response.find("[RECOMMENDED_STYLE]:") {
            let rest = &response[pos + 20..];
            let end_pos = rest.find('[').unwrap_or(rest.len());
            let clean = rest[..end_pos].trim();
            if !clean.is_empty() {
                recommended_style = Some(clean.to_string());
            }
        }

        if let Some(pos) = response.find("[RECOMMENDED_RATIO]:") {
            let rest = &response[pos + 20..];
            let end_pos = rest.find('[').unwrap_or(rest.len());
            let clean = rest[..end_pos].trim();
            if !clean.is_empty() {
                recommended_ratio = Some(clean.to_string());
            }
        }

        Ok(EnhancePromptResult {
            original_prompt: raw_prompt.to_string(),
            enhanced_prompt,
            creative_reasoning: reasoning,
            recommended_aspect_ratio: recommended_ratio,
            recommended_style,
            agent_used: agent_id.to_string(),
        })
    }
}

#[cfg(test)]
mod tests;
