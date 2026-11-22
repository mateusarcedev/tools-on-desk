import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import React from 'react';
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react';
import { AiAgentsSettings } from '../components/screens/settings/AiAgentsSettings';
import { AgentPicker, AgentChoice } from '../components/creative/AgentPicker';
import { TauriService } from '../services/tauri';
import { groupAgents, pickDefaultAgent, isRunnableLocalAgent } from '../services/agents';
import {
  agentFixture,
  READY_CLAUDE,
  READY_CODEX,
  UNVERIFIED_AGY,
  UNAUTH_CODEX,
  OTHER_ENV_CLAUDE,
  NVIDIA_API,
} from './agentFixtures';

beforeEach(() => {
  vi.restoreAllMocks();
});

describe('agent helpers', () => {
  it('separates local agents from API providers', () => {
    const { local, api } = groupAgents([READY_CLAUDE, NVIDIA_API, READY_CODEX]);
    expect(local.map((a) => a.id)).toEqual(['claude_code', 'codex']);
    expect(api.map((a) => a.id)).toEqual(['nvidia']);
  });

  it('never picks an unavailable agent and prefers a verified one', () => {
    expect(pickDefaultAgent([UNAUTH_CODEX, OTHER_ENV_CLAUDE])).toBeNull();
    expect(pickDefaultAgent([UNVERIFIED_AGY, READY_CODEX])?.id).toBe('codex');
    expect(pickDefaultAgent([UNVERIFIED_AGY, NVIDIA_API])?.id).toBe('antigravity');
    expect(pickDefaultAgent([READY_CLAUDE, READY_CODEX], 'codex')?.id).toBe('codex');
  });

  it('API providers are never runnable as local agents', () => {
    expect(isRunnableLocalAgent(NVIDIA_API)).toBe(false);
  });
});

describe('AiAgentsSettings states', () => {
  it('shows each real state, separate groups, and keeps NVIDIA configuration visible', async () => {
    vi.spyOn(TauriService, 'listAgentEngines').mockResolvedValue([
      READY_CLAUDE,
      UNAUTH_CODEX,
      UNVERIFIED_AGY,
      agentFixture({ id: 'opencode', name: 'OpenCode' }),
      NVIDIA_API,
    ]);
    render(<AiAgentsSettings />);

    await waitFor(() => expect(screen.getByTestId('agent-status-claude_code')).toBeInTheDocument());
    expect(screen.getByText('Agentes locais')).toBeInTheDocument();
    expect(screen.getByText('Provedores por API')).toBeInTheDocument();
    expect(screen.getByTestId('agent-status-claude_code')).toHaveTextContent('Instalado e autenticado');
    expect(screen.getByTestId('agent-status-codex')).toHaveTextContent('Instalado, não autenticado');
    expect(screen.getByTestId('agent-status-antigravity')).toHaveTextContent('login não verificável');
    expect(screen.getByTestId('agent-status-opencode')).toHaveTextContent('Não encontrado');

    // Fluxo oficial de login é exibido, nunca executado pela UI
    expect(screen.getByText('codex login')).toBeInTheDocument();

    // NVIDIA permanece no grupo de API, fora dos agentes locais
    const nvidia = screen.getByTestId('agent-card-nvidia');
    expect(within(nvidia).getByText('NVIDIA NIM')).toBeInTheDocument();
    expect(within(screen.getByTestId('agent-card-claude_code')).queryByText('NVIDIA NIM')).toBeNull();
  });

  it('shows other-environment path and allows setting an explicit executable path', async () => {
    vi.spyOn(TauriService, 'listAgentEngines').mockResolvedValue([OTHER_ENV_CLAUDE]);
    const setOverride = vi.spyOn(TauriService, 'setAgentBinaryOverride').mockResolvedValue();
    render(<AiAgentsSettings />);

    await waitFor(() => expect(screen.getByTestId('agent-status-claude_code')).toHaveTextContent('outro ambiente'));
    expect(screen.getByText(/claude\.exe/)).toBeInTheDocument();

    const input = screen.getByLabelText(/Caminho do executável de Claude Code/);
    fireEvent.change(input, { target: { value: '/opt/claude/bin/claude' } });
    fireEvent.click(screen.getByRole('button', { name: /Definir caminho/ }));
    await waitFor(() => expect(setOverride).toHaveBeenCalledWith('claude_code', '/opt/claude/bin/claude'));
  });

  it('re-scans agents on demand', async () => {
    const list = vi.spyOn(TauriService, 'listAgentEngines').mockResolvedValue([UNAUTH_CODEX]);
    render(<AiAgentsSettings />);
    await waitFor(() => expect(list).toHaveBeenCalledTimes(1));
    list.mockResolvedValue([READY_CODEX]);
    fireEvent.click(screen.getByRole('button', { name: /Verificar novamente/ }));
    await waitFor(() => expect(screen.getByTestId('agent-status-codex')).toHaveTextContent('Instalado e autenticado'));
  });

  it('does not allow running with no usable agent', async () => {
    vi.spyOn(TauriService, 'listAgentEngines').mockResolvedValue([UNAUTH_CODEX, OTHER_ENV_CLAUDE, NVIDIA_API]);
    render(<AiAgentsSettings />);
    const btn = await screen.findByRole('button', { name: /Executar \(consome cota\)/ });
    await waitFor(() => expect(btn).toBeDisabled());
    expect(screen.getByText(/Nenhum agente local utilizável/)).toBeInTheDocument();
  });

  it('runs with a run id, shows cancel while running, and reports cancellation', async () => {
    vi.spyOn(TauriService, 'listAgentEngines').mockResolvedValue([READY_CODEX]);
    let reject!: (e: Error) => void;
    const exec = vi.spyOn(TauriService, 'executeAgentPrompt').mockImplementation(
      () => new Promise<string>((_res, rej) => (reject = rej))
    );
    const cancel = vi.spyOn(TauriService, 'cancelAgentRun').mockResolvedValue(true);
    render(<AiAgentsSettings />);

    const run = await screen.findByRole('button', { name: /Executar \(consome cota\)/ });
    await waitFor(() => expect(run).not.toBeDisabled());
    fireEvent.click(run);

    const cancelBtn = await screen.findByRole('button', { name: 'Cancelar' });
    const runId = exec.mock.calls[0][3]?.runId;
    expect(runId).toMatch(/^run-/);
    fireEvent.click(cancelBtn);
    await waitFor(() => expect(cancel).toHaveBeenCalledWith(runId));
    reject(new Error('Operação cancelada pelo usuário'));
    await waitFor(() => expect(screen.getByText('Execução cancelada.')).toBeInTheDocument());
  });

  it('surfaces execution failures instead of faking success', async () => {
    vi.spyOn(TauriService, 'listAgentEngines').mockResolvedValue([READY_CODEX]);
    vi.spyOn(TauriService, 'executeAgentPrompt').mockRejectedValue(new Error('Tempo limite de 180s excedido'));
    render(<AiAgentsSettings />);
    const run = await screen.findByRole('button', { name: /Executar \(consome cota\)/ });
    await waitFor(() => expect(run).not.toBeDisabled());
    fireEvent.click(run);
    await waitFor(() => expect(screen.getByText(/Erro na execução: Tempo limite/)).toBeInTheDocument());
  });
});

describe('AgentPicker', () => {
  const Harness: React.FC<{ onChange: (c: AgentChoice) => void }> = ({ onChange }) => {
    const [v, setV] = React.useState<AgentChoice>({ agentId: '', model: '' });
    return (
      <AgentPicker
        value={v}
        onChange={(n) => {
          setV(n);
          onChange(n);
        }}
      />
    );
  };

  it('offers default flow + only usable local agents, disabling the others', async () => {
    vi.spyOn(TauriService, 'listAgentEngines').mockResolvedValue([
      READY_CLAUDE,
      UNAUTH_CODEX,
      OTHER_ENV_CLAUDE.id === 'claude_code' ? UNVERIFIED_AGY : UNVERIFIED_AGY,
      NVIDIA_API,
    ]);
    const onChange = vi.fn();
    render(<Harness onChange={onChange} />);
    const select = await screen.findByLabelText('Agente ou provedor de planejamento');
    await waitFor(() => expect(within(select).getAllByRole('option').length).toBeGreaterThan(2));

    const codex = within(select).getByRole('option', { name: /OpenAI Codex/ }) as HTMLOptionElement;
    expect(codex.disabled).toBe(true);
    const claude = within(select).getByRole('option', { name: /Claude Code/ }) as HTMLOptionElement;
    expect(claude.disabled).toBe(false);
    // NVIDIA não aparece como agente local; fluxo padrão menciona o provedor por API
    expect(within(select).getByRole('option', { name: /Provedor por API \(NVIDIA\)/ })).toBeInTheDocument();

    fireEvent.change(select, { target: { value: 'claude_code' } });
    expect(onChange).toHaveBeenCalledWith({ agentId: 'claude_code', model: '' });
    // aviso de cota ao escolher agente verificado
    expect(await screen.findByText(/consome cota\/uso do seu plano/)).toBeInTheDocument();
  });

  it('shows a clear error when detection fails', async () => {
    vi.spyOn(TauriService, 'listAgentEngines').mockRejectedValue(new Error('ipc quebrou'));
    render(<AgentPicker value={{ agentId: '', model: '' }} onChange={() => {}} />);
    await waitFor(() => expect(screen.getByText(/Falha ao detectar agentes: ipc quebrou/)).toBeInTheDocument());
  });
});

describe('IPC contract', () => {
  afterEach(() => {
    delete (window as any).__TAURI_INTERNALS__;
    vi.resetModules();
  });

  it('execute_agent_prompt receives a single `payload` argument (Rust signature)', async () => {
    const invoke = vi.fn().mockResolvedValue('resposta');
    vi.doMock('@tauri-apps/api/core', () => ({ invoke }));
    (window as any).__TAURI_INTERNALS__ = {};
    vi.resetModules();
    const { TauriService: T } = await import('../services/tauri');
    const out = await T.executeAgentPrompt('codex', 'oi', 'm1', { runId: 'run-1', timeoutSecs: 60 });
    expect(out).toBe('resposta');
    expect(invoke).toHaveBeenCalledWith('execute_agent_prompt', {
      payload: {
        agent_id: 'codex',
        prompt: 'oi',
        model: 'm1',
        system_instruction: null,
        run_id: 'run-1',
        timeout_secs: 60,
      },
    });
    vi.doUnmock('@tauri-apps/api/core');
  });

  it('enhance_image_prompt result is normalised from the backend field names', async () => {
    const invoke = vi.fn().mockResolvedValue({
      original_prompt: 'a',
      enhanced_prompt: 'b',
      creative_reasoning: 'porque',
      recommended_aspect_ratio: '16:9',
      recommended_style: 'cinematic',
      agent_used: 'codex',
    });
    vi.doMock('@tauri-apps/api/core', () => ({ invoke }));
    (window as any).__TAURI_INTERNALS__ = {};
    vi.resetModules();
    const { TauriService: T } = await import('../services/tauri');
    const r = await T.enhanceImagePrompt('a', 'codex', 'm');
    expect(r).toMatchObject({ agent_id: 'codex', reasoning: 'porque', recommended_ratio: '16:9' });
    vi.doUnmock('@tauri-apps/api/core');
  });
});
