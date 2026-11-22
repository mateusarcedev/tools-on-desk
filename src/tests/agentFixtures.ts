import type { AgentInfo } from '../types/creative';

/** Fixtures explícitas para testes unitários (mocks restritos aos testes). */
export function agentFixture(over: Partial<AgentInfo> & { id: string; name: string }): AgentInfo {
  return {
    binary_path: null,
    version: null,
    auth_status: 'not_installed',
    account_info: null,
    default_model: null,
    available_models: [],
    supports_streaming: false,
    is_subscription: false,
    kind: 'local',
    availability: 'not_found',
    environment: 'Linux',
    integration: null,
    auth_method: null,
    detail: null,
    warnings: [],
    login_hint: null,
    other_environment_path: null,
    selectable: false,
    ...over,
  };
}

export const READY_CLAUDE = agentFixture({
  id: 'claude_code',
  name: 'Claude Code',
  binary_path: '/home/u/.local/bin/claude',
  version: '2.1.330 (Claude Code)',
  auth_status: 'authenticated',
  availability: 'ready',
  selectable: true,
  is_subscription: true,
  auth_method: 'subscription',
  account_info: 'Assinatura Claude (pro)',
  integration: 'claude -p --output-format json',
  available_models: [{ id: 'sonnet', name: 'Sonnet (alias oficial)', description: null }],
});

export const READY_CODEX = agentFixture({
  id: 'codex',
  name: 'OpenAI Codex',
  version: 'codex-cli 0.171.0',
  auth_status: 'authenticated',
  availability: 'ready',
  selectable: true,
  is_subscription: true,
  auth_method: 'subscription',
});

export const UNVERIFIED_AGY = agentFixture({
  id: 'antigravity',
  name: 'Google Antigravity',
  version: '1.5.14',
  auth_status: 'unverified',
  availability: 'auth_unverified',
  selectable: true,
  detail: 'A autenticação só é confirmada ao executar um prompt (que consome cota).',
  available_models: [{ id: 'gemini-3.8-flash-high', name: 'Gemini 3.8 Flash (High)', description: null }],
});

export const UNAUTH_CODEX = agentFixture({
  id: 'codex',
  name: 'OpenAI Codex',
  availability: 'unauthenticated',
  auth_status: 'unauthenticated',
  login_hint: 'codex login',
});

export const OTHER_ENV_CLAUDE = agentFixture({
  id: 'claude_code',
  name: 'Claude Code',
  availability: 'other_environment',
  other_environment_path: '/mnt/c/Users/x/AppData/Local/Programs/claude/claude.exe',
  detail: 'Detectado em outro ambiente (Windows).',
});

export const NVIDIA_API = agentFixture({
  id: 'nvidia',
  name: 'NVIDIA NIM',
  kind: 'api',
  environment: 'Nuvem',
  availability: 'auth_unverified',
  auth_status: 'unverified',
  auth_method: 'api_key',
  account_info: 'Chave de API salva no cofre',
});
