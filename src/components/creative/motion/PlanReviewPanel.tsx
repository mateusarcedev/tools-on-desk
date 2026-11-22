import React, { useCallback, useEffect, useState } from 'react';
import type {
  AssetPendency,
  FidelityNote,
  MotionAssetAudit,
  MotionDirectorPlan,
  UnverifiedClaim,
} from '../../../types/creative';
import { TauriService } from '../../../services/tauri';
import { Button } from '../../common/Button';
import { Select } from '../../common/Select';
import { SVG_GENERATOR_LABELS } from './CompositionIssuesPanel';

/** Human label of who produced the plan (never claims NVIDIA when an agent planned). */
export function plannerLabel(generator: string | undefined, model?: string | null): string {
  const g = generator ?? '';
  const agents: Record<string, string> = {
    claude_code: 'Claude Code (agente local)',
    claude: 'Claude Code (agente local)',
    codex: 'OpenAI Codex (agente local)',
    antigravity: 'Google Antigravity (agente local)',
    opencode: 'OpenCode (agente local)',
  };
  let label: string;
  if (g.startsWith('agent:')) label = agents[g.slice(6)] ?? `Agente local ${g.slice(6)}`;
  else if (g === 'nvidia_llm') label = 'NVIDIA NIM (provedor por API)';
  else if (g === 'local_fallback') label = 'Plano local (sem IA externa)';
  else label = g || 'desconhecido';
  return model ? `${label} · modelo ${model}` : label;
}

/** Pure helpers so the plan edits are testable. */
export function removeLayer(plan: MotionDirectorPlan, layerId: string): MotionDirectorPlan {
  return { ...plan, scenes: plan.scenes.map((s) => ({ ...s, layers: s.layers.filter((l) => l.id !== layerId) })) };
}

export function assignAsset(plan: MotionDirectorPlan, layerId: string, assetId: string): MotionDirectorPlan {
  return {
    ...plan,
    scenes: plan.scenes.map((s) => ({ ...s, layers: s.layers.map((l) => (l.id === layerId ? { ...l, asset_id: assetId } : l)) })),
  };
}

/** Plan-level counterpart of the composition repair: deterministic SVG generator for a layer. */
export function applyPlanSvgGenerator(plan: MotionDirectorPlan, layerId: string, kind: string): MotionDirectorPlan {
  return {
    ...plan,
    scenes: plan.scenes.map((s) => ({
      ...s,
      layers: s.layers.map((l) =>
        l.id === layerId
          ? {
              ...l,
              content: '',
              component_data: {
                ...((l.component_data as Record<string, unknown> | undefined) ?? {}),
                svg_generator: { kind, color: l.style?.color },
                ...(l.content ? { original_content: l.content.slice(0, 2000) } : {}),
              },
            }
          : l
      ),
    })),
  };
}

export function assignAudio(plan: MotionDirectorPlan, trackId: string, assetId: string | null): MotionDirectorPlan {
  if (!plan.audio) return plan;
  if (assetId === null) {
    const tracks = plan.audio.tracks.filter((t) => t.id !== trackId);
    return { ...plan, audio: tracks.length ? { ...plan.audio, tracks } : undefined };
  }
  return { ...plan, audio: { ...plan.audio, tracks: plan.audio.tracks.map((t) => (t.id === trackId ? { ...t, asset_path: assetId } : t)) } };
}

/** The user confirms a flagged claim is true: it becomes a user fact (explicit, recorded). */
export function confirmClaim(plan: MotionDirectorPlan, claim: UnverifiedClaim): MotionDirectorPlan {
  const bf = plan.brief_fidelity ?? { facts_used: [], suggestions: [], open_questions: [], asset_requests: [], unverified_claims: [] };
  return {
    ...plan,
    brief_fidelity: {
      ...bf,
      facts_used: [...bf.facts_used, `Confirmado pelo usuário: "${claim.text}"`],
      unverified_claims: bf.unverified_claims.filter((c) => c.layer_id !== claim.layer_id),
    },
  };
}

export function dropClaimLayer(plan: MotionDirectorPlan, claim: UnverifiedClaim): MotionDirectorPlan {
  const next = removeLayer(plan, claim.layer_id);
  const bf = next.brief_fidelity;
  return bf ? { ...next, brief_fidelity: { ...bf, unverified_claims: bf.unverified_claims.filter((c) => c.layer_id !== claim.layer_id) } } : next;
}

interface PlanReviewPanelProps {
  plan: MotionDirectorPlan;
  model?: string | null;
  onPlanChange: (plan: MotionDirectorPlan) => void;
  /** true while something must be resolved before the composition can be built. */
  onBlockingChange: (blocking: boolean) => void;
}

const box: React.CSSProperties = { backgroundColor: 'var(--surface)', borderRadius: 10, border: '1px solid var(--line)', padding: 16, display: 'grid', gap: 8 };
const h4: React.CSSProperties = { margin: 0, fontSize: 13, fontWeight: 600, color: 'var(--muted)', textTransform: 'uppercase', letterSpacing: '0.05em' };

export const PlanReviewPanel: React.FC<PlanReviewPanelProps> = ({ plan, model, onPlanChange, onBlockingChange }) => {
  const [audit, setAudit] = useState<MotionAssetAudit | null>(null);
  const [auditError, setAuditError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [svgChoice, setSvgChoice] = useState<Record<string, string>>({});

  const refreshAudit = useCallback(async () => {
    try {
      setAudit(await TauriService.auditMotionPlanAssets(JSON.stringify(plan)));
      setAuditError(null);
    } catch (e: any) {
      setAuditError(String(e?.message || e));
    }
  }, [plan]);

  useEffect(() => {
    refreshAudit();
  }, [refreshAudit]);

  const claims = plan.brief_fidelity?.unverified_claims ?? [];
  const pendencies = audit?.pendencies ?? [];
  const blocking = claims.length > 0 || pendencies.length > 0 || audit === null;
  useEffect(() => onBlockingChange(blocking), [blocking, onBlockingChange]);

  const importFor = async (p: AssetPendency) => {
    setBusy(true);
    try {
      const ext = p.required_kind === 'audio' ? ['mp3', 'wav', 'aac', 'm4a', 'flac', 'ogg'] : ['png', 'jpg', 'jpeg', 'webp', 'svg'];
      const file = await TauriService.selectFile({ title: `Selecionar ${p.required_kind === 'audio' ? 'áudio' : 'imagem'} para “${p.layer_name}”`, extensions: ext });
      if (!file) return;
      const asset = await TauriService.importCreativeAsset(file);
      onPlanChange(p.required_kind === 'audio' ? assignAudio(plan, p.layer_id ?? '', asset.id) : assignAsset(plan, p.layer_id ?? '', asset.id));
    } catch (e: any) {
      setAuditError(String(e?.message || e));
    } finally {
      setBusy(false);
    }
  };

  const bf = plan.brief_fidelity;
  return (
    <div data-testid="plan-review" style={{ display: 'grid', gap: 12 }}>
      <div style={box}>
        <h4 style={h4}>Origem do plano</h4>
        <div data-testid="plan-provider" style={{ fontSize: 13 }}>
          Planejado por: <strong>{plannerLabel(plan.metadata.generator, model)}</strong>
        </div>
        {plan.metadata.skills_used.some((s) => s.includes('motion-studio-skills')) && (
          <div style={{ fontSize: 12, color: 'var(--fg-dim)' }}>
            Skill oficial do MOTION Studio aplicada: {plan.metadata.skills_used.filter((s) => s.includes('motion-studio-skills')).join(', ')}
          </div>
        )}
      </div>

      {bf && (bf.facts_used.length > 0 || bf.suggestions.length > 0 || bf.open_questions.length > 0 || bf.asset_requests.length > 0) && (
        <div style={box} data-testid="plan-fidelity">
          <h4 style={h4}>Fidelidade ao briefing</h4>
          {bf.facts_used.length > 0 && (
            <div style={{ fontSize: 12 }}>
              <strong>Fatos fornecidos por você:</strong>
              <ul style={{ margin: '4px 0 0 18px' }}>{bf.facts_used.map((f) => <li key={f}>{f}</li>)}</ul>
            </div>
          )}
          {bf.suggestions.length > 0 && (
            <div style={{ fontSize: 12 }}>
              <strong>Sugestões do planejador (não são fatos seus):</strong>
              <ul style={{ margin: '4px 0 0 18px' }}>{bf.suggestions.map((f) => <li key={f}>{f}</li>)}</ul>
            </div>
          )}
          {bf.open_questions.length > 0 && (
            <div style={{ fontSize: 12, color: '#F59E0B' }}>
              <strong>Informações em aberto:</strong>
              <ul style={{ margin: '4px 0 0 18px' }}>{bf.open_questions.map((f) => <li key={f}>{f}</li>)}</ul>
            </div>
          )}
          {bf.asset_requests.length > 0 && (
            <div style={{ fontSize: 12 }}>
              <strong>Assets que o planejador gostaria de usar (não incluídos):</strong>
              <ul style={{ margin: '4px 0 0 18px' }}>{bf.asset_requests.map((f) => <li key={f}>{f}</li>)}</ul>
            </div>
          )}
        </div>
      )}

      {claims.length > 0 && (
        <div style={{ ...box, borderColor: 'rgba(245, 158, 11, 0.5)' }} role="alert" data-testid="plan-claims">
          <h4 style={{ ...h4, color: '#F59E0B' }}>Afirmações que não estão no seu briefing ({claims.length})</h4>
          {claims.map((c) => (
            <div key={c.layer_id} style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap', fontSize: 12 }}>
              <span style={{ flex: 1, minWidth: 220 }}>
                “{c.text}” — {c.reason}
              </span>
              <Button size="sm" variant="secondary" onClick={() => onPlanChange(dropClaimLayer(plan, c))}>
                Remover do vídeo
              </Button>
              <Button size="sm" variant="ghost" onClick={() => onPlanChange(confirmClaim(plan, c))}>
                É verdadeiro, manter
              </Button>
            </div>
          ))}
        </div>
      )}

      {(pendencies.length > 0 || auditError) && (
        <div style={{ ...box, borderColor: 'rgba(239, 68, 68, 0.5)' }} role="alert" data-testid="asset-pendencies">
          <h4 style={{ ...h4, color: '#EF4444' }}>Assets pendentes ({pendencies.length})</h4>
          {auditError && <div style={{ fontSize: 12, color: '#EF4444' }}>{auditError}</div>}
          {pendencies.map((p) => {
            const options = (audit?.approved ?? []).filter((a) => a.kind === p.required_kind);
            const id = p.layer_id ?? '';
            return (
              <div key={`${p.scene_id}-${id}`} data-testid={`pendency-${id}`} style={{ display: 'grid', gap: 6, fontSize: 12, paddingTop: 6, borderTop: '1px solid var(--line)' }}>
                <div>
                  <strong>{p.layer_name}</strong> — {p.reason}
                </div>
                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
                  {p.required_kind === 'svg' && (
                    <>
                      <Select
                        size="sm"
                        aria-label={`Gerador SVG para ${p.layer_name}`}
                        value={svgChoice[id] ?? p.suggested_generator ?? 'line_grid'}
                        onChange={(e) => setSvgChoice((c) => ({ ...c, [id]: e.target.value }))}
                      >
                        {Object.entries(SVG_GENERATOR_LABELS).map(([k, label]) => (
                          <option key={k} value={k}>
                            {label}
                          </option>
                        ))}
                      </Select>
                      <Button size="sm" variant="primary" onClick={() => onPlanChange(applyPlanSvgGenerator(plan, id, svgChoice[id] ?? p.suggested_generator ?? 'line_grid'))}>
                        Gerar SVG seguro
                      </Button>
                    </>
                  )}
                  {p.required_kind !== 'video' && p.required_kind !== 'svg' && (
                    <Select
                      size="sm"
                      aria-label={`Asset aprovado para ${p.layer_name}`}
                      placeholder={options.length ? 'Escolher asset aprovado' : 'Nenhum asset aprovado deste tipo'}
                      value=""
                      disabled={!options.length || busy}
                      onChange={(e) =>
                        onPlanChange(p.required_kind === 'audio' ? assignAudio(plan, id, e.target.value) : assignAsset(plan, id, e.target.value))
                      }
                    >
                      {options.map((a) => (
                        <option key={a.id} value={a.id}>
                          {a.name}
                        </option>
                      ))}
                    </Select>
                  )}
                  {p.required_kind !== 'video' && p.required_kind !== 'svg' && (
                    <Button size="sm" variant="secondary" onClick={() => importFor(p)} disabled={busy}>
                      Importar arquivo…
                    </Button>
                  )}
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => onPlanChange(p.required_kind === 'audio' ? assignAudio(plan, id, null) : removeLayer(plan, id))}
                  >
                    {p.required_kind === 'audio' ? 'Remover faixa' : 'Remover camada'}
                  </Button>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
};

/** Composition-level report of how each creative instruction was rendered. */
export const FidelityNotes: React.FC<{ notes?: FidelityNote[] }> = ({ notes }) => {
  const relevant = (notes ?? []).filter((n) => n.status !== 'realized');
  if (!relevant.length) return null;
  return (
    <div role="note" data-testid="fidelity-notes" style={{ ...box, fontSize: 12 }}>
      <h4 style={h4}>Instruções do plano não realizadas integralmente ({relevant.length})</h4>
      {relevant.map((n, i) => (
        <div key={`${n.id}-${i}`} data-status={n.status}>
          <strong>{n.status === 'unsupported' ? 'Não suportado' : 'Aproximado'}</strong> · {n.scope} {n.id}: {n.instruction} — {n.detail}
        </div>
      ))}
    </div>
  );
};
