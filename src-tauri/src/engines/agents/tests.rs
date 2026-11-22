//! Testes da infraestrutura de agentes. Usam CLIs falsas (scripts shell) criadas em diretórios
//! temporários — mocks explícitos, restritos a testes. Execuções reais ficam em verificações manuais.
#![cfg(unix)]

use super::discovery::Located;
use super::runner::{self, RunGuard, RunSpec};
use super::types::{AgentAvailability, AgentKind};
use super::*;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "tod-agent-test-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn found(p: PathBuf) -> Located {
    Located::Found {
        path: p,
        environment: "Linux".into(),
    }
}

fn spec_for_script(bin: PathBuf, args: &[&str]) -> RunSpec {
    let mut s = RunSpec::new(bin, args.iter().map(|a| a.to_string()).collect());
    s.cwd = Some(std::env::temp_dir());
    s
}

// ------------------------------ Claude Code ------------------------------

const CLAUDE_OK: &str = r#"
case "$1" in
  --version) echo "9.9.9 (Claude Code)";;
  auth) echo '{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty","email":"secret@example.com","subscriptionType":"pro"}';;
esac"#;

#[tokio::test]
async fn claude_installed_and_authenticated_by_subscription() {
    let d = tmp("claude-ok");
    let info = ClaudeCodeDriver::detect_with(found(script(&d, "claude", CLAUDE_OK))).await;
    assert_eq!(info.availability, AgentAvailability::Ready);
    assert!(info.selectable && info.is_subscription);
    assert_eq!(info.auth_method.as_deref(), Some("subscription"));
    assert_eq!(info.version.as_deref(), Some("9.9.9 (Claude Code)"));
    let json = serde_json::to_string(&info).unwrap();
    assert!(
        !json.contains("secret@example.com"),
        "e-mail não pode vazar para a UI"
    );
}

#[tokio::test]
async fn claude_installed_but_not_authenticated() {
    let d = tmp("claude-unauth");
    let body =
        r#"case "$1" in --version) echo 1.0;; auth) echo '{"loggedIn":false}'; exit 1;; esac"#;
    let info = ClaudeCodeDriver::detect_with(found(script(&d, "claude", body))).await;
    assert_eq!(info.availability, AgentAvailability::Unauthenticated);
    assert!(!info.selectable);
    assert_eq!(info.login_hint.as_deref(), Some("claude auth login"));
}

#[tokio::test]
async fn claude_invalid_auth_output_is_check_error() {
    let d = tmp("claude-garbage");
    let body = r#"case "$1" in --version) echo 1.0;; auth) echo 'oops not json';; esac"#;
    let info = ClaudeCodeDriver::detect_with(found(script(&d, "claude", body))).await;
    assert_eq!(info.availability, AgentAvailability::CheckError);
    assert!(!info.selectable);
}

#[tokio::test]
async fn claude_not_found_and_other_environment() {
    let info = ClaudeCodeDriver::detect_with(Located::NotFound).await;
    assert_eq!(info.availability, AgentAvailability::NotFound);
    assert!(info.binary_path.is_none());

    let info = ClaudeCodeDriver::detect_with(Located::OtherEnvironment {
        path: "C:\\Users\\x\\claude.exe".into(),
        environment: "Windows".into(),
    })
    .await;
    assert_eq!(info.availability, AgentAvailability::OtherEnvironment);
    assert!(info.other_environment_path.is_some());
    assert!(!info.selectable);
}

#[tokio::test]
async fn nonexistent_command_is_reported_not_panicked() {
    let info = ClaudeCodeDriver::detect_with(found(PathBuf::from("/nonexistent/claude"))).await;
    assert_eq!(info.availability, AgentAvailability::CheckError);
}

#[tokio::test]
async fn permission_failure_on_non_executable_file() {
    let d = tmp("perm");
    let p = d.join("claude");
    std::fs::write(&p, "#!/bin/sh\necho hi\n").unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
    let err = runner::run_bounded(&spec_for_script(p, &[]), None, |_| {})
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("Não foi possível iniciar"),
        "{err}"
    );
}

#[test]
fn claude_parse_result_variants() {
    assert_eq!(
        claude::parse_result(r#"{"type":"result","is_error":false,"result":" olá "}"#).unwrap(),
        "olá"
    );
    assert_eq!(
        claude::parse_result(r#"[{"type":"system"},{"type":"result","result":"ok"}]"#).unwrap(),
        "ok"
    );
    assert!(claude::parse_result("not json").is_err());
    assert!(
        claude::parse_result(r#"{"type":"result","is_error":true,"result":"Invalid API key"}"#)
            .is_err()
    );
    assert!(claude::parse_result(r#"{"type":"result","result":""}"#).is_err());
}

#[test]
fn claude_spec_has_no_tools_no_prompt_in_argv_and_rejects_bad_model() {
    let mut req = RunRequest::new("SEGREDO-NO-PROMPT", Some("sonnet"), Some("sys"));
    req.timeout = Duration::from_secs(30);
    let spec = ClaudeCodeDriver::build_spec(PathBuf::from("/bin/claude"), &req).unwrap();
    let joined = spec.args.join(" ");
    assert!(
        !joined.contains("SEGREDO-NO-PROMPT"),
        "prompt deve ir por stdin"
    );
    assert!(spec.stdin.as_deref().unwrap().contains("SEGREDO-NO-PROMPT"));
    let i = spec.args.iter().position(|a| a == "--tools").unwrap();
    assert_eq!(spec.args[i + 1], "");
    assert!(spec.args.contains(&"--no-session-persistence".to_string()));
    assert!(!joined.contains("dangerously"));

    let bad = RunRequest::new("x", Some("--dangerously-skip-permissions"), None);
    assert!(ClaudeCodeDriver::build_spec(PathBuf::from("/bin/claude"), &bad).is_err());
}

// --------------------------------- Codex ---------------------------------

#[tokio::test]
async fn codex_login_variants() {
    let d = tmp("codex");
    let mk = |out: &str, code: i32| {
        script(
            &d,
            &format!("codex{code}{}", out.len()),
            &format!(
                "case \"$1\" in --version) echo 'codex-cli 1.0';; login) echo '{out}'; exit {code};; esac"
            ),
        )
    };
    let chatgpt = CodexDriver::detect_with(found(mk("Logged in using ChatGPT", 0))).await;
    assert_eq!(chatgpt.availability, AgentAvailability::Ready);
    assert!(chatgpt.is_subscription);

    let api = CodexDriver::detect_with(found(mk("Logged in using an API key", 0))).await;
    assert_eq!(api.availability, AgentAvailability::Ready);
    assert!(!api.is_subscription);
    assert!(api.warnings.iter().any(|w| w.contains("API key")));

    let out = CodexDriver::detect_with(found(mk("Not logged in", 1))).await;
    assert_eq!(out.availability, AgentAvailability::Unauthenticated);

    let weird = CodexDriver::detect_with(found(mk("explodiu", 2))).await;
    assert_eq!(weird.availability, AgentAvailability::CheckError);
    assert!(
        chatgpt.available_models.is_empty(),
        "sem modelos inventados"
    );
}

#[test]
fn codex_jsonl_parsing() {
    let ok = "{\"type\":\"thread.started\"}\n{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"resposta\"}}\n{\"type\":\"turn.completed\"}\n";
    assert_eq!(codex::parse_jsonl(ok).unwrap(), "resposta");
    let failed = "{\"type\":\"turn.failed\",\"error\":{\"message\":\"quota exceeded\"}}\n";
    assert!(
        codex::parse_jsonl(failed)
            .unwrap_err()
            .to_string()
            .contains("quota")
    );
    assert!(codex::parse_jsonl("lixo\n\n").is_err());
    assert_eq!(
        codex::message_from_line(
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"x\"}}"
        )
        .as_deref(),
        Some("x")
    );
    assert!(codex::message_from_line("garbage").is_none());
}

#[test]
fn codex_spec_is_read_only_and_reads_prompt_from_stdin() {
    let req = RunRequest::new("PROMPT-SECRETO", Some("gpt-test"), None);
    let spec = CodexDriver::build_spec(PathBuf::from("/bin/codex"), &req).unwrap();
    assert_eq!(spec.args.first().map(String::as_str), Some("exec"));
    assert!(spec.args.windows(2).any(|w| w == ["-s", "read-only"]));
    assert_eq!(spec.args.last().map(String::as_str), Some("-"));
    assert!(!spec.args.join(" ").contains("PROMPT-SECRETO"));
    assert!(
        !spec
            .args
            .iter()
            .any(|a| a.contains("dangerously") || a == "danger-full-access")
    );
}

// ------------------------------- Antigravity -------------------------------

#[tokio::test]
async fn antigravity_models_listed_but_auth_unverified() {
    let d = tmp("agy");
    let body = r#"case "$1" in --version) echo 1.5.14;; models) echo 'Fetching available models...'; printf 'gemini-x\tGemini X\nclaude-y\tClaude Y\n';; esac"#;
    let info = AntigravityDriver::detect_with(found(script(&d, "agy", body))).await;
    assert_eq!(info.availability, AgentAvailability::AuthUnverified);
    assert!(info.selectable);
    assert_eq!(info.version.as_deref(), Some("1.5.14"));
    assert_eq!(info.available_models.len(), 2);
    assert!(info.detail.unwrap().contains("consome cota"));
}

#[tokio::test]
async fn antigravity_no_models_is_check_error() {
    let d = tmp("agy-empty");
    let body =
        r#"case "$1" in --version) echo 1.0;; models) echo 'Fetching available models...';; esac"#;
    let info = AntigravityDriver::detect_with(found(script(&d, "agy", body))).await;
    assert_eq!(info.availability, AgentAvailability::CheckError);
    assert!(!info.selectable);
}

#[test]
fn antigravity_spec_is_sandboxed_and_never_skips_permissions() {
    let req = RunRequest::new("oi", Some("gemini-x"), None);
    let spec = AntigravityDriver::build_spec(PathBuf::from("/bin/agy"), &req).unwrap();
    assert!(spec.args.contains(&"--sandbox".to_string()));
    assert!(!spec.args.iter().any(|a| a.contains("dangerously")));
    assert!(
        AntigravityDriver::build_spec(
            PathBuf::from("/bin/agy"),
            &RunRequest::new("x", Some("a b"), None)
        )
        .is_err()
    );
}

// ---------------------------- Runner: processos ----------------------------

#[tokio::test]
async fn runner_delivers_stdin_and_captures_stdout() {
    let d = tmp("stdin");
    let bin = script(&d, "echoer", "cat");
    let mut s = spec_for_script(bin, &[]);
    s.stdin = Some("olá mundo".into());
    let out = runner::run_bounded(&s, None, |_| {}).await.unwrap();
    assert_eq!(out.stdout.trim(), "olá mundo");
    assert_eq!(out.exit_code, Some(0));
}

#[tokio::test]
async fn runner_times_out_and_kills_process() {
    let d = tmp("timeout");
    let bin = script(&d, "slow", "sleep 30");
    let mut s = spec_for_script(bin, &[]);
    s.timeout = Duration::from_millis(400);
    let t0 = std::time::Instant::now();
    let err = runner::run_bounded(&s, None, |_| {}).await.unwrap_err();
    assert!(err.to_string().contains("Tempo limite"), "{err}");
    assert!(t0.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn runner_cancellation_terminates_process() {
    let d = tmp("cancel");
    let bin = script(&d, "slow", "sleep 30");
    let guard = RunGuard::register("test-cancel-run").unwrap();
    let s = spec_for_script(bin, &[]);
    let rx = guard.cancel.clone();
    let handle = tokio::spawn(async move { runner::run_bounded(&s, Some(rx), |_| {}).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(runner::cancel_run("test-cancel-run"));
    let res = tokio::time::timeout(Duration::from_secs(5), handle)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(res, Err(crate::error::AppError::Canceled)));
    drop(guard);
    assert!(
        !runner::cancel_run("test-cancel-run"),
        "registro deve ser limpo"
    );
}

#[tokio::test]
async fn runner_rejects_duplicate_run_id() {
    let g = RunGuard::register("dup-run").unwrap();
    assert!(RunGuard::register("dup-run").is_err());
    drop(g);
    assert!(RunGuard::register("dup-run").is_ok());
}

#[tokio::test]
async fn runner_strips_nested_session_env_but_keeps_others() {
    let d = tmp("env");
    let bin = script(
        &d,
        "printenv_script",
        r#"echo "NESTED=${TODTEST_NESTED_SESSION:-unset} KEEP=${TODTEST_KEEP:-unset}""#,
    );
    // SAFETY: variável exclusiva deste teste.
    unsafe {
        std::env::set_var("TODTEST_NESTED_SESSION", "x");
        std::env::set_var("TODTEST_KEEP", "y");
    }
    let mut s = spec_for_script(bin, &[]);
    s.env_remove_prefixes = vec!["TODTEST_NESTED".into()];
    let out = runner::run_bounded(&s, None, |_| {}).await.unwrap();
    assert!(
        out.stdout.contains("NESTED=unset") && out.stdout.contains("KEEP=y"),
        "{}",
        out.stdout
    );
}

#[tokio::test]
async fn runner_output_is_capped() {
    let d = tmp("cap");
    let bin = script(
        &d,
        "flood",
        "yes AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA | head -c 6000000",
    );
    let s = spec_for_script(bin, &[]);
    let out = runner::run_bounded(&s, None, |_| {}).await.unwrap();
    assert!(out.stdout.len() <= runner::MAX_OUTPUT_BYTES + 200);
    assert!(out.stdout.contains("truncada"));
}

#[tokio::test]
async fn execute_rejects_unknown_agent_empty_prompt_and_nvidia() {
    let noop = |_e: AgentRunEvent| {};
    assert!(
        AgentManager::execute("xyz", RunRequest::new("oi", None, None), None, &noop)
            .await
            .is_err()
    );
    assert!(
        AgentManager::execute("codex", RunRequest::new("   ", None, None), None, &noop)
            .await
            .is_err()
    );
    let e = AgentManager::execute("nvidia", RunRequest::new("oi", None, None), None, &noop)
        .await
        .unwrap_err();
    assert!(e.to_string().contains("provedor por API"));
}

// ------------------------------ Segurança/logs ------------------------------

#[test]
fn snippets_never_leak_credentials() {
    let raw = "Authorization: Bearer sk-ant-abcdefghijklmnopqrstuvwxyz0123 key nvapi-ABCDEFGHIJKLMNOPQRSTUVWXYZ012345 token=abc123secret at /home/mateus/projeto/x";
    let s = runner::safe_snippet(raw, 400);
    for needle in [
        "sk-ant-abcdefghijklmnopqrstuvwxyz0123",
        "nvapi-ABCDEFGHIJKLMNOPQRSTUVWXYZ012345",
        "abc123secret",
        "/home/mateus/",
    ] {
        assert!(!s.contains(needle), "vazou {needle}: {s}");
    }
}

#[test]
fn model_validation() {
    assert!(valid_model("gemini-3.8-flash-high"));
    assert!(valid_model("claude-opus-4-6-thinking"));
    assert!(!valid_model("--flag"));
    assert!(!valid_model("a b"));
    assert!(!valid_model("a;rm -rf"));
    assert!(!valid_model(""));
}

// --------------------- Compatibilidade agente local × API ---------------------

#[test]
fn api_providers_are_separate_from_local_agents() {
    let api = AgentManager::api_providers();
    assert!(api.iter().all(|a| a.kind == AgentKind::Api));
    assert!(api.iter().any(|a| a.id == "nvidia"));
    let json = serde_json::to_string(&api).unwrap();
    assert!(!json.contains("nvapi-"), "nenhuma chave na saída IPC");
}

#[test]
fn legacy_motion_briefing_without_agent_fields_still_deserializes() {
    let legacy = r#"{"prompt":"p","project_type":"reels","style":"s","aspect_ratio":"9:16","references":[]}"#;
    let b: crate::engines::MotionBriefing = serde_json::from_str(legacy).unwrap();
    assert!(
        b.agent_id.is_none(),
        "sem agente → fluxo NVIDIA/local preservado"
    );
}

#[test]
fn motion_agent_plan_parsing_rejects_garbage_and_fences() {
    use crate::engines::MotionDirector;
    assert!(MotionDirector::parse_agent_plan("sem json").is_err());
    assert!(MotionDirector::parse_agent_plan("```json\n{\"a\":1}\n```").is_err());
}

/// Verificação REAL (não consome cota): `cargo test --lib real_agents_detection -- --ignored --nocapture`.
#[tokio::test]
#[ignore]
async fn real_agents_detection() {
    let mut all = AgentManager::list_agents().await;
    all.extend(AgentManager::api_providers());
    for a in all {
        println!(
            "{:<12} {:?} sel={} env={:?} ver={:?} auth={:?} sub={} models={} warn={}",
            a.id,
            a.availability,
            a.selectable,
            a.environment,
            a.version,
            a.auth_method,
            a.is_subscription,
            a.available_models.len(),
            a.warnings.len()
        );
    }
}
