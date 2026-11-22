//! Descoberta centralizada de CLIs de agentes de IA (Linux, Windows, macOS, WSL).
//!
//! Regras:
//! - Nunca executa shell nem altera PATH/configurações do sistema.
//! - Distingue o ambiente onde o Tools on Desk roda do ambiente onde a CLI foi instalada.
//! - Overrides explícitos do usuário ficam em `agent_overrides.json` (somente caminhos).

use crate::platform::PathManager;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Onde (e em qual ambiente) um executável foi localizado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Located {
    /// Executável utilizável no ambiente atual.
    Found {
        path: PathBuf,
        environment: String,
    },
    /// Existe em outro ambiente; informativo, só executável via override explícito.
    OtherEnvironment {
        path: String,
        environment: String,
    },
    NotFound,
}

/// Descrição estática de como procurar um agente.
pub struct AgentSearchSpec {
    pub agent_id: &'static str,
    pub binary: &'static str,
    /// Caminhos relativos ao HOME (`~/.local/bin/claude`, ...).
    pub home_relative: &'static [&'static str],
    /// Caminhos absolutos conhecidos (Unix).
    pub absolute_unix: &'static [&'static str],
    /// Caminhos relativos a %LOCALAPPDATA% / %APPDATA% (Windows).
    pub windows_relative: &'static [&'static str],
}

pub fn current_environment_label() -> String {
    if cfg!(target_os = "windows") {
        "Windows".into()
    } else if cfg!(target_os = "macos") {
        "macOS".into()
    } else if is_wsl() {
        "WSL (Linux)".into()
    } else {
        "Linux".into()
    }
}

pub fn is_wsl() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/version")
            .map(|v| {
                let l = v.to_lowercase();
                l.contains("microsoft") || l.contains("wsl")
            })
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

fn is_executable_file(p: &Path) -> bool {
    if !p.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p)
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

// ---------------------------------------------------------------------------
// Overrides explícitos
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Serialize, Deserialize)]
struct OverrideFile {
    #[serde(default)]
    binaries: BTreeMap<String, String>,
}

fn overrides_path() -> PathBuf {
    PathManager::config_dir().join("agent_overrides.json")
}

fn read_overrides_from(path: &Path) -> OverrideFile {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn get_override(agent_id: &str) -> Option<PathBuf> {
    read_overrides_from(&overrides_path())
        .binaries
        .get(agent_id)
        .map(PathBuf::from)
}

/// Valida o caminho informado pelo usuário: arquivo existente, executável, nome compatível.
pub fn validate_override(spec: &AgentSearchSpec, path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("Informe um caminho absoluto.".into());
    }
    if !is_executable_file(path) {
        return Err("O caminho não é um arquivo executável existente.".into());
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if stem != spec.binary {
        return Err(format!(
            "O executável deve se chamar '{}' (recebido '{}').",
            spec.binary, stem
        ));
    }
    Ok(())
}

pub fn set_override(spec: &AgentSearchSpec, path: Option<&Path>) -> crate::error::AppResult<()> {
    let file = overrides_path();
    let mut data = read_overrides_from(&file);
    match path {
        Some(p) => {
            validate_override(spec, p).map_err(crate::error::AppError::InvalidInput)?;
            data.binaries
                .insert(spec.agent_id.to_string(), p.to_string_lossy().to_string());
        }
        None => {
            data.binaries.remove(spec.agent_id);
        }
    }
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(&data)
        .map_err(|e| crate::error::AppError::Internal(e.to_string()))?;
    std::fs::write(&file, json)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Localização
// ---------------------------------------------------------------------------

fn path_dirs() -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default()
}

fn exe_names(binary: &str) -> Vec<String> {
    if cfg!(windows) {
        vec![
            format!("{binary}.exe"),
            format!("{binary}.cmd"),
            binary.to_string(),
        ]
    } else {
        vec![binary.to_string()]
    }
}

/// Núcleo puro e testável: procura em `path_dirs` e em candidatos explícitos.
pub fn locate_in(
    spec: &AgentSearchSpec,
    override_path: Option<PathBuf>,
    path_dirs: &[PathBuf],
    home: Option<&Path>,
    extra_dirs: &[PathBuf],
) -> Option<PathBuf> {
    if let Some(p) = override_path {
        if is_executable_file(&p) {
            return Some(p);
        }
    }
    for dir in path_dirs {
        for n in exe_names(spec.binary) {
            let c = dir.join(n);
            if is_executable_file(&c) {
                return Some(c);
            }
        }
    }
    if let Some(h) = home {
        for rel in spec.home_relative {
            let c = h.join(rel);
            if is_executable_file(&c) {
                return Some(c);
            }
        }
    }
    for abs in spec.absolute_unix {
        let c = PathBuf::from(abs);
        if cfg!(unix) && is_executable_file(&c) {
            return Some(c);
        }
    }
    for dir in extra_dirs {
        for n in exe_names(spec.binary) {
            let c = dir.join(n);
            if is_executable_file(&c) {
                return Some(c);
            }
        }
    }
    None
}

fn windows_extra_dirs() -> Vec<PathBuf> {
    let mut out = vec![];
    if cfg!(windows) {
        for var in ["LOCALAPPDATA", "APPDATA"] {
            if let Some(base) = std::env::var_os(var) {
                let base = PathBuf::from(base);
                out.push(base.join("npm"));
                out.push(base.join("Programs"));
            }
        }
    }
    out
}

/// Procura o executável no ambiente atual e, se ausente, sinaliza instalações em outro ambiente.
pub async fn locate(spec: &AgentSearchSpec) -> Located {
    let env_label = current_environment_label();
    let home = home_dir();
    let mut extra = windows_extra_dirs();
    for rel in spec.windows_relative {
        if cfg!(windows) {
            if let Some(base) = std::env::var_os("LOCALAPPDATA") {
                if let Some(parent) = PathBuf::from(base).join(rel).parent() {
                    extra.push(parent.to_path_buf());
                }
            }
        }
    }

    let found = |path: PathBuf| Located::Found {
        path,
        environment: env_label.clone(),
    };
    let managed_only = crate::engines::ExternalToolManager::managed_tools_only();

    // Override explícito do usuário sempre vence.
    if let Some(p) = get_override(spec.agent_id).filter(|p| is_executable_file(p)) {
        return found(p);
    }
    if managed_only {
        // Modo hermético: somente binários gerenciados pelo app.
        return crate::engines::ExternalToolManager::find_executable(spec.binary)
            .map(found)
            .unwrap_or(Located::NotFound);
    }

    // A ordem do PATH do usuário vence diretórios de sistema (evita pegar versões antigas, ex.:
    // /snap/bin, antes da instalação em ~/.local/bin). Apps GUI têm PATH reduzido, então
    // os diretórios de instalação conhecidos vêm logo em seguida.
    let dirs = path_dirs();
    if let Some(p) = locate_in(spec, None, &dirs, home.as_deref(), &extra) {
        return found(p);
    }
    if let Some(p) = crate::engines::ExternalToolManager::find_executable(spec.binary) {
        return found(p);
    }

    if let Some((path, environment)) = other_environment(spec).await {
        return Located::OtherEnvironment { path, environment };
    }
    Located::NotFound
}

#[cfg(target_os = "linux")]
async fn other_environment(spec: &AgentSearchSpec) -> Option<(String, String)> {
    if !is_wsl() {
        return None;
    }
    // WSL → procura instalações do Windows em /mnt/c/Users/*/...
    let users = Path::new("/mnt/c/Users");
    let entries = std::fs::read_dir(users).ok()?;
    for entry in entries.flatten() {
        let base = entry.path();
        let mut cands: Vec<PathBuf> = vec![];
        for rel in spec.windows_relative {
            cands.push(base.join("AppData/Local").join(rel.replace('\\', "/")));
        }
        for n in [".exe", ".cmd"] {
            cands.push(
                base.join("AppData/Roaming/npm")
                    .join(format!("{}{n}", spec.binary)),
            );
            cands.push(base.join(".local/bin").join(format!("{}{n}", spec.binary)));
            cands.push(
                base.join("AppData/Local/Programs")
                    .join(spec.binary)
                    .join(format!("{}{n}", spec.binary)),
            );
        }
        for c in cands {
            if c.is_file() {
                return Some((c.to_string_lossy().to_string(), "Windows".into()));
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
async fn other_environment(spec: &AgentSearchSpec) -> Option<(String, String)> {
    use crate::platform::ProcessManager;
    use tokio::process::Command;
    // Windows → verifica se a CLI existe numa distro WSL (argumentos estruturados, sem shell).
    let mut cmd = Command::new("wsl.exe");
    cmd.args(["-e", "which", spec.binary]);
    ProcessManager::configure_command(&mut cmd);
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::null());
    let out = tokio::time::timeout(std::time::Duration::from_secs(6), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if p.starts_with('/') {
        Some((p, "WSL (Linux)".into()))
    } else {
        None
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
async fn other_environment(_spec: &AgentSearchSpec) -> Option<(String, String)> {
    None
}

pub const CLAUDE_SPEC: AgentSearchSpec = AgentSearchSpec {
    agent_id: "claude_code",
    binary: "claude",
    home_relative: &[
        ".local/bin/claude",
        ".claude/local/claude",
        ".npm-global/bin/claude",
        ".bun/bin/claude",
    ],
    absolute_unix: &[
        "/usr/local/bin/claude",
        "/opt/homebrew/bin/claude",
        "/usr/bin/claude",
    ],
    windows_relative: &["Programs/claude/claude.exe", "Programs/Claude/claude.exe"],
};

pub const CODEX_SPEC: AgentSearchSpec = AgentSearchSpec {
    agent_id: "codex",
    binary: "codex",
    home_relative: &[
        ".local/bin/codex",
        ".cargo/bin/codex",
        ".npm-global/bin/codex",
        ".bun/bin/codex",
    ],
    absolute_unix: &[
        "/usr/local/bin/codex",
        "/opt/homebrew/bin/codex",
        "/usr/bin/codex",
    ],
    windows_relative: &["Programs/Codex/codex.exe", "Programs/codex/codex.exe"],
};

pub const ANTIGRAVITY_SPEC: AgentSearchSpec = AgentSearchSpec {
    agent_id: "antigravity",
    binary: "agy",
    home_relative: &[".local/bin/agy", ".antigravity/bin/agy"],
    absolute_unix: &[
        "/usr/local/bin/agy",
        "/opt/homebrew/bin/agy",
        "/usr/bin/agy",
    ],
    windows_relative: &["Programs/agy/agy.exe", "Programs/Antigravity/bin/agy.exe"],
};

pub const OPENCODE_SPEC: AgentSearchSpec = AgentSearchSpec {
    agent_id: "opencode",
    binary: "opencode",
    home_relative: &[".opencode/bin/opencode", ".local/bin/opencode"],
    absolute_unix: &["/usr/local/bin/opencode", "/opt/homebrew/bin/opencode"],
    windows_relative: &["Programs/OpenCode/opencode.exe"],
};

pub fn spec_for(agent_id: &str) -> Option<&'static AgentSearchSpec> {
    match agent_id {
        "claude_code" | "claude" => Some(&CLAUDE_SPEC),
        "codex" => Some(&CODEX_SPEC),
        "antigravity" | "agy" => Some(&ANTIGRAVITY_SPEC),
        "opencode" => Some(&OPENCODE_SPEC),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn make_exe(dir: &Path, name: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join(name);
        std::fs::write(&p, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    #[cfg(unix)]
    #[test]
    fn finds_in_path_dir() {
        let tmp = tempfile_dir("disc-path");
        let exe = make_exe(&tmp, "claude");
        let got = locate_in(&CLAUDE_SPEC, None, &[tmp.clone()], None, &[]);
        assert_eq!(got, Some(exe));
    }

    #[cfg(unix)]
    #[test]
    fn finds_in_home_relative_when_path_empty() {
        let home = tempfile_dir("disc-home");
        std::fs::create_dir_all(home.join(".local/bin")).unwrap();
        let exe = make_exe(&home.join(".local/bin"), "codex");
        let got = locate_in(&CODEX_SPEC, None, &[], Some(&home), &[]);
        assert_eq!(got, Some(exe));
    }

    #[cfg(unix)]
    #[test]
    fn ignores_non_executable_file() {
        let tmp = tempfile_dir("disc-nonexec");
        std::fs::write(tmp.join("agy"), "x").unwrap();
        assert_eq!(locate_in(&ANTIGRAVITY_SPEC, None, &[tmp], None, &[]), None);
    }

    #[test]
    fn missing_returns_none() {
        let tmp = tempfile_dir("disc-missing");
        assert_eq!(locate_in(&CLAUDE_SPEC, None, &[tmp], None, &[]), None);
    }

    #[cfg(unix)]
    #[test]
    fn override_takes_priority_and_is_validated() {
        let tmp = tempfile_dir("disc-override");
        let exe = make_exe(&tmp, "claude");
        assert!(validate_override(&CLAUDE_SPEC, &exe).is_ok());
        assert!(validate_override(&CODEX_SPEC, &exe).is_err());
        assert!(validate_override(&CLAUDE_SPEC, Path::new("relative/claude")).is_err());
        let got = locate_in(&CLAUDE_SPEC, Some(exe.clone()), &[], None, &[]);
        assert_eq!(got, Some(exe));
    }

    #[test]
    fn spec_lookup_covers_aliases() {
        assert!(spec_for("claude").is_some());
        assert!(spec_for("claude_code").is_some());
        assert!(spec_for("agy").is_some());
        assert!(spec_for("nope").is_none());
    }

    pub(crate) fn tempfile_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "tod-agents-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
}
