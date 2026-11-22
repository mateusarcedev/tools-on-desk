import { describe, it, expect, vi, beforeEach } from 'vitest';
import React from 'react';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { CriticPanel } from '../components/creative/motion/CriticPanel';
import { AuthoredPanel } from '../components/creative/motion/AuthoredPanel';
import { MotionPlayer } from '../components/creative/motion/MotionPlayer';
import { TauriService } from '../services/tauri';
import { applyCriticRepair, authoredAssetIds, authoredStubComposition } from '../services/motionAuthoring';
// @ts-expect-error — plain ESM module shared with the Node critic
import { applyRepair as applyRepairJs, staticCritique } from '../../scripts/motion_critic.mjs';
import type { AuthoredPackage, CriticIssue, MotionComposition } from '../types/creative';

const L = (id: string, type: string, extra: Record<string, unknown> = {}) => ({ id, layer_type: type, name: id, content: '', start_time: 0, duration_sec: 4, x: 0.1, y: 0.1, width: 0.8, height: 0.2, opacity: 1, scale: 1, rotation: 0, color: '#F3F4F6', z_index: 1, ...extra });
const comp = (layers: unknown[]): MotionComposition => ({ id: 'c', title: 't', width: 1080, height: 1920, fps: 30, duration_sec: 4, background_color: '#000000', scenes: [{ id: 's1', title: 's', start_time: 0, duration_sec: 4, layers: layers as never }] });

// Reduced fixture of the real project 008e24c4: centre coordinates.
const REAL = comp([
  L('s1_bg', 'gradient', { x: 0.5, y: 0.5, width: 1, height: 1 }),
  L('s1_title', 'text', { x: 0.5, y: 0.46, width: 0.86, height: 0.3, content: 'ALIENS NO BRASIL', tracks: [{ property: 'x', keyframes: [{ time: 0, value: 0.5 }, { time: 1, value: 0.52 }], easing: 'linear' }] }),
  L('s4_glow', 'shape', { content: 'circle', x: 0.25, y: 0.3, width: 0.5, height: 0.28 }),
]);

beforeEach(() => vi.restoreAllMocks());

describe('critic repairs: UI (TS) and Node critic (JS) apply exactly the same patch', () => {
  it('for every repair kind found on the real fixture', () => {
    const issues = staticCritique(REAL) as CriticIssue[];
    const withRepair = issues.filter((i) => i.repair);
    expect(withRepair.map((i) => i.code).sort()).toEqual(['ANCHOR_AS_CENTER', 'SHAPE_LABEL']);
    for (const issue of withRepair) expect(applyCriticRepair(REAL, issue)).toEqual(applyRepairJs(REAL, issue));
    for (const repair of [{ kind: 'move_into_safe_area', safe: true, summary: '', x: 0.06, y: 0.1, width: 0.88 }, { kind: 'set_color', safe: false, summary: '', color: '#F3F4F6' }, { kind: 'widen_text_box', safe: false, summary: '', x: 0.06, width: 0.88 }]) {
      const issue = { code: 'X', severity: 'warning', scene_id: 's1', layer_id: 's1_title', time_range: null, detail: '', repair } as CriticIssue;
      expect(applyCriticRepair(REAL, issue)).toEqual(applyRepairJs(REAL, issue));
    }
  });
});

describe('CriticPanel', () => {
  it('shows deterministic issues, applies safe repairs on click and approval-only repairs one by one', async () => {
    const issues = staticCritique(REAL) as CriticIssue[];
    const safeApplied = applyCriticRepair(REAL, issues.find((i) => i.code === 'SHAPE_LABEL')!);
    vi.spyOn(TauriService, 'critiqueMotionComposition').mockResolvedValue({
      status: 'FAIL', issues: issues.filter((i) => i.code !== 'SHAPE_LABEL'), composition: safeApplied,
      applied: [{ round: 0, code: 'SHAPE_LABEL', layer_id: 's4_glow', repair: issues.find((i) => i.code === 'SHAPE_LABEL')!.repair! }],
    });
    const onChange = vi.fn();
    render(<CriticPanel composition={REAL} onChange={onChange} />);
    fireEvent.click(screen.getByRole('button', { name: 'Revisar composição' }));
    await screen.findByTestId('critic-issue-ANCHOR_AS_CENTER');
    expect(screen.getByTestId('critic-status')).toHaveTextContent('problemas a corrigir');
    expect(screen.getByText(/Não é uma nota estética/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Aplicar reparos seguros' }));
    expect(onChange.mock.calls[0][0]).toEqual(safeApplied);
    fireEvent.click(screen.getByRole('button', { name: 'Aprovar e aplicar' }));
    const anchored = onChange.mock.calls[1][0] as MotionComposition;
    expect(anchored.scenes[0].layers.find((l) => l.id === 's1_title')!.x).toBe(0.07);
  });

  it('authored reports are listed without Scene Graph repairs', async () => {
    vi.spyOn(TauriService, 'critiqueMotionComposition').mockResolvedValue({ status: 'WARN', authored: true, applied: [], composition: null, issues: [{ code: 'TEXT_OUTSIDE_SAFE_AREA', severity: 'warning', scene_id: null, layer_id: null, time_range: [1, 2], detail: 'Texto fora', repair: null }] });
    render(<CriticPanel composition={REAL} authoredJson="{}" onChange={vi.fn()} />);
    fireEvent.click(screen.getByRole('button', { name: 'Revisar composição' }));
    await screen.findByTestId('critic-issue-TEXT_OUTSIDE_SAFE_AREA');
    expect(screen.getByTestId('critic-status')).toHaveTextContent('composição autoral');
    expect(screen.queryByRole('button', { name: 'Aprovar e aplicar' })).toBeNull();
  });
});

const PKG: AuthoredPackage = { schema: 'toolsondesk-authored@1', title: 'Demo', width: 1080, height: 1920, fps: 30, duration_sec: 12, background: '#0B0626', styles: '', markup: '<img src="asset:demo-lua">', script: 'function onFrame(t){}', producer_skill: 'explainer-motion', scenes: [{ id: 'a', start: 0, end: 12 }] };

describe('AuthoredPanel', () => {
  const briefing = { prompt: 'Teste', project_type: 'reels', style: 's', aspect_ratio: '9:16', references: [] };

  it('generation needs an agent and an explicit quota confirmation', async () => {
    vi.spyOn(TauriService, 'listProducerSkills').mockResolvedValue([{ name: 'explainer-motion', available: true, version: 'snapshot-x', sha256: 'ab' }]);
    const gen = vi.spyOn(TauriService, 'generateAuthoredComposition').mockResolvedValue({ package: PKG, producer_skill: 'explainer-motion', skills_used: [], agent_id: 'claude_code' });
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    const onPackage = vi.fn();
    const { rerender } = render(<AuthoredPanel briefing={briefing} agentId="" onPackage={onPackage} />);
    fireEvent.click(screen.getByRole('button', { name: /Gerar composição autoral/ }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Escolha um agente local');
    rerender(<AuthoredPanel briefing={briefing} agentId="claude_code" onPackage={onPackage} />);
    fireEvent.click(screen.getByRole('button', { name: /Gerar composição autoral/ }));
    expect(confirm).toHaveBeenCalled();
    expect(gen).not.toHaveBeenCalled();
    confirm.mockReturnValue(true);
    fireEvent.click(screen.getByRole('button', { name: /Gerar composição autoral/ }));
    await waitFor(() => expect(onPackage).toHaveBeenCalledWith(PKG, { agent: 'claude_code', model: null, skills: [] }));
  });

  it('the homologation example loads without any agent', async () => {
    vi.spyOn(TauriService, 'listProducerSkills').mockResolvedValue([]);
    vi.spyOn(TauriService, 'loadAuthoredExample').mockResolvedValue({ package: PKG, asset_id: 'demo-lua', briefing: 'fictício' });
    const onPackage = vi.fn();
    render(<AuthoredPanel briefing={briefing} agentId="" onPackage={onPackage} />);
    fireEvent.click(screen.getByRole('button', { name: /Carregar exemplo de homologação/ }));
    await waitFor(() => expect(onPackage).toHaveBeenCalledWith(PKG, expect.objectContaining({ example: true })));
  });
});

describe('authored helpers and preview isolation', () => {
  it('stub carries dimensions/duration; asset ids are collected', () => {
    expect(authoredStubComposition(PKG)).toMatchObject({ width: 1080, height: 1920, fps: 30, duration_sec: 12, scenes: [{ layers: [] }] });
    expect(authoredAssetIds(PKG)).toEqual(['demo-lua']);
  });

  it('authored code is previewed in an opaque-origin iframe (sandbox="allow-scripts" only)', async () => {
    vi.spyOn(TauriService, 'getMotionPreview').mockResolvedValue({ html: '<html></html>', width: 1080, height: 1920, fps: 30, durationSec: 12, components: [], diagnostics: [] });
    render(<MotionPlayer composition={authoredStubComposition(PKG)} authoredJson={JSON.stringify(PKG)} />);
    const frame = await screen.findByTestId('motion-engine-frame', {}, { timeout: 2000 });
    expect(frame.getAttribute('sandbox')).toBe('allow-scripts');
    expect((TauriService.getMotionPreview as unknown as { mock: { calls: unknown[][] } }).mock.calls[0][0]).toMatchObject({ authored_json: JSON.stringify(PKG) });
  });
});
