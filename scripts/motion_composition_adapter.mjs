import { createHash } from 'node:crypto';
import { readFile, realpath, stat } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { motionFrameContractSource } from './motion_frame_contract.mjs';

const LAYER_TYPES = new Set(['text', 'shape', 'badge', 'circle', 'gradient', 'image', 'screenshot', 'svg', 'chart', 'icon', 'component']);
const IMAGE_EXTENSIONS = new Map([
  ['.png', 'image/png'], ['.jpg', 'image/jpeg'], ['.jpeg', 'image/jpeg'],
  ['.webp', 'image/webp'], ['.avif', 'image/avif'], ['.svg', 'image/svg+xml'],
]);
const EASING_MAP = {
  linear: 'linear', ease_in: 'inOutCubic', ease_out: 'outCubic', ease_in_out: 'inOutCubic',
  spring: 'spring', bounce: 'outBack',
};

// Motion Studio direction features realised by this adapter (M16). Anything else is rejected with a
// structured error: the Rust side records unsupported plan instructions as fidelity notes instead.
export const TRACK_PROPERTIES = new Set(['x', 'y', 'scale', 'rotation', 'opacity']);
export const EXIT_EFFECTS = new Set(['fade_out', 'slide_up_out', 'slide_down_out', 'slide_left_out', 'slide_right_out', 'zoom_out']);
export const TEXT_ANIMATION_MODES = new Set(['words', 'chars', 'lines']);
export const TEXT_ANIMATION_EFFECTS = new Set(['rise', 'fade', 'pop', 'type']);
export const SCENE_TRANSITIONS = new Set(['fade', 'slide_left', 'slide_right', 'slide_up', 'slide_down', 'zoom', 'wipe_left', 'wipe_right', 'wipe_up', 'wipe_down']);
export const CAMERA_MOVES = new Set(['push_in', 'pull_out', 'pan_left', 'pan_right', 'tilt_up', 'tilt_down', 'drift', 'ken_burns']);
const CORE_EASINGS = new Set(['linear', 'inQuad', 'outQuad', 'inOutQuad', 'outCubic', 'inOutCubic', 'outQuart', 'outExpo', 'inOutSine', 'outBack', 'spring']);
const toCoreEasing = (value, field) => {
  const e = String(value ?? 'ease_out');
  if (CORE_EASINGS.has(e)) return e;
  if (Object.hasOwn(EASING_MAP, e)) return EASING_MAP[e];
  fail('UNSUPPORTED_EASING', `A curva "${e}" (${field}) não tem equivalente nas curvas do MOTION Core.`);
};

function normalizeTracks(layer, layerId) {
  if (layer.tracks === undefined || layer.tracks === null) return [];
  if (!Array.isArray(layer.tracks) || layer.tracks.length > 8) fail('INVALID_COMPOSITION', `tracks de ${layerId} precisa ser uma lista com até 8 trilhas.`);
  return layer.tracks.map((track, i) => {
    const property = String(track?.property ?? '');
    if (!TRACK_PROPERTIES.has(property)) fail('UNSUPPORTED_TRACK', `A propriedade animada "${property}" (${layerId}) não é suportada; use ${[...TRACK_PROPERTIES].join(', ')}.`, { layerId });
    if (!Array.isArray(track.keyframes) || track.keyframes.length < 2 || track.keyframes.length > 16) fail('INVALID_COMPOSITION', `A trilha ${property} de ${layerId} precisa de 2 a 16 keyframes.`);
    const keyframes = track.keyframes.map((kf, k) => ({
      time: finite(kf?.time, NaN, `${layerId}.tracks[${i}].keyframes[${k}].time`, { min: 0, max: 1 }),
      value: finite(kf?.value, NaN, `${layerId}.tracks[${i}].keyframes[${k}].value`, { min: -100000, max: 100000 }),
    })).sort((a, b) => a.time - b.time);
    return { property, keyframes, easing: toCoreEasing(track.easing, `${layerId}.tracks.${property}`) };
  });
}

function normalizeExit(layer, layerId, layerDuration) {
  if (!layer.exit) return null;
  const effect = String(layer.exit.effect ?? '');
  if (!EXIT_EFFECTS.has(effect)) fail('UNSUPPORTED_ANIMATION', `A saída "${effect}" (${layerId}) não é suportada.`, { layerId, effect });
  return { effect, duration_sec: finite(layer.exit.duration_sec, 0.4, `${layerId}.exit.duration_sec`, { min: 0.01, max: layerDuration }), easing: toCoreEasing(layer.exit.easing ?? 'ease_in_out', `${layerId}.exit`) };
}

function normalizeTextAnimation(layer, layerId, type) {
  if (!layer.text_animation) return null;
  if (type !== 'text') fail('INVALID_COMPOSITION', `text_animation só se aplica a layers de texto (${layerId}).`);
  const mode = String(layer.text_animation.mode ?? 'words');
  const effect = String(layer.text_animation.effect ?? 'rise');
  if (!TEXT_ANIMATION_MODES.has(mode)) fail('UNSUPPORTED_TEXT_ANIMATION', `Modo de tipografia animada "${mode}" (${layerId}) não suportado.`, { layerId });
  if (!TEXT_ANIMATION_EFFECTS.has(effect)) fail('UNSUPPORTED_TEXT_ANIMATION', `Efeito de tipografia animada "${effect}" (${layerId}) não suportado.`, { layerId });
  return {
    mode, effect,
    stagger_sec: finite(layer.text_animation.stagger_sec, mode === 'chars' ? 0.03 : 0.08, `${layerId}.text_animation.stagger_sec`, { min: 0, max: 2 }),
    duration_sec: finite(layer.text_animation.duration_sec, 0.5, `${layerId}.text_animation.duration_sec`, { min: 0.01, max: 5 }),
    easing: toCoreEasing(layer.text_animation.easing ?? 'ease_out', `${layerId}.text_animation`),
  };
}

function normalizeTransition(value, field, sceneDuration) {
  if (!value) return null;
  const kind = String(value.kind ?? value.type ?? '');
  if (!SCENE_TRANSITIONS.has(kind)) fail('UNSUPPORTED_TRANSITION', `A transição "${kind}" (${field}) não é suportada.`);
  return { kind, duration_sec: finite(value.duration_sec, 0.5, `${field}.duration_sec`, { min: 0.01, max: sceneDuration / 2 }), easing: toCoreEasing(value.easing ?? 'ease_in_out', field) };
}

function normalizeCamera(value, field) {
  if (!value) return null;
  const kind = String(value.kind ?? '');
  if (!CAMERA_MOVES.has(kind)) fail('UNSUPPORTED_CAMERA', `O movimento de câmera "${kind}" (${field}) não é suportado.`);
  return { kind, intensity: finite(value.intensity, 1, `${field}.intensity`, { min: 0, max: 3 }), easing: toCoreEasing(value.easing ?? 'inOutSine', field) };
}

// ---------------------------------------------------------------------------------------------
// Inline SVG contract (M17). An `svg` layer is exactly one of:
//   1. `asset_id` of an approved SVG/image file (resolved like images);
//   2. `component_data.svg_generator` = { kind, ...params } → deterministic markup built here;
//   3. `content` = a complete SVG document (`<svg …>…</svg>`, optional BOM/XML declaration).
// Anything else is rejected with a precise code before reaching the Core, and the Core's strict
// validator (assertSafeSvg) still runs on every inline SVG, generated ones included.
// The only normalization is trimming surrounding whitespace / a UTF-8 BOM (unambiguous).
// ---------------------------------------------------------------------------------------------
export const MAX_INLINE_SVG_BYTES = 512 * 1024;
export const SVG_GENERATORS = new Set(['perspective_grid', 'line_grid', 'dot_grid', 'particle_field', 'orbit_rings']);

/** Shape of `content` before any parsing: why it is (not) an SVG document. */
export function classifySvgContent(raw) {
  if (typeof raw !== 'string') return { code: 'SVG_MISSING', reason: 'o conteúdo SVG não é texto' };
  const text = raw.replace(/^﻿/, '').trim();
  if (!text) return { code: 'SVG_MISSING', reason: 'a camada SVG não tem conteúdo, asset aprovado nem gerador' };
  if (Buffer.byteLength(text, 'utf8') > MAX_INLINE_SVG_BYTES) return { code: 'SVG_TOO_LARGE', reason: `o SVG inline excede ${MAX_INLINE_SVG_BYTES / 1024} KiB` };
  if (/^`{3}|^~{3}/.test(text) || /`{3}\s*svg/i.test(text)) return { code: 'SVG_MARKDOWN', reason: 'o conteúdo é um bloco Markdown (```), não um documento SVG' };
  if (/^data:/i.test(text)) return { code: 'SVG_DATA_URI', reason: 'data URI não é aceita como SVG inline; importe o arquivo como asset aprovado' };
  if (/^&lt;|^&#0*60;|^&#x0*3c;/i.test(text)) return { code: 'SVG_ESCAPED', reason: 'o SVG está escapado como entidades HTML/XML (&lt;svg…)' };
  if (/^"?\s*\\?"?</.test(text) && /^"/.test(text)) return { code: 'SVG_ESCAPED', reason: 'o SVG chegou serializado como string JSON' };
  const prolog = /^(?:<\?xml[^>]*\?>\s*)?(?:<!--[\s\S]*?-->\s*)*/;
  const body = text.replace(prolog, '');
  if (!/^<svg[\s>]/i.test(body)) {
    if (!text.includes('<')) return { code: 'SVG_NOT_MARKUP', reason: `o conteúdo é texto (provavelmente uma descrição), não SVG: começa com "${text.slice(0, 24).replace(/[^\p{L}\p{N} .,:;-]/gu, '?')}…"` };
    return { code: 'SVG_TEXT_BEFORE_ROOT', reason: 'há conteúdo antes da tag raiz <svg>' };
  }
  if (!/<\/svg>\s*$/i.test(body)) return { code: 'SVG_TRUNCATED', reason: 'o documento SVG não termina em </svg> (truncado)' };
  return { code: null, text };
}

const num = (v, def, min, max, field) => {
  const n = v === undefined || v === null ? def : Number(v);
  const layerId = String(field).split('.svg_generator.')[0];
  if (!Number.isFinite(n) || n < min || n > max) fail('SVG_GENERATOR_INVALID', `${field} precisa ser um número entre ${min} e ${max}.`, { layerId });
  return n;
};

/** Deterministic, validated markup for decorative SVG elements (no free text from an AI). */
export function generateSvg(spec, layer) {
  const kind = String(spec?.kind ?? '');
  if (!SVG_GENERATORS.has(kind)) fail('SVG_GENERATOR_INVALID', `Gerador SVG "${kind || '(vazio)'}" do layer ${layer.id} não existe; use ${[...SVG_GENERATORS].join(', ')}.`, { layerId: layer.id });
  const f = (k) => `${layer.id}.svg_generator.${k}`;
  let color;
  try { color = safeColor(spec.color ?? layer.color, '#15F5BA', f('color')); }
  catch (error) { fail('SVG_GENERATOR_INVALID', error.message, { layerId: layer.id }); }
  const vw = 1000;
  const vh = Math.max(1, Math.round(1000 * (layer.height / Math.max(1e-9, layer.width))));
  const sw = num(spec.stroke_width, 2, 0.1, 40, f('stroke_width'));
  const r3 = (n) => Math.round(n * 1000) / 1000;
  let inner = '';
  if (kind === 'perspective_grid') {
    const lines = Math.round(num(spec.lines, 16, 2, 64, f('lines')));
    const rows = Math.round(num(spec.rows, 10, 2, 64, f('rows')));
    const horizon = num(spec.horizon, 0, 0, 0.9, f('horizon')) * vh;
    const vx = vw / 2;
    for (let i = 0; i <= lines; i++) {
      const x = (i / lines) * vw * 2 - vw / 2;
      inner += `<line x1="${r3(vx)}" y1="${r3(horizon)}" x2="${r3(x)}" y2="${vh}"/>`;
    }
    for (let j = 1; j <= rows; j++) {
      const t = (j / rows) ** 2; // denser toward the horizon, like a receding floor
      const y = horizon + (vh - horizon) * t;
      inner += `<line x1="0" y1="${r3(y)}" x2="${vw}" y2="${r3(y)}" stroke-opacity="${r3(0.25 + 0.75 * t)}"/>`;
    }
  } else if (kind === 'line_grid') {
    const cols = Math.round(num(spec.cols, 12, 1, 128, f('cols')));
    const rows = Math.round(num(spec.rows, 8, 1, 128, f('rows')));
    for (let i = 0; i <= cols; i++) inner += `<line x1="${r3((i / cols) * vw)}" y1="0" x2="${r3((i / cols) * vw)}" y2="${vh}"/>`;
    for (let j = 0; j <= rows; j++) inner += `<line x1="0" y1="${r3((j / rows) * vh)}" x2="${vw}" y2="${r3((j / rows) * vh)}"/>`;
  } else if (kind === 'orbit_rings') {
    const rings = Math.round(num(spec.rings, 2, 1, 8, f('rings')));
    const tilt = num(spec.tilt, 18, -89, 89, f('tilt'));
    const cx = vw / 2, cy = vh / 2;
    for (let i = 0; i < rings; i++) {
      const k = (i + 1) / rings;
      const rot = tilt * (i % 2 === 0 ? 1 : -1);
      inner += `<ellipse cx="${cx}" cy="${r3(cy)}" rx="${r3(vw * 0.48 * k)}" ry="${r3(vh * 0.22 * k)}" transform="rotate(${r3(rot)} ${cx} ${r3(cy)})"/>`;
    }
  } else if (kind === 'particle_field') {
    const count = Math.round(num(spec.count, 60, 1, 400, f('count')));
    const seed = Math.round(num(spec.seed, 7, 0, 2 ** 31 - 1, f('seed')));
    const maxR = num(spec.radius, 4, 0.2, 50, f('radius'));
    // mulberry32: deterministic for a given seed (same picture in preview and export).
    let a = seed >>> 0;
    const rnd = () => { a = (a + 0x6d2b79f5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
    for (let i = 0; i < count; i++) {
      inner += `<circle cx="${r3(rnd() * vw)}" cy="${r3(rnd() * vh)}" r="${r3(maxR * (0.3 + 0.7 * rnd()))}" fill-opacity="${r3(0.35 + 0.65 * rnd())}"/>`;
    }
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${vw} ${vh}"><g fill="${escAttr(color)}">${inner}</g></svg>`;
  } else {
    const cols = Math.round(num(spec.cols, 16, 1, 128, f('cols')));
    const rows = Math.round(num(spec.rows, 10, 1, 128, f('rows')));
    const radius = num(spec.radius, 3, 0.2, 50, f('radius'));
    for (let i = 0; i < cols; i++) for (let j = 0; j < rows; j++) {
      inner += `<circle cx="${r3(((i + 0.5) / cols) * vw)}" cy="${r3(((j + 0.5) / rows) * vh)}" r="${radius}"/>`;
    }
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${vw} ${vh}"><g fill="${escAttr(color)}">${inner}</g></svg>`;
  }
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${vw} ${vh}"><g stroke="${escAttr(color)}" stroke-width="${sw}" fill="none" stroke-linecap="round">${inner}</g></svg>`;
}

/** Returns sanitized inline SVG markup for a layer, or throws a structured, layer-specific error. */
export function resolveInlineSvg(layer, core) {
  const spec = layer.component_data?.svg_generator;
  let markup;
  if (spec) {
    markup = generateSvg(spec, layer);
  } else {
    const shape = classifySvgContent(layer.content);
    if (shape.code) fail(shape.code, `SVG inválido no layer ${layer.id}: ${shape.reason}.`, { layerId: layer.id });
    markup = shape.text;
  }
  const result = core.validateSvg(markup, { strict: true });
  if (!result.ok) {
    const unsafe = result.findings.find((x) => x.severity === 'unsafe');
    const error = result.findings.find((x) => x.severity === 'error');
    if (unsafe) fail('UNSAFE_SVG', `O MOTION Core rejeitou o SVG do layer ${layer.id} por segurança: ${unsafe.message}`, { layerId: layer.id });
    fail('SVG_MALFORMED', `O MOTION Core não conseguiu ler o SVG do layer ${layer.id}: ${error?.message ?? 'SVG inválido'}`, { layerId: layer.id });
  }
  return result.svg;
}

// Presentation attributes of a root <svg> that its children inherit (Lucide icons put
// fill="none" stroke="<color>" on the root). Dropping them made icons render black-filled.
const INHERITED_SVG_ATTRS = ['fill', 'stroke', 'stroke-width', 'stroke-linecap', 'stroke-linejoin', 'stroke-miterlimit', 'stroke-dasharray', 'stroke-opacity', 'fill-opacity', 'fill-rule', 'color', 'opacity'];
export function rootPresentationAttrs(svg) {
  const root = svg.match(/<svg\b([^>]*)>/i)?.[1] ?? '';
  return INHERITED_SVG_ATTRS
    .map((name) => {
      const m = root.match(new RegExp(`\\s${name}\\s*=\\s*("([^"]*)"|'([^']*)')`, 'i'));
      return m ? ` ${name}="${escAttr(m[2] ?? m[3])}"` : '';
    })
    .join('');
}

// Shape semantics (M18): geometry, text and accessible label are separate. A shape never shows its
// geometry name as text. `component_data.shape` declares the geometry; legacy projects that put
// the geometry word in `content` are read as geometry, not as a label.
export const SHAPE_KINDS = new Set(['rectangle', 'rounded_rectangle', 'circle', 'ellipse', 'ring', 'pill', 'line']);
const SHAPE_WORDS = new Map([
  ['rect', 'rectangle'], ['rectangle', 'rectangle'], ['retangulo', 'rectangle'], ['retângulo', 'rectangle'], ['square', 'rectangle'], ['quadrado', 'rectangle'],
  ['rounded rectangle', 'rounded_rectangle'], ['rounded_rectangle', 'rounded_rectangle'], ['rounded rect', 'rounded_rectangle'], ['card', 'rounded_rectangle'],
  ['circle', 'circle'], ['círculo', 'circle'], ['circulo', 'circle'], ['dot', 'circle'], ['orb', 'circle'],
  ['ellipse', 'ellipse'], ['elipse', 'ellipse'], ['oval', 'ellipse'],
  ['ring', 'ring'], ['anel', 'ring'], ['donut', 'ring'],
  ['pill', 'pill'], ['capsule', 'pill'], ['cápsula', 'pill'], ['line', 'line'], ['linha', 'line'],
]);
export function geometryWord(content) {
  return SHAPE_WORDS.get(String(content ?? '').trim().toLowerCase().replace(/\s+/g, ' ')) ?? null;
}
export function resolveShape(layer) {
  const declared = layer.component_data?.shape;
  if (declared !== undefined) {
    const kind = String(declared).toLowerCase();
    if (!SHAPE_KINDS.has(kind)) fail('UNSUPPORTED_SHAPE', `A forma "${declared}" do layer ${layer.id} não é suportada; use ${[...SHAPE_KINDS].join(', ')}.`, { layerId: layer.id });
    return { kind, label: layer.component_data?.label ?? (layer.layer_type === 'badge' ? layer.content : '') };
  }
  const fromContent = geometryWord(layer.content);
  const kind = layer.layer_type === 'circle' ? 'circle' : fromContent ?? 'rounded_rectangle';
  // Only badges (or an explicit component_data.label) carry visible text inside a shape.
  const label = layer.component_data?.label ?? (layer.layer_type === 'badge' && !fromContent ? layer.content : '');
  return { kind, label, ignoredContent: !fromContent && layer.layer_type !== 'badge' && layer.content ? layer.content : null };
}

export class MotionCompositionAdapterError extends Error {
  constructor(code, message, details) {
    super(message);
    this.name = 'MotionCompositionAdapterError';
    this.code = code;
    this.details = details;
  }
}

const fail = (code, message, details) => { throw new MotionCompositionAdapterError(code, message, details); };
const escText = (value) => String(value ?? '').replace(/[&<>]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' }[c]));
const escAttr = (value) => escText(value).replace(/["']/g, (c) => c === '"' ? '&quot;' : '&#39;');
const finite = (value, fallback, field, { min = -1000000, max = 1000000 } = {}) => {
  const n = value === undefined || value === null ? fallback : Number(value);
  if (!Number.isFinite(n) || n < min || n > max) fail('INVALID_COMPOSITION', `${field} precisa ser um número entre ${min} e ${max}.`);
  return n;
};
const safeColor = (value, fallback = '#F3F4F6', field = 'cor') => {
  const color = value || fallback;
  if (typeof color !== 'string' || !(/^(#[\da-f]{3}|#[\da-f]{6}|#[\da-f]{8}|transparent|white|black|currentColor)$/i.test(color))) {
    fail('INVALID_COMPOSITION', `${field} não é uma cor segura: ${String(value)}.`);
  }
  return color;
};
const safeId = (value, fallback) => {
  const id = String(value ?? fallback);
  if (!/^[A-Za-z0-9][A-Za-z0-9_.:-]{0,127}$/.test(id)) fail('INVALID_COMPOSITION', `ID inválido no Scene Graph: ${id}.`);
  return id;
};
const xmlTag = (name, attrs, body = '') => `<${name}${Object.entries(attrs).filter(([, value]) => value !== undefined && value !== null).map(([key, value]) => ` ${key}="${escAttr(value)}"`).join('')}>${body}</${name}>`;

export async function loadCore(coreRoot) {
  if (!coreRoot) fail('MOTION_CORE_REQUIRED', 'Informe o diretório gerenciado do @technomanceer/motion-core 1.1.1.');
  const entry = path.resolve(coreRoot, 'node_modules/@technomanceer/motion-core/index.js');
  let packageJson;
  try {
    packageJson = JSON.parse(await readFile(path.resolve(coreRoot, 'node_modules/@technomanceer/motion-core/package.json'), 'utf8'));
  } catch (error) {
    fail('MOTION_CORE_REQUIRED', `Não foi possível abrir o MOTION Core gerenciado: ${error.message}`);
  }
  if (packageJson.name !== '@technomanceer/motion-core' || packageJson.version !== '1.1.1') {
    fail('MOTION_CORE_VERSION', `O adaptador requer @technomanceer/motion-core@1.1.1; encontrou ${packageJson.name}@${packageJson.version}.`);
  }
  try { return await import(pathToFileURL(entry).href); }
  catch (error) { fail('MOTION_CORE_REQUIRED', `Falha ao carregar o contrato público do MOTION Core: ${error.message}`); }
}

function normalizeComposition(input) {
  if (!input || typeof input !== 'object' || !Array.isArray(input.scenes) || input.scenes.length === 0) {
    fail('INVALID_COMPOSITION', 'A composição precisa conter ao menos uma cena editável.');
  }
  const width = finite(input.width, 1080, 'largura', { min: 1, max: 7680 });
  const height = finite(input.height, 1920, 'altura', { min: 1, max: 7680 });
  const fps = finite(input.fps, 30, 'fps', { min: 1, max: 120 });
  const duration = finite(input.duration_sec, 8, 'duração', { min: 0.1, max: 300 });
  if (![width, height, fps].every(Number.isInteger)) fail('INVALID_COMPOSITION', 'Largura, altura e fps precisam ser inteiros.');
  const compositionId = safeId(input.id, 'composition');
  const scenes = input.scenes.map((scene, sceneIndex) => {
    const id = safeId(scene?.id, `scene-${sceneIndex + 1}`);
    const start = finite(scene.start_time, 0, `${id}.start_time`, { min: 0, max: duration });
    const sceneDuration = finite(scene.duration_sec, duration - start, `${id}.duration_sec`, { min: 0.001, max: duration });
    if (start + sceneDuration > duration + 1e-6) fail('INVALID_COMPOSITION', `A cena ${id} ultrapassa a duração da composição.`);
    if (!Array.isArray(scene.layers)) fail('INVALID_COMPOSITION', `A cena ${id} precisa conter uma lista de layers.`);
    const layers = [...scene.layers].map((layer, layerIndex) => {
      const layerId = safeId(layer?.id, `${id}-layer-${layerIndex + 1}`);
      const type = String(layer?.layer_type ?? '').toLowerCase();
      if (!LAYER_TYPES.has(type)) fail('UNSUPPORTED_LAYER', `O adaptador MOTION não suporta o layer type "${type || '(vazio)'}" em ${layerId}.`, { layerId, type });
      const startTime = finite(layer.start_time, 0, `${layerId}.start_time`, { min: 0, max: sceneDuration });
      const layerDuration = finite(layer.duration_sec, sceneDuration - startTime, `${layerId}.duration_sec`, { min: 0.001, max: sceneDuration });
      if (startTime + layerDuration > sceneDuration + 1e-6) fail('INVALID_COMPOSITION', `O layer ${layerId} ultrapassa a duração da cena.`);
      const result = {
        ...layer,
        id: layerId,
        layer_type: type,
        name: String(layer.name ?? layerId),
        content: String(layer.content ?? ''),
        start_time: startTime,
        duration_sec: layerDuration,
        x: finite(layer.x, 0, `${layerId}.x`, { min: -10, max: 10 }) * width,
        y: finite(layer.y, 0, `${layerId}.y`, { min: -10, max: 10 }) * height,
        width: finite(layer.width, 1, `${layerId}.width`, { min: 0.0001, max: 10 }) * width,
        height: finite(layer.height, 1, `${layerId}.height`, { min: 0.0001, max: 10 }) * height,
        opacity: finite(layer.opacity, 1, `${layerId}.opacity`, { min: 0, max: 1 }),
        scale: finite(layer.scale, 1, `${layerId}.scale`, { min: 0.0001, max: 100 }),
        rotation: finite(layer.rotation, 0, `${layerId}.rotation`, { min: -36000, max: 36000 }),
        z_index: finite(layer.z_index, 0, `${layerId}.z_index`, { min: -100000, max: 100000 }),
        tracks: normalizeTracks(layer, layerId),
        exit: normalizeExit(layer, layerId, layerDuration),
        text_animation: normalizeTextAnimation(layer, layerId, type),
      };
      if (layer.animation) {
        const effect = String(layer.animation.effect ?? '');
        if (!['fade_in', 'slide_up', 'slide_down', 'slide_left', 'slide_right', 'zoom_in', 'scale_in', 'bounce', 'spring', 'glow', 'wipe', 'pulse', 'typewriter'].includes(effect)) {
          fail('UNSUPPORTED_ANIMATION', `O efeito de animação "${effect}" não tem mapeamento MOTION compatível.`, { layerId, effect });
        }
        if (!Object.hasOwn(EASING_MAP, layer.animation.easing ?? 'linear')) {
          fail('UNSUPPORTED_EASING', `A curva "${layer.animation.easing}" não tem mapeamento MOTION compatível.`, { layerId });
        }
        result.animation = {
          ...layer.animation,
          effect,
          easing: EASING_MAP[layer.animation.easing ?? 'linear'],
          duration_sec: finite(layer.animation.duration_sec, 0.6, `${layerId}.animation.duration_sec`, { min: 0.001, max: layerDuration }),
          delay_sec: finite(layer.animation.delay_sec, 0, `${layerId}.animation.delay_sec`, { min: 0, max: layerDuration }),
        };
      }
      return result;
    }).sort((a, b) => a.z_index - b.z_index);
    return {
      id, title: String(scene.title ?? id), start_time: start, duration_sec: sceneDuration, layers,
      transition_in: normalizeTransition(scene.transition_in, `${id}.transition_in`, sceneDuration),
      transition_out: normalizeTransition(scene.transition_out, `${id}.transition_out`, sceneDuration),
      camera: normalizeCamera(scene.camera, `${id}.camera`),
    };
  });
  return {
    id: compositionId,
    title: String(input.title ?? compositionId),
    width, height, fps, duration,
    backgroundColor: safeColor(input.background_color, '#0B0F10', 'background_color'),
    scenes,
  };
}

export async function resolveApprovedAsset(layer, options, core, manifest) {
  const id = String(layer.asset_id ?? '');
  const asset = (options.assets ?? []).find((candidate) =>
    (id && String(candidate.id) === id) || (!id && candidate.file_path && layer.content && path.resolve(String(candidate.file_path)) === path.resolve(layer.content)));
  if (!asset || !(options.assetRoot || options.assetRoots?.length)) fail('ASSET_NOT_MAPPED', `O asset ${id || '(sem asset_id)'} do layer ${layer.id} não está mapeado para um arquivo aprovado do projeto.`);
  if (typeof asset.file_path !== 'string' || /^(?:https?:|data:|file:)/i.test(asset.file_path)) fail('UNSAFE_ASSET_PATH', `URL externa ou data URL não é permitida como caminho de asset: ${asset.file_path}.`);
  const roots = [...new Set([...(options.assetRoots ?? []), ...(options.assetRoot ? [options.assetRoot] : [])])];
  const canonicalRoots = (await Promise.all(roots.map((root) => realpath(root).catch(() => null)))).filter(Boolean);
  const sourcePath = path.resolve(asset.file_path);
  const resolvedPath = await realpath(sourcePath).catch(() => null);
  if (!resolvedPath || !canonicalRoots.some((root) => resolvedPath === root || resolvedPath.startsWith(`${root}${path.sep}`))) {
    fail('UNSAFE_ASSET_PATH', `O asset do layer ${layer.id} precisa ser um arquivo real dentro da raiz de assets do projeto.`);
  }
  if (sourcePath !== resolvedPath) fail('UNSAFE_ASSET_PATH', `O asset ${id} usa symlink; o adaptador permite somente arquivos regulares do projeto.`);
  const metadata = await stat(resolvedPath);
  if (!metadata.isFile() || metadata.size <= 0 || metadata.size > 100 * 1024 * 1024) fail('UNSAFE_ASSET_PATH', `O asset ${id} está vazio ou excede o limite de 100 MB.`);
  const extension = path.extname(resolvedPath).toLowerCase();
  const mime = IMAGE_EXTENSIONS.get(extension);
  if (!mime) fail('UNSUPPORTED_ASSET', `Formato de asset não suportado em ${id}: ${extension || '(sem extensão)'}.`);
  let bytes = await readFile(resolvedPath);
  if (mime === 'image/svg+xml') {
    let sanitized;
    try { sanitized = core.assertSafeSvg(bytes.toString('utf8'), { strict: true }); }
    catch (error) { fail('UNSAFE_SVG', `O MOTION Core rejeitou o SVG ${id}: ${error.message}`); }
    bytes = Buffer.from(sanitized, 'utf8');
  }
  const sha256 = createHash('sha256').update(bytes).digest('hex');
  manifest.assets.push({ id, name: String(asset.name ?? path.basename(resolvedPath)), mime_type: mime, bytes: bytes.length, sha256 });
  return `data:${mime};base64,${bytes.toString('base64')}`;
}

// Ids from the pre-MOTION-Core canvas renderer. They are not in the Core catalog, but old projects
// may still carry them on layers that have a native rendering (text, shape, image, chart...).
const LEGACY_COMPONENT_IDS = new Set([
  'animatedgrid', 'animatedarray', 'animatedchart', 'progresscounter', 'animatedbar', 'diagramnode',
  'animatedconnector', 'featurecard', 'screenshotshowcase', 'logoreveal', 'shapereveal', 'comparisonchart',
]);
const NATIVE_LAYER_TYPES = new Set(['text', 'shape', 'badge', 'circle', 'gradient', 'image', 'screenshot', 'svg', 'chart', 'icon']);

// Decides whether a layer goes through the MOTION Core component path.
// - Core catalog id: yes. layer_type "component" or typewriter: yes (validated, errors are structured).
// - Legacy id on a natively renderable layer: no; render natively and record a diagnostic.
// - Any other component_type (unknown id): yes, so componentConfigFor raises UNSUPPORTED_COMPONENT.
function usesCoreComponent(layer, core, manifest) {
  if (layer.layer_type === 'component' || layer.animation?.effect === 'typewriter') return true;
  const id = String(layer.component_type ?? '');
  if (!id) return false;
  if (core.listMotionComponents().some((descriptor) => descriptor.id === id)) return true;
  if (LEGACY_COMPONENT_IDS.has(id.toLowerCase()) && NATIVE_LAYER_TYPES.has(layer.layer_type)) {
    manifest.diagnostics.push({
      layer_id: layer.id,
      code: 'LEGACY_COMPONENT_RENDERED_NATIVELY',
      message: `component_type legado "${id}" não existe no MOTION Core 1.1.1; o layer ${layer.id} foi renderizado como ${layer.layer_type}.`,
    });
    return false;
  }
  return true;
}

function componentConfigFor(layer, composition, core) {
  let component = String(layer.component_type ?? '');
  let componentData = layer.component_data;
  if (layer.animation?.effect === 'typewriter' && layer.layer_type === 'text') {
    component = 'kinetic-text-reveal';
    componentData = { ...(componentData ?? {}), text: layer.content, revealBy: 'word' };
  }
  if (!core.listMotionComponents().some((descriptor) => descriptor.id === component)) {
    fail('UNSUPPORTED_COMPONENT', `O componente "${component || '(vazio)'}" não existe no catálogo público do MOTION Core 1.1.1.`, { layerId: layer.id, component });
  }
  const base = componentData && typeof componentData === 'object' && !Array.isArray(componentData) ? componentData : {};
  return {
    ...base,
    component,
    instanceId: `layer-${layer.id}`.replace(/[^A-Za-z0-9_-]/g, '-').slice(0, 64),
    duration: layer.duration_sec,
    fps: composition.fps,
    aspectRatio: `${composition.width}:${composition.height}`,
    transparent: true,
    theme: {
      primary: safeColor(layer.color, '#15F5BA'),
      accent: safeColor(layer.color, '#15F5BA'),
      background: 'transparent',
      surface: safeColor(layer.background_color, '#141A1C'),
      text: safeColor(layer.color, '#F3F4F6'),
      muted: '#94A3B8',
    },
  };
}

function buildText(layer) {
  const size = finite(layer.font_size, 48, `${layer.id}.font_size`, { min: 1, max: 1000 });
  const weight = String(layer.font_weight ?? '700');
  if (!/^(?:[1-9]00|normal|bold)$/.test(weight)) fail('INVALID_COMPOSITION', `Peso da fonte inválido no layer ${layer.id}.`);
  const alignment = ({ left: 'start', center: 'middle', right: 'end' })[layer.text_align ?? 'left'];
  if (!alignment) fail('INVALID_COMPOSITION', `Alinhamento do texto inválido no layer ${layer.id}.`);
  const x = layer.x + (alignment === 'start' ? 0 : alignment === 'middle' ? layer.width / 2 : layer.width);
  const color = safeColor(layer.color, '#F3F4F6', `${layer.id}.color`);
  // The page runtime lays this text out (wrap + fit + vertical centring) before the first frame;
  // the raw content stays in data-text so layout never depends on a previous pass.
  return xmlTag('text', {
    x, y: layer.y, fill: color, 'font-size': size, 'font-family': escAttr(String(layer.font_family ?? 'Geist, sans-serif')),
    'font-weight': weight, 'text-anchor': alignment, 'dominant-baseline': 'hanging',
    'data-motion-text-layer': layer.id, 'data-text': layer.content,
  }, escText(layer.content));
}

function buildGradient(layer, index) {
  const gradient = layer.gradient;
  if (!gradient || !Array.isArray(gradient.stops) || gradient.stops.length < 2 || gradient.stops.length > 8) {
    fail('INVALID_COMPOSITION', `O layer de gradiente ${layer.id} precisa conter de 2 a 8 paradas.`);
  }
  const gradientId = `gradient-${index}`;
  const type = gradient.type === 'radial' ? 'radialGradient' : 'linearGradient';
  const stops = gradient.stops.map((stop, stopIndex) => {
    const position = finite(stop.position, stopIndex / (gradient.stops.length - 1), `${layer.id}.gradient.stop`, { min: 0, max: 1 });
    return `<stop offset="${position * 100}%" stop-color="${escAttr(safeColor(stop.color, '#15F5BA'))}"/>`;
  }).join('');
  const angle = finite(gradient.angle, 0, `${layer.id}.gradient.angle`, { min: -360, max: 360 });
  const definition = type === 'radialGradient'
    ? `<radialGradient id="${gradientId}">${stops}</radialGradient>`
    : `<linearGradient id="${gradientId}" gradientTransform="rotate(${angle})">${stops}</linearGradient>`;
  return { definition, fill: `url(#${gradientId})` };
}

function buildChart(layer) {
  const values = layer.component_data?.items ?? layer.component_data?.values;
  if (!Array.isArray(values) || values.length < 1 || values.length > 24) fail('INVALID_CHART_DATA', `O chart ${layer.id} precisa conter de 1 a 24 valores em component_data.items ou values.`);
  const normalized = values.map((value, index) => {
    const item = typeof value === 'number' ? { value, label: String(index + 1) } : value;
    if (!item || typeof item !== 'object') fail('INVALID_CHART_DATA', `O valor ${index} do chart ${layer.id} está inválido.`);
    return { value: finite(item.value, NaN, `${layer.id}.value[${index}]`, { min: 0 }), label: String(item.label ?? index + 1) };
  });
  const max = Math.max(1, ...normalized.map((item) => item.value));
  const gap = 8;
  const barWidth = Math.max(1, (layer.width - gap * (normalized.length - 1)) / normalized.length);
  return normalized.map((item, index) => {
    const height = Math.max(2, (layer.height - 28) * item.value / max);
    const x = layer.x + index * (barWidth + gap);
    const y = layer.y + layer.height - height - 22;
    return `<g data-chart-value="${item.value}" data-chart-index="${index}"><rect x="${x}" y="${y}" width="${barWidth}" height="${height}" rx="5" fill="${escAttr(safeColor(layer.color, '#15F5BA'))}"/><text x="${x + barWidth / 2}" y="${layer.y + layer.height - 2}" text-anchor="middle" fill="#F3F4F6" font-size="14">${escText(item.label)}</text></g>`;
  }).join('');
}

async function buildLayerMarkup(layer, index, dataUrl, core, composition, manifest, componentFrames, defs, runtimeSpec) {
  const cx = layer.x + layer.width / 2;
  const cy = layer.y + layer.height / 2;
  const scale = layer.scale;
  const baseTransform = `translate(${cx} ${cy}) rotate(${layer.rotation}) scale(${scale}) translate(${-cx} ${-cy})`;
  let body = '';

  if (usesCoreComponent(layer, core, manifest)) {
    const config = componentConfigFor(layer, composition, core);
    // image-reveal loads its picture through an <image href>. The page CSP only allows data: URLs
    // and the Core caps `src` at 2048 characters, so the approved asset is injected after the Core
    // validated a short placeholder. Paths and external URLs are never loaded.
    let assetToken = null;
    if (config.component === 'image-reveal') {
      if (!dataUrl) fail('ASSET_NOT_MAPPED', `O componente image-reveal do layer ${layer.id} precisa de um asset aprovado (asset_id); caminhos e URLs externas não são carregados.`, { layerId: layer.id });
      assetToken = `asset:${String(layer.asset_id ?? layer.id).replace(/[^A-Za-z0-9_-]/g, '-').slice(0, 64)}`;
      config.src = assetToken;
    }
    let componentHtml;
    try {
      const validated = core.validateComponentConfig(config);
      componentHtml = core.generateComponentHtml(validated);
      if (assetToken) componentHtml = componentHtml.split(assetToken).join(dataUrl);
    } catch (error) {
      fail('INVALID_COMPONENT_CONFIG', `O MOTION Core rejeitou a configuração do layer ${layer.id}: ${error.message}`, { layerId: layer.id });
    }
    const frameIndex = componentFrames.push({ index, layerId: layer.id }) - 1;
    manifest.components.push({ layer_id: layer.id, component: config.component, package: '@technomanceer/motion-core', version: '1.1.1', instance_id: config.instanceId, config });
    const escapedHtml = escAttr(componentHtml);
    body = `<foreignObject x="${layer.x}" y="${layer.y}" width="${layer.width}" height="${layer.height}" data-motion-component="${escAttr(config.component)}"><iframe title="${escAttr(layer.name)}" data-motion-component-frame="${frameIndex}" sandbox="allow-scripts allow-same-origin" srcdoc="${escapedHtml}" style="border:0;width:100%;height:100%"></iframe></foreignObject>`;
  } else if (layer.layer_type === 'text') {
    body = buildText(layer);
    runtimeSpec.blocks.push({ layerId: layer.id, x: layer.x, y: layer.y, w: layer.width, h: layer.height });
  } else if (layer.layer_type === 'gradient') {
    const fill = buildGradient(layer, index);
    defs.push(fill.definition);
    const radius = finite(layer.border_radius, 0, `${layer.id}.border_radius`, { min: 0, max: 10000 });
    body = `<rect x="${layer.x}" y="${layer.y}" width="${layer.width}" height="${layer.height}" rx="${radius}" fill="${fill.fill}"/>`;
  } else if (layer.layer_type === 'shape' || layer.layer_type === 'badge' || layer.layer_type === 'circle') {
    const shape = resolveShape(layer);
    if (shape.ignoredContent) {
      manifest.diagnostics.push({ layer_id: layer.id, code: 'SHAPE_CONTENT_IGNORED', kind: 'shape', message: `O texto "${String(shape.ignoredContent).slice(0, 40)}" da forma ${layer.id} não é exibido: formas não mostram texto; use uma camada de texto ou component_data.label.` });
    }
    const shapeColor = safeColor(layer.background_color ?? layer.color, '#15F5BA', `${layer.id}.background_color`);
    const border = finite(layer.border_width, 0, `${layer.id}.border_width`, { min: 0, max: 1000 });
    const strokeColor = escAttr(safeColor(layer.border_color, shapeColor));
    const r = Math.min(layer.width, layer.height) / 2;
    let geometry;
    if (shape.kind === 'circle') geometry = `<circle cx="${cx}" cy="${cy}" r="${r}" fill="${shapeColor}" stroke="${strokeColor}" stroke-width="${border}"/>`;
    else if (shape.kind === 'ellipse') geometry = `<ellipse cx="${cx}" cy="${cy}" rx="${layer.width / 2}" ry="${layer.height / 2}" fill="${shapeColor}" stroke="${strokeColor}" stroke-width="${border}"/>`;
    else if (shape.kind === 'ring') {
      const w = border > 0 ? border : Math.max(2, r * 0.12);
      geometry = `<circle cx="${cx}" cy="${cy}" r="${Math.max(0, r - w / 2)}" fill="none" stroke="${escAttr(safeColor(layer.border_color ?? layer.background_color ?? layer.color, '#15F5BA'))}" stroke-width="${w}"/>`;
    } else if (shape.kind === 'line') {
      const w = border > 0 ? border : Math.max(2, layer.height);
      geometry = `<line x1="${layer.x}" y1="${cy}" x2="${layer.x + layer.width}" y2="${cy}" stroke="${shapeColor}" stroke-width="${w}" stroke-linecap="round"/>`;
    } else {
      const radius = shape.kind === 'rectangle' ? finite(layer.border_radius, 0, `${layer.id}.border_radius`, { min: 0, max: 10000 })
        : shape.kind === 'pill' ? Math.min(layer.width, layer.height) / 2
          : finite(layer.border_radius, 8, `${layer.id}.border_radius`, { min: 0, max: 10000 });
      geometry = `<rect x="${layer.x}" y="${layer.y}" width="${layer.width}" height="${layer.height}" rx="${radius}" fill="${shapeColor}" stroke="${strokeColor}" stroke-width="${border}"/>`;
    }
    const label = shape.label
      ? `<text x="${cx}" y="${cy}" text-anchor="middle" dominant-baseline="central" fill="${escAttr(safeColor(layer.component_data?.label_color ?? layer.border_color, '#0B0F10'))}" font-size="${Math.max(12, layer.height * 0.42)}" font-weight="700">${escText(shape.label)}</text>`
      : '';
    body = `<g data-shape-kind="${shape.kind}" role="img" aria-label="${escAttr(layer.component_data?.aria_label ?? layer.name)}">${geometry}${label}</g>`;
  } else if (layer.layer_type === 'image' || layer.layer_type === 'screenshot') {
    body = `<image x="${layer.x}" y="${layer.y}" width="${layer.width}" height="${layer.height}" href="${escAttr(dataUrl)}" preserveAspectRatio="xMidYMid slice" data-motion-image="${escAttr(layer.asset_id)}" data-motion-alt="${escAttr(layer.name)}"/>`;
  } else if (layer.layer_type === 'svg') {
    if (dataUrl) {
      body = `<image x="${layer.x}" y="${layer.y}" width="${layer.width}" height="${layer.height}" href="${escAttr(dataUrl)}" preserveAspectRatio="xMidYMid meet" data-motion-image="${escAttr(layer.asset_id ?? layer.id)}"/>`;
    } else {
      const safeSvg = resolveInlineSvg(layer, core);
      if (layer.component_data?.svg_generator) {
        manifest.realized.push({ scope: 'layer', id: layer.id, feature: `svg_generator:${layer.component_data.svg_generator.kind}` });
      }
      const viewBox = safeSvg.match(/<svg\b[^>]*\bviewBox=["']([^"']+)["']/i)?.[1];
      if (!viewBox) fail('INVALID_SVG', `O SVG inline do layer ${layer.id} precisa ter viewBox.`);
      const inner = safeSvg.replace(/^.*?<svg\b[^>]*>/is, '').replace(/<\/svg>\s*$/i, '');
      body = `<svg x="${layer.x}" y="${layer.y}" width="${layer.width}" height="${layer.height}" viewBox="${escAttr(viewBox)}" preserveAspectRatio="xMidYMid meet" data-inline-svg="${escAttr(layer.id)}"${rootPresentationAttrs(safeSvg)}>${inner}</svg>`;
    }
  } else if (layer.layer_type === 'chart') {
    body = buildChart(layer);
  } else if (layer.layer_type === 'icon') {
    const iconSpec = String(layer.component_data?.icon ?? layer.content ?? '');
    const [prefix, name] = iconSpec.split(':');
    if (prefix !== 'lucide' || !name) fail('INVALID_ICON', `Ícone ${iconSpec} inválido; use um ícone lucide:<nome> disponível no MOTION Core.`);
    const { packs } = await core.loadIconPacks({ cwd: process.cwd() });
    const pack = packs.find((candidate) => candidate.prefix === prefix);
    if (!pack) fail('INVALID_ICON', 'O MOTION Core não carregou seu pacote público lucide.');
    let iconSvg;
    try { iconSvg = core.renderIcon(pack, name, { size: Math.round(Math.min(layer.width, layer.height)), color: safeColor(layer.color, '#15F5BA'), idPrefix: `icon-${index}` }); }
    catch (error) { fail('INVALID_ICON', `O MOTION Core rejeitou o ícone ${iconSpec}: ${error.message}`); }
    try { iconSvg = core.assertSafeSvg(iconSvg, { strict: true }); }
    catch (error) { fail('INVALID_ICON', `O MOTION Core produziu um SVG de ícone inseguro: ${error.message}`); }
    const viewBox = iconSvg.match(/<svg\b[^>]*\bviewBox=["']([^"']+)["']/i)?.[1];
    const inner = iconSvg.replace(/^.*?<svg\b[^>]*>/is, '').replace(/<\/svg>\s*$/i, '');
    body = `<svg x="${layer.x}" y="${layer.y}" width="${layer.width}" height="${layer.height}" viewBox="${escAttr(viewBox)}" preserveAspectRatio="xMidYMid meet" data-motion-icon="${escAttr(iconSpec)}" data-icon-color="${escAttr(safeColor(layer.color, '#15F5BA'))}"${rootPresentationAttrs(iconSvg)}>${inner}</svg>`;
    manifest.icons.push(core.iconProvenance(pack, name));
  }

  let timing = null;
  if (layer.animation && !layer.text_animation) {
    const animation = layer.animation;
    if (animation.effect === 'glow') {
      manifest.diagnostics.push({ layer_id: layer.id, code: 'EFFECT_APPROXIMATED', kind: 'approximated', message: `O efeito "glow" do layer ${layer.id} não existe no MOTION Core 1.1.1; foi realizado como fade.` });
    }
    const start = layer.start_time + animation.delay_sec;
    const duration = animation.duration_sec;
    const easing = animation.easing;
    if (animation.effect === 'fade_in' || animation.effect === 'glow') {
      timing = { target: `[data-motion-layer="${index}"]`, effect: 'fade', start, duration, from: 0, to: 1, easing };
    } else if (animation.effect === 'slide_up') {
      timing = { target: `[data-motion-layer="${index}"]`, effect: 'translate', start, duration, from: [0, Math.round(layer.height * 0.12)], to: [0, 0], fade: true, easing };
    } else if (animation.effect === 'slide_down' || animation.effect === 'slide_left' || animation.effect === 'slide_right') {
      // Same Core `translate` as slide_up, entering from the opposite side (offset = 12% of the layer size).
      const offsets = {
        slide_down: [0, -Math.round(layer.height * 0.12)],
        slide_left: [Math.round(layer.width * 0.12), 0],
        slide_right: [-Math.round(layer.width * 0.12), 0],
      };
      timing = { target: `[data-motion-layer="${index}"]`, effect: 'translate', start, duration, from: offsets[animation.effect], to: [0, 0], fade: true, easing };
    } else if (['zoom_in', 'scale_in', 'bounce', 'spring'].includes(animation.effect)) {
      // zoom_in/scale_in grow from 55%; bounce/spring (springy entrances) start closer to full size.
      timing = { target: `[data-motion-layer="${index}"]`, effect: 'pop', start, duration, from: ['bounce', 'spring'].includes(animation.effect) ? 0.72 : 0.55, easing };
    } else if (animation.effect === 'pulse') {
      timing = { target: `[data-motion-layer="${index}"]`, effect: 'pulse', start, duration, amplitude: 0.1, cycles: 2, easing: 'linear' };
    } else if (animation.effect === 'wipe') {
      timing = { target: `[data-motion-layer="${index}"]`, effect: 'reveal', start, duration, direction: 'up', easing };
    }
  }
  if (timing) {
    manifest.timeline.push(timing);
    manifest.realized.push({ scope: 'layer', id: layer.id, feature: `entrance:${layer.animation.effect}` });
  }
  const begin = layer.start_time;
  const end = Math.min(layer.start_time + layer.duration_sec, composition.duration);
  let inner = `<g opacity="${layer.opacity}">${body}</g>`;
  if (layer.tracks.length) {
    runtimeSpec.tracks.push({
      index, start: begin, duration: end - begin, tracks: layer.tracks, cx, cy,
      baseX: layer.x / composition.width, baseY: layer.y / composition.height, baseScale: layer.scale, baseRotation: layer.rotation,
    });
    inner = `<g data-motion-track="${index}">${inner}</g>`;
    manifest.realized.push({ scope: 'layer', id: layer.id, feature: `tracks:${layer.tracks.map((t) => t.property).join(',')}` });
  }
  if (layer.exit) {
    runtimeSpec.exits.push({ index, effect: layer.exit.effect, start: end - layer.exit.duration_sec, duration: layer.exit.duration_sec, easing: layer.exit.easing, w: layer.width, h: layer.height, cx, cy });
    inner = `<g data-motion-exit="${index}">${inner}</g>`;
    manifest.realized.push({ scope: 'layer', id: layer.id, feature: `exit:${layer.exit.effect}` });
  }
  if (layer.text_animation) {
    const ta = layer.text_animation;
    runtimeSpec.texts.push({
      layerId: layer.id, mode: ta.mode, effect: ta.effect, stagger: ta.stagger_sec, duration: ta.duration_sec, easing: ta.easing,
      start: begin + (layer.animation?.delay_sec ?? 0), boxX: layer.x, boxY: layer.y, boxW: layer.width, wrapWidth: layer.width,
    });
    manifest.realized.push({ scope: 'layer', id: layer.id, feature: `text_animation:${ta.mode}:${ta.effect}` });
  }
  const sceneLayer = `<g data-motion-layer="${index}" data-layer-id="${escAttr(layer.id)}" data-layer-type="${escAttr(layer.layer_type)}" data-layer-start="${begin}" data-layer-end="${end}" data-base-transform="${escAttr(baseTransform)}" transform="${escAttr(baseTransform)}" style="visibility:hidden">${inner}</g>`;
  return sceneLayer;
}

/**
 * Deterministic timeline runtime embedded in the page (serialized with toString, so it must not
 * reference anything outside its own body). State is a pure function of `t`; easing curves are the
 * MOTION Core ones (`easings` exported by svg-motion), so timing matches the Core vocabulary.
 * spec = { width, height, tracks[], exits[], texts[], scenes[] } built by compositionToMotionHtml.
 */
export function motionTimelineRuntime(svg, spec, easings) {
  const NS = 'http://www.w3.org/2000/svg';
  const clamp01 = (x) => Math.min(1, Math.max(0, x));
  const r4 = (n) => Math.round(n * 10000) / 10000;
  const ease = (name, p) => (easings[name] || easings.outCubic)(clamp01(p));
  const win = (t, start, dur) => (dur > 0 ? clamp01((t - start) / dur) : t >= start ? 1 : 0);
  const about = (cx, cy, s, r) => `translate(${r4(cx)} ${r4(cy)}) rotate(${r4(r)}) scale(${r4(s)}) translate(${r4(-cx)} ${r4(-cy)})`;

  // ---- text layout (all text layers): measured with the effective font, wrapped to the layer
  // width, scaled down only when a word or the block does not fit the box (never below 55%),
  // vertically centred in the box. Kinetic layers get one token per word/char/line. The applied
  // scale is recorded in data-fit-scale so the critic can report it. Deterministic per engine/font.
  const textRuns = [];
  const layoutBlock = (source, box) => {
    const parent = source.parentNode;
    const baseSize = Number(source.getAttribute('font-size'));
    const content = source.getAttribute('data-text') ?? source.textContent ?? '';
    const probe = document.createElementNS(NS, 'text');
    for (const a of ['font-family', 'font-weight']) probe.setAttribute(a, source.getAttribute(a));
    probe.setAttribute('visibility', 'hidden');
    parent.appendChild(probe);
    const measureAt = (str, size) => { probe.setAttribute('font-size', String(size)); probe.textContent = str; return probe.getComputedTextLength(); };
    const words = content.split(/\s+/).filter(Boolean);
    const wrap = (size) => {
      const space = measureAt('a a', size) - measureAt('aa', size);
      const lines = []; let line = [], w = 0, widest = 0;
      for (const word of words) {
        const ww = measureAt(word, size); widest = Math.max(widest, ww);
        if (line.length && w + space + ww > box.w) { lines.push({ words: line, width: w }); line = []; w = 0; }
        w += (line.length ? space : 0) + ww; line.push({ text: word, width: ww });
      }
      if (line.length) lines.push({ words: line, width: w });
      return { lines, widest, space, height: lines.length * size * 1.15 };
    };
    let scale = 1, laid = wrap(baseSize);
    while (scale > 0.55 && (laid.widest > box.w * 1.001 || laid.height > box.h * 1.001)) {
      scale = Math.max(0.55, scale - 0.05);
      laid = wrap(baseSize * scale);
    }
    parent.removeChild(probe);
    const size = baseSize * scale;
    const lineHeight = size * 1.15;
    const top = box.y + Math.max(0, (box.h - laid.lines.length * lineHeight) / 2);
    source.setAttribute('data-fit-scale', String(r4(scale)));
    source.setAttribute('data-lines', String(laid.lines.length));
    return { ...laid, size, lineHeight, top, anchor: source.getAttribute('text-anchor') || 'start', measureAt };
  };
  const lineX = (anchor, box, width) => (anchor === 'middle' ? box.x + (box.w - width) / 2 : anchor === 'end' ? box.x + box.w - width : box.x);

  for (const block of spec.blocks) {
    const source = svg.querySelector(`[data-motion-text-layer="${block.layerId}"]`);
    if (!source) throw new Error(`MOTION timeline: texto ${block.layerId} não encontrado`);
    const kinetic = spec.texts.find((t) => t.layerId === block.layerId);
    const L = layoutBlock(source, block);
    if (!kinetic) {
      source.textContent = '';
      source.setAttribute('font-size', String(r4(L.size)));
      source.setAttribute('text-anchor', 'start');
      L.lines.forEach((ln, li) => {
        const t = document.createElementNS(NS, 'tspan');
        t.setAttribute('x', r4(lineX(L.anchor, block, ln.width)));
        t.setAttribute('y', r4(L.top + li * L.lineHeight));
        t.textContent = ln.words.map((w) => w.text).join(' ');
        source.appendChild(t);
      });
      continue;
    }
    const tokens = [];
    L.lines.forEach((ln, li) => {
      let x = lineX(L.anchor, block, ln.width);
      const y = L.top + li * L.lineHeight;
      ln.words.forEach((w, wi) => {
        if (kinetic.mode === 'chars') {
          let cx = x;
          for (const ch of w.text) { const cw = L.measureAt(ch, L.size); tokens.push({ str: ch, x: cx, y, w: cw, line: li }); cx += cw; }
        } else {
          tokens.push({ str: w.text, x, y, w: w.width * (L.size / L.size), line: li });
        }
        x += w.width + (wi < ln.words.length - 1 ? L.space : 0);
      });
    });
    source.setAttribute('visibility', 'hidden');
    source.setAttribute('data-motion-text-source', 'replaced');
    const parent = source.parentNode;
    const nodes = tokens.map((tk, k) => {
      const el = document.createElementNS(NS, 'text');
      for (const a of ['font-family', 'font-weight', 'fill']) el.setAttribute(a, source.getAttribute(a));
      el.setAttribute('font-size', String(r4(L.size)));
      el.setAttribute('x', r4(tk.x)); el.setAttribute('y', r4(tk.y));
      el.setAttribute('dominant-baseline', 'hanging');
      el.setAttribute('data-motion-token', String(k));
      el.setAttribute('data-token-of', kinetic.layerId);
      el.textContent = tk.str;
      parent.appendChild(el);
      return { el, tk };
    });
    textRuns.push({ ...kinetic, nodes, size: L.size, lineCount: L.lines.length });
  }

  function seekTexts(t) {
    for (const run of textRuns) {
      run.nodes.forEach(({ el, tk }, k) => {
        const order = run.mode === 'lines' ? tk.line : k;
        const p = ease(run.easing, win(t, run.start + order * run.stagger, run.duration));
        let op = p, tr = '';
        if (run.effect === 'type') { op = t >= run.start + order * run.stagger ? 1 : 0; }
        else if (run.effect === 'rise') { tr = `translate(0 ${r4((1 - p) * run.size * 0.45)})`; op = clamp01(p * 1.6); }
        else if (run.effect === 'pop') { tr = about(tk.x + tk.w / 2, tk.y + run.size / 2, 0.55 + 0.45 * p, 0); op = clamp01(p * 2); }
        el.setAttribute('opacity', String(r4(op)));
        if (tr) el.setAttribute('transform', tr); else el.removeAttribute('transform');
      });
    }
  }

  function trackValue(kfs, u, easing) {
    if (u <= kfs[0].time) return kfs[0].value;
    for (let i = 0; i < kfs.length - 1; i++) {
      const a = kfs[i], b = kfs[i + 1];
      if (u <= b.time) return a.value + (b.value - a.value) * ease(easing, (u - a.time) / Math.max(1e-9, b.time - a.time));
    }
    return kfs[kfs.length - 1].value;
  }

  const trackEls = spec.tracks.map((tr) => ({ ...tr, el: svg.querySelector(`[data-motion-track="${tr.index}"]`) }));
  const exitEls = spec.exits.map((ex) => ({ ...ex, el: svg.querySelector(`[data-motion-exit="${ex.index}"]`) }));
  const sceneEls = spec.scenes.map((sc) => ({
    ...sc,
    tr: svg.querySelector(`[data-motion-transition="${sc.id}"]`),
    cam: svg.querySelector(`[data-motion-camera="${sc.id}"]`),
    clip: sc.clipId ? svg.querySelector(`#${sc.clipId} rect`) : null,
  }));
  for (const list of [trackEls, exitEls]) for (const item of list) if (!item.el) throw new Error('MOTION timeline: elemento animado ausente');

  return {
    seek(t) {
      for (const tr of trackEls) {
        const u = win(t, tr.start, tr.duration);
        let dx = 0, dy = 0, s = 1, r = 0, op = 1;
        for (const track of tr.tracks) {
          const v = trackValue(track.keyframes, u, track.easing);
          if (track.property === 'x') dx = (v - tr.baseX) * spec.width;
          else if (track.property === 'y') dy = (v - tr.baseY) * spec.height;
          else if (track.property === 'scale') s = v / tr.baseScale;
          else if (track.property === 'rotation') r = v - tr.baseRotation;
          else if (track.property === 'opacity') op = clamp01(v);
        }
        tr.el.setAttribute('transform', `translate(${r4(dx)} ${r4(dy)}) ${about(tr.cx, tr.cy, s, r)}`);
        tr.el.setAttribute('opacity', String(r4(op)));
      }
      for (const ex of exitEls) {
        const p = ease(ex.easing, win(t, ex.start, ex.duration));
        let tr = '', op = 1 - p;
        const d = { slide_up_out: [0, -ex.h * 0.15], slide_down_out: [0, ex.h * 0.15], slide_left_out: [-ex.w * 0.15, 0], slide_right_out: [ex.w * 0.15, 0] }[ex.effect];
        if (d) tr = `translate(${r4(d[0] * p)} ${r4(d[1] * p)})`;
        if (ex.effect === 'zoom_out') tr = about(ex.cx, ex.cy, 1 - 0.2 * p, 0);
        ex.el.setAttribute('opacity', String(r4(op)));
        if (tr) ex.el.setAttribute('transform', tr); else ex.el.removeAttribute('transform');
      }
      seekTexts(t);
      const W = spec.width, H = spec.height, cx = W / 2, cy = H / 2;
      for (const sc of sceneEls) {
        if (sc.cam && sc.camera) {
          const p = ease(sc.camera.easing, win(t, sc.start, sc.end - sc.start));
          const k = sc.camera.intensity;
          let s = 1, dx = 0, dy = 0;
          switch (sc.camera.kind) {
            case 'push_in': s = 1 + 0.12 * k * p; break;
            case 'pull_out': s = 1 + 0.12 * k * (1 - p); break;
            case 'pan_left': s = 1 + 0.08 * k; dx = 0.06 * W * k * (0.5 - p) * 2; break;
            case 'pan_right': s = 1 + 0.08 * k; dx = -0.06 * W * k * (0.5 - p) * 2; break;
            case 'tilt_up': s = 1 + 0.08 * k; dy = 0.06 * H * k * (0.5 - p) * 2; break;
            case 'tilt_down': s = 1 + 0.08 * k; dy = -0.06 * H * k * (0.5 - p) * 2; break;
            case 'drift': s = 1 + 0.03 * k + 0.02 * k * p; dx = 0.015 * W * k * Math.sin(Math.PI * p); dy = -0.01 * H * k * p; break;
            case 'ken_burns': s = 1 + 0.1 * k * p; dx = -0.03 * W * k * p; dy = -0.02 * H * k * p; break;
          }
          sc.cam.setAttribute('transform', `translate(${r4(dx)} ${r4(dy)}) ${about(cx, cy, s, 0)}`);
        }
        if (sc.tr) {
          let op = 1, tx = 0, ty = 0, s = 1, clip = null;
          const phases = [];
          if (sc.in) phases.push({ ...sc.in, p: ease(sc.in.easing, win(t, sc.start, sc.in.duration_sec)), dir: 'in' });
          if (sc.out) phases.push({ ...sc.out, p: ease(sc.out.easing, win(t, sc.end - sc.out.duration_sec, sc.out.duration_sec)), dir: 'out' });
          for (const ph of phases) {
            const q = ph.dir === 'in' ? 1 - ph.p : ph.p; // 0 = fully on screen
            const sign = ph.dir === 'in' ? 1 : -1;
            switch (ph.kind) {
              case 'fade': op *= 1 - q; break;
              case 'slide_left': tx += sign * W * q; break;
              case 'slide_right': tx -= sign * W * q; break;
              case 'slide_up': ty += sign * H * q; break;
              case 'slide_down': ty -= sign * H * q; break;
              case 'zoom': s *= ph.dir === 'in' ? 1 + 0.15 * q : 1 - 0.08 * q; op *= 1 - q; break;
              default: { // wipe_*: reveal (in) / hide (out) through an animated clip rect
                const vis = 1 - q;
                const rect = { wipe_left: [W * (1 - vis), 0, W * vis, H], wipe_right: [0, 0, W * vis, H], wipe_up: [0, H * (1 - vis), W, H * vis], wipe_down: [0, 0, W, H * vis] }[ph.kind];
                clip = rect; // the out-wipe (later in the list) wins if both overlap
              }
            }
          }
          sc.tr.setAttribute('opacity', String(r4(op)));
          sc.tr.setAttribute('transform', `translate(${r4(tx)} ${r4(ty)}) ${about(cx, cy, s, 0)}`);
          if (sc.clip) {
            const c = clip || [0, 0, W, H];
            sc.clip.setAttribute('x', r4(c[0])); sc.clip.setAttribute('y', r4(c[1]));
            sc.clip.setAttribute('width', r4(Math.max(0, c[2]))); sc.clip.setAttribute('height', r4(Math.max(0, c[3])));
          }
        }
      }
    },
  };
}

/** Convert editable ToolsOnDesk Scene Graph JSON into a self-contained MOTION CLI HTML input. */
// The export HTML imports two MOTION Core modules by bare specifier; the MOTION CLI serves them
// through an import map. A preview inside the app webview has no such server, so `preview: true`
// embeds the very same module sources (frame.js, svg-motion.js) instead. Behaviour is identical:
// only how the modules are resolved changes (verified by tests/motion_preview_parity.test.mjs).
export async function inlineCoreModule(coreRoot, relativePath, namespace, names) {
  const file = path.resolve(coreRoot, 'node_modules/@technomanceer/motion-core', relativePath);
  let source;
  try { source = await readFile(file, 'utf8'); }
  catch (error) { fail('MOTION_CORE_REQUIRED', `Não foi possível ler ${relativePath} do MOTION Core: ${error.message}`); }
  const body = source
    .replace(/^export default [^\n]*;\s*$/gm, '')
    .replace(/^export (?=(?:async function|function|const|let|class)\b)/gm, '');
  if (/^\s*(?:export|import)\b/m.test(body) || /\bimport\s*\(/.test(body)) {
    fail('MOTION_CORE_PREVIEW_UNSUPPORTED', `O módulo ${relativePath} do MOTION Core usa uma forma de import/export que o preview não consegue embutir.`);
  }
  // The vendored sources mention `</script>` in comments; inside an inline <script> that would end
  // the block early. Escaping keeps comments and strings equivalent.
  const safeBody = body.replace(/<\/(script)/gi, '<\\/$1').replace(/<!--/g, '<\\!--');
  return `const ${namespace}=(()=>{${safeBody}\nreturn {${names.join(',')}};})();`;
}

export async function compositionToMotionHtml(input, options = {}) {
  const composition = normalizeComposition(input);
  const core = await loadCore(options.coreRoot);
  const manifest = {
    schema: 'toolsondesk-motion-project@1',
    composition_id: composition.id,
    title: composition.title,
    motion: { package: '@technomanceer/motion-core', version: '1.1.1', callback: 'Core object + Skill positional normalized' },
    dimensions: { width: composition.width, height: composition.height, fps: composition.fps, duration_sec: composition.duration },
    layerIds: [], assets: [], components: [], icons: [], timeline: [], diagnostics: [], realized: [],
  };
  const runtimeSpec = { width: composition.width, height: composition.height, tracks: [], exits: [], texts: [], blocks: [], scenes: [] };
  const componentFrames = [];
  const defs = [];
  const sceneMarkup = [];
  const frameMetadata = [];
  let layerCounter = 0;
  for (const scene of composition.scenes) {
    const sceneLayerMarkup = [];
    for (const layer of scene.layers) {
      const index = layerCounter++;
      manifest.layerIds.push(layer.id);
      const assetType = ['image', 'screenshot'].includes(layer.layer_type) || (layer.layer_type === 'svg' && layer.asset_id) || layer.component_type === 'image-reveal';
      const dataUrl = assetType ? await resolveApprovedAsset(layer, options, core, manifest) : null;
      const effectiveLayer = { ...layer, start_time: scene.start_time + layer.start_time };
      const layerHtml = await buildLayerMarkup(effectiveLayer, index, dataUrl, core, composition, manifest, componentFrames, defs, runtimeSpec);
      sceneLayerMarkup.push(layerHtml);
      frameMetadata.push({ index, sceneStart: scene.start_time, sceneEnd: scene.start_time + scene.duration_sec, layerStart: effectiveLayer.start_time, layerEnd: Math.min(effectiveLayer.start_time + layer.duration_sec, composition.duration) });
    }
    let sceneBody = sceneLayerMarkup.join('');
    const sceneEnd = scene.start_time + scene.duration_sec;
    if (scene.camera || scene.transition_in || scene.transition_out) {
      const wipes = [scene.transition_in, scene.transition_out].some((tr) => tr?.kind.startsWith('wipe_'));
      const clipId = wipes ? `clip-scene-${runtimeSpec.scenes.length}` : null;
      if (clipId) defs.push(`<clipPath id="${clipId}" clipPathUnits="userSpaceOnUse"><rect x="0" y="0" width="${composition.width}" height="${composition.height}"/></clipPath>`);
      runtimeSpec.scenes.push({ id: scene.id, start: scene.start_time, end: sceneEnd, camera: scene.camera, in: scene.transition_in, out: scene.transition_out, clipId });
      if (scene.camera) {
        sceneBody = `<g data-motion-camera="${escAttr(scene.id)}">${sceneBody}</g>`;
        manifest.realized.push({ scope: 'scene', id: scene.id, feature: `camera:${scene.camera.kind}` });
      }
      sceneBody = `<g data-motion-transition="${escAttr(scene.id)}"${clipId ? ` clip-path="url(#${clipId})"` : ''}>${sceneBody}</g>`;
      if (scene.transition_in) manifest.realized.push({ scope: 'scene', id: scene.id, feature: `transition_in:${scene.transition_in.kind}` });
      if (scene.transition_out) manifest.realized.push({ scope: 'scene', id: scene.id, feature: `transition_out:${scene.transition_out.kind}` });
    }
    sceneMarkup.push(`<g data-motion-scene="${escAttr(scene.id)}" data-scene-start="${scene.start_time}" data-scene-end="${sceneEnd}" style="visibility:hidden">${sceneBody}</g>`);
  }
  const normalizer = motionFrameContractSource();
  let moduleImports = "import { createMotionDriver } from '@technomanceer/motion-core/frame';import { createSvgMotion, easings } from '@technomanceer/motion-core/svg-motion';";
  // Export keeps the original eager call (the CLI waits for readiness itself). In the app preview
  // the component iframes may still be loading, so the first frame waits for __MOTION_READY__.
  const firstFrame = 'window.__onFrame__({frame:0,time:0,progress:0,fps:composition.fps,totalFrames:composition.totalFrames,seed:0});';
  let initialFrame = firstFrame;
  let driveInit = '';
  if (options.preview) {
    initialFrame = `window.__MOTION_READY__.then(async()=>{const state={frame:0,time:0,progress:0,fps:composition.fps,totalFrames:composition.totalFrames,seed:0};await window.__onFrame__(state);if(!window.__MOTION_STATE__||window.__MOTION_STATE__.frame!==0)throw new Error('O runtime MOTION não confirmou o primeiro frame.');}).catch(error=>{window.__MOTION_ERROR__=String(error&&error.message||error);throw error;});`;
    driveInit = `<script>window.__MOTION_DRIVEN__=true;window.__MOTION__={fps:${composition.fps},totalFrames:${Math.ceil(composition.duration * composition.fps)},seed:1,frame:0,time:0,progress:0};</script>`;
    const frame = await inlineCoreModule(options.coreRoot, 'design-system/frame.js', '__motionFrameModule', ['createMotionDriver']);
    const svg = await inlineCoreModule(options.coreRoot, 'design-system/svg-motion.js', '__motionSvgModule', ['createSvgMotion', 'easings']);
    moduleImports = `${frame}${svg}const {createMotionDriver}=__motionFrameModule;const {createSvgMotion,easings}=__motionSvgModule;`;
  }
  const html = `<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; font-src data:; style-src 'unsafe-inline'; script-src 'unsafe-inline' http://127.0.0.1:*; frame-src data:; connect-src 'none'"><title>${escText(composition.title)}</title>${driveInit}<style>html,body{margin:0;width:100%;height:100%;overflow:hidden;background:${escAttr(composition.backgroundColor)}}svg{display:block;width:100vw;height:100vh;font-family:Geist,Arial,sans-serif}iframe{display:block;background:transparent}</style></head><body><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${composition.width} ${composition.height}" role="img" aria-label="${escAttr(composition.title)}" data-motion-composition="${escAttr(composition.id)}"><defs>${defs.join('')}</defs><rect width="${composition.width}" height="${composition.height}" fill="${escAttr(composition.backgroundColor)}"/>${sceneMarkup.join('')}</svg><script>${normalizer}</script><script type="module">${moduleImports}const composition={fps:${composition.fps},totalFrames:${Math.ceil(composition.duration * composition.fps)},duration:${composition.duration}};const timeline=${JSON.stringify(manifest.timeline)};const svgMotion=createSvgMotion(document.querySelector('svg'),timeline);const motionTimelineRuntime=${motionTimelineRuntime.toString()};const runtimeSpec=${JSON.stringify(runtimeSpec)};let motionTimeline=null;const frameMetadata=${JSON.stringify(frameMetadata)};const componentFrames=${JSON.stringify(componentFrames)};window.__MOTION_READY__=Promise.all([document.fonts.ready,...Array.from(document.querySelectorAll('[data-motion-component-frame]')).map(frame=>new Promise(resolve=>{const started=Date.now();const check=()=>{if(typeof frame.contentWindow?.__onFrame__==='function'||Date.now()-started>5000)resolve();else setTimeout(check,10)};check()}))]);window.__onFrame__=async(...args)=>{const state=window.__normalizeMotionFrameArgs(...args);const driver=createMotionDriver({frame:state.frame,time:state.time,fps:state.fps,totalFrames:state.totalFrames,seed:state.seed});svgMotion.seek(state);if(!motionTimeline){await document.fonts.ready;motionTimeline=motionTimelineRuntime(document.querySelector('svg'),runtimeSpec,easings)}motionTimeline.seek(driver.t);for(const scene of document.querySelectorAll('[data-motion-scene]')){const t=driver.t;const active=t>=Number(scene.dataset.sceneStart)&&t<=Number(scene.dataset.sceneEnd);scene.style.visibility=active?'visible':'hidden'}for(const meta of frameMetadata){const group=document.querySelector('[data-motion-layer="'+meta.index+'"]');if(!group)continue;const t=driver.t;const active=t>=meta.sceneStart&&t<=meta.sceneEnd&&t>=meta.layerStart&&t<=meta.layerEnd;group.style.visibility=active?'visible':'hidden'}await Promise.all(Array.from(document.querySelectorAll('[data-motion-component-frame]')).map(async(frame)=>{const child=frame.contentWindow;if(typeof child?.__onFrame__!=='function')throw new Error('MOTION Core component frame callback indisponível.');await child.__onFrame__(state)}));window.__MOTION_STATE__={...state,time:driver.t,components:componentFrames.length}};${initialFrame}</script></body></html>`;
  manifest.sha256 = createHash('sha256').update(html).digest('hex');
  return { html, manifest };
}

// ---------------------------------------------------------------------------------------------
// Pre-render validation (M17): collects EVERY problem (not just the first) with the layer and a
// recovery suggestion, using the same normalization, asset resolution, SVG contract and Core
// validators as preview and export. Nothing is rendered.
// ---------------------------------------------------------------------------------------------
const SVG_REPAIRABLE = new Set(['SVG_MISSING', 'SVG_NOT_MARKUP', 'SVG_MARKDOWN', 'SVG_TEXT_BEFORE_ROOT', 'SVG_TRUNCATED', 'SVG_ESCAPED', 'SVG_MALFORMED', 'SVG_TOO_LARGE', 'INVALID_SVG']);

export function recoveryFor(code) {
  if (SVG_REPAIRABLE.has(code)) return ['generate_svg', 'replace_with_asset', 'remove_layer'];
  if (code === 'UNSAFE_SVG') return ['generate_svg', 'replace_with_asset', 'remove_layer'];
  if (code === 'SVG_DATA_URI') return ['replace_with_asset', 'remove_layer'];
  if (code === 'SVG_GENERATOR_INVALID') return ['generate_svg', 'remove_layer'];
  if (['ASSET_NOT_MAPPED', 'UNSAFE_ASSET_PATH', 'UNSUPPORTED_ASSET'].includes(code)) return ['replace_with_asset', 'remove_layer'];
  if (['UNSUPPORTED_COMPONENT', 'INVALID_COMPONENT_CONFIG', 'UNSUPPORTED_LAYER', 'INVALID_ICON'].includes(code)) return ['remove_layer'];
  return [];
}

function toIssue(error, sceneId = null, layerId = null) {
  const code = error?.code && typeof error.code === 'string' ? error.code : 'ADAPTER_ERROR';
  const issue = {
    code,
    message: String(error?.message ?? error),
    scene_id: sceneId,
    layer_id: error?.details?.layerId ?? layerId,
    recovery: recoveryFor(code),
  };
  if (error?.details?.suggestedIcon) {
    issue.suggested_icon = error.details.suggestedIcon;
    issue.recovery = ['use_suggested_icon', ...issue.recovery];
  }
  return issue;
}

/** Same rule as the export (`lucide:<name>` from the Core pack); suggests the prefixed id when the
 *  bare name exists in the only available pack (applied only if the user confirms). */
async function validateIconLayer(layer, core) {
  const iconSpec = String(layer.component_data?.icon ?? layer.content ?? '');
  const [prefix, name] = iconSpec.includes(':') ? iconSpec.split(':') : [null, iconSpec];
  const { packs } = await core.loadIconPacks({ cwd: process.cwd() });
  const pack = packs.find((candidate) => candidate.prefix === 'lucide');
  const exists = (n) => { try { core.renderIcon(pack, n, { size: 24 }); return true; } catch { return false; } };
  if (prefix === 'lucide' && name && pack && exists(name)) return;
  const suggestion = pack && name && exists(name.trim().toLowerCase()) ? `lucide:${name.trim().toLowerCase()}` : null;
  fail('INVALID_ICON', `Ícone "${iconSpec}" do layer ${layer.id} inválido; use lucide:<nome>${suggestion ? ` (sugestão: ${suggestion})` : ''}.`, { layerId: layer.id, suggestedIcon: suggestion });
}

export async function validateComposition(input, options = {}) {
  let composition;
  try { composition = normalizeComposition(input); }
  catch (error) { return { status: 'FAIL', issues: [toIssue(error)] }; }
  let core;
  try { core = await loadCore(options.coreRoot); }
  catch (error) { return { status: 'FAIL', issues: [toIssue(error)] }; }
  const issues = [];
  const scratch = { assets: [], components: [], icons: [], diagnostics: [], realized: [] };
  for (const scene of composition.scenes) {
    for (const layer of scene.layers) {
      try {
        const needsAsset = ['image', 'screenshot'].includes(layer.layer_type) || (layer.layer_type === 'svg' && layer.asset_id) || layer.component_type === 'image-reveal';
        if (needsAsset) await resolveApprovedAsset(layer, options, core, scratch);
        if (layer.layer_type === 'svg' && !layer.asset_id) resolveInlineSvg(layer, core);
        if (layer.layer_type === 'icon') await validateIconLayer(layer, core);
        if (usesCoreComponent(layer, core, scratch)) {
          const config = componentConfigFor(layer, composition, core);
          if (config.component === 'image-reveal') config.src = 'asset:validation';
          try { core.validateComponentConfig(config); }
          catch (error) { fail('INVALID_COMPONENT_CONFIG', `O MOTION Core rejeitou a configuração do layer ${layer.id}: ${error.message}`, { layerId: layer.id }); }
        }
      } catch (error) {
        issues.push(toIssue(error, scene.id, layer.id));
      }
    }
  }
  if (!issues.length) {
    try { await compositionToMotionHtml(input, options); }
    catch (error) { issues.push(toIssue(error)); }
  }
  return { status: issues.length ? 'FAIL' : 'PASS', issues };
}
