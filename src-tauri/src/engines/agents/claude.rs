use super::discovery::{self, CLAUDE_SPEC, Located};
use super::runner::{self, RunSpec};
use super::types::{AgentAvailability, AgentInfo, AgentModel};
use super::{RunRequest, prelude, valid_model};
use crate::error::{AppError, AppResult};
use std::time::Duration;

pub struct ClaudeCodeDriver;

pub const INTEGRATION: &str = "claude -p --output-format json (CLI oficial, sem ferramentas)";

#[derive(Debug, PartialEq, Eq)]
pub struct ClaudeAuth {
    pub logged_in: bool,
    pub method: Option<String>,
    pub plan: Option<String>,
    pub provider: Option<String>,
}

/// Interpreta a saída JSON de `claude auth status` (nunca guarda e-mail, org ou tokens).
pub fn parse_auth_status(stdout: &str) -> Option<ClaudeAuth> {
    let v: serde_json::Value = serde_json::from_str(stdout.trim()).ok()?;
    let logged_in = v.get("loggedIn")?.as_bool()?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(|x| x.to_string());
    Some(ClaudeAuth {
        logged_in,
        method: s("authMethod"),
        plan: s("subscriptionType"),
        provider: s("apiProvider"),
    })
}

/// Extrai o texto final da saída de `claude -p --output-format json`.
pub fn parse_result(stdout: &str) -> AppResult<String> {
    let v: serde_json::Value = serde_json::from_str(stdout.trim())
        .map_err(|_| AppError::Internal("Saída inválida do Claude Code (JSON esperado).".into()))?;
    let obj = match &v {
        serde_json::Value::Array(items) => items
            .iter()
            .rev()
            .find(|i| i.get("type").and_then(|t| t.as_str()) == Some("result"))
            .cloned(),
        serde_json::Value::Object(_) => Some(v.clone()),
        _ => None,
    }
    .ok_or_else(|| AppError::Internal("Saída do Claude Code sem resultado.".into()))?;
    let text = obj
        .get("result")
        .and_then(|r| r.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if obj.get("is_error").and_then(|b| b.as_bool()) == Some(true) {
        return Err(AppError::Internal(format!(
            "Claude Code retornou erro: {}",
            runner::safe_snippet(&text, 300)
        )));
    }
    if text.is_empty() {
        return Err(AppError::Internal(
            "Claude Code retornou texto vazio.".into(),
        ));
    }
    Ok(text)
}

fn env_warnings() -> Vec<String> {
    let mut w = vec![];
    for (var, msg) in [
        (
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_API_KEY definida: a CLI pode usar a API (cobrança por token) em vez da assinatura.",
        ),
        (
            "ANTHROPIC_AUTH_TOKEN",
            "ANTHROPIC_AUTH_TOKEN definida: pode alterar o método de autenticação.",
        ),
        (
            "CLAUDE_CODE_USE_BEDROCK",
            "CLAUDE_CODE_USE_BEDROCK ativa: a execução usa AWS Bedrock, não a assinatura.",
        ),
        (
            "CLAUDE_CODE_USE_VERTEX",
            "CLAUDE_CODE_USE_VERTEX ativa: a execução usa Google Vertex, não a assinatura.",
        ),
    ] {
        if std::env::var_os(var).is_some() {
            w.push(msg.to_string());
        }
    }
    w
}

impl ClaudeCodeDriver {
    pub async fn detect() -> AgentInfo {
        Self::detect_with(discovery::locate(&CLAUDE_SPEC).await).await
    }

    pub async fn detect_with(located: Located) -> AgentInfo {
        let (mut info, bin) = match prelude("claude_code", "Claude Code", INTEGRATION, located) {
            Ok(v) => v,
            Err(done) => return done,
        };
        info.supports_streaming = false;
        info.login_hint = Some("claude auth login".into());
        info.warnings = env_warnings();
        info.available_models = vec![
            AgentModel {
                id: "sonnet".into(),
                name: "Sonnet (alias oficial)".into(),
                description: Some(
                    "Alias resolvido pela própria CLI para o Sonnet mais recente do seu plano"
                        .into(),
                ),
            },
            AgentModel {
                id: "opus".into(),
                name: "Opus (alias oficial)".into(),
                description: Some("Alias para o Opus mais recente disponível no plano".into()),
            },
            AgentModel {
                id: "haiku".into(),
                name: "Haiku (alias oficial)".into(),
                description: Some("Alias para o Haiku mais recente; respostas rápidas".into()),
            },
        ];

        info.version = runner::probe(&bin, &["--version"], Duration::from_secs(8))
            .await
            .ok()
            .filter(|o| o.exit_code == Some(0))
            .map(|o| o.stdout.trim().to_string());

        match runner::probe(&bin, &["auth", "status"], Duration::from_secs(15)).await {
            Ok(out) => match parse_auth_status(&out.stdout) {
                Some(a) if a.logged_in => {
                    let subscription = a.method.as_deref() == Some("claude.ai");
                    info.is_subscription = subscription;
                    info.auth_method = Some(
                        if subscription {
                            "subscription"
                        } else {
                            "api_key"
                        }
                        .into(),
                    );
                    info.account_info = Some(if subscription {
                        format!(
                            "Assinatura Claude ({})",
                            a.plan.as_deref().unwrap_or("plano não informado")
                        )
                    } else {
                        format!(
                            "Autenticado via {}",
                            a.method.as_deref().unwrap_or("método não informado")
                        )
                    });
                    if !subscription {
                        info.warnings.push("Autenticação não é por assinatura claude.ai: o uso pode gerar cobrança por API.".into());
                    }
                    if a.provider.as_deref().is_some_and(|p| p != "firstParty") {
                        info.warnings.push(format!(
                            "Provedor: {} (não é a API Anthropic direta).",
                            a.provider.unwrap_or_default()
                        ));
                    }
                    info.detail = Some("Login confirmado por `claude auth status`.".into());
                    info.set_availability(AgentAvailability::Ready);
                }
                Some(_) => {
                    info.detail = Some(
                        "Instalado, mas sem login. Execute `claude auth login` no terminal.".into(),
                    );
                    info.set_availability(AgentAvailability::Unauthenticated);
                }
                None => {
                    info.detail = Some(format!(
                        "Saída inesperada de `claude auth status`: {}",
                        runner::safe_snippet(&format!("{} {}", out.stdout, out.stderr), 200)
                    ));
                    info.set_availability(AgentAvailability::CheckError);
                }
            },
            Err(e) => {
                info.detail = Some(format!("Falha ao verificar autenticação: {e}"));
                info.set_availability(AgentAvailability::CheckError);
            }
        }
        info
    }

    pub fn build_spec(bin: std::path::PathBuf, req: &RunRequest) -> AppResult<RunSpec> {
        let mut args: Vec<String> = vec![
            "-p".into(),
            "--output-format".into(),
            "json".into(),
            "--no-session-persistence".into(),
            "--disable-slash-commands".into(),
            "--strict-mcp-config".into(),
            // Geração de texto: nenhuma ferramenta (sem leitura/escrita de arquivos nem shell).
            "--tools".into(),
            String::new(),
        ];
        if let Some(m) = req.model.as_deref().filter(|m| !m.is_empty()) {
            if !valid_model(m) {
                return Err(AppError::InvalidInput(
                    "Identificador de modelo inválido.".into(),
                ));
            }
            args.push("--model".into());
            args.push(m.to_string());
        }
        let mut spec = RunSpec::new(bin, args);
        spec.stdin = Some(req.full_prompt());
        spec.cwd = Some(runner::isolated_workspace()?);
        spec.timeout = req.timeout;
        spec.env_remove_prefixes = runner::claude_nested_env_prefixes();
        Ok(spec)
    }
}
