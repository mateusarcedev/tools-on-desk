import { describe, it, expect, vi, beforeEach } from 'vitest';
import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { PlanReviewPanel, FidelityNotes, plannerLabel, removeLayer, assignAsset, confirmClaim } from '../components/creative/motion/PlanReviewPanel';
import { TauriService } from '../services/tauri';
import type { MotionDirectorPlan } from '../types/creative';

function plan(over: Partial<MotionDirectorPlan> = {}): MotionDirectorPlan {
  return {
    project: { title: 'Loja do Parlindo', concept: 'c', style: 's', width: 1080, height: 1920, fps: 30, duration_sec: 6, background_color: '#000000', color_palette: [], typography: { primary_font: 'Geist', secondary_font: 'Geist Mono', heading_size: 72, body_size: 24, accent_color: '#15F5BA' } },
    scenes: [{ id: 's1', order: 1, title: 'Abertura', duration_sec: 3, start_time: 0, description: '', visual_cue: '', camera_movement: undefined, layers: [
      { id: 'hero', layer_type: 'image', name: 'Gadget Hero', content: '', asset_id: 'gadget-hero', start_time: 0, duration_sec: 3, transform: { x: 0, y: 0, width: 1, height: 1, rotation: 0, scale: 1, opacity: 1, anchor_x: 0, anchor_y: 0 }, style: { color: '#fff' }, z_index: 1 },
      { id: 'offer', layer_type: 'text', name: 'Oferta', content: '50% OFF e Frete Grátis', start_time: 0, duration_sec: 3, transform: { x: 0, y: 0, width: 1, height: 1, rotation: 0, scale: 1, opacity: 1, anchor_x: 0, anchor_y: 0 }, style: { color: '#fff' }, z_index: 2 },
    ] }],
    metadata: { created_at: '', generator: 'agent:claude_code', skills_used: ['@technomanceer/motion-studio-skills/motion-director@snapshot-x'], references_used: [], version: '1.0' },
    brief_fidelity: {
      facts_used: ['Publicidade para a loja do parlindo'],
      suggestions: ['Paleta laranja e azul'],
      open_questions: ['Qual produto destacar?'],
      asset_requests: ['Foto da fachada da loja'],
      unverified_claims: [{ scene_id: 's1', layer_id: 'offer', text: '50% OFF e Frete Grátis', reason: '"frete" não consta no briefing' }],
    },
    ...over,
  } as unknown as MotionDirectorPlan;
}

beforeEach(() => vi.restoreAllMocks());

describe('plannerLabel', () => {
  it('names the real planner, never NVIDIA for an agent', () => {
    expect(plannerLabel('agent:claude_code', 'sonnet')).toBe('Claude Code (agente local) · modelo sonnet');
    expect(plannerLabel('agent:codex')).toBe('OpenAI Codex (agente local)');
    expect(plannerLabel('nvidia_llm')).toBe('NVIDIA NIM (provedor por API)');
    expect(plannerLabel('local_fallback')).toBe('Plano local (sem IA externa)');
  });
});

describe('plan edit helpers', () => {
  it('remove/assign/confirm are pure and targeted', () => {
    const p = plan();
    expect(removeLayer(p, 'hero').scenes[0].layers.map((l) => l.id)).toEqual(['offer']);
    expect(assignAsset(p, 'hero', 'a1').scenes[0].layers[0].asset_id).toBe('a1');
    const confirmed = confirmClaim(p, p.brief_fidelity!.unverified_claims[0]);
    expect(confirmed.brief_fidelity!.unverified_claims).toEqual([]);
    expect(confirmed.brief_fidelity!.facts_used.at(-1)).toContain('Confirmado pelo usuário');
    expect(p.brief_fidelity!.unverified_claims).toHaveLength(1);
  });
});

describe('PlanReviewPanel', () => {
  it('shows provider, facts vs suggestions, claims and pendencies, and blocks approval', async () => {
    vi.spyOn(TauriService, 'auditMotionPlanAssets').mockResolvedValue({
      pendencies: [{ scene_id: 's1', layer_id: 'hero', layer_name: 'Gadget Hero', required_kind: 'image', requested_asset_id: 'gadget-hero', reason: 'O asset "gadget-hero" não existe entre os assets aprovados.' }],
      approved: [{ id: 'a1', name: 'fachada.png', kind: 'image', file_path: '/x/fachada.png' }],
    });
    const onChange = vi.fn();
    const onBlocking = vi.fn();
    render(<PlanReviewPanel plan={plan()} model="sonnet" onPlanChange={onChange} onBlockingChange={onBlocking} />);
    expect(screen.getByTestId('plan-provider')).toHaveTextContent('Claude Code (agente local) · modelo sonnet');
    expect(screen.getByTestId('plan-provider')).not.toHaveTextContent('NVIDIA');
    expect(screen.getByText(/Skill oficial do MOTION Studio aplicada/)).toBeInTheDocument();
    expect(screen.getByText('Paleta laranja e azul')).toBeInTheDocument();
    expect(screen.getByTestId('plan-claims')).toHaveTextContent('50% OFF e Frete Grátis');
    await waitFor(() => expect(screen.getByTestId('pendency-hero')).toHaveTextContent('gadget-hero'));
    expect(onBlocking).toHaveBeenLastCalledWith(true);

    fireEvent.change(screen.getByLabelText('Asset aprovado para Gadget Hero'), { target: { value: 'a1' } });
    expect(onChange.mock.calls[0][0].scenes[0].layers[0].asset_id).toBe('a1');

    fireEvent.click(screen.getByRole('button', { name: 'Remover do vídeo' }));
    expect(onChange.mock.calls[1][0].scenes[0].layers.map((l: { id: string }) => l.id)).toEqual(['hero']);
  });

  it('unblocks only when there are no claims and no pendencies', async () => {
    vi.spyOn(TauriService, 'auditMotionPlanAssets').mockResolvedValue({ pendencies: [], approved: [] });
    const onBlocking = vi.fn();
    const clean = plan({ brief_fidelity: { facts_used: [], suggestions: [], open_questions: [], asset_requests: [], unverified_claims: [] } });
    render(<PlanReviewPanel plan={clean} onPlanChange={vi.fn()} onBlockingChange={onBlocking} />);
    await waitFor(() => expect(onBlocking).toHaveBeenLastCalledWith(false));
    expect(screen.queryByTestId('asset-pendencies')).toBeNull();
  });

  it('audit failure is shown and keeps the plan blocked', async () => {
    vi.spyOn(TauriService, 'auditMotionPlanAssets').mockRejectedValue(new Error('db indisponível'));
    const onBlocking = vi.fn();
    render(<PlanReviewPanel plan={plan({ brief_fidelity: undefined })} onPlanChange={vi.fn()} onBlockingChange={onBlocking} />);
    await waitFor(() => expect(screen.getByText('db indisponível')).toBeInTheDocument());
    expect(onBlocking).toHaveBeenLastCalledWith(true);
  });
});

describe('FidelityNotes', () => {
  it('lists unsupported/approximated instructions and hides realized ones', () => {
    render(<FidelityNotes notes={[
      { scope: 'scene', id: 's1', instruction: 'câmera orbit', status: 'unsupported', detail: 'não suportado' },
      { scope: 'layer', id: 'l1', instruction: 'entrada glow', status: 'approximated', detail: 'fade' },
      { scope: 'layer', id: 'l2', instruction: 'x', status: 'realized', detail: '' },
    ]} />);
    expect(screen.getByTestId('fidelity-notes')).toHaveTextContent('Não suportado · scene s1: câmera orbit');
    expect(screen.getByTestId('fidelity-notes')).toHaveTextContent('Aproximado');
    expect(screen.getByTestId('fidelity-notes')).not.toHaveTextContent('l2');
  });
});
