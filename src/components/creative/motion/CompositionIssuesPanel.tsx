import React, { useEffect, useState } from 'react';
import type {
  CreativeAsset,
  MotionComposition,
  MotionValidation,
  MotionValidationIssue,
  SvgGeneratorKind,
} from '../../../types/creative';
import { TauriService } from '../../../services/tauri';
import { classifyMotionError } from '../../../services/motionPreviewErrors';
import { Button } from '../../common/Button';
import { Select } from '../../common/Select';

export const SVG_GENERATOR_LABELS: Record<SvgGeneratorKind, string> = {
  perspective_grid: 'Grade em perspectiva',
  line_grid: 'Grade de linhas',
  dot_grid: 'Grade de pontos',
  particle_field: 'Campo de partículas',
  orbit_rings: 'Anéis orbitais',
};

const mapLayer = (
  composition: MotionComposition,
  layerId: string,
  fn: (layer: MotionComposition['scenes'][number]['layers'][number]) => MotionComposition['scenes'][number]['layers'][number]
): MotionComposition => ({
  ...composition,
  scenes: composition.scenes.map((s) => ({ ...s, layers: s.layers.map((l) => (l.id === layerId ? fn(l) : l)) })),
});

/**
 * Replaces a broken inline SVG with a deterministic generator. Position, size, colour, opacity,
 * animations, tracks, exits and z-order are untouched; the original text is kept as provenance.
 */
export function applySvgGenerator(composition: MotionComposition, layerId: string, kind: SvgGeneratorKind): MotionComposition {
  return mapLayer(composition, layerId, (l) => ({
    ...l,
    layer_type: 'svg',
    content: '',
    asset_id: undefined,
    component_data: {
      ...(l.component_data ?? {}),
      svg_generator: { kind, color: l.color },
      ...(l.content && !l.component_data?.original_content ? { original_content: l.content.slice(0, 2000) } : {}),
    },
  }));
}

/** Uses an approved image file for the layer (keeps geometry and animation). */
export function applyApprovedAsset(composition: MotionComposition, layerId: string, assetId: string): MotionComposition {
  return mapLayer(composition, layerId, (l) => {
    const data = { ...(l.component_data ?? {}) } as Record<string, unknown>;
    delete data.svg_generator;
    return { ...l, layer_type: 'image', content: '', asset_id: assetId, component_data: Object.keys(data).length ? data : undefined };
  });
}

/** Applies the `lucide:<name>` id suggested by the validator to an icon layer. */
export function applySuggestedIcon(composition: MotionComposition, layerId: string, icon: string): MotionComposition {
  return mapLayer(composition, layerId, (l) => ({
    ...l,
    content: icon,
    component_data: l.component_data && 'icon' in l.component_data ? { ...l.component_data, icon } : l.component_data,
  }));
}

export function removeCompositionLayer(composition: MotionComposition, layerId: string): MotionComposition {
  return { ...composition, scenes: composition.scenes.map((s) => ({ ...s, layers: s.layers.filter((l) => l.id !== layerId) })) };
}

interface Props {
  composition: MotionComposition;
  projectId?: string | null;
  /** Authored package JSON: validated by the authored contract instead of the Scene Graph. */
  authoredJson?: string;
  onChange: (next: MotionComposition) => void;
  /** Reports whether the composition can be exported (validated PASS). */
  onValidity?: (valid: boolean | null) => void;
}

const box: React.CSSProperties = { backgroundColor: 'var(--surface)', borderRadius: 10, border: '1px solid rgba(239, 68, 68, 0.5)', padding: 16, display: 'grid', gap: 10, fontSize: 12 };

/** Validates the composition with the real adapter/Core and offers safe, explicit repairs. */
export const CompositionIssuesPanel: React.FC<Props> = ({ composition, projectId, authoredJson, onChange, onValidity }) => {
  const [report, setReport] = useState<MotionValidation | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [assets, setAssets] = useState<CreativeAsset[]>([]);
  const [choice, setChoice] = useState<Record<string, SvgGeneratorKind>>({});

  useEffect(() => {
    let cancelled = false;
    onValidity?.(null);
    const timer = setTimeout(async () => {
      try {
        const r = await TauriService.validateMotionComposition({
          ...(authoredJson ? { authored_json: authoredJson } : {}),
          project_id: projectId ?? undefined,
          composition_json: JSON.stringify(composition),
          output_filename: 'validate.mp4',
          format: 'mp4',
          quality: 'standard',
        });
        if (cancelled) return;
        setReport(r);
        setError(null);
        onValidity?.(r.status === 'PASS');
      } catch (e: any) {
        if (cancelled) return;
        setError(String(e?.message || e));
        onValidity?.(false);
      }
    }, 300);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [composition, projectId, onValidity, authoredJson]);

  useEffect(() => {
    TauriService.listCreativeAssets()
      .then((list) => setAssets(list.filter((a) => a.asset_type === 'image')))
      .catch(() => setAssets([]));
  }, []);

  if (!error && (!report || report.status === 'PASS')) return null;
  const issues: MotionValidationIssue[] = report?.issues ?? [];

  return (
    <div role="alert" data-testid="composition-issues" style={box}>
      <strong style={{ color: '#EF4444' }}>
        A composição não pode ser exportada ainda ({issues.length || 1} problema{issues.length === 1 ? '' : 's'})
      </strong>
      {error && <div>{classifyMotionError(error, 'preview').title}: {error}</div>}
      {issues.map((issue, i) => {
        const info = classifyMotionError(`[${issue.code}] ${issue.message}`, 'preview');
        const layerId = issue.layer_id ?? '';
        const kind = (choice[layerId] ?? (issue.suggested_generator as SvgGeneratorKind) ?? 'line_grid') as SvgGeneratorKind;
        return (
          <div key={`${issue.code}-${layerId}-${i}`} data-testid={`issue-${layerId || i}`} data-category={info.category} style={{ display: 'grid', gap: 6, paddingTop: 8, borderTop: '1px solid var(--line)' }}>
            <div>
              <strong>{info.title}</strong>
              {layerId && <> · camada <code>{layerId}</code></>}
            </div>
            <div style={{ color: 'var(--fg-dim)' }}>{issue.message}</div>
            {info.hint && <div style={{ color: 'var(--fg-dim)' }}>{info.hint}</div>}
            {layerId && (
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
                {issue.recovery.includes('use_suggested_icon') && issue.suggested_icon && (
                  <Button size="sm" variant="primary" onClick={() => onChange(applySuggestedIcon(composition, layerId, issue.suggested_icon!))}>
                    Usar ícone {issue.suggested_icon}
                  </Button>
                )}
                {issue.recovery.includes('generate_svg') && (
                  <>
                    <Select
                      size="sm"
                      aria-label={`Gerador SVG para ${layerId}`}
                      value={kind}
                      onChange={(e) => setChoice((c) => ({ ...c, [layerId]: e.target.value as SvgGeneratorKind }))}
                    >
                      {(Object.keys(SVG_GENERATOR_LABELS) as SvgGeneratorKind[]).map((k) => (
                        <option key={k} value={k}>
                          {SVG_GENERATOR_LABELS[k]}
                        </option>
                      ))}
                    </Select>
                    <Button size="sm" variant="primary" onClick={() => onChange(applySvgGenerator(composition, layerId, kind))}>
                      Gerar SVG seguro
                    </Button>
                  </>
                )}
                {issue.recovery.includes('replace_with_asset') && (
                  <Select
                    size="sm"
                    aria-label={`Imagem aprovada para ${layerId}`}
                    placeholder={assets.length ? 'Usar imagem aprovada' : 'Nenhuma imagem aprovada'}
                    value=""
                    disabled={!assets.length}
                    onChange={(e) => onChange(applyApprovedAsset(composition, layerId, e.target.value))}
                  >
                    {assets.map((a) => (
                      <option key={a.id} value={a.id}>
                        {a.name}
                      </option>
                    ))}
                  </Select>
                )}
                {issue.recovery.includes('remove_layer') && (
                  <Button size="sm" variant="ghost" onClick={() => onChange(removeCompositionLayer(composition, layerId))}>
                    Remover camada
                  </Button>
                )}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
};
