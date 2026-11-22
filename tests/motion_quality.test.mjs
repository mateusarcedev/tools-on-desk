// M18 — regressions for the defects found in the real 40 s video and the composition critic.
import nodeTest from 'node:test';
import assert from 'node:assert/strict';
import { compositionToMotionHtml, resolveShape, geometryWord, rootPresentationAttrs, SHAPE_KINDS } from '../scripts/motion_composition_adapter.mjs';
import { staticCritique, applyRepair, critiqueComposition, critiqueAndRepair, contrastRatio, safeAreaFor, MAX_ROUNDS } from '../scripts/motion_critic.mjs';
import { coreRoot, decodePng, detectRealTools, openBrowser } from './helpers/motion_test_kit.mjs';

const coreSkip = !coreRoot ? 'MOTION runtime not found (set MOTION_RUNTIME_DIR)' : false;
const skipReason = await detectRealTools();
const realSkip = skipReason && process.env.MOTION_PARITY_REQUIRED !== '1' ? skipReason : false;
const unit = (name, fn) => nodeTest(name, fn);
const core = (name, fn) => nodeTest(name, { skip: coreSkip }, fn);
const real = (name, fn) => nodeTest(name, { skip: realSkip, timeout: 240_000 }, fn);

const L = (id, type, extra = {}) => ({ id, layer_type: type, name: id, content: '', start_time: 0, duration_sec: 4, x: 0.1, y: 0.1, width: 0.8, height: 0.2, opacity: 1, scale: 1, rotation: 0, color: '#F3F4F6', z_index: 1, ...extra });
const C = (layers, extra = {}) => ({ id: 'q', title: 'q', width: 540, height: 960, fps: 20, duration_sec: 4, background_color: '#0B0F10', scenes: [{ id: 's1', title: 's1', start_time: 0, duration_sec: 4, layers }], ...extra });

// Reduced fixture of the real project 008e24c4 ("ALIENS NO BRASIL"): the agent wrote x/y as centres.
const REAL_CENTER_LAYERS = [
  L('s1_bg', 'gradient', { x: 0.5, y: 0.5, width: 1, height: 1, gradient: { type: 'linear', angle: 90, stops: [{ color: '#05070D', position: 0 }, { color: '#1B1F3A', position: 1 }] } }),
  L('s1_title', 'text', { x: 0.5, y: 0.46, width: 0.86, height: 0.3, font_size: 70, text_align: 'center', content: 'ALIENS NO BRASIL', z_index: 3 }),
  L('s1_cta', 'text', { x: 0.5, y: 0.72, width: 0.8, height: 0.1, font_size: 28, text_align: 'center', content: 'Comente o que você pensa', z_index: 3 }),
];

// ---------------------------------------------------------------- shapes
unit('shape geometry words are geometry, never visible text', () => {
  for (const [word, kind] of [['circle', 'circle'], ['rectangle', 'rectangle'], ['ring', 'ring'], ['ellipse', 'ellipse'], ['rounded rectangle', 'rounded_rectangle'], ['pill', 'pill'], ['line', 'line']]) {
    assert.equal(geometryWord(word), kind);
    const s = resolveShape({ id: word, layer_type: 'shape', content: word });
    assert.deepEqual([s.kind, s.label], [kind, ''], word);
  }
  assert.equal(resolveShape({ id: 'c', layer_type: 'circle', content: 'circle' }).label, '');
  assert.equal(resolveShape({ id: 'b', layer_type: 'badge', content: 'NOVO' }).label, 'NOVO', 'badges keep their label');
  assert.equal(resolveShape({ id: 'x', layer_type: 'shape', content: 'glow', component_data: { shape: 'ellipse', label: 'Promo' } }).label, 'Promo');
  assert.throws(() => resolveShape({ id: 'z', layer_type: 'shape', component_data: { shape: 'star' } }), (e) => e.code === 'UNSUPPORTED_SHAPE');
  assert.ok(SHAPE_KINDS.has('ring'));
});

core('rendered shapes contain the right geometry and no geometry-name text', async () => {
  const layers = ['rectangle', 'circle', 'ellipse', 'ring', 'pill', 'line'].map((w, i) => L(`s-${w}`, 'shape', { content: w, background_color: '#15F5BA', y: 0.05 + i * 0.15, height: 0.1 }));
  layers.push(L('legacy-text', 'shape', { content: 'Texto antigo', y: 0.92, height: 0.05 }));
  const { html, manifest } = await compositionToMotionHtml(C(layers), { coreRoot });
  for (const w of ['rectangle', 'circle', 'ellipse', 'ring', 'pill', 'line']) {
    assert.doesNotMatch(html, new RegExp(`>${w}</text>`), `${w} must not be printed`);
  }
  assert.match(html, /data-shape-kind="ring"[^>]*><circle[^>]*fill="none"/);
  assert.match(html, /data-shape-kind="ellipse"[^>]*><ellipse/);
  assert.match(html, /data-shape-kind="line"[^>]*><line/);
  assert.ok(manifest.diagnostics.some((d) => d.code === 'SHAPE_CONTENT_IGNORED' && d.layer_id === 'legacy-text'));
});

// ---------------------------------------------------------------- icons
unit('root presentation attributes are carried over (icons were black-filled)', () => {
  assert.equal(rootPresentationAttrs('<svg viewBox="0 0 24 24" fill="none" stroke="#15F5BA" stroke-width="2" stroke-linecap="round">'), ' fill="none" stroke="#15F5BA" stroke-width="2" stroke-linecap="round"');
});

core('lucide icons keep stroke colour and fill="none" in the composition', async () => {
  const { html } = await compositionToMotionHtml(C([L('icon', 'icon', { content: 'lucide:user', color: '#FF8800', width: 0.2, height: 0.2 })]), { coreRoot });
  assert.match(html, /data-motion-icon="lucide:user"[^>]*fill="none"[^>]*stroke="#FF8800"/);
});

unit('contrast ratio follows WCAG', () => {
  assert.ok(Math.abs(contrastRatio(1, 0) - 21) < 1e-9);
  assert.equal(contrastRatio(0.5, 0.5), 1);
});

// ---------------------------------------------------------------- static critic
unit('safe area defaults to 6% and is configurable', () => {
  assert.deepEqual(safeAreaFor(C([])), { x: 0.06, y: 0.06, left: 0.06, right: 0.94, top: 0.06, bottom: 0.94 });
  assert.equal(safeAreaFor(C([], { safe_area: { x: 0.1, y: 0.08 } })).right, 0.9);
});

unit('the real failure is detected: x/y used as centres (ANCHOR_AS_CENTER) and repaired only with approval', () => {
  const comp = C(REAL_CENTER_LAYERS);
  const anchor = staticCritique(comp).find((i) => i.code === 'ANCHOR_AS_CENTER');
  assert.ok(anchor, 'detected');
  assert.equal(anchor.repair.safe, false, 'moves every layer: needs approval');
  const fixed = applyRepair(comp, anchor);
  const t = fixed.scenes[0].layers.find((l) => l.id === 's1_title');
  assert.deepEqual([t.x, t.y], [0.07, 0.31]);
  assert.deepEqual(fixed.scenes[0].layers[0].x, 0, 'background covers the whole frame again');
  assert.equal(staticCritique(fixed).some((i) => i.code === 'ANCHOR_AS_CENTER'), false);
  assert.equal(comp.scenes[0].layers[1].x, 0.5, 'pure: input untouched');
});

unit('anchor repair also shifts x/y keyframes', () => {
  const comp = C([L('a', 'text', { x: 0.5, y: 0.5, width: 0.8, height: 0.2, tracks: [{ property: 'x', keyframes: [{ time: 0, value: 0.5 }, { time: 1, value: 0.6 }], easing: 'linear' }] }), L('bg', 'gradient', { x: 0.5, y: 0.5, width: 1, height: 1, gradient: { type: 'linear', angle: 0, stops: [{ color: '#000000', position: 0 }, { color: '#111111', position: 1 }] } })]);
  const fixed = applyRepair(comp, staticCritique(comp).find((i) => i.code === 'ANCHOR_AS_CENTER'));
  assert.deepEqual(fixed.scenes[0].layers[0].tracks[0].keyframes.map((k) => k.value), [0.1, 0.2]);
});

unit('legacy shape labels are repaired safely; timing gaps and plan divergence are reported', () => {
  const comp = C([L('s4_glow', 'shape', { content: 'circle', duration_sec: 1 }), L('t', 'text', { content: 'Oi', start_time: 2.5, duration_sec: 1.5 })], { fidelity: [{ scope: 'scene', id: 's1', instruction: 'câmera orbit', status: 'unsupported', detail: 'x' }] });
  const issues = staticCritique(comp);
  const shape = issues.find((i) => i.code === 'SHAPE_LABEL');
  assert.equal(shape.repair.safe, true);
  assert.deepEqual(applyRepair(comp, shape).scenes[0].layers[0].component_data, { shape: 'circle' });
  assert.ok(issues.some((i) => i.code === 'TIMING_GAP' && i.time_range[0] === 1 && i.time_range[1] === 2.5));
  assert.ok(issues.some((i) => i.code === 'PLAN_DIVERGENCE'));
});

unit('text boxes outside the safe area: small overflow is a safe nudge, large overflow needs approval', () => {
  const small = staticCritique(C([L('t', 'text', { x: 0.04, width: 0.8, content: 'x' })])).find((i) => i.code === 'TEXT_BOX_OUTSIDE_SAFE_AREA');
  assert.equal(small.repair.safe, true);
  assert.equal(small.repair.x, 0.06);
  const big = staticCritique(C([L('t', 'text', { x: 0.3, width: 0.8, content: 'x' })])).find((i) => i.code === 'TEXT_BOX_OUTSIDE_SAFE_AREA');
  assert.equal(big.repair.safe, false);
});

// ---------------------------------------------------------------- browser critic
real('text layout wraps and fits inside the box with the effective font; clipping is measured', async () => {
  const long = 'Você acredita em aliens no Brasil de verdade?';
  const comp = C([L('bg', 'gradient', { x: 0, y: 0, width: 1, height: 1, gradient: { type: 'linear', angle: 0, stops: [{ color: '#05070D', position: 0 }, { color: '#1B1F3A', position: 1 }] } }),
    L('q', 'text', { content: long, font_size: 88, text_align: 'center', x: 0.08, y: 0.4, width: 0.84, height: 0.3 })]);
  const browser = await openBrowser();
  try {
    const page = await browser.newPage({ viewport: { width: 540, height: 960 } });
    const { html } = await compositionToMotionHtml(comp, { coreRoot, preview: true });
    await page.setContent(html, { waitUntil: 'load' });
    await page.evaluate(async () => { await window.__MOTION_READY__; await window.__onFrame__({ frame: 40, time: 2, progress: 0.5, fps: 20, totalFrames: 80, seed: 1 }); });
    const info = await page.evaluate(() => { const t = document.querySelector('[data-motion-text-layer="q"]'); const r = t.getBoundingClientRect(); return { lines: Number(t.getAttribute('data-lines')), fit: Number(t.getAttribute('data-fit-scale')), left: r.left, right: r.right, text: Array.from(t.querySelectorAll('tspan')).map((n) => n.textContent).join(' ') }; });
    assert.ok(info.lines >= 2, `wrapped (${info.lines} lines)`);
    assert.equal(info.text, long, 'no word lost');
    assert.ok(info.left >= 540 * 0.08 - 1 && info.right <= 540 * 0.92 + 1, `inside its box: ${info.left}–${info.right}`);
  } finally { await browser.close(); }
  const report = await critiqueComposition(comp, { coreRoot, decodePng });
  assert.equal(report.issues.filter((i) => i.code === 'TEXT_CLIPPED').length, 0);
});

real('critic: clipped text before the anchor repair, none after; bounded safe-repair loop', async () => {
  const comp = C(REAL_CENTER_LAYERS);
  const before = await critiqueComposition(comp, { coreRoot, decodePng });
  assert.equal(before.status, 'FAIL');
  assert.ok(before.issues.filter((i) => i.code === 'TEXT_CLIPPED').length >= 2, JSON.stringify(before.issues.map((i) => i.code)));
  const fixed = applyRepair(comp, before.issues.find((i) => i.code === 'ANCHOR_AS_CENTER'));
  const result = await critiqueAndRepair(fixed, { coreRoot, decodePng });
  assert.equal(result.report.issues.filter((i) => i.code === 'TEXT_CLIPPED').length, 0);
  assert.ok(result.applied.every((a) => a.round < MAX_ROUNDS));
});

real('animated transforms and camera are measured along the timeline; transitions are exempt', async () => {
  const comp = C([
    L('bg', 'gradient', { x: 0, y: 0, width: 1, height: 1, gradient: { type: 'linear', angle: 0, stops: [{ color: '#05070D', position: 0 }, { color: '#1B1F3A', position: 1 }] } }),
    L('mover', 'text', { content: 'Sai da tela', font_size: 40, x: 0.1, y: 0.4, width: 0.8, height: 0.1, tracks: [{ property: 'x', keyframes: [{ time: 0, value: 0.1 }, { time: 1, value: 0.7 }], easing: 'linear' }] }),
  ]);
  comp.scenes[0].transition_in = { kind: 'slide_left', duration_sec: 0.5, easing: 'outCubic' };
  const report = await critiqueComposition(comp, { coreRoot, decodePng });
  const clipped = report.issues.find((i) => i.code === 'TEXT_CLIPPED' && i.layer_id === 'mover');
  assert.ok(clipped, 'track pushes the text off the frame late in the timeline');
  assert.ok(clipped.time_range[0] > 0.5, `not flagged during the slide-in transition (${clipped.time_range})`);
});

real('empty intervals: flagged when unexpected, not during transitions or intentional empty scenes', async () => {
  const bg = L('bg', 'gradient', { x: 0, y: 0, width: 1, height: 1, gradient: { type: 'linear', angle: 0, stops: [{ color: '#05070D', position: 0 }, { color: '#1B1F3A', position: 1 }] } });
  const comp = C([bg, L('t', 'text', { content: 'Olá', start_time: 0, duration_sec: 1.2 })]);
  const report = await critiqueComposition(comp, { coreRoot, decodePng });
  const empty = report.issues.find((i) => i.code === 'EMPTY_INTERVAL');
  assert.ok(empty && empty.time_range[0] >= 1.2, JSON.stringify(report.issues));
  const intentional = C([bg, L('t', 'text', { content: 'Olá', start_time: 0, duration_sec: 1.2 })]);
  intentional.scenes[0].intentional_empty = true;
  assert.equal((await critiqueComposition(intentional, { coreRoot, decodePng })).issues.some((i) => i.code === 'EMPTY_INTERVAL'), false);
});

real('icon contrast is measured against the real pixels behind the icon', async () => {
  const comp = C([L('bg', 'shape', { content: '', x: 0, y: 0, width: 1, height: 1, background_color: '#0B0F10', border_radius: 0 }),
    L('dark', 'icon', { content: 'lucide:user', color: '#111111', x: 0.1, y: 0.1, width: 0.2, height: 0.12 }),
    L('light', 'icon', { content: 'lucide:user', color: '#F3F4F6', x: 0.6, y: 0.1, width: 0.2, height: 0.12 })]);
  const report = await critiqueComposition(comp, { coreRoot, decodePng });
  const low = report.issues.filter((i) => i.code === 'ICON_LOW_CONTRAST').map((i) => i.layer_id);
  assert.deepEqual(low, ['dark']);
  assert.equal(report.issues.find((i) => i.code === 'ICON_LOW_CONTRAST').repair.color, '#F3F4F6');
});
