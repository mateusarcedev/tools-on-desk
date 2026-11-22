import React, { useEffect, useState } from 'react';
import type { AuthoredPackage, MotionBriefing, ProducerSkillInfo } from '../../../types/creative';
import { TauriService } from '../../../services/tauri';
import { newRunId } from '../../../services/agents';
import { Button } from '../../common/Button';
import { Select } from '../../common/Select';

const SKILL_LABELS: Record<string, string> = {
  'explainer-motion': 'explainer-motion — HTML/SVG por frames, diagramas vivos',
  'shorts-director': 'shorts-director — vídeos verticais curtos',
  'story-studio': 'story-studio — narrativa de marca',
};

interface Props {
  briefing: MotionBriefing;
  agentId: string;
  agentModel?: string;
  disabled?: boolean;
  onPackage: (pkg: AuthoredPackage, origin: { agent: string; model?: string | null; skills: string[]; example?: boolean }) => void;
}

/**
 * Authored composition (path B). Generation runs the selected local agent with a verified
 * MOTION Studio producer Skill and spends the user's plan quota, so it needs an explicit
 * confirmation. The example loads a fictional homologation package without any agent.
 */
export const AuthoredPanel: React.FC<Props> = ({ briefing, agentId, agentModel, disabled, onPackage }) => {
  const [skills, setSkills] = useState<ProducerSkillInfo[]>([]);
  const [skill, setSkill] = useState('');
  const [busy, setBusy] = useState<'generate' | 'example' | null>(null);
  const [runId, setRunId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    TauriService.listProducerSkills().then(setSkills).catch(() => setSkills([]));
  }, []);

  const generate = async () => {
    if (!agentId) {
      setError('Escolha um agente local em "Planejar com" para gerar a composição autoral.');
      return;
    }
    if (!window.confirm('Gerar a composição autoral executa o agente local escolhido e consome a cota do seu plano. Continuar?')) return;
    const id = newRunId();
    setRunId(id);
    setBusy('generate');
    setError(null);
    try {
      const r = await TauriService.generateAuthoredComposition({ ...briefing, agent_model: agentModel }, agentId, skill || undefined, id);
      onPackage(r.package, { agent: r.agent_id, model: r.model ?? agentModel ?? null, skills: r.skills_used });
    } catch (e: any) {
      setError(String(e?.message || e));
    } finally {
      setBusy(null);
      setRunId(null);
    }
  };

  const loadExample = async () => {
    setBusy('example');
    setError(null);
    try {
      const r = await TauriService.loadAuthoredExample();
      onPackage(r.package, { agent: 'exemplo de homologação', skills: [], example: true });
    } catch (e: any) {
      setError(String(e?.message || e));
    } finally {
      setBusy(null);
    }
  };

  return (
    <div data-testid="authored-panel" style={{ display: 'grid', gap: 10, padding: 14, borderRadius: 10, border: '1px solid var(--line)', background: 'var(--surface)', fontSize: 12 }}>
      <strong style={{ fontSize: 13 }}>Composição autoral (agente produtor)</strong>
      <div style={{ color: 'var(--fg-dim)', lineHeight: 1.45 }}>
        Um agente local escreve uma composição própria para este briefing, guiado por uma Skill produtora oficial do MOTION Studio. O código é validado,
        executado primeiro num navegador isolado sem rede e só então pré-visualizado e exportado. Nada roda automaticamente.
      </div>
      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
        <Select size="sm" aria-label="Skill produtora" placeholder="Skill produtora (automática pelo tipo)" value={skill} onChange={(e) => setSkill(e.target.value)} disabled={disabled || !!busy}>
          {skills.map((s) => (
            <option key={s.name} value={s.name} disabled={!s.available}>
              {SKILL_LABELS[s.name] ?? s.name}{s.available ? ` · ${s.version}` : ' · indisponível'}
            </option>
          ))}
        </Select>
        <Button size="sm" variant="primary" onClick={generate} disabled={disabled || !!busy || !briefing.prompt?.trim()}>
          {busy === 'generate' ? 'Agente produzindo…' : 'Gerar composição autoral (consome cota)'}
        </Button>
        {busy === 'generate' && runId && (
          <Button size="sm" variant="ghost" onClick={() => TauriService.cancelAgentRun(runId)}>
            Cancelar
          </Button>
        )}
        <Button size="sm" variant="secondary" onClick={loadExample} disabled={disabled || !!busy}>
          {busy === 'example' ? 'Carregando…' : 'Carregar exemplo de homologação (sem cota)'}
        </Button>
      </div>
      {error && <div role="alert" style={{ color: '#EF4444' }}>{error}</div>}
    </div>
  );
};
