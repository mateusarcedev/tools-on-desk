import React, { useState } from 'react';
import type { CriticIssue, CriticReport, MotionComposition } from '../../../types/creative';
import { TauriService } from '../../../services/tauri';
import { applyCriticRepair } from '../../../services/motionAuthoring';
import { Button } from '../../common/Button';

const SEVERITY_LABEL = { error: 'Erro', warning: 'Aviso', info: 'Info' } as const;
const SEVERITY_COLOR = { error: '#EF4444', warning: '#F59E0B', info: 'var(--fg-dim)' } as const;

interface Props {
  composition: MotionComposition;
  projectId?: string | null;
  authoredJson?: string;
  onChange: (next: MotionComposition) => void;
}

/**
 * Pre-export review: deterministic checks in the real renderer (no aesthetic score). Safe repairs
 * come pre-applied in the proposal and are applied only when the user clicks; repairs that change
 * the visual intent are listed one by one and need approval. Nothing is removed to hide a problem.
 */
export const CriticPanel: React.FC<Props> = ({ composition, projectId, authoredJson, onChange }) => {
  const [report, setReport] = useState<CriticReport | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const run = async () => {
    setBusy(true);
    setError(null);
    try {
      const r = await TauriService.critiqueMotionComposition({
        project_id: projectId ?? undefined,
        composition_json: JSON.stringify(composition),
        output_filename: 'critic.mp4',
        format: 'mp4',
        quality: 'standard',
        ...(authoredJson ? { authored_json: authoredJson } : {}),
      });
      if (r.status === 'ERROR') setError(r.error ?? 'Falha no crítico.');
      setReport(r);
    } catch (e: any) {
      setError(String(e?.message || e));
    } finally {
      setBusy(false);
    }
  };

  const approve = (issue: CriticIssue) => {
    onChange(applyCriticRepair(composition, issue));
    setReport((r) => (r ? { ...r, issues: r.issues.filter((i) => i !== issue) } : r));
  };

  const issues = report?.issues ?? [];
  return (
    <div data-testid="critic-panel" style={{ backgroundColor: 'var(--surface)', borderRadius: 10, border: '1px solid var(--line)', padding: 16, display: 'grid', gap: 10, fontSize: 12 }}>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
        <strong>Revisão antes da exportação</strong>
        <Button size="sm" variant="secondary" onClick={run} disabled={busy}>
          {busy ? 'Revisando no renderizador…' : report ? 'Revisar novamente' : 'Revisar composição'}
        </Button>
      </div>
      <div style={{ color: 'var(--fg-dim)' }}>
        Verifica texto cortado, área segura, ícones, formas, intervalos vazios, sobreposição e divergência do plano no renderizador real. Não é uma nota estética.
      </div>
      {error && <div role="alert" style={{ color: '#EF4444' }}>{error}</div>}
      {report && !error && (
        <div data-testid="critic-status">
          Resultado: <strong>{report.status === 'PASS' ? 'sem problemas detectados' : report.status === 'WARN' ? 'avisos' : 'problemas a corrigir'}</strong>
          {report.authored && ' · composição autoral: correções são feitas regenerando ou editando o pacote'}
        </div>
      )}
      {report && report.applied.length > 0 && report.composition && (
        <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
          <span>{report.applied.length} reparo(s) seguro(s) proposto(s): {report.applied.map((a) => `${a.code}${a.layer_id ? ` (${a.layer_id})` : ''}`).join(', ')}.</span>
          <Button size="sm" variant="primary" onClick={() => { onChange(report.composition!); setReport({ ...report, applied: [] }); }}>
            Aplicar reparos seguros
          </Button>
        </div>
      )}
      {issues.map((issue, i) => (
        <div key={`${issue.code}-${issue.layer_id}-${i}`} data-testid={`critic-issue-${issue.code}`} style={{ display: 'grid', gap: 4, paddingTop: 8, borderTop: '1px solid var(--line)' }}>
          <div>
            <strong style={{ color: SEVERITY_COLOR[issue.severity] ?? 'var(--fg)' }}>{SEVERITY_LABEL[issue.severity] ?? issue.severity}</strong> · {issue.code}
            {issue.scene_id && <> · cena <code>{issue.scene_id}</code></>}
            {issue.layer_id && <> · camada <code>{issue.layer_id}</code></>}
            {issue.time_range && <> · {issue.time_range[0].toFixed(2)}s–{issue.time_range[1].toFixed(2)}s</>}
          </div>
          <div style={{ color: 'var(--fg-dim)' }}>{issue.detail}</div>
          {issue.repair && !issue.repair.safe && !report?.authored && (
            <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
              <span>Proposta: {issue.repair.summary}</span>
              <Button size="sm" variant="secondary" onClick={() => approve(issue)}>
                Aprovar e aplicar
              </Button>
            </div>
          )}
        </div>
      ))}
    </div>
  );
};
