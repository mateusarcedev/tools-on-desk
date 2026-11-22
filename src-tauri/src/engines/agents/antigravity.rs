use super::discovery::{self, ANTIGRAVITY_SPEC, Located};
use super::runner::{self, RunSpec};
use super::types::{AgentAvailability, AgentInfo, AgentModel};
use super::{RunRequest, prelude, valid_model};
use crate::error::{AppError, AppResult};
use std::time::Duration;

pub struct AntigravityDriver;

pub const INTEGRATION: &str = "agy -p (CLI oficial do Antigravity, modo print, sandbox)";

/// `agy models` imprime linhas `id<TAB>nome`, precedidas de mensagens de progresso.
pub fn parse_models(stdout: &str) -> Vec<AgentModel> {
    stdout
        .lines()
        .filter_map(|l| {
            let (id, name) = l.split_once('\t')?;
            let id = id.trim();
            let name = name.trim();
            if id.is_empty() || name.is_empty() || !valid_model(id) {
                return None;
            }
            Some(AgentModel {
                id: id.to_string(),
                name: name.to_string(),
                description: None,
            })
        })
        .collect()
}

pub fn parse_output(stdout: &str) -> AppResult<String> {
    let t = stdout.trim();
    if t.is_empty() {
        return Err(AppError::Internal(
            "Antigravity retornou texto vazio.".into(),
        ));
    }
    Ok(t.to_string())
}

impl AntigravityDriver {
    pub async fn detect() -> AgentInfo {
        Self::detect_with(discovery::locate(&ANTIGRAVITY_SPEC).await).await
    }

    pub async fn detect_with(located: Located) -> AgentInfo {
        let (mut info, bin) =
            match prelude("antigravity", "Google Antigravity", INTEGRATION, located) {
                Ok(v) => v,
                Err(done) => return done,
            };
        info.supports_streaming = false;
        info.is_subscription = true;
        info.version = runner::probe(&bin, &["--version"], Duration::from_secs(8))
            .await
            .ok()
            .filter(|o| o.exit_code == Some(0))
            .map(|o| o.stdout.trim().to_string());

        // `agy models` consulta a rede (~2 s); timeout folgado.
        match runner::probe(&bin, &["models"], Duration::from_secs(25)).await {
            Ok(out) if out.exit_code == Some(0) => {
                let models = parse_models(&out.stdout);
                if models.is_empty() {
                    info.detail = Some("`agy models` não retornou modelos; verifique o login no aplicativo Antigravity.".into());
                    info.set_availability(AgentAvailability::CheckError);
                } else {
                    info.default_model = None;
                    info.available_models = models;
                    info.auth_method = Some("unknown".into());
                    info.detail = Some("A CLI `agy` não possui comando de status de login. A lista de modelos foi obtida, mas a autenticação só é confirmada ao executar um prompt (que consome cota).".into());
                    info.set_availability(AgentAvailability::AuthUnverified);
                }
            }
            Ok(out) => {
                info.detail = Some(format!(
                    "`agy models` falhou: {}",
                    runner::safe_snippet(&format!("{} {}", out.stdout, out.stderr), 200)
                ));
                info.set_availability(AgentAvailability::CheckError);
            }
            Err(e) => {
                info.detail = Some(format!("Falha ao consultar modelos: {e}"));
                info.set_availability(AgentAvailability::CheckError);
            }
        }
        info
    }

    pub fn build_spec(bin: std::path::PathBuf, req: &RunRequest) -> AppResult<RunSpec> {
        let mut args: Vec<String> = vec![
            "--sandbox".into(),
            "--output-format".into(),
            "text".into(),
            "--print-timeout".into(),
            format!("{}s", req.timeout.as_secs()),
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
        let mut prompt = String::new();
        if !req.images.is_empty() {
            prompt.push_str("[ARQUIVOS DE IMAGEM PARA ANÁLISE]:\n");
            for p in &req.images {
                prompt.push_str(&format!("- {p}\n"));
            }
            prompt.push('\n');
        }
        prompt.push_str(&req.full_prompt());
        // `-p` recebe o prompt como valor (a CLI não documenta leitura por stdin).
        args.push("-p".into());
        args.push(prompt);
        let mut spec = RunSpec::new(bin, args);
        spec.cwd = Some(runner::isolated_workspace()?);
        spec.timeout = req.timeout;
        Ok(spec)
    }
}
