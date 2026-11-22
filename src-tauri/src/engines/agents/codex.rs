use super::discovery::{self, CODEX_SPEC, Located};
use super::runner::{self, RunSpec};
use super::types::{AgentAvailability, AgentInfo};
use super::{RunRequest, prelude, valid_model};
use crate::error::{AppError, AppResult};
use std::time::Duration;

pub struct CodexDriver;

pub const INTEGRATION: &str = "codex exec --json (CLI oficial, sandbox somente leitura)";

#[derive(Debug, PartialEq, Eq)]
pub enum CodexLogin {
    ChatGpt,
    ApiKey,
    LoggedInOther,
    NotLoggedIn,
    Unknown,
}

/// Interpreta `codex login status` (exit 0 = logado; texto indica o método).
pub fn parse_login_status(exit_code: Option<i32>, text: &str) -> CodexLogin {
    let t = text.to_lowercase();
    if exit_code == Some(0) {
        if t.contains("chatgpt") {
            CodexLogin::ChatGpt
        } else if t.contains("api key") || t.contains("apikey") {
            CodexLogin::ApiKey
        } else {
            CodexLogin::LoggedInOther
        }
    } else if t.contains("not logged in") || t.contains("not signed in") {
        CodexLogin::NotLoggedIn
    } else {
        CodexLogin::Unknown
    }
}

/// Extrai a última mensagem do agente (ou o erro) do JSONL de `codex exec --json`.
/// Chama `on_message` a cada mensagem completa recebida.
pub fn parse_jsonl(stdout: &str) -> AppResult<String> {
    let mut last = String::new();
    let mut failure: Option<String> = None;
    for line in stdout.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        match v.get("type").and_then(|t| t.as_str()) {
            Some("item.completed") => {
                if let Some(item) = v.get("item") {
                    if item.get("type").and_then(|t| t.as_str()) == Some("agent_message") {
                        if let Some(t) = item.get("text").and_then(|t| t.as_str()) {
                            last = t.to_string();
                        }
                    }
                }
            }
            Some("turn.failed") | Some("error") => {
                let msg = v
                    .pointer("/error/message")
                    .or_else(|| v.get("message"))
                    .and_then(|m| m.as_str())
                    .unwrap_or("falha sem detalhes");
                failure = Some(msg.to_string());
            }
            _ => {}
        }
    }
    if !last.trim().is_empty() {
        return Ok(last.trim().to_string());
    }
    match failure {
        Some(f) => Err(AppError::Internal(format!(
            "Codex falhou: {}",
            runner::safe_snippet(&f, 300)
        ))),
        None => Err(AppError::Internal(
            "Codex não retornou mensagem de resposta.".into(),
        )),
    }
}

/// Texto de uma linha JSONL que seja mensagem completa (para streaming de progresso).
pub fn message_from_line(line: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    if v.get("type")?.as_str()? != "item.completed" {
        return None;
    }
    let item = v.get("item")?;
    if item.get("type")?.as_str()? != "agent_message" {
        return None;
    }
    item.get("text")?.as_str().map(|s| s.to_string())
}

impl CodexDriver {
    pub async fn detect() -> AgentInfo {
        Self::detect_with(discovery::locate(&CODEX_SPEC).await).await
    }

    pub async fn detect_with(located: Located) -> AgentInfo {
        let (mut info, bin) = match prelude("codex", "OpenAI Codex", INTEGRATION, located) {
            Ok(v) => v,
            Err(done) => return done,
        };
        info.supports_streaming = true;
        info.login_hint = Some("codex login".into());
        if std::env::var_os("OPENAI_API_KEY").is_some() {
            info.warnings.push("OPENAI_API_KEY definida: pode alterar o método de autenticação/cobrança dependendo da configuração do Codex.".into());
        }
        info.version = runner::probe(&bin, &["--version"], Duration::from_secs(8))
            .await
            .ok()
            .filter(|o| o.exit_code == Some(0))
            .map(|o| o.stdout.trim().to_string());

        match runner::probe(&bin, &["login", "status"], Duration::from_secs(15)).await {
            Ok(out) => {
                let text = format!("{}\n{}", out.stdout, out.stderr);
                match parse_login_status(out.exit_code, &text) {
                    CodexLogin::ChatGpt => {
                        info.is_subscription = true;
                        info.auth_method = Some("subscription".into());
                        info.account_info = Some("Login ChatGPT (assinatura)".into());
                        info.detail = Some("Login confirmado por `codex login status`.".into());
                        info.set_availability(AgentAvailability::Ready);
                    }
                    CodexLogin::ApiKey => {
                        info.auth_method = Some("api_key".into());
                        info.account_info = Some("Login por chave de API OpenAI".into());
                        info.warnings.push(
                            "Autenticado por API key: o uso é cobrado por token pela API.".into(),
                        );
                        info.set_availability(AgentAvailability::Ready);
                    }
                    CodexLogin::LoggedInOther => {
                        info.auth_method = Some("unknown".into());
                        info.account_info =
                            Some("Autenticado (método não informado pela CLI)".into());
                        info.set_availability(AgentAvailability::Ready);
                    }
                    CodexLogin::NotLoggedIn => {
                        info.detail = Some(
                            "Instalado, mas sem login. Execute `codex login` no terminal.".into(),
                        );
                        info.set_availability(AgentAvailability::Unauthenticated);
                    }
                    CodexLogin::Unknown => {
                        info.detail = Some(format!(
                            "Resposta inesperada de `codex login status`: {}",
                            runner::safe_snippet(&text, 200)
                        ));
                        info.set_availability(AgentAvailability::CheckError);
                    }
                }
            }
            Err(e) => {
                info.detail = Some(format!("Falha ao verificar autenticação: {e}"));
                info.set_availability(AgentAvailability::CheckError);
            }
        }
        // Sem lista de modelos inventada: o Codex usa o modelo padrão da conta quando nenhum é informado.
        info
    }

    pub fn build_spec(bin: std::path::PathBuf, req: &RunRequest) -> AppResult<RunSpec> {
        let cwd = runner::isolated_workspace()?;
        let mut args: Vec<String> = vec![
            "exec".into(),
            "--json".into(),
            "--ephemeral".into(),
            "--skip-git-repo-check".into(),
            "-s".into(),
            "read-only".into(),
            "-C".into(),
            cwd.to_string_lossy().to_string(),
        ];
        if let Some(m) = req.model.as_deref().filter(|m| !m.is_empty()) {
            if !valid_model(m) {
                return Err(AppError::InvalidInput(
                    "Identificador de modelo inválido.".into(),
                ));
            }
            args.push("-m".into());
            args.push(m.to_string());
        }
        for img in &req.images {
            if std::path::Path::new(img).is_file() {
                args.push("-i".into());
                args.push(img.clone());
            }
        }
        // "-" → o prompt é lido do stdin (não aparece em `ps`).
        args.push("-".into());
        let mut spec = RunSpec::new(bin, args);
        spec.stdin = Some(req.full_prompt());
        spec.cwd = Some(cwd);
        spec.timeout = req.timeout;
        Ok(spec)
    }
}
