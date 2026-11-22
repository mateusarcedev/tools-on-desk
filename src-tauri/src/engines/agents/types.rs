use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgentAuthStatus {
    Authenticated,
    Unauthenticated,
    NotInstalled,
    /// Executável presente, mas a CLI não oferece verificação de login sem executar um prompt.
    Unverified,
    Error,
}

/// Estado real e detalhado de um agente local (não presume autenticação pela presença do binário).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgentAvailability {
    /// Instalado e autenticado (verificado pelo comando oficial da CLI).
    Ready,
    /// Instalado, mas sem login válido.
    Unauthenticated,
    /// Instalado; a CLI não permite confirmar o login sem gastar cota.
    AuthUnverified,
    #[default]
    NotFound,
    /// Encontrado em outro ambiente (ex.: Windows visto do WSL, ou WSL visto do Windows).
    OtherEnvironment,
    /// Integração oficial inexistente para este agente nesta versão.
    Unsupported,
    /// A verificação falhou (timeout, saída inválida, erro de execução).
    CheckError,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    #[default]
    Local,
    Api,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentModel {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub auth_status: AgentAuthStatus,
    pub account_info: Option<String>,
    pub default_model: Option<String>,
    pub available_models: Vec<AgentModel>,
    pub supports_streaming: bool,
    pub is_subscription: bool,
    #[serde(default)]
    pub kind: AgentKind,
    #[serde(default)]
    pub availability: AgentAvailability,
    /// Ambiente onde o executável foi encontrado (ex.: "Linux", "Windows", "WSL (Linux)").
    #[serde(default)]
    pub environment: Option<String>,
    /// Mecanismo de integração usado (ex.: "claude -p --output-format json").
    #[serde(default)]
    pub integration: Option<String>,
    /// "subscription" | "api_key" | "unknown" | ...
    #[serde(default)]
    pub auth_method: Option<String>,
    /// Explicação humana do estado (sem credenciais).
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Comando oficial para autenticar (executado pelo usuário no terminal).
    #[serde(default)]
    pub login_hint: Option<String>,
    /// Caminho encontrado em outro ambiente (informativo).
    #[serde(default)]
    pub other_environment_path: Option<String>,
    /// Pode ser escolhido para executar tarefas.
    #[serde(default)]
    pub selectable: bool,
}

impl AgentInfo {
    pub fn blank(id: &str, name: &str) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            binary_path: None,
            version: None,
            auth_status: AgentAuthStatus::NotInstalled,
            account_info: None,
            default_model: None,
            available_models: vec![],
            supports_streaming: false,
            is_subscription: false,
            kind: AgentKind::Local,
            availability: AgentAvailability::NotFound,
            environment: None,
            integration: None,
            auth_method: None,
            detail: None,
            warnings: vec![],
            login_hint: None,
            other_environment_path: None,
            selectable: false,
        }
    }

    /// Define a disponibilidade e mantém `auth_status`/`selectable` coerentes.
    pub fn set_availability(&mut self, a: AgentAvailability) {
        self.availability = a;
        self.auth_status = match a {
            AgentAvailability::Ready => AgentAuthStatus::Authenticated,
            AgentAvailability::Unauthenticated => AgentAuthStatus::Unauthenticated,
            AgentAvailability::AuthUnverified => AgentAuthStatus::Unverified,
            AgentAvailability::NotFound
            | AgentAvailability::OtherEnvironment
            | AgentAvailability::Unsupported => AgentAuthStatus::NotInstalled,
            AgentAvailability::CheckError => AgentAuthStatus::Error,
        };
        self.selectable = matches!(
            a,
            AgentAvailability::Ready | AgentAvailability::AuthUnverified
        );
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum AgentEvent {
    SessionStarted {
        session_id: String,
        agent_id: String,
        model: String,
    },
    MessageDelta {
        text: String,
    },
    ReasoningSummary {
        summary: String,
    },
    ToolRequested {
        tool_call_id: String,
        tool_name: String,
        arguments_json: String,
    },
    ToolResult {
        tool_call_id: String,
        result: String,
    },
    AgentCompleted {
        final_text: String,
        prompt_tokens: Option<u32>,
        completion_tokens: Option<u32>,
    },
    AgentFailed {
        error: String,
    },
    SessionInterrupted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecuteAgentPromptPayload {
    pub agent_id: String,
    pub prompt: String,
    pub model: Option<String>,
    pub system_instruction: Option<String>,
    /// Identificador da execução, usado para cancelar (`cancel_agent_run`) e correlacionar eventos.
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnhancePromptResult {
    pub original_prompt: String,
    pub enhanced_prompt: String,
    pub creative_reasoning: Option<String>,
    pub recommended_aspect_ratio: Option<String>,
    pub recommended_style: Option<String>,
    pub agent_used: String,
}
