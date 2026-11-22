import React, { useState, useEffect } from 'react';
import { AgentInfo, AgentRunEvent } from '../../../types/creative';
import {
  AVAILABILITY_LABEL,
  availabilityTone,
  groupAgents,
  isRunnableLocalAgent,
  newRunId,
  pickDefaultAgent,
} from '../../../services/agents';
import { TauriService } from '../../../services/tauri';
import { Button } from '../../common/Button';
import { Icon } from '../../common/Icon';

interface AiAgentsSettingsProps {
  onShowToast?: (msg: string, kind?: 'ok' | 'err' | 'warn') => void;
  onNavigateToImageStudio?: (prompt: string) => void;
}

export const AiAgentsSettings: React.FC<AiAgentsSettingsProps> = ({
  onShowToast,
  onNavigateToImageStudio,
}) => {
  const [agents, setAgents] = useState<AgentInfo[]>([]);
  const [isLoading, setIsLoading] = useState<boolean>(true);
  const [selectedAgentId, setSelectedAgentId] = useState<string>('');
  const [selectedModel, setSelectedModel] = useState<string>('');
  const [testPrompt, setTestPrompt] = useState<string>(
    'Responda apenas com a palavra: ok.'
  );
  const [isExecuting, setIsExecuting] = useState<boolean>(false);
  const [executionOutput, setExecutionOutput] = useState<string | null>(null);
  const [runId, setRunId] = useState<string | null>(null);
  const [elapsedMs, setElapsedMs] = useState<number>(0);
  const [overridePath, setOverridePath] = useState<Record<string, string>>({});

  const loadAgents = async () => {
    setIsLoading(true);
    try {
      const data = await TauriService.listAgentEngines();
      setAgents(data);
      const pick = pickDefaultAgent(data, selectedAgentId);
      setSelectedAgentId(pick?.id ?? '');
      setSelectedModel(pick?.default_model || '');
    } catch (err: any) {
      console.warn('Erro ao carregar agentes:', err);
      onShowToast?.(`Erro ao detectar agentes: ${err?.message || err}`, 'err');
    } finally {
      setIsLoading(false);
    }
  };

  useEffect(() => {
    loadAgents();
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let alive = true;
    TauriService.onAgentRunEvent((e: AgentRunEvent) => {
      if (e.run_id === runId) setElapsedMs(e.elapsed_ms);
    }).then((u) => {
      if (alive) unlisten = u;
      else u();
    });
    return () => {
      alive = false;
      unlisten?.();
    };
  }, [runId]);

  const saveOverride = async (agentId: string, clear = false) => {
    try {
      await TauriService.setAgentBinaryOverride(agentId, clear ? null : overridePath[agentId] || null);
      onShowToast?.(clear ? 'Caminho manual removido.' : 'Caminho salvo. Verificando novamente…', 'ok');
      await loadAgents();
    } catch (err: any) {
      onShowToast?.(`Caminho inválido: ${err?.message || err}`, 'err');
    }
  };

  const handleAgentSelect = (agentId: string) => {
    setSelectedAgentId(agentId);
    const ag = agents.find((a) => a.id === agentId);
    setSelectedModel(ag?.default_model || '');
  };

  const handleExecutePrompt = async () => {
    if (!testPrompt.trim() || !selectedAgentId) return;
    const id = newRunId();
    setRunId(id);
    setElapsedMs(0);
    setIsExecuting(true);
    setExecutionOutput(null);
    try {
      const res = await TauriService.executeAgentPrompt(
        selectedAgentId,
        testPrompt.trim(),
        selectedModel || undefined,
        { runId: id }
      );
      setExecutionOutput(res);
      onShowToast?.('Execução do agente concluída!', 'ok');
    } catch (err: any) {
      const msg = String(err?.message || err);
      const canceled = /cancelad/i.test(msg);
      setExecutionOutput(canceled ? 'Execução cancelada.' : `Erro na execução: ${msg}`);
      onShowToast?.(canceled ? 'Execução cancelada.' : `Erro: ${msg}`, canceled ? 'warn' : 'err');
    } finally {
      setIsExecuting(false);
      setRunId(null);
    }
  };

  const handleCancel = async () => {
    if (runId) await TauriService.cancelAgentRun(runId);
  };

  const TONES = {
    ok: { bg: 'rgba(21, 245, 186, 0.12)', fg: 'var(--mint)', bd: 'rgba(21, 245, 186, 0.3)' },
    warn: { bg: 'rgba(245, 158, 11, 0.12)', fg: '#F59E0B', bd: 'rgba(245, 158, 11, 0.3)' },
    err: { bg: 'rgba(239, 68, 68, 0.12)', fg: '#EF4444', bd: 'rgba(239, 68, 68, 0.3)' },
    muted: { bg: 'rgba(148, 163, 184, 0.1)', fg: 'var(--muted)', bd: 'var(--line)' },
  } as const;

  const getStatusBadge = (agent: AgentInfo) => {
    const t = TONES[availabilityTone(agent.availability ?? 'not_found')];
    return (
      <span
        data-testid={`agent-status-${agent.id}`}
        style={{
          padding: '3px 8px',
          borderRadius: 4,
          fontSize: 11,
          fontWeight: 600,
          backgroundColor: t.bg,
          color: t.fg,
          border: `1px solid ${t.bd}`,
          fontFamily: 'var(--mono, monospace)',
          whiteSpace: 'nowrap',
        }}
      >
        {AVAILABILITY_LABEL[agent.availability ?? 'not_found']}
      </span>
    );
  };

  const { local: localAgents, api: apiProviders } = groupAgents(agents);
  const mono = { fontFamily: 'var(--mono, monospace)' } as const;

  const sectionTitle = (text: string) => (
    <div style={{ fontSize: 11, color: 'var(--muted)', textTransform: 'uppercase', letterSpacing: 0.6, ...mono }}>
      {text}
    </div>
  );

  const currentAgent = agents.find((a) => a.id === selectedAgentId);

  return (
    <div
      style={{
        background: 'var(--surface)',
        border: '1px solid var(--line)',
        borderRadius: 12,
        padding: 20,
        display: 'flex',
        flexDirection: 'column',
        gap: 18,
      }}
    >
      {/* Header */}
      <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', flexWrap: 'wrap', gap: 12 }}>
        <div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <h2 style={{ fontSize: '14px', fontWeight: 600, color: 'var(--fg)', margin: 0 }}>
              Agentes de IA
            </h2>
          </div>
          <div style={{ fontSize: '12px', color: 'var(--fg-dim)', marginTop: 4 }}>
            Agentes locais usam a CLI oficial já instalada e autenticada na sua máquina (sem ler tokens). Provedores por API usam chaves guardadas no cofre. O uso de qualquer agente pode consumir a cota ou gerar cobrança conforme o seu plano.
          </div>
        </div>

        <Button size="sm" variant="secondary" onClick={loadAgents} disabled={isLoading}>
          <Icon name="refresh" size={13} /> {isLoading ? 'Verificando...' : 'Verificar novamente'}
        </Button>
      </div>

      {/* Agentes locais */}
      {sectionTitle('Agentes locais')}
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(280px, 1fr))', gap: 14 }}>
        {localAgents.map((ag) => {
          const isSelected = ag.id === selectedAgentId;
          const canSelect = isRunnableLocalAgent(ag);
          const needsPath = ag.availability === 'not_found' || ag.availability === 'other_environment';
          return (
            <div
              key={ag.id}
              data-testid={`agent-card-${ag.id}`}
              onClick={() => canSelect && handleAgentSelect(ag.id)}
              style={{
                borderRadius: 8,
                border: isSelected ? '2px solid var(--mint)' : '1px solid var(--line)',
                backgroundColor: isSelected ? 'rgba(21, 245, 186, 0.04)' : 'var(--surface-2, rgba(20, 26, 28, 0.6))',
                padding: 14,
                cursor: canSelect ? 'pointer' : 'default',
                opacity: canSelect ? 1 : 0.85,
                display: 'flex',
                flexDirection: 'column',
                gap: 8,
                transition: 'all 150ms ease',
              }}
            >
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', gap: 8 }}>
                <div>
                  <div style={{ fontWeight: 600, fontSize: 13, color: 'var(--fg)' }}>{ag.name}</div>
                  <div style={{ fontSize: 11, color: 'var(--muted)', ...mono, marginTop: 2 }}>
                    {[ag.version, ag.environment].filter(Boolean).join(' · ') || '—'}
                  </div>
                </div>
                {getStatusBadge(ag)}
              </div>

              {ag.account_info && (
                <div style={{ fontSize: 11, color: 'var(--fg-dim)', backgroundColor: 'var(--bg)', padding: '4px 8px', borderRadius: 4 }}>
                  {ag.account_info}
                </div>
              )}

              {ag.integration && (
                <div style={{ fontSize: 10, color: 'var(--muted)', ...mono }}>Integração: {ag.integration}</div>
              )}

              {ag.detail && (
                <div style={{ fontSize: 11, color: 'var(--fg-dim)', lineHeight: 1.35 }}>{ag.detail}</div>
              )}

              {ag.warnings?.map((w) => (
                <div key={w} style={{ fontSize: 11, color: '#F59E0B', lineHeight: 1.3 }}>⚠ {w}</div>
              ))}

              {ag.availability === 'unauthenticated' && ag.login_hint && (
                <div style={{ fontSize: 11, color: '#F59E0B', lineHeight: 1.3 }}>
                  Autentique pelo fluxo oficial, no terminal: <code style={{ color: 'var(--fg)', ...mono }}>{ag.login_hint}</code>. Depois clique em “Verificar novamente”.
                </div>
              )}

              {ag.availability === 'other_environment' && ag.other_environment_path && (
                <div style={{ fontSize: 11, color: 'var(--fg-dim)', ...mono, wordBreak: 'break-all' }}>
                  Encontrado em: {ag.other_environment_path}
                </div>
              )}

              {needsPath && (
                <div style={{ display: 'flex', gap: 6, alignItems: 'center' }} onClick={(e) => e.stopPropagation()}>
                  <input
                    aria-label={`Caminho do executável de ${ag.name}`}
                    placeholder="/caminho/absoluto/do/executável"
                    value={overridePath[ag.id] ?? ''}
                    onChange={(e) => setOverridePath((p) => ({ ...p, [ag.id]: e.target.value }))}
                    style={{ flex: 1, height: 26, padding: '0 8px', borderRadius: 4, backgroundColor: 'var(--bg)', border: '1px solid var(--line)', color: 'var(--fg)', fontSize: 11, ...mono }}
                  />
                  <Button size="sm" variant="secondary" onClick={() => saveOverride(ag.id)} disabled={!overridePath[ag.id]?.trim()}>
                    Definir caminho
                  </Button>
                </div>
              )}

              {ag.available_models.length > 0 && (
                <div style={{ marginTop: 'auto', paddingTop: 4 }}>
                  <div style={{ fontSize: 10, color: 'var(--muted)', textTransform: 'uppercase', ...mono, marginBottom: 4 }}>
                    Modelos informados pela CLI:
                  </div>
                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
                    {ag.available_models.map((m) => (
                      <span
                        key={m.id}
                        style={{ fontSize: 10, padding: '2px 6px', borderRadius: 3, backgroundColor: 'var(--bg)', border: '1px solid var(--line)', color: 'var(--fg-dim)', ...mono }}
                      >
                        {m.name}
                      </span>
                    ))}
                  </div>
                </div>
              )}
            </div>
          );
        })}
      </div>

      {/* Provedores por API */}
      {sectionTitle('Provedores por API')}
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(280px, 1fr))', gap: 14 }}>
        {apiProviders.map((p) => (
          <div
            key={p.id}
            data-testid={`agent-card-${p.id}`}
            style={{ borderRadius: 8, border: '1px solid var(--line)', backgroundColor: 'var(--surface-2, rgba(20, 26, 28, 0.6))', padding: 14, display: 'flex', flexDirection: 'column', gap: 8 }}
          >
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', gap: 8 }}>
              <div>
                <div style={{ fontWeight: 600, fontSize: 13, color: 'var(--fg)' }}>{p.name}</div>
                <div style={{ fontSize: 11, color: 'var(--muted)', ...mono, marginTop: 2 }}>{p.environment}</div>
              </div>
              {getStatusBadge(p)}
            </div>
            {p.account_info && <div style={{ fontSize: 11, color: 'var(--fg-dim)' }}>{p.account_info}</div>}
            {p.integration && <div style={{ fontSize: 10, color: 'var(--muted)', ...mono }}>Integração: {p.integration}</div>}
            {p.detail && <div style={{ fontSize: 11, color: 'var(--fg-dim)', lineHeight: 1.35 }}>{p.detail}</div>}
          </div>
        ))}
      </div>

      {/* Interactive Agent Task Runner */}
      <div
        style={{
          borderTop: '1px solid var(--line)',
          paddingTop: 16,
          display: 'flex',
          flexDirection: 'column',
          gap: 12,
        }}
      >
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
          <div style={{ fontSize: 13, fontWeight: 600, color: 'var(--fg)' }}>
            Executar tarefa de teste em um agente local
          </div>

          {currentAgent && currentAgent.available_models.length > 0 && (
            <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              <span style={{ fontSize: 11, color: 'var(--muted)' }}>Modelo:</span>
              <select
                aria-label="Modelo do agente"
                value={selectedModel}
                onChange={(e) => setSelectedModel(e.target.value)}
                style={{
                  height: 28,
                  padding: '0 8px',
                  borderRadius: 4,
                  backgroundColor: 'var(--bg)',
                  border: '1px solid var(--line)',
                  color: 'var(--fg)',
                  fontSize: 11,
                  fontFamily: 'var(--mono, monospace)',
                }}
              >
                <option value="">Padrão da CLI</option>
                {currentAgent.available_models.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.name}
                  </option>
                ))}
              </select>
            </div>
          )}
        </div>

        <div style={{ display: 'flex', gap: 10 }}>
          <textarea
            value={testPrompt}
            onChange={(e) => setTestPrompt(e.target.value)}
            rows={2}
            placeholder="Digite uma instrução ou prompt criativo para executar no harness local..."
            style={{
              flex: 1,
              padding: '8px 12px',
              borderRadius: 6,
              backgroundColor: 'var(--bg)',
              border: '1px solid var(--line)',
              color: 'var(--fg)',
              fontSize: 12,
              lineHeight: 1.4,
              fontFamily: 'Geist, sans-serif',
              resize: 'vertical',
            }}
          />

          <div style={{ display: 'flex', flexDirection: 'column', gap: 6, alignSelf: 'flex-start' }}>
            <Button
              size="sm"
              variant="primary"
              onClick={handleExecutePrompt}
              disabled={isExecuting || !testPrompt.trim() || !currentAgent || !isRunnableLocalAgent(currentAgent)}
              style={{ height: 36 }}
            >
              {isExecuting ? `Executando… ${Math.round(elapsedMs / 1000)}s` : 'Executar (consome cota)'}
            </Button>
            {isExecuting && (
              <Button size="sm" variant="secondary" onClick={handleCancel}>
                Cancelar
              </Button>
            )}
          </div>
        </div>

        {!currentAgent && (
          <div style={{ fontSize: 11, color: '#F59E0B' }}>
            ℹ Nenhum agente local utilizável. Instale e autentique uma CLI oficial e clique em “Verificar novamente”.
          </div>
        )}
        {currentAgent?.availability === 'auth_unverified' && (
          <div style={{ fontSize: 11, color: '#F59E0B' }}>
            ℹ O login de {currentAgent.name} não pode ser confirmado sem executar um prompt. Esta execução consome cota do seu plano.
          </div>
        )}

        {/* Execution Output */}
        {executionOutput && (
          <div
            style={{
              backgroundColor: '#050708',
              borderRadius: 8,
              border: '1px solid var(--line)',
              padding: 14,
              display: 'flex',
              flexDirection: 'column',
              gap: 8,
            }}
          >
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <span style={{ fontSize: 11, color: 'var(--mint)', fontFamily: 'var(--mono, monospace)' }}>
                RESPOSTA DO AGENTE ({selectedAgentId} · {selectedModel || 'default'})
              </span>
              {onNavigateToImageStudio && (
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => onNavigateToImageStudio(executionOutput)}
                  style={{ height: 24, fontSize: 11 }}
                >
                  Usar no AI Image Studio →
                </Button>
              )}
            </div>

            <pre
              style={{
                margin: 0,
                fontSize: 12,
                color: 'var(--fg)',
                whiteSpace: 'pre-wrap',
                wordBreak: 'break-word',
                maxHeight: 240,
                overflowY: 'auto',
                fontFamily: 'var(--mono, monospace)',
                lineHeight: 1.5,
              }}
            >
              {executionOutput}
            </pre>
          </div>
        )}
      </div>
    </div>
  );
};
