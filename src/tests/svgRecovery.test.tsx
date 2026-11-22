import { describe, it, expect, vi, beforeEach } from 'vitest';
import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { classifyMotionError } from '../services/motionPreviewErrors';
import { CompositionIssuesPanel, applySvgGenerator, applyApprovedAsset, removeCompositionLayer } from '../components/creative/motion/CompositionIssuesPanel';
import { PlanReviewPanel, applyPlanSvgGenerator } from '../components/creative/motion/PlanReviewPanel';
import { TauriService } from '../services/tauri';
import type { MotionComposition, MotionDirectorPlan } from '../types/creative';

// Reduced, safe fixture of the real failing project: s1_grid carried a description, not SVG.
const S1_GRID_TEXT = 'Perspective neon grid floor: thin cyan lines receding to a central vanishing point, fading toward the horizon';

function composition(): MotionComposition {
  return {
    id: 'c', title: 't', width: 1080, height: 1920, fps: 30, duration_sec: 3, background_color: '#000000',
    scenes: [{ id: 's1', title: 'S1', start_time: 0, duration_sec: 3, layers: [
      { id: 's1_grid', layer_type: 'svg', name: 'Grid 3D em perspectiva', content: S1_GRID_TEXT, start_time: 0, duration_sec: 3,
        x: 0.5, y: 0.78, width: 1.4, height: 0.4, opacity: 0.35, scale: 1, rotation: 0, color: '#00D1FF', z_index: 1,
        animation: { effect: 'fade_in', easing: 'ease_out', duration_sec: 0.9, delay_sec: 0 },
        tracks: [{ property: 'y', keyframes: [{ time: 0, value: 0.84 }, { time: 1, value: 0.76 }], easing: 'ease_out' }] },
      { id: 'title', layer_type: 'text', name: 'T', content: 'Olá', start_time: 0, duration_sec: 3, x: 0, y: 0, width: 1, height: 0.1, opacity: 1, scale: 1, rotation: 0, color: '#fff', z_index: 2 },
    ] }],
  } as MotionComposition;
}

beforeEach(() => vi.restoreAllMocks());

describe('error classification', () => {
  it.each([
    ['[SVG_NOT_MARKUP] SVG inválido no layer s1_grid: o conteúdo é texto', 'svg-invalid', 'SVG inline malformado'],
    ['MOTION falhou na etapa source (exit status: 1): [SVG_MARKDOWN] bloco', 'svg-invalid', 'SVG inline malformado'],
    ['[SVG_TRUNCATED] x', 'svg-invalid', 'SVG inline malformado'],
    ['[SVG_DATA_URI] x', 'svg-invalid', 'SVG em data URI'],
    ['[UNSAFE_SVG] script', 'svg-unsafe', 'SVG rejeitado por segurança'],
    ['[ASSET_NOT_MAPPED] asset', 'resource-missing', 'Imagem aprovada ausente'],
    ['[UNSAFE_ASSET_PATH] fora da raiz', 'resource-missing', 'Arquivo não aprovado ou não suportado'],
    ['[UNSUPPORTED_COMPONENT] "x"', 'component-unknown', 'Componente desconhecido'],
    ['[UNSUPPORTED_CAMERA] orbit', 'parameter-invalid', 'Parâmetro de animação inválido'],
    ['[SVG_GENERATOR_INVALID] lines', 'parameter-invalid', 'Parâmetros do gerador SVG inválidos'],
  ])('%s → %s', (raw, category, title) => {
    const issue = classifyMotionError(raw, 'export');
    expect(issue.category).toBe(category);
    expect(issue.title).toBe(title);
  });

  it('a malformed SVG never suggests picking an approved image', () => {
    expect(classifyMotionError('[SVG_NOT_MARKUP] x').hint).not.toMatch(/Selecione uma imagem aprovada/);
  });
});

describe('composition repairs keep the layer intact', () => {
  it('applySvgGenerator swaps only the content source', () => {
    const before = composition();
    const after = applySvgGenerator(before, 's1_grid', 'perspective_grid');
    const a = after.scenes[0].layers[0], b = before.scenes[0].layers[0];
    expect(a.content).toBe('');
    expect(a.component_data).toMatchObject({ svg_generator: { kind: 'perspective_grid', color: '#00D1FF' }, original_content: S1_GRID_TEXT });
    for (const k of ['x', 'y', 'width', 'height', 'opacity', 'color', 'z_index', 'animation', 'tracks', 'start_time', 'duration_sec'] as const) {
      expect(a[k]).toEqual(b[k]);
    }
    expect(after.scenes[0].layers[1]).toBe(before.scenes[0].layers[1]);
    expect(before.scenes[0].layers[0].content).toBe(S1_GRID_TEXT); // immutable
  });

  it('applyApprovedAsset and removeCompositionLayer are targeted', () => {
    const withAsset = applyApprovedAsset(applySvgGenerator(composition(), 's1_grid', 'line_grid'), 's1_grid', 'a1');
    expect(withAsset.scenes[0].layers[0]).toMatchObject({ layer_type: 'image', asset_id: 'a1' });
    expect(withAsset.scenes[0].layers[0].component_data?.svg_generator).toBeUndefined();
    expect(removeCompositionLayer(composition(), 's1_grid').scenes[0].layers.map((l) => l.id)).toEqual(['title']);
  });
});

describe('CompositionIssuesPanel', () => {
  it('shows the structured issue with svg recovery and applies the suggested generator', async () => {
    vi.spyOn(TauriService, 'listCreativeAssets').mockResolvedValue([]);
    vi.spyOn(TauriService, 'validateMotionComposition').mockResolvedValue({
      status: 'FAIL',
      issues: [{ code: 'SVG_NOT_MARKUP', message: 'SVG inválido no layer s1_grid: o conteúdo é texto', scene_id: 's1', layer_id: 's1_grid', recovery: ['generate_svg', 'replace_with_asset', 'remove_layer'], suggested_generator: 'perspective_grid' }],
    });
    const onChange = vi.fn();
    const onValidity = vi.fn();
    const comp = composition();
    render(<CompositionIssuesPanel composition={comp} onChange={onChange} onValidity={onValidity} />);
    const issue = await screen.findByTestId('issue-s1_grid');
    expect(issue).toHaveAttribute('data-category', 'svg-invalid');
    expect(issue).toHaveTextContent('SVG inline malformado');
    expect(onValidity).toHaveBeenLastCalledWith(false);
    expect((screen.getByLabelText('Gerador SVG para s1_grid') as HTMLSelectElement).value).toBe('perspective_grid');
    fireEvent.click(screen.getByRole('button', { name: 'Gerar SVG seguro' }));
    expect(onChange.mock.calls[0][0].scenes[0].layers[0].component_data.svg_generator.kind).toBe('perspective_grid');
    fireEvent.click(screen.getByRole('button', { name: 'Remover camada' }));
    expect(onChange.mock.calls[1][0].scenes[0].layers).toHaveLength(1);
  });

  it('renders nothing and reports valid when the real validator passes', async () => {
    vi.spyOn(TauriService, 'listCreativeAssets').mockResolvedValue([]);
    vi.spyOn(TauriService, 'validateMotionComposition').mockResolvedValue({ status: 'PASS', issues: [] });
    const onValidity = vi.fn();
    render(<CompositionIssuesPanel composition={composition()} onChange={vi.fn()} onValidity={onValidity} />);
    await waitFor(() => expect(onValidity).toHaveBeenLastCalledWith(true));
    expect(screen.queryByTestId('composition-issues')).toBeNull();
  });

  it('a validator failure is shown and blocks export (no false success)', async () => {
    vi.spyOn(TauriService, 'listCreativeAssets').mockResolvedValue([]);
    vi.spyOn(TauriService, 'validateMotionComposition').mockRejectedValue(new Error('[MOTION_RUNTIME_UNAVAILABLE] runtime'));
    const onValidity = vi.fn();
    render(<CompositionIssuesPanel composition={composition()} onChange={vi.fn()} onValidity={onValidity} />);
    await waitFor(() => expect(screen.getByTestId('composition-issues')).toHaveTextContent('Motion Studio não está pronto'));
    expect(onValidity).toHaveBeenLastCalledWith(false);
  });
});

describe('plan-level SVG pendency', () => {
  it('offers the suggested deterministic generator and keeps the plan otherwise intact', async () => {
    const plan = {
      project: { title: 't', concept: 'c', style: 's', width: 1080, height: 1920, fps: 30, duration_sec: 3, background_color: '#000000', color_palette: [], typography: {} },
      scenes: [{ id: 's1', order: 1, title: 'S1', duration_sec: 3, start_time: 0, description: '', visual_cue: '', layers: [
        { id: 's1_grid', layer_type: 'svg', name: 'Grid 3D em perspectiva', content: S1_GRID_TEXT, start_time: 0, duration_sec: 3,
          transform: { x: 0.5, y: 0.78, width: 1.4, height: 0.4, rotation: 0, scale: 1, opacity: 0.35, anchor_x: 0.5, anchor_y: 0.5 }, style: { color: '#00D1FF' }, z_index: 1 },
      ] }],
      metadata: { created_at: '', generator: 'agent:claude_code', skills_used: [], references_used: [], version: '1.0' },
    } as unknown as MotionDirectorPlan;
    vi.spyOn(TauriService, 'auditMotionPlanAssets').mockResolvedValue({
      pendencies: [{ scene_id: 's1', layer_id: 's1_grid', layer_name: 'Grid 3D em perspectiva', required_kind: 'svg', requested_asset_id: null, reason: 'SVG inválido: o conteúdo é uma descrição em texto, não SVG.', suggested_generator: 'perspective_grid' }],
      approved: [],
    });
    const onChange = vi.fn();
    render(<PlanReviewPanel plan={plan} onPlanChange={onChange} onBlockingChange={vi.fn()} />);
    await screen.findByTestId('pendency-s1_grid');
    fireEvent.click(screen.getByRole('button', { name: 'Gerar SVG seguro' }));
    const layer = onChange.mock.calls[0][0].scenes[0].layers[0];
    expect(layer.component_data.svg_generator).toEqual({ kind: 'perspective_grid', color: '#00D1FF' });
    expect(layer.transform).toEqual(plan.scenes[0].layers[0].transform);
    expect(applyPlanSvgGenerator(plan, 'nope', 'dot_grid')).toEqual(plan);
  });
});

import { openMotionProject } from '../services/motionProjects';

describe('reopening a saved project after a failure', () => {
  const project = (data_json: string) => ({
    id: 'p1', title: 'Neon', project_type: 'motion', data_json, prompt: 'Neon', aspect_ratio: '9:16', width: 1080, height: 1920, fps: 30, duration_sec: 3,
  }) as never;

  it('restores the stored composition untouched (invalid layer kept for the validator to report)', () => {
    const comp = composition();
    const opened = openMotionProject(project(JSON.stringify({ schema_version: 1, briefing: 'Neon city', scene_graph: comp })));
    expect(opened.projectId).toBe('p1');
    expect(opened.briefing).toBe('Neon city');
    expect(opened.composition).toEqual(comp);
    expect(opened.composition.scenes[0].layers[0].content).toBe(S1_GRID_TEXT);
  });

  it('restores an authored package and the exact original prompt from the saved source', () => {
    const comp = composition();
    const authored = {
      schema: 'toolsondesk-authored@1', title: 'Explainer', width: 1080, height: 1920, fps: 30,
      duration_sec: 30, background: '#0A1018', markup: '<main>Zona Franca</main>', styles: '',
      script: 'function onFrame() {}', scenes: [], producer_skill: 'explainer-motion',
    };
    const opened = openMotionProject(project(JSON.stringify({
      schema_version: 1,
      briefing: 'Tipo: explainer\n\nEstilo: Editorial\n\nBriefing combinado',
      original_prompt: 'Faça um vídeo sobre a Zona Franca',
      scene_graph: comp,
      authored,
      agent: { id: 'codex', name: 'Codex', model: null, skill: 'explainer-motion' },
    })));

    expect((opened as unknown as { authored?: unknown }).authored).toEqual(authored);
    expect(opened.briefing).toBe('Faça um vídeo sobre a Zona Franca');
  });

  it('corrupted or empty project data raises a clear error and changes nothing', () => {
    expect(() => openMotionProject(project('{oops'))).toThrow(/corrompidos/);
    expect(() => openMotionProject(project('{}'))).toThrow(/ainda não tem uma composição/);
  });
});

import { applySuggestedIcon } from '../components/creative/motion/CompositionIssuesPanel';

describe('icon recovery (found in the real project after fixing its SVG layers)', () => {
  it('classifies INVALID_ICON and applies the suggested lucide id only on request', async () => {
    expect(classifyMotionError('[INVALID_ICON] Ícone "link"').category).toBe('parameter-invalid');
    const comp = composition();
    comp.scenes[0].layers.push({ id: 's2_icon_link', layer_type: 'icon', name: 'Link', content: 'link', start_time: 0, duration_sec: 3, x: 0, y: 0, width: 0.1, height: 0.1, opacity: 1, scale: 1, rotation: 0, color: '#fff', z_index: 3 } as never);
    expect(applySuggestedIcon(comp, 's2_icon_link', 'lucide:link').scenes[0].layers[2].content).toBe('lucide:link');
    vi.spyOn(TauriService, 'listCreativeAssets').mockResolvedValue([]);
    vi.spyOn(TauriService, 'validateMotionComposition').mockResolvedValue({ status: 'FAIL', issues: [
      { code: 'INVALID_ICON', message: 'Ícone "link" do layer s2_icon_link inválido', scene_id: 's1', layer_id: 's2_icon_link', recovery: ['use_suggested_icon', 'remove_layer'], suggested_icon: 'lucide:link' },
    ] });
    const onChange = vi.fn();
    render(<CompositionIssuesPanel composition={comp} onChange={onChange} />);
    fireEvent.click(await screen.findByRole('button', { name: 'Usar ícone lucide:link' }));
    expect(onChange.mock.calls[0][0].scenes[0].layers[2].content).toBe('lucide:link');
  });
});
