//! Execução supervisionada de CLIs de agentes: argumentos estruturados (sem shell), prompt via
//! stdin, diretório de trabalho isolado, timeout, cancelamento, limite de saída e sanitização.

use crate::error::{AppError, AppResult};
use crate::platform::processes::ProcessManager;
use crate::utils::sanitizer::sanitize_error_text;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::watch;

pub const DEFAULT_TIMEOUT_SECS: u64 = 180;
pub const MAX_TIMEOUT_SECS: u64 = 900;
pub const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_PROMPT_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone)]
pub struct RunSpec {
    pub bin: PathBuf,
    pub args: Vec<String>,
    pub stdin: Option<String>,
    pub cwd: Option<PathBuf>,
    pub timeout: Duration,
    /// Variáveis removidas do ambiente do filho (por nome exato).
    pub env_remove: Vec<String>,
    /// Variáveis removidas por prefixo (ex.: sessões aninhadas do Claude Code).
    pub env_remove_prefixes: Vec<String>,
}

impl RunSpec {
    pub fn new(bin: PathBuf, args: Vec<String>) -> Self {
        Self {
            bin,
            args,
            stdin: None,
            cwd: None,
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
            env_remove: vec![],
            env_remove_prefixes: vec![],
        }
    }
}

#[derive(Debug, Clone)]
pub struct RunOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
}

pub fn clamp_timeout(secs: Option<u64>) -> Duration {
    Duration::from_secs(
        secs.unwrap_or(DEFAULT_TIMEOUT_SECS)
            .clamp(5, MAX_TIMEOUT_SECS),
    )
}

pub fn validate_prompt(prompt: &str) -> AppResult<()> {
    if prompt.trim().is_empty() {
        return Err(AppError::InvalidInput("O prompt está vazio.".into()));
    }
    if prompt.len() > MAX_PROMPT_BYTES {
        return Err(AppError::InvalidInput(format!(
            "Prompt excede o limite de {} KiB.",
            MAX_PROMPT_BYTES / 1024
        )));
    }
    Ok(())
}

/// Diretório de trabalho isolado e vazio, para que o agente não enxergue o repositório do usuário.
pub fn isolated_workspace() -> AppResult<PathBuf> {
    let dir = crate::platform::PathManager::workspace_dir().join("agent-runs");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

// ---------------------------------------------------------------------------
// Registro de execuções (cancelamento)
// ---------------------------------------------------------------------------

type Registry = Mutex<HashMap<String, watch::Sender<bool>>>;

fn registry() -> &'static Registry {
    static REG: OnceLock<Registry> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HashMap::new()))
}

pub struct RunGuard {
    run_id: String,
    pub cancel: watch::Receiver<bool>,
}

impl RunGuard {
    pub fn register(run_id: &str) -> AppResult<Self> {
        let (tx, rx) = watch::channel(false);
        let mut map = registry()
            .lock()
            .map_err(|_| AppError::Internal("registro de execuções corrompido".into()))?;
        if map.contains_key(run_id) {
            return Err(AppError::InvalidInput(format!(
                "Já existe uma execução ativa com o id '{run_id}'."
            )));
        }
        map.insert(run_id.to_string(), tx);
        Ok(Self {
            run_id: run_id.to_string(),
            cancel: rx,
        })
    }
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        if let Ok(mut map) = registry().lock() {
            map.remove(&self.run_id);
        }
    }
}

/// Solicita o cancelamento de uma execução ativa. Retorna `true` se o id existia.
pub fn cancel_run(run_id: &str) -> bool {
    registry()
        .lock()
        .ok()
        .and_then(|m| m.get(run_id).map(|tx| tx.send(true).is_ok()))
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Execução
// ---------------------------------------------------------------------------

/// Executa o processo com timeout/cancelamento. `on_stdout_line` recebe cada linha de stdout.
pub async fn run_bounded(
    spec: &RunSpec,
    mut cancel: Option<watch::Receiver<bool>>,
    mut on_stdout_line: impl FnMut(&str),
) -> AppResult<RunOutput> {
    let mut cmd = Command::new(&spec.bin);
    cmd.args(&spec.args);
    ProcessManager::configure_command(&mut cmd);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.stdin(if spec.stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    cmd.kill_on_drop(true);
    if let Some(cwd) = &spec.cwd {
        cmd.current_dir(cwd);
    }
    for k in &spec.env_remove {
        cmd.env_remove(k);
    }
    if !spec.env_remove_prefixes.is_empty() {
        for (k, _) in std::env::vars_os() {
            let key = k.to_string_lossy().to_string();
            if spec.env_remove_prefixes.iter().any(|p| key.starts_with(p)) {
                cmd.env_remove(&key);
            }
        }
    }

    let mut child = cmd.spawn().map_err(|e| {
        AppError::Internal(format!(
            "Não foi possível iniciar '{}': {}",
            spec.bin
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("agente"),
            e
        ))
    })?;

    if let (Some(input), Some(mut stdin)) = (spec.stdin.as_ref(), child.stdin.take()) {
        let input = input.clone();
        tokio::spawn(async move {
            let _ = stdin.write_all(input.as_bytes()).await;
            let _ = stdin.shutdown().await;
        });
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AppError::Internal("stdout indisponível".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| AppError::Internal("stderr indisponível".into()))?;
    let mut out_lines = BufReader::new(stdout).lines();
    let mut err_lines = BufReader::new(stderr).lines();

    let mut out = String::new();
    let mut err = String::new();
    let (mut out_done, mut err_done) = (false, false);
    let mut exit: Option<Option<i32>> = None;
    let mut truncated = false;

    let deadline = tokio::time::sleep(spec.timeout);
    tokio::pin!(deadline);
    let mut drain_deadline: Option<std::pin::Pin<Box<tokio::time::Sleep>>> = None;

    loop {
        if exit.is_some() && out_done && err_done {
            break;
        }
        let cancel_fut = async {
            match cancel.as_mut() {
                Some(rx) => {
                    if *rx.borrow() {
                        return;
                    }
                    let _ = rx.changed().await;
                    if !*rx.borrow() {
                        std::future::pending::<()>().await;
                    }
                }
                None => std::future::pending::<()>().await,
            }
        };
        let drain_fut = async {
            match drain_deadline.as_mut() {
                Some(s) => s.as_mut().await,
                None => std::future::pending::<()>().await,
            }
        };

        tokio::select! {
            line = out_lines.next_line(), if !out_done => {
                match line {
                    Ok(Some(l)) => {
                        on_stdout_line(&l);
                        if out.len() + l.len() < MAX_OUTPUT_BYTES {
                            out.push_str(&l);
                            out.push('\n');
                        } else {
                            truncated = true;
                        }
                    }
                    _ => out_done = true,
                }
            }
            line = err_lines.next_line(), if !err_done => {
                match line {
                    Ok(Some(l)) => {
                        if err.len() + l.len() < 64 * 1024 {
                            err.push_str(&l);
                            err.push('\n');
                        }
                    }
                    _ => err_done = true,
                }
            }
            status = child.wait(), if exit.is_none() => {
                exit = Some(status.ok().and_then(|s| s.code()));
                drain_deadline = Some(Box::pin(tokio::time::sleep(Duration::from_secs(2))));
            }
            _ = &mut deadline => {
                let _ = ProcessManager::terminate_process_tree(&mut child).await;
                return Err(AppError::Internal(format!(
                    "Tempo limite de {}s excedido; o processo foi encerrado.",
                    spec.timeout.as_secs()
                )));
            }
            _ = cancel_fut => {
                let _ = ProcessManager::terminate_process_tree(&mut child).await;
                return Err(AppError::Canceled);
            }
            _ = drain_fut => {
                // O filho saiu, mas netos mantêm os pipes abertos; encerra a espera.
                out_done = true;
                err_done = true;
            }
        }
    }

    if truncated {
        out.push_str("\n[saída truncada pelo limite de segurança]\n");
    }
    Ok(RunOutput {
        stdout: out,
        stderr: err,
        exit_code: exit.flatten(),
    })
}

/// Executa um comando curto de verificação (versão/auth), sem stdin e com timeout.
pub async fn probe(bin: &Path, args: &[&str], timeout: Duration) -> AppResult<RunOutput> {
    let mut spec = RunSpec::new(
        bin.to_path_buf(),
        args.iter().map(|s| s.to_string()).collect(),
    );
    spec.timeout = timeout;
    spec.cwd = std::env::temp_dir().into();
    run_bounded(&spec, None, |_| {}).await
}

/// Resumo curto e sanitizado de stderr para mensagens ao usuário.
pub fn safe_snippet(text: &str, max: usize) -> String {
    let s = sanitize_error_text(text.trim());
    let first: String = s.lines().take(4).collect::<Vec<_>>().join(" | ");
    if first.chars().count() > max {
        let cut: String = first.chars().take(max).collect();
        format!("{cut}…")
    } else {
        first
    }
}

/// Variáveis de sessão do Claude Code que não devem vazar para uma execução aninhada.
pub fn claude_nested_env_prefixes() -> Vec<String> {
    // Preserva variáveis de autenticação legítimas (ex.: CLAUDE_CODE_OAUTH_TOKEN).
    [
        "CLAUDECODE",
        "CLAUDE_CODE_SESSION",
        "CLAUDE_CODE_CHILD",
        "CLAUDE_CODE_MESSAGING",
        "CLAUDE_CODE_ENTRYPOINT",
        "CLAUDE_CODE_EXECPATH",
        "CLAUDE_PID",
        "CLAUDE_EFFORT",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}
