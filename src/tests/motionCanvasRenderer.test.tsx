import { describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import { MotionPlayer } from '../components/creative/motion/MotionPlayer';
import { MotionComposition } from '../types/creative';
import { renderMotionCanvasFrame } from '../services/motionCanvasRenderer';

function recordingCanvasContext(texts: string[]): CanvasRenderingContext2D {
  const target: Record<string, unknown> = {
    fillText: (text: unknown) => texts.push(String(text)),
  };
  return new Proxy(target, {
    get(current, property) {
      if (property in current) return current[property as string];
      return () => undefined;
    },
    set(current, property, value) {
      current[property as string] = value;
      return true;
    },
  }) as unknown as CanvasRenderingContext2D;
}

describe('renderMotionCanvasFrame', () => {
  it('missing approved image (e.g. invented "Gadget Hero") draws a pending placeholder and reports it, never crashes', () => {
    const texts: string[] = [];
    const context = recordingCanvasContext(texts);
    const composition = {
      id: 'missing-asset', title: 'Missing asset', width: 640, height: 360, fps: 30, duration_sec: 1, background_color: '#0B0F10',
      scenes: [{ id: 's', title: 'S', start_time: 0, duration_sec: 1, layers: [{
        id: 'hero', layer_type: 'image', name: 'Gadget Hero', content: '', asset_id: 'gadget-hero',
        start_time: 0, duration_sec: 1, x: 0, y: 0, width: 0.5, height: 0.5, opacity: 1, scale: 1, rotation: 0, color: '#FFFFFF', z_index: 0,
      }] }],
    } as MotionComposition;
    const diagnostics = renderMotionCanvasFrame(context, composition, 0.5, 640, 360);
    expect(texts).toContain('Asset pendente');
    expect(diagnostics).toEqual([expect.objectContaining({ layerId: 'hero', kind: 'missing_asset' })]);
  });

  it('fails visibly when a composition contains an unsupported layer type', () => {
    const context = {
      fillRect: vi.fn(),
      save: vi.fn(),
      restore: vi.fn(),
      fillStyle: '#000000',
    } as unknown as CanvasRenderingContext2D;
    const composition = {
      id: 'unknown-layer',
      title: 'Unknown layer regression',
      width: 640,
      height: 360,
      fps: 30,
      duration_sec: 1,
      background_color: '#0B0F10',
      scenes: [{
        id: 'scene-1',
        title: 'Scene',
        start_time: 0,
        duration_sec: 1,
        layers: [{
          id: 'unknown',
          layer_type: 'unimplemented_visual_type',
          name: 'Unknown graphic',
          content: 'must not disappear',
          start_time: 0,
          duration_sec: 1,
          x: 0,
          y: 0,
          width: 1,
          height: 1,
          opacity: 1,
          scale: 1,
          rotation: 0,
          color: '#15F5BA',
          z_index: 0,
        }],
      }],
    } as MotionComposition;

    expect(() => renderMotionCanvasFrame(context, composition, 0, 640, 360))
      .toThrow(/unsupported.*layer|layer.*unsupported/i);
  });

  it('shows an actionable preview error instead of leaving a partial frame', () => {
    const context = {
      fillRect: vi.fn(),
      save: vi.fn(),
      restore: vi.fn(),
      fillStyle: '#000000',
    } as unknown as CanvasRenderingContext2D;
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(context);
    const composition = {
      id: 'unknown-preview-layer',
      title: 'Preview error test',
      width: 640,
      height: 360,
      fps: 30,
      duration_sec: 1,
      background_color: '#0B0F10',
      scenes: [{
        id: 'scene-1',
        title: 'Scene',
        start_time: 0,
        duration_sec: 1,
        layers: [{
          id: 'unknown',
          layer_type: 'unimplemented_visual_type',
          name: 'Unknown graphic',
          content: 'must not disappear',
          start_time: 0,
          duration_sec: 1,
          x: 0,
          y: 0,
          width: 1,
          height: 1,
          opacity: 1,
          scale: 1,
          rotation: 0,
          color: '#15F5BA',
          z_index: 0,
        }],
      }],
    } as MotionComposition;

    render(<MotionPlayer composition={composition} />);

    expect(screen.getByRole('alert')).toHaveTextContent(/Prévia indisponível/i);
    expect(screen.getByRole('alert')).toHaveTextContent(/Unsupported motion layer type/i);
  });

  it('derives binary-search highlights and comparison count from the configured target', () => {
    const texts: string[] = [];
    const context = recordingCanvasContext(texts);
    const composition = {
      id: 'binary-search',
      title: 'Binary search execution',
      width: 1280,
      height: 720,
      fps: 30,
      duration_sec: 4,
      background_color: '#0B0F10',
      scenes: [{
        id: 'scene-1',
        title: 'Binary search',
        start_time: 0,
        duration_sec: 4,
        layers: [{
          id: 'array',
          layer_type: 'text',
          component_type: 'animatedarray',
          name: 'Binary Search',
          content: '[1,4,7,12,19,28,42,65]',
          component_data: { algorithm: 'binary_search', target: 19 },
          start_time: 0,
          duration_sec: 4,
          x: 0.05,
          y: 0.25,
          width: 0.9,
          height: 0.5,
          opacity: 1,
          scale: 1,
          rotation: 0,
          color: '#15F5BA',
          z_index: 1,
        }],
      }],
    } as MotionComposition;

    renderMotionCanvasFrame(context, composition, 3.1, 1280, 720);

    expect(texts).toContain('arr[4]');
    expect(texts).toContain('FOUND 19');
    expect(texts).toContain('COMPARISONS: 3');
  });
});
