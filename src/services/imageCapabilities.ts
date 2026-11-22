import type { ImageModelCapabilities } from '../types/creative';

export interface CapabilityParseResult {
  valid: ImageModelCapabilities[];
  /** Human-readable reasons for each rejected entry (never silently defaulted). */
  errors: string[];
}

const NUMERIC_KEYS = ['min_steps', 'max_steps', 'default_steps', 'min_cfg', 'max_cfg', 'default_cfg'] as const;

/**
 * Validates the backend capability contract. An entry missing a numeric field (e.g. the old
 * backend shape without `default_cfg`) is rejected with an explicit error instead of reaching the
 * UI as `undefined` (which crashed `cfgScale.toFixed`).
 */
export function parseImageCapabilities(raw: unknown): CapabilityParseResult {
  const valid: ImageModelCapabilities[] = [];
  const errors: string[] = [];
  if (!Array.isArray(raw)) {
    return { valid, errors: ['Resposta de capacidades de modelos inválida (lista esperada).'] };
  }
  raw.forEach((entry, idx) => {
    const e = entry as Record<string, unknown>;
    const id = typeof e?.id === 'string' ? e.id : `#${idx}`;
    const problems: string[] = [];
    if (typeof e?.id !== 'string' || !e.id) problems.push('id');
    if (typeof e?.display_name !== 'string') problems.push('display_name');
    for (const k of NUMERIC_KEYS) {
      if (typeof e?.[k] !== 'number' || !Number.isFinite(e[k] as number)) problems.push(k);
    }
    if (!Array.isArray(e?.supported_aspect_ratios)) problems.push('supported_aspect_ratios');
    if (problems.length === 0) {
      const c = e as unknown as ImageModelCapabilities;
      if (!(c.min_cfg <= c.default_cfg && c.default_cfg <= c.max_cfg)) problems.push('default_cfg fora de [min_cfg, max_cfg]');
      if (!(c.min_steps <= c.default_steps && c.default_steps <= c.max_steps)) problems.push('default_steps fora de [min_steps, max_steps]');
    }
    if (problems.length) {
      errors.push(`Modelo ${id}: campos ausentes ou inválidos (${problems.join(', ')}).`);
    } else {
      valid.push({ supports_dimensions: false, supports_negative_prompt: false, provider: '', ...(e as object) } as ImageModelCapabilities);
    }
  });
  return { valid, errors };
}
