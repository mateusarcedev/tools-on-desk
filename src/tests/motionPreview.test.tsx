import { readFileSync } from 'node:fs';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MotionPlayer } from '../components/creative/motion/MotionPlayer';
import { renderMotionCanvasFrame } from '../services/motionCanvasRenderer';
import {
  LEGACY_COMPONENT_IDS,
  MOTION_CORE_COMPONENT_IDS,
  classifyComponentType,
} from '../services/motionComponents';
import { DesktopRequiredError, classifyMotionError } from '../services/motionPreviewErrors';
import { rescaleCompositionDuration } from '../services/motionComposition';
import { TauriService } from '../services/tauri';
import { MotionComposition, MotionLayer, MotionPreview } from '../types/creative';

function layer(overrides: Partial<MotionLayer>): MotionLayer {
  return {
    id: 'layer-1', layer_type: 'component', name: 'Camada', content: '', start_time: 0, duration_sec: 2,
    x: 0.1, y: 0.1, width: 0.8, height: 0.8, opacity: 1, scale: 1, rotation: 0, color: '#15F5BA', z_index: 1,
    ...overrides,
  } as MotionLayer;
}

function composition(layers: MotionLayer[], duration = 2): MotionComposition {
  return {
    id: 'c', title: 'Teste', width: 640, height: 360, fps: 25, duration_sec: duration, background_color: '#0B0F10',
    scenes: [{ id: 's', title: 'Cena', start_time: 0, duration_sec: duration, layers }],
  } as MotionComposition;
}

function recordingContext(texts: string[]) {
  const target: Record<string, unknown> = { fillText: (text: unknown) => texts.push(String(text)) };
  return new Proxy(target, {
    get: (current, property) => (property in current ? current[property as string] : () => undefined),
    set: (current, property, value) => { current[property as string] = value; return true; },
  }) as unknown as CanvasRenderingContext2D;
}

afterEach(() => { vi.restoreAllMocks(); vi.unstubAllEnvs(); });

describe('component vocabularies', () => {
  it('stay identical to the Rust contract (single source of truth for the ids)', () => {
    const rust = readFileSync('src-tauri/src/engines/motion_director.rs', 'utf8');
    const list = (name: string) => {
      const block = new RegExp(`pub const ${name}: \\[&str; \\d+\\] = \\[([^\\]]*)\\]`).exec(rust)![1];
      return [...block.matchAll(/"([^"]+)"/g)].map((match) => match[1]);
    };
    expect([...MOTION_CORE_COMPONENT_IDS]).toEqual(list('MOTION_CORE_COMPONENT_IDS'));
    expect([...LEGACY_COMPONENT_IDS]).toEqual(list('LEGACY_COMPONENT_IDS'));
    expect(MOTION_CORE_COMPONENT_IDS).toHaveLength(8);
  });

  it('classifies without rewriting values', () => {
    expect(classifyComponentType('animated-counter')).toBe('core');
    expect(classifyComponentType('AnimatedGrid')).toBe('legacy');
    expect(classifyComponentType('invented-widget')).toBe('unknown');
    expect(classifyComponentType('  ')).toBe('none');
    expect(classifyComponentType(undefined)).toBe('none');
  });
});

describe('classifyMotionError', () => {
  it.each([
    ['[UNSUPPORTED_COMPONENT] O componente "invented-widget" não existe no catálogo', 'component-unknown'],
    ['[UNSUPPORTED_COMPONENT] O componente "animatedgrid" não existe no catálogo', 'component-legacy'],
    ['[INVALID_COMPONENT_CONFIG] value: deve ser um número', 'component-invalid'],
    ['[ASSET_NOT_MAPPED] O asset do layer x não está mapeado', 'resource-missing'],
    ['[MOTION_RUNTIME_UNAVAILABLE] O Motion Studio ainda não foi preparado.', 'runtime-unavailable'],
    ['[MOTION_CORE_VERSION] versão errada', 'runtime-unavailable'],
    ['algo inesperado', 'preview-error'],
  ])('%s -> %s', (raw, category) => {
    const issue = classifyMotionError(raw, 'preview');
    expect(issue.category).toBe(category);
    expect(issue.message).not.toMatch(/^\[/);
    expect(issue.title.length).toBeGreaterThan(5);
  });

  it('labels uncategorised failures during export as export errors', () => {
    expect(classifyMotionError('falhou', 'export').category).toBe('export-error');
  });
});

describe('canvas never fakes a MOTION Core component', () => {
  it('draws a labelled marker plus a diagnostic for Core and unknown ids, and keeps legacy ids', () => {
    const texts: string[] = [];
    const ctx = recordingContext(texts);
    const diagnostics = renderMotionCanvasFrame(ctx, composition([
      layer({ id: 'core', component_type: 'animated-counter' }),
      layer({ id: 'unk', component_type: 'invented-widget' }),
      layer({ id: 'legacy', layer_type: 'text', component_type: 'animatedarray', content: '[1,2,3]' }),
    ]), 1, 640, 360);

    expect(diagnostics.map((d) => [d.layerId, d.kind])).toEqual([['core', 'core'], ['unk', 'unknown']]);
    expect(texts).toContain('MOTION Core · animated-counter');
    expect(texts).toContain('Componente desconhecido · invented-widget');
    expect(diagnostics[1].message).toContain('invented-widget');
  });

  it('preserves the component_type value on the composition (no silent rewrite)', () => {
    const comp = composition([layer({ component_type: 'invented-widget' })]);
    const before = JSON.stringify(comp);
    renderMotionCanvasFrame(recordingContext([]), comp, 0, 640, 360);
    expect(JSON.stringify(comp)).toBe(before);
  });
});

describe('MotionPlayer engine preview', () => {
  const preview: MotionPreview = {
    html: '<!doctype html><html><body>engine</body></html>', width: 640, height: 360, fps: 25, durationSec: 2,
    components: ['animated-counter'], diagnostics: [],
  };

  async function mountWithEngine() {
    vi.spyOn(TauriService, 'getMotionPreview').mockResolvedValue(preview);
    render(<MotionPlayer composition={composition([layer({ component_type: 'animated-counter' })])} />);
    const frame = (await screen.findByTestId('motion-engine-frame', {}, { timeout: 3000 })) as HTMLIFrameElement;
    const calls: Array<Record<string, number>> = [];
    const win = frame.contentWindow as unknown as Record<string, unknown>;
    win.__MOTION_READY__ = Promise.resolve();
    win.__onFrame__ = async (state: Record<string, number>) => { calls.push(state); win.__MOTION_STATE__ = state; };
    await act(async () => { fireEvent.load(frame); await Promise.resolve(); });
    return { frame, calls };
  }

  it('loads the exporter page in a sandboxed iframe and seeks by timeline time', async () => {
    const { frame, calls } = await mountWithEngine();
    expect(frame.getAttribute('sandbox')).toBe('allow-scripts allow-same-origin');
    expect(frame.getAttribute('srcdoc')).toContain('engine');
    await waitFor(() => expect(calls.length).toBeGreaterThan(0));
    expect(calls[0]).toMatchObject({ frame: 0, fps: 25, totalFrames: 50, time: 0 });
    expect(screen.getByText(/Prévia fiel/)).toBeInTheDocument();

    const slider = screen.getByRole('slider');
    await act(async () => { fireEvent.change(slider, { target: { value: '1.2' } }); });
    await waitFor(() => expect(calls.at(-1)).toMatchObject({ frame: 30, time: 30 / 25 }));
    // Going backwards gives the state of that time again: no accumulated history.
    await act(async () => { fireEvent.change(slider, { target: { value: '0.4' } }); });
    await waitFor(() => expect(calls.at(-1)).toMatchObject({ frame: 10 }));
    await act(async () => { fireEvent.change(slider, { target: { value: '1.2' } }); });
    await waitFor(() => expect(calls.at(-1)).toMatchObject({ frame: 30, time: 30 / 25 }));
    // The last frame is clamped inside the timeline.
    await act(async () => { fireEvent.change(slider, { target: { value: '2' } }); });
    await waitFor(() => expect(calls.at(-1)).toMatchObject({ frame: 49 }));
  });

  it('keeps the authored preview pending until a real first-frame handshake and surfaces runtime errors', async () => {
    vi.spyOn(TauriService, 'getMotionPreview').mockResolvedValue(preview);
    const pkg = { schema: 'toolsondesk-authored@1', title: 'Teste', width: 640, height: 360, fps: 25, duration_sec: 2, background: '#000000', styles: '', markup: '<div></div>', script: 'function onFrame(t) {}' };
    render(<MotionPlayer composition={composition([])} authoredJson={JSON.stringify(pkg)} />);
    const frame = (await screen.findByTestId('motion-engine-frame', {}, { timeout: 3000 })) as HTMLIFrameElement;
    expect(screen.getByTestId('motion-preview-pending')).toHaveTextContent(/Aguardando a primeira composição/);
    expect(screen.queryByText(/Prévia fiel/)).not.toBeInTheDocument();

    await act(async () => {
      window.dispatchEvent(new MessageEvent('message', {
        source: frame.contentWindow,
        data: { type: 'motion-error', phase: 'initialization', message: 'WebKit não executou onFrame' },
      }));
    });
    expect(await screen.findByTestId('motion-preview-authoring-error')).toHaveTextContent('WebKit não executou onFrame');
    expect(screen.queryByText(/Prévia aproximada/)).not.toBeInTheDocument();
  });

  it('shows the structured reason and the approximate canvas when the engine cannot build the page', async () => {
    vi.spyOn(TauriService, 'getMotionPreview').mockRejectedValue(
      new Error('[UNSUPPORTED_COMPONENT] O componente "invented-widget" não existe no catálogo público do MOTION Core 1.1.1.'),
    );
    render(<MotionPlayer composition={composition([layer({ component_type: 'invented-widget' })])} />);
    const issue = await screen.findByTestId('motion-engine-issue', {}, { timeout: 3000 });
    expect(issue).toHaveAttribute('data-category', 'component-unknown');
    expect(issue).toHaveTextContent('invented-widget');
    expect(issue).toHaveTextContent('prévia aproximada (canvas)');
    expect(screen.queryByTestId('motion-engine-frame')).not.toBeInTheDocument();
  });

  it('outside the desktop app says so plainly instead of pretending', async () => {
    render(<MotionPlayer composition={composition([layer({ component_type: 'animated-counter' })])} />);
    const issue = await screen.findByTestId('motion-engine-issue', {}, { timeout: 3000 });
    expect(issue).toHaveAttribute('data-category', 'desktop-required');
    expect(issue).toHaveTextContent('aplicativo desktop');
  });

  it('keeps the previous project readable: legacy components still render on the canvas without engine', async () => {
    render(<MotionPlayer composition={composition([layer({ layer_type: 'text', component_type: 'animatedarray', content: '[1,2,3]' })])} />);
    await screen.findByTestId('motion-engine-issue', {}, { timeout: 3000 });
    expect(screen.queryByTestId('motion-canvas-diagnostic')).not.toBeInTheDocument();
  });
});

describe('no silent success mocks in the shipped app', () => {
  it('fake task ids and fake generated results are refused outside the test runner', async () => {
    vi.stubEnv('MODE', 'production');
    await expect(TauriService.startPosterTask({})).rejects.toBeInstanceOf(DesktopRequiredError);
    await expect(TauriService.exportRemotionProject('{}')).rejects.toThrow(/aplicativo desktop/);
    await expect(TauriService.getMotionPreview({ composition_json: '{}', output_filename: 'x', format: 'mp4', quality: 'standard' }))
      .rejects.toBeInstanceOf(DesktopRequiredError);
  });

  it('keeps the explicit stand-ins available to unit tests', async () => {
    await expect(TauriService.startPosterTask({})).resolves.toBe('mock-task-id');
  });
});

describe('changing the total duration keeps the Scene Graph valid', () => {
  it('rescales scenes and layers proportionally so nothing outlasts the composition', () => {
    const comp = {
      ...composition([layer({ start_time: 1, duration_sec: 2 })], 20),
      scenes: [
        { id: 's1', title: 'A', start_time: 0, duration_sec: 3, layers: [layer({ id: 'a', start_time: 1, duration_sec: 2 })] },
        { id: 's2', title: 'B', start_time: 3, duration_sec: 17, layers: [layer({ id: 'b', start_time: 0, duration_sec: 17 })] },
      ],
    } as MotionComposition;
    const out = rescaleCompositionDuration(comp, 2);
    expect(out.duration_sec).toBe(2);
    expect(out.scenes[0]).toMatchObject({ start_time: 0, duration_sec: 0.3 });
    expect(out.scenes[1]).toMatchObject({ start_time: 0.3, duration_sec: 1.7 });
    expect(out.scenes[1].layers[0].duration_sec).toBe(1.7);
    for (const scene of out.scenes) {
      expect(scene.start_time + scene.duration_sec).toBeLessThanOrEqual(out.duration_sec + 1e-9);
    }
    // The input is not mutated and invalid input is left alone.
    expect(comp.scenes[0].duration_sec).toBe(3);
    expect(rescaleCompositionDuration(comp, NaN).scenes).toBe(comp.scenes);

    const animated = {
      ...comp,
      scenes: [{ ...comp.scenes[0], layers: [layer({ duration_sec: 3, animation: { effect: 'fade_in', easing: 'linear', duration_sec: 0.6, delay_sec: 0.3 } as never })] }],
    } as MotionComposition;
    const scaled = rescaleCompositionDuration(animated, 2).scenes[0].layers[0];
    expect(scaled.animation).toMatchObject({ duration_sec: 0.06, delay_sec: 0.03 });
    expect(scaled.animation!.duration_sec + scaled.animation!.delay_sec).toBeLessThanOrEqual(scaled.duration_sec);

    // Rounding can never push a layer past its scene or a scene past the composition (many awkward ratios).
    for (const total of [2, 1.7, 0.9, 7.3, 13.37]) {
      const out = rescaleCompositionDuration(
        { ...comp, scenes: [3, 5.5, 4.4, 7.1].reduce((acc, dur) => {
          const start = acc.at(-1) ? acc.at(-1)!.start_time + acc.at(-1)!.duration_sec : 0;
          return [...acc, { id: `s${acc.length}`, title: 'x', start_time: start, duration_sec: dur, layers: [layer({ id: 'l', start_time: 0.3, duration_sec: dur - 0.3, animation: { effect: 'fade_in', easing: 'linear', duration_sec: 0.6, delay_sec: 0.1 } as never })] }];
        }, [] as MotionComposition['scenes']) } as MotionComposition,
        total,
      );
      for (const scene of out.scenes) {
        expect(scene.start_time + scene.duration_sec).toBeLessThanOrEqual(total + 1e-9);
        for (const l of scene.layers) {
          expect(l.start_time + l.duration_sec).toBeLessThanOrEqual(scene.duration_sec + 1e-9);
          expect(l.animation!.delay_sec + l.animation!.duration_sec).toBeLessThanOrEqual(l.duration_sec + 1e-9);
        }
      }
    }
  });

  it('classifies adapter errors even after a "MOTION falhou na etapa" prefix', () => {
    const issue = classifyMotionError('Erro: MOTION falhou na etapa source (exit status: 1): [INVALID_COMPOSITION] scene-1.duration_sec precisa ser um número entre 0.001 e 2.', 'export');
    expect(issue.category).toBe('component-invalid');
    expect(issue.message).toBe('scene-1.duration_sec precisa ser um número entre 0.001 e 2.');
  });
});
