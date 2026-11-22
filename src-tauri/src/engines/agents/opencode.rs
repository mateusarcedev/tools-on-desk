use super::discovery::{self, Located, OPENCODE_SPEC};
use super::runner::{self, RunSpec};
use super::types::{AgentAvailability, AgentInfo};
use super::{RunRequest, prelude};
use crate::error::{AppError, AppResult};
use std::time::Duration;

pub struct OpenCodeDriver;

pub const INTEGRATION: &str = "opencode run (CLI)";

impl OpenCodeDriver {
    pub async fn detect() -> AgentInfo {
        Self::detect_with(discovery::locate(&OPENCODE_SPEC).await).await
    }

    pub async fn detect_with(located: Located) -> AgentInfo {
        let (mut info, bin) = match prelude("opencode", "OpenCode", INTEGRATION, located) {
            Ok(v) => v,
            Err(done) => return done,
        };
        info.version = runner::probe(&bin, &["--version"], Duration::from_secs(8))
            .await
            .ok()
            .filter(|o| o.exit_code == Some(0))
            .map(|o| o.stdout.trim().to_string());
        info.detail = Some("Provedor/credenciais são configurados no próprio OpenCode; o login não é verificável sem executar um prompt.".into());
        info.set_availability(AgentAvailability::AuthUnverified);
        info
    }

    pub fn build_spec(bin: std::path::PathBuf, req: &RunRequest) -> AppResult<RunSpec> {
        let mut spec = RunSpec::new(bin, vec!["run".into(), req.full_prompt()]);
        spec.cwd = Some(runner::isolated_workspace()?);
        spec.timeout = req.timeout;
        Ok(spec)
    }

    pub fn parse_output(stdout: &str) -> AppResult<String> {
        let t = stdout.trim();
        if t.is_empty() {
            return Err(AppError::Internal("OpenCode retornou texto vazio.".into()));
        }
        Ok(t.to_string())
    }
}
