// MOTION composition critic (M18).
//
// Deterministic checks only: geometry (canvas + safe area, measured in a real browser along the
// timeline, with camera/tracks/transitions applied), text clipping/shrinking with the effective
// font, shape semantics, icon visibility/contrast, timing gaps and visually empty intervals,
// overlaps and plan↔result divergence. It never scores aesthetics: "creative notes" are listed
// separately and are not a quality verdict.
//
// Repairs: every issue may carry a proposal. `safe: true` proposals are structural and keep the
// visual intent (applied automatically, at most MAX_ROUNDS rounds); everything else needs the
// user's approval. Nothing is removed to hide a problem.

import { createRequire } from 'node:module';
import { inflateSync } from 'node:zlib';
import path from 'node:path';
import { compositionToMotionHtml, geometryWord } from './motion_composition_adapter.mjs';

export const MAX_ROUNDS = 2;

/** Minimal 8-bit RGB/RGBA PNG decoder (screenshots of the critic page). */
export function decodePng(buffer) {
  let offset = 8, width = 0, height = 0, channels = 0; const idat = [];
  while (offset < buffer.length) {
    const length = buffer.readUInt32BE(offset); const type = buffer.toString('ascii', offset + 4, offset + 8);
    const data = buffer.subarray(offset + 8, offset + 8 + length);
    if (type === 'IHDR') { width = data.readUInt32BE(0); height = data.readUInt32BE(4); channels = ({ 2: 3, 6: 4 })[data[9]]; }
    else if (type === 'IDAT') idat.push(data);
    offset += length + 12;
  }
  if (!channels) throw new Error('PNG não suportado pelo crítico');
  const raw = inflateSync(Buffer.concat(idat)); const stride = width * channels;
  const out = Buffer.alloc(width * height * 4); let prev = Buffer.alloc(stride);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)]; const line = Buffer.from(raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1)));
    for (let i = 0; i < stride; i++) {
      const a = i >= channels ? line[i - channels] : 0, b = prev[i], c = i >= channels ? prev[i - channels] : 0;
      let add = 0;
      if (filter === 1) add = a; else if (filter === 2) add = b; else if (filter === 3) add = (a + b) >> 1;
      else if (filter === 4) { const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c); add = pa <= pb && pa <= pc ? a : pb <= pc ? b : c; }
      line[i] = (line[i] + add) & 255;
    }
    for (let x = 0; x < width; x++) { const s0 = x * channels, d = (y * width + x) * 4; out[d] = line[s0]; out[d + 1] = line[s0 + 1]; out[d + 2] = line[s0 + 2]; out[d + 3] = channels === 4 ? line[s0 + 3] : 255; }
    prev = line;
  }
  return { width, height, data: out };
}
export const DEFAULT_SAFE_AREA = { x: 0.06, y: 0.06 };

export function safeAreaFor(composition, override) {
  const cfg = override ?? composition.safe_area ?? DEFAULT_SAFE_AREA;
  const sx = Math.min(0.25, Math.max(0, Number(cfg.x ?? DEFAULT_SAFE_AREA.x)));
  const sy = Math.min(0.25, Math.max(0, Number(cfg.y ?? DEFAULT_SAFE_AREA.y)));
  return { x: sx, y: sy, left: sx, right: 1 - sx, top: sy, bottom: 1 - sy };
}

const isBackground = (l) => l.width * l.height >= 0.8 || l.layer_type === 'gradient';
const isForeground = (l) => !isBackground(l);
const round3 = (n) => Math.round(n * 1000) / 1000;

function issue(code, severity, fields) {
  return { code, severity, scene_id: null, layer_id: null, time_range: null, detail: '', repair: null, ...fields };
}

// ------------------------------------------------------------------ static (no browser) checks
export function staticCritique(composition, options = {}) {
  const safe = safeAreaFor(composition, options.safeArea);
  const issues = [];
  const layers = composition.scenes.flatMap((s) => s.layers.map((l) => ({ ...l, scene_id: s.id })));

  // x/y written as the layer CENTER (agents often assume CSS-like centring). Signature: full-bleed
  // layers starting at x≈0.5/y≈0.5, and boxes leaving the canvas exactly by half their size.
  const centerLike = layers.filter((l) => {
    const exceedsAsCorner = l.x + l.width > 1.02 || l.y + l.height > 1.02;
    const fitsAsCenter = l.x - l.width / 2 >= -0.08 && l.x + l.width / 2 <= 1.08 && l.y - l.height / 2 >= -0.08 && l.y + l.height / 2 <= 1.08;
    return exceedsAsCorner && fitsAsCenter;
  });
  const fullBleedShifted = layers.filter((l) => l.width >= 0.95 && l.height >= 0.95 && Math.abs(l.x - 0.5) < 0.02 && Math.abs(l.y - 0.5) < 0.02);
  if (centerLike.length >= Math.max(2, Math.ceil(layers.length * 0.3)) || fullBleedShifted.length > 0) {
    issues.push(issue('ANCHOR_AS_CENTER', 'error', {
      detail: `${centerLike.length} de ${layers.length} camadas usam x/y como centro (o Scene Graph usa o canto superior esquerdo): o conteúdo desliza meia largura para a direita/baixo, cortando textos e deixando a metade esquerda vazia.`,
      repair: { kind: 'anchor_center_to_corner', safe: false, layers: centerLike.map((l) => l.id).concat(fullBleedShifted.map((l) => l.id)).filter((v, i, a) => a.indexOf(v) === i), summary: 'Reinterpretar x/y dessas camadas como centro (desloca cada uma por metade de sua largura/altura, inclusive keyframes x/y).' },
    }));
  }

  for (const l of layers) {
    if (['shape', 'circle', 'badge'].includes(l.layer_type) && !l.component_data?.shape && geometryWord(l.content)) {
      issues.push(issue('SHAPE_LABEL', 'warning', {
        scene_id: l.scene_id, layer_id: l.id,
        detail: `A forma guarda "${l.content}" como conteúdo: é a geometria, não um rótulo (agora ela não é mais exibida como texto).`,
        repair: { kind: 'shape_kind_from_content', safe: true, shape: geometryWord(l.content), summary: `Declarar component_data.shape = "${geometryWord(l.content)}" e limpar o conteúdo.` },
      }));
    }
    if (l.layer_type === 'text' && isForeground(l)) {
      const out = { left: safe.left - l.x, right: l.x + l.width - safe.right, top: safe.top - l.y, bottom: l.y + l.height - safe.bottom };
      const worst = Math.max(out.left, out.right, out.top, out.bottom);
      if (worst > 0.002 && !centerLike.includes(l)) {
        issues.push(issue('TEXT_BOX_OUTSIDE_SAFE_AREA', worst > 0.06 ? 'error' : 'warning', {
          scene_id: l.scene_id, layer_id: l.id,
          detail: `A caixa do texto ultrapassa a área segura em ${(worst * 100).toFixed(1)}% do quadro.`,
          repair: nudgeRepair(l, safe, worst <= 0.03),
        }));
      }
    }
  }

  // Timing gaps: moments of a scene where no foreground layer is scheduled.
  for (const s of composition.scenes) {
    const spans = s.layers.filter(isForeground).map((l) => [l.start_time, l.start_time + l.duration_sec]).sort((a, b) => a[0] - b[0]);
    const lead = (s.transition_in?.duration_sec ?? 0) + 0.8;
    let cursor = 0;
    for (const [a, b] of spans) {
      if (a - cursor > lead && a - cursor > 1.0) issues.push(issue('TIMING_GAP', 'warning', { scene_id: s.id, time_range: [round3(s.start_time + cursor), round3(s.start_time + a)], detail: `Nenhuma camada em primeiro plano entre ${cursor.toFixed(1)}s e ${a.toFixed(1)}s da cena.` }));
      cursor = Math.max(cursor, b);
    }
    const tail = s.duration_sec - cursor;
    if (spans.length && tail > Math.max(1.0, (s.transition_out?.duration_sec ?? 0) + 0.5)) {
      issues.push(issue('TIMING_GAP', 'warning', { scene_id: s.id, time_range: [round3(s.start_time + cursor), round3(s.start_time + s.duration_sec)], detail: `A cena fica sem primeiro plano nos últimos ${tail.toFixed(1)}s.` }));
    }
    if (!spans.length && !s.intentional_empty) issues.push(issue('TIMING_GAP', 'warning', { scene_id: s.id, time_range: [s.start_time, s.start_time + s.duration_sec], detail: 'Cena sem nenhuma camada em primeiro plano.' }));
  }

  for (const note of composition.fidelity ?? []) {
    if (note.status === 'unsupported') issues.push(issue('PLAN_DIVERGENCE', 'info', { layer_id: note.scope === 'layer' ? note.id : null, scene_id: note.scope === 'scene' ? note.id : null, detail: `${note.instruction}: ${note.detail}` }));
  }
  return issues;
}

function nudgeRepair(l, safe, smallEnough) {
  const nx = Math.min(Math.max(l.x, safe.left), Math.max(safe.left, safe.right - l.width));
  const ny = Math.min(Math.max(l.y, safe.top), Math.max(safe.top, safe.bottom - l.height));
  const nw = Math.min(l.width, safe.right - safe.left);
  return { kind: 'move_into_safe_area', safe: smallEnough, x: round3(nx), y: round3(ny), width: round3(nw), summary: `Mover a caixa para dentro da área segura (x ${l.x.toFixed(3)}→${nx.toFixed(3)}, y ${l.y.toFixed(3)}→${ny.toFixed(3)}).` };
}

// ------------------------------------------------------------------ repairs (pure)
export function applyRepair(composition, item) {
  const r = item.repair;
  if (!r) return composition;
  const mapLayers = (fn) => ({ ...composition, scenes: composition.scenes.map((s) => ({ ...s, layers: s.layers.map(fn) })) });
  switch (r.kind) {
    case 'anchor_center_to_corner': {
      const ids = new Set(r.layers);
      return mapLayers((l) => {
        if (!ids.has(l.id)) return l;
        const dx = l.width / 2, dy = l.height / 2;
        const tracks = (l.tracks ?? []).map((t) => (t.property === 'x' || t.property === 'y')
          ? { ...t, keyframes: t.keyframes.map((k) => ({ ...k, value: round3(k.value - (t.property === 'x' ? dx : dy)) })) }
          : t);
        return { ...l, x: round3(l.x - dx), y: round3(l.y - dy), tracks };
      });
    }
    case 'shape_kind_from_content':
      return mapLayers((l) => (l.id === item.layer_id ? { ...l, content: '', component_data: { ...(l.component_data ?? {}), shape: r.shape } } : l));
    case 'move_into_safe_area':
      return mapLayers((l) => (l.id === item.layer_id ? { ...l, x: r.x, y: r.y, width: r.width } : l));
    case 'set_color':
      return mapLayers((l) => (l.id === item.layer_id ? { ...l, color: r.color } : l));
    case 'widen_text_box':
      return mapLayers((l) => (l.id === item.layer_id ? { ...l, x: r.x, width: r.width } : l));
    default:
      return composition;
  }
}

// ------------------------------------------------------------------ browser measurements
const luminance = (hex) => {
  const m = /^#?([\da-f]{6})$/i.exec(String(hex ?? '').trim());
  if (!m) return null;
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(m[1].slice(i, i + 2), 16) / 255).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const lumRgb = ([r, g, b]) => [r, g, b].map((c) => c / 255).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)).reduce((acc, c, i) => acc + c * [0.2126, 0.7152, 0.0722][i], 0);
export const contrastRatio = (l1, l2) => (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);

/** Measures the loaded preview page at `times` (seconds). Runs inside page.evaluate. */
function measureInPage(times) {
  return (async () => {
    const svg = document.querySelector('svg[data-motion-composition]');
    const vb = svg.viewBox.baseVal;
    const out = [];
    const effectiveOpacity = (el) => {
      let o = 1;
      for (let n = el; n && n !== svg; n = n.parentNode) {
        if (n.nodeType !== 1) continue;
        const cs = getComputedStyle(n);
        if (cs.visibility === 'hidden' || cs.display === 'none') return 0;
        o *= Number(cs.opacity ?? 1);
      }
      return o;
    };
    for (const t of times) {
      const total = window.__MOTION__?.totalFrames ?? Math.round(t * 30) + 1;
      const fps = window.__MOTION__?.fps ?? 30;
      const frame = Math.min(total - 1, Math.round(t * fps));
      await window.__onFrame__({ frame, time: frame / fps, progress: frame / total, fps, totalFrames: total, seed: 1 });
      const sr = svg.getBoundingClientRect();
      const k = sr.width / vb.width;
      const layers = [];
      for (const g of document.querySelectorAll('[data-motion-layer]')) {
        const op = effectiveOpacity(g);
        if (op < 0.05) continue;
        const target = g.querySelector('[data-motion-text-layer]:not([data-motion-text-source])') ? g.querySelectorAll('tspan') : null;
        let rect = g.getBoundingClientRect();
        if (target && target.length) {
          const rs = Array.from(target).map((n) => n.getBoundingClientRect());
          rect = { left: Math.min(...rs.map((r) => r.left)), top: Math.min(...rs.map((r) => r.top)), right: Math.max(...rs.map((r) => r.right)), bottom: Math.max(...rs.map((r) => r.bottom)) };
        } else if (g.querySelector('[data-token-of]')) {
          const rs = Array.from(g.querySelectorAll('[data-token-of]')).filter((n) => Number(n.getAttribute('opacity') ?? 1) > 0.05).map((n) => n.getBoundingClientRect());
          if (!rs.length) continue;
          rect = { left: Math.min(...rs.map((r) => r.left)), top: Math.min(...rs.map((r) => r.top)), right: Math.max(...rs.map((r) => r.right)), bottom: Math.max(...rs.map((r) => r.bottom)) };
        }
        const textEl = g.querySelector('[data-motion-text-layer]');
        const icon = g.querySelector('[data-motion-icon]');
        layers.push({
          id: g.getAttribute('data-layer-id'), type: g.getAttribute('data-layer-type'), opacity: op,
          box: [(rect.left - sr.left) / k, (rect.top - sr.top) / k, (rect.right - sr.left) / k, (rect.bottom - sr.top) / k],
          fit: textEl ? Number(textEl.getAttribute('data-fit-scale') ?? 1) : null,
          iconColor: icon ? icon.getAttribute('data-icon-color') : null,
          iconStroke: icon ? icon.getAttribute('stroke') : null,
        });
      }
      out.push({ t, layers });
    }
    return out;
  })();
}

export async function browserCritique(page, composition, options = {}) {
  const safe = safeAreaFor(composition, options.safeArea);
  const W = composition.width, H = composition.height;
  const step = options.step ?? 0.5;
  const times = [];
  for (let t = 0.25; t < composition.duration_sec; t += step) times.push(Math.round(t * 1000) / 1000);
  const samples = await page.evaluate(measureInPage, times);
  const byId = new Map(composition.scenes.flatMap((s) => s.layers.map((l) => [l.id, { ...l, scene: s }])));
  // Windows where off-screen content is intentional: scene transitions and layer entrances/exits.
  const inTransition = (t, l) => {
    if (!l) return false;
    const s = l.scene; const local = t - s.start_time;
    if (s.transition_in && local < s.transition_in.duration_sec + 0.05) return true;
    if (s.transition_out && local > s.duration_sec - s.transition_out.duration_sec - 0.05) return true;
    const ls = l.start_time, le = l.start_time + l.duration_sec;
    if (l.animation && local < ls + (l.animation.delay_sec ?? 0) + l.animation.duration_sec + 0.05) return true;
    if (l.exit && local > le - l.exit.duration_sec - 0.05) return true;
    return false;
  };
  const agg = new Map();
  const note = (code, severity, l, t, detail, extra = {}) => {
    const key = `${code}:${l?.id ?? ''}`;
    const prev = agg.get(key);
    if (prev) { prev.time_range[1] = t; prev.count++; if (extra.amount > (prev.amount ?? 0)) Object.assign(prev, { detail, amount: extra.amount }); return; }
    agg.set(key, issue(code, severity, { scene_id: l?.scene?.id ?? null, layer_id: l?.id ?? null, time_range: [t, t], detail, count: 1, ...extra }));
  };
  const emptyRanges = [];
  for (const { t, layers } of samples) {
    let foreground = 0;
    const texts = [];
    for (const m of layers) {
      const l = byId.get(m.id);
      if (!l) continue;
      const [x0, y0, x1, y1] = m.box;
      const visibleW = Math.min(x1, W) - Math.max(x0, 0), visibleH = Math.min(y1, H) - Math.max(y0, 0);
      if (visibleW > 2 && visibleH > 2 && isForeground(l)) foreground++;
      if (inTransition(t, l)) continue;
      if (m.type === 'text') {
        texts.push({ l, box: m.box });
        const over = Math.max(-x0, x1 - W, -y0, y1 - H);
        if (over > 1) note('TEXT_CLIPPED', 'error', l, t, `Texto cortado pela borda do quadro (${Math.round(over)} px).`, { amount: over, repair: widenRepair(l, safe) });
        const safeOver = Math.max(safe.left * W - x0, x1 - safe.right * W, safe.top * H - y0, y1 - safe.bottom * H);
        if (over <= 1 && safeOver > 2) note('TEXT_OUTSIDE_SAFE_AREA', 'warning', l, t, `Texto fora da área segura (${Math.round(safeOver)} px).`, { amount: safeOver, repair: nudgeRepair(l, safe, safeOver / W <= 0.03) });
        if (m.fit !== null && m.fit < 0.8) note('TEXT_SHRUNK', 'warning', l, t, `O texto precisou ser reduzido para ${Math.round(m.fit * 100)}% para caber na caixa.`, { amount: 1 - m.fit, repair: widenRepair(l, safe) });
      } else if (isForeground(l)) {
        const over = Math.max(-x0, x1 - W, -y0, y1 - H);
        if (over > W * 0.02 && m.type !== 'svg') note('LAYER_OUT_OF_FRAME', 'warning', l, t, `Camada parcialmente fora do quadro (${Math.round(over)} px).`, { amount: over });
      }
      if (m.type === 'icon' && m.iconStroke === null) note('ICON_STYLE_LOST', 'error', l, t, 'O ícone perdeu os atributos de traço/preenchimento da raiz.');
    }
    for (let i = 0; i < texts.length; i++) for (let j = i + 1; j < texts.length; j++) {
      const a = texts[i].box, b = texts[j].box;
      const ix = Math.max(0, Math.min(a[2], b[2]) - Math.max(a[0], b[0])), iy = Math.max(0, Math.min(a[3], b[3]) - Math.max(a[1], b[1]));
      const smaller = Math.min((a[2] - a[0]) * (a[3] - a[1]), (b[2] - b[0]) * (b[3] - b[1]));
      if (smaller > 0 && (ix * iy) / smaller > 0.2) note('TEXT_OVERLAP', 'warning', texts[i].l, t, `Textos ${texts[i].l.id} e ${texts[j].l.id} se sobrepõem.`);
    }
    const scene = composition.scenes.find((s) => t >= s.start_time && t < s.start_time + s.duration_sec);
    const intentional = !scene || scene.intentional_empty || (scene.transition_in && t - scene.start_time < scene.transition_in.duration_sec + 0.1) || (scene.transition_out && scene.start_time + scene.duration_sec - t < scene.transition_out.duration_sec + 0.1) || t < 0.6 || composition.duration_sec - t < 0.6;
    if (!foreground && !intentional) {
      const last = emptyRanges[emptyRanges.length - 1];
      if (last && t - last.time_range[1] <= step + 1e-6) last.time_range[1] = t;
      else emptyRanges.push(issue('EMPTY_INTERVAL', 'warning', { scene_id: scene?.id ?? null, time_range: [t, t], detail: 'Nenhum conteúdo em primeiro plano visível (fora de transições e fades intencionais).' }));
    }
  }
  return [...agg.values(), ...emptyRanges];
}

function widenRepair(l, safe) {
  const width = round3(safe.right - safe.left);
  return { kind: 'widen_text_box', safe: false, x: round3(safe.left), width, summary: `Alargar a caixa do texto até a área segura (largura ${l.width.toFixed(3)}→${width}).` };
}

/** Icon contrast against the pixels around each icon (needs a screenshot buffer decoder). */
export async function iconContrastCritique(page, composition, decodePng, times) {
  const issues = [];
  const icons = composition.scenes.flatMap((s) => s.layers.filter((l) => l.layer_type === 'icon').map((l) => ({ ...l, scene: s })));
  if (!icons.length) return issues;
  for (const icon of icons) {
    const t = Math.min(icon.scene.start_time + icon.start_time + icon.duration_sec * 0.6, composition.duration_sec - 0.05);
    await page.evaluate(async (time) => { const fps = window.__MOTION__.fps; const total = window.__MOTION__.totalFrames; const frame = Math.min(total - 1, Math.round(time * fps)); await window.__onFrame__({ frame, time: frame / fps, progress: frame / total, fps, totalFrames: total, seed: 1 }); }, t);
    const box = await page.evaluate((id) => { const g = document.querySelector(`[data-layer-id="${id}"]`); const svg = document.querySelector('svg[data-motion-composition]'); const r = g.getBoundingClientRect(); const s = svg.getBoundingClientRect(); return [r.left - s.left, r.top - s.top, r.width, r.height, s.width]; }, icon.id);
    const png = decodePng(await page.screenshot());
    const k = png.width / box[4];
    const pad = Math.max(4, Math.round(box[2] * k * 0.15));
    const x0 = Math.round(box[0] * k), y0 = Math.round(box[1] * k), x1 = Math.round((box[0] + box[2]) * k), y1 = Math.round((box[1] + box[3]) * k);
    const ring = [];
    for (let y = Math.max(0, y0 - pad); y < Math.min(png.height, y1 + pad); y += 2) for (let x = Math.max(0, x0 - pad); x < Math.min(png.width, x1 + pad); x += 2) {
      if (x >= x0 && x < x1 && y >= y0 && y < y1) continue;
      const i = (y * png.width + x) * 4; ring.push([png.data[i], png.data[i + 1], png.data[i + 2]]);
    }
    if (!ring.length) continue;
    const bg = ring.reduce((a, c) => [a[0] + c[0], a[1] + c[1], a[2] + c[2]], [0, 0, 0]).map((v) => v / ring.length);
    const fg = luminance(icon.color);
    if (fg === null) continue;
    const ratio = contrastRatio(fg, lumRgb(bg));
    if (ratio < 3) {
      const light = lumRgb(bg) < 0.4;
      issues.push(issue('ICON_LOW_CONTRAST', 'warning', {
        scene_id: icon.scene.id, layer_id: icon.id, time_range: [t, t],
        detail: `Contraste do ícone ${ratio.toFixed(2)}:1 sobre o fundo (mínimo recomendado 3:1).`,
        repair: { kind: 'set_color', safe: false, color: light ? '#F3F4F6' : '#0B0F10', summary: `Usar ${light ? 'cor clara' : 'cor escura'} no ícone.` },
      }));
    }
  }
  return issues;
}

// ------------------------------------------------------------------ orchestration
export async function openCriticBrowser(coreRoot) {
  const playwright = createRequire(path.join(coreRoot, 'package.json'))('playwright-core');
  return playwright.chromium.launch({
    executablePath: process.env.CHROME_PATH || playwright.chromium.executablePath(),
    headless: true,
    args: ['--use-gl=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist', '--js-flags=--max-old-space-size=768'],
  });
}

export async function critiqueComposition(composition, options = {}) {
  const issues = staticCritique(composition, options);
  if (options.browser === false) return summarize(issues);
  const { html } = await compositionToMotionHtml(composition, { ...options, preview: true });
  const browser = options.browserInstance ?? await openCriticBrowser(options.coreRoot);
  try {
    const scale = Math.min(1, 540 / composition.width);
    const page = await browser.newPage({ viewport: { width: Math.round(composition.width * scale), height: Math.round(composition.height * scale) }, deviceScaleFactor: 1 });
    page.setDefaultTimeout(options.timeoutMs ?? 60_000);
    await page.setContent(html, { waitUntil: 'load' });
    await page.evaluate(async () => { await window.__MOTION_READY__; });
    issues.push(...await browserCritique(page, composition, options));
    issues.push(...await iconContrastCritique(page, composition, options.decodePng ?? decodePng));
    await page.close();
  } finally {
    if (!options.browserInstance) await browser.close();
  }
  return summarize(issues);
}

function summarize(issues) {
  const errors = issues.filter((i) => i.severity === 'error').length;
  return {
    status: errors ? 'FAIL' : issues.some((i) => i.severity === 'warning') ? 'WARN' : 'PASS',
    issues,
    note: 'Verificações determinísticas (geometria, legibilidade, timing). Não são uma avaliação estética.',
  };
}

/** Applies safe repairs, re-critiques, at most MAX_ROUNDS times. Returns the history. */
export async function critiqueAndRepair(composition, options = {}) {
  let current = composition;
  const applied = [];
  let report = await critiqueComposition(current, options);
  for (let round = 0; round < MAX_ROUNDS; round++) {
    const safeOnes = report.issues.filter((i) => i.repair?.safe);
    if (!safeOnes.length) break;
    for (const item of safeOnes) { current = applyRepair(current, item); applied.push({ round, code: item.code, layer_id: item.layer_id, repair: item.repair }); }
    report = await critiqueComposition(current, options);
  }
  return { composition: current, applied, report, pending: report.issues.filter((i) => i.repair && !i.repair.safe) };
}
