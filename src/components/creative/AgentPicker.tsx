import React, { useCallback, useEffect, useState } from 'react';
import { AgentInfo } from '../../types/creative';
import { TauriService } from '../../services/tauri';
import { AVAILABILITY_LABEL, groupAgents, isRunnableLocalAgent } from '../../services/agents';
import { Button } from '../common/Button';

export interface AgentChoice {
  /** '' = fluxo padrão (provedor por API configurado, ou plano local). */
  agentId: string;
  model: string;
}

interface AgentPickerProps {
  value: AgentChoice;
  onChange: (next: AgentChoice) => void;
  disabled?: boolean;
}

/** Seleção separada: agentes locais (CLI oficial) x provedores por API (NVIDIA etc.). */
export const AgentPicker: React.FC<AgentPickerProps> = ({ value, onChange, disabled }) => {
  const [agents, setAgents] = useState<AgentInfo[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setAgents(await TauriService.listAgentEngines());
    } catch (e: any) {
      setError(String(e?.message || e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  const { local, api } = groupAgents(agents);
  const current = local.find((a) => a.id === value.agentId);
  const selectStyle: React.CSSProperties = {
    height: 32,
    padding: '0 8px',
    borderRadius: 6,
    backgroundColor: 'var(--bg)',
    border: '1px solid var(--line)',
    color: 'var(--fg)',
    fontSize: 12,
  };

  return (
    <div
      data-testid="agent-picker"
      style={{ display: 'flex', flexDirection: 'column', gap: 6, padding: 12, borderRadius: 8, border: '1px solid var(--line)', background: 'var(--surface)' }}
    >
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
        <label htmlFor="agent-picker-select" style={{ fontSize: 12, fontWeight: 500, color: 'var(--muted)' }}>
          Planejar com
        </label>
        <select
          id="agent-picker-select"
          aria-label="Agente ou provedor de planejamento"
          value={value.agentId}
          disabled={disabled}
          onChange={(e) => onChange({ agentId: e.target.value, model: '' })}
          style={selectStyle}
        >
          <optgroup label="Padrão">
            <option value="">
              {api.some((p) => p.id === 'nvidia' && p.availability !== 'unauthenticated')
                ? 'Provedor por API (NVIDIA) → plano local se falhar'
                : 'Plano local (sem IA externa)'}
            </option>
          </optgroup>
          <optgroup label="Agentes locais">
            {local.map((a) => (
              <option key={a.id} value={a.id} disabled={!isRunnableLocalAgent(a)}>
                {a.name} — {AVAILABILITY_LABEL[a.availability ?? 'not_found']}
              </option>
            ))}
          </optgroup>
        </select>

        {current && current.available_models.length > 0 && (
          <select
            aria-label="Modelo do agente"
            value={value.model}
            disabled={disabled}
            onChange={(e) => onChange({ ...value, model: e.target.value })}
            style={selectStyle}
          >
            <option value="">Modelo padrão da CLI</option>
            {current.available_models.map((m) => (
              <option key={m.id} value={m.id}>
                {m.name}
              </option>
            ))}
          </select>
        )}

        <Button size="sm" variant="secondary" onClick={refresh} disabled={loading || disabled}>
          {loading ? 'Verificando…' : 'Verificar novamente'}
        </Button>
      </div>

      {current && (
        <div style={{ fontSize: 11, color: 'var(--fg-dim)', lineHeight: 1.4 }}>
          {[current.environment, current.version, current.integration].filter(Boolean).join(' · ')}
          {current.availability === 'auth_unverified' && ' — login não verificável; a execução consome cota do plano.'}
          {current.availability === 'ready' && ' — a execução consome cota/uso do seu plano.'}
        </div>
      )}
      {current?.warnings?.map((w) => (
        <div key={w} style={{ fontSize: 11, color: '#F59E0B' }}>⚠ {w}</div>
      ))}
      {error && <div style={{ fontSize: 11, color: '#EF4444' }}>Falha ao detectar agentes: {error}</div>}
    </div>
  );
};
