import { describe, it, expect, vi, beforeEach } from 'vitest';
import React from 'react';
import { render, screen, fireEvent, act } from '@testing-library/react';
import { CreativeStudioScreen } from '../components/screens/creative/CreativeStudioScreen';
import { TauriService } from '../services/tauri';
import { parseImageCapabilities } from '../services/imageCapabilities';

// Shape the Rust backend sent before the fix: `model_id`/`name`, no CFG fields.
const LEGACY_BACKEND_SHAPE = [
  {
    model_id: 'black-forest-labs/flux.1-schnell',
    name: 'FLUX.1 [schnell]',
    provider: 'Black Forest Labs / NVIDIA NIM',
    supported_aspect_ratios: ['1:1', '16:9'],
    min_steps: 1,
    max_steps: 4,
    default_steps: 4,
    supports_negative_prompt: false,
    supports_reference_image: false,
    reference_mode: 'none',
  },
];

// Shape produced by the fixed Rust struct (serde rename id/display_name + CFG range).
const FIXED_BACKEND_SHAPE = [
  {
    id: 'black-forest-labs/flux.1-dev',
    display_name: 'FLUX.1 [dev]',
    provider: 'Black Forest Labs / NVIDIA NIM',
    supported_aspect_ratios: ['1:1', '16:9'],
    supports_dimensions: false,
    min_steps: 20,
    max_steps: 50,
    default_steps: 28,
    min_cfg: 1,
    max_cfg: 10,
    default_cfg: 3.5,
    supports_negative_prompt: false,
    supports_reference_image: false,
    reference_mode: 'none',
  },
];

async function openImageStudio() {
  await act(async () => {
    render(<CreativeStudioScreen />);
  });
  await act(async () => {
    fireEvent.click(screen.getByText('AI Image Studio'));
  });
}

beforeEach(() => vi.restoreAllMocks());

describe('cfgScale regression (Image Studio)', () => {
  it('legacy/invalid capability payload no longer crashes with cfgScale.toFixed; it is reported', async () => {
    vi.spyOn(TauriService, 'listImageModelCapabilities').mockResolvedValue(LEGACY_BACKEND_SHAPE as never);
    const consoleErr = vi.spyOn(console, 'error').mockImplementation(() => {});
    await openImageStudio();
    expect(screen.getByText('Escala de Orientação (CFG)')).toBeInTheDocument();
    expect(screen.getByTestId('capability-errors')).toHaveTextContent('default_cfg');
    // value stays a real number (initial state), never "undefined"
    expect(screen.getByText('1.0')).toBeInTheDocument();
    expect(consoleErr.mock.calls.some((c) => String(c[0]).includes('toFixed'))).toBe(false);
  });

  it('fixed backend contract feeds the model default CFG into the slider', async () => {
    vi.spyOn(TauriService, 'listImageModelCapabilities').mockResolvedValue(FIXED_BACKEND_SHAPE as never);
    await openImageStudio();
    expect(screen.queryByTestId('capability-errors')).toBeNull();
    expect(screen.getByText('3.5')).toBeInTheDocument();
    expect(screen.getByText('Min: 1.0')).toBeInTheDocument();
    expect(screen.getByText('Max: 10.0')).toBeInTheDocument();
  });
});

describe('parseImageCapabilities', () => {
  it('rejects missing, non-finite and out-of-range values with explicit reasons', () => {
    const r = parseImageCapabilities([
      ...LEGACY_BACKEND_SHAPE,
      { ...FIXED_BACKEND_SHAPE[0], id: 'nan', default_cfg: Number.NaN },
      { ...FIXED_BACKEND_SHAPE[0], id: 'range', default_cfg: 99 },
      FIXED_BACKEND_SHAPE[0],
    ]);
    expect(r.valid.map((c) => c.id)).toEqual(['black-forest-labs/flux.1-dev']);
    expect(r.errors).toHaveLength(3);
    expect(r.errors.join(' ')).toMatch(/default_cfg fora/);
  });
  it('non-array payload is an error, not an empty success', () => {
    expect(parseImageCapabilities(null).errors).toHaveLength(1);
  });
});
