// M17 — inline SVG contract: the real failing payload (s1_grid), every malformed/unsafe shape,
// deterministic generators, collect-all validation, and a real preview + export with SVG layers.
import nodeTest from 'node:test';
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { promisify } from 'node:util';
import { compositionToMotionHtml, generateSvg, validateComposition, SVG_GENERATORS, MAX_INLINE_SVG_BYTES } from '../scripts/motion_composition_adapter.mjs';
import { coreRoot, decodePng, detectRealTools, diff, motionCli, openBrowser, readPng, run } from './helpers/motion_test_kit.mjs';

const exec = promisify(execFile);
const coreSkip = !coreRoot ? 'MOTION runtime not found (set MOTION_RUNTIME_DIR)' : false;
const skipReason = await detectRealTools();
const realSkip = skipReason && process.env.MOTION_PARITY_REQUIRED !== '1' ? skipReason : false;
const unit = (name, fn) => nodeTest(name, { skip: coreSkip }, fn);

// Reduced, safe fixture of the real project (layer ids, geometry, animation and the exact kind of
// content the planner sent: prose descriptions in `content` of svg layers).
const REAL_LAYERS = [
  { id: 's1_grid', name: 'Grid 3D em perspectiva', content: 'Perspective neon grid floor: thin cyan lines receding to a central vanishing point, fading toward the horizon' },
  { id: 's3_particles', name: 'Partículas', content: 'Floating particle field: small glowing dots drifting upward' },
  { id: 's4_orbit', name: 'Órbitas', content: 'Two tilted elliptical orbits crossing behind the logo' },
];
const VALID = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><rect x="10" y="10" width="80" height="80" fill="#FF3366"/></svg>';

function svgLayer(id, extra = {}) {
  return {
    id, layer_type: 'svg', name: id, content: VALID, start_time: 0, duration_sec: 3,
    x: 0.05, y: 0.55, width: 0.9, height: 0.4, opacity: 1, scale: 1, rotation: 0, color: '#00D1FF', z_index: 1, ...extra,
  };
}
function comp(layers, w = 360, h = 640, fps = 20) {
  return { id: 'svg-test', title: 'SVG', width: w, height: h, fps, duration_sec: 3, background_color: '#0B0F10',
    scenes: [{ id: 's1', title: 'S1', start_time: 0, duration_sec: 3, layers }] };
}
const rejectsWith = async (layer, code) => {
  await assert.rejects(compositionToMotionHtml(comp([layer]), { coreRoot }), (e) => {
    assert.equal(e.code, code, `${e.code}: ${e.message}`);
    assert.match(e.message, new RegExp(layer.id));
    assert.equal(e.details?.layerId, layer.id);
    return true;
  });
};

unit('real s1_grid payload: prose in an svg layer is SVG_NOT_MARKUP, and validation reports all 3 layers', async () => {
  await rejectsWith(svgLayer('s1_grid', { content: REAL_LAYERS[0].content }), 'SVG_NOT_MARKUP');
  const report = await validateComposition(comp(REAL_LAYERS.map((l) => svgLayer(l.id, l))), { coreRoot });
  assert.equal(report.status, 'FAIL');
  assert.deepEqual(report.issues.map((i) => [i.code, i.layer_id]), REAL_LAYERS.map((l) => ['SVG_NOT_MARKUP', l.id]));
  assert.ok(report.issues.every((i) => i.recovery.includes('generate_svg') && i.recovery.includes('remove_layer')));
});

unit('valid inline SVG passes through the Core sanitizer', async () => {
  const { html } = await compositionToMotionHtml(comp([svgLayer('ok')]), { coreRoot });
  assert.match(html, /data-inline-svg="ok"/);
  const bom = await compositionToMotionHtml(comp([svgLayer('bom', { content: `﻿\n  <?xml version="1.0"?>${VALID}\n` })]), { coreRoot });
  assert.match(bom.html, /data-inline-svg="bom"/);
});

unit('malformed shapes are rejected with precise codes (no stripping to force validity)', async () => {
  const cases = [
    ['md', '```svg\n' + VALID + '\n```', 'SVG_MARKDOWN'],
    ['before', `Aqui está: ${VALID}`, 'SVG_TEXT_BEFORE_ROOT'],
    ['datauri', 'data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=', 'SVG_DATA_URI'],
    ['escaped', VALID.replace(/</g, '&lt;').replace(/>/g, '&gt;'), 'SVG_ESCAPED'],
    ['jsonstr', JSON.stringify(VALID), 'SVG_ESCAPED'],
    ['trunc', VALID.slice(0, 60), 'SVG_TRUNCATED'],
    ['empty', '   ', 'SVG_MISSING'],
    ['broken', '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect x="1" y=</svg>', 'SVG_MALFORMED'],
    ['huge', `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><!--${'x'.repeat(MAX_INLINE_SVG_BYTES)}--></svg>`, 'SVG_TOO_LARGE'],
  ];
  for (const [id, content, code] of cases) await rejectsWith(svgLayer(id, { content }), code);
});

unit('scripts, event handlers and external resources stay rejected by the Core (UNSAFE_SVG)', async () => {
  const cases = [
    ['script', '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><script>alert(1)</script></svg>'],
    ['onload', '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" onload="alert(1)"><rect width="5" height="5"/></svg>'],
    ['ext', '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 10 10"><image href="https://example.com/x.png" width="10" height="10"/></svg>'],
    ['jsurl', '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><a href="javascript:alert(1)"><rect width="5" height="5"/></a></svg>'],
  ];
  for (const [id, content] of cases) await rejectsWith(svgLayer(id, { content }), 'UNSAFE_SVG');
});

unit('every deterministic generator produces Core-valid SVG; bad specs are SVG_GENERATOR_INVALID', async () => {
  for (const kind of SVG_GENERATORS) {
    const layer = svgLayer(`g-${kind}`, { content: '', component_data: { svg_generator: { kind, color: '#00D1FF' } } });
    const { html, manifest } = await compositionToMotionHtml(comp([layer]), { coreRoot });
    assert.match(html, new RegExp(`data-inline-svg="g-${kind}"`));
    assert.ok(manifest.realized.some((r) => r.feature === `svg_generator:${kind}`));
    assert.equal(generateSvg({ kind }, { id: 'x', color: '#00D1FF', width: 100, height: 40 }), generateSvg({ kind }, { id: 'x', color: '#00D1FF', width: 100, height: 40 }), 'deterministic');
  }
  await rejectsWith(svgLayer('bad', { content: '', component_data: { svg_generator: { kind: 'hologram' } } }), 'SVG_GENERATOR_INVALID');
  await rejectsWith(svgLayer('range', { content: '', component_data: { svg_generator: { kind: 'perspective_grid', lines: 9999 } } }), 'SVG_GENERATOR_INVALID');
});

unit('decorative generated layer keeps its animation (fade + y track) and geometry', async () => {
  const layer = svgLayer('s1_grid', {
    content: '', x: 0.5, y: 0.78, width: 1.4, height: 0.4, opacity: 0.35,
    component_data: { svg_generator: { kind: 'perspective_grid', color: '#00D1FF' } },
    animation: { effect: 'fade_in', easing: 'ease_out', duration_sec: 0.9, delay_sec: 0 },
    tracks: [{ property: 'y', keyframes: [{ time: 0, value: 0.84 }, { time: 1, value: 0.76 }], easing: 'ease_out' }],
  });
  const { manifest, html } = await compositionToMotionHtml(comp([layer]), { coreRoot });
  const features = manifest.realized.filter((r) => r.id === 's1_grid').map((r) => r.feature).sort();
  assert.deepEqual(features, ['entrance:fade_in', 'svg_generator:perspective_grid', 'tracks:y']);
  assert.match(html, /<g opacity="0\.35">/);
});

unit('adapter CLI: validate lists issues; composition prints one [CODE] line with the count', async () => {
  const work = await mkdtemp(path.join(os.tmpdir(), 'tod-svg-cli-'));
  try {
    const input = path.join(work, 'in.json');
    await writeFile(input, JSON.stringify({ source: { scene_graph: comp(REAL_LAYERS.map((l) => svgLayer(l.id, l))) }, assets: [], asset_roots: [] }));
    const { stdout } = await exec(process.execPath, [path.resolve('scripts/motion_adapter_cli.mjs'), 'validate', coreRoot, input]);
    const report = JSON.parse(stdout.trim());
    assert.equal(report.issues.length, 3);
    await assert.rejects(exec(process.execPath, [path.resolve('scripts/motion_adapter_cli.mjs'), 'composition', coreRoot, input, path.join(work, 'o.html'), path.join(work, 'm.json')]), (error) => {
      assert.match(error.stderr.trim(), /^\[SVG_NOT_MARKUP\] .*s1_grid.*\(\+2 outro\(s\) problema\(s\)\)$/);
      return true;
    });
  } finally { await rm(work, { recursive: true, force: true }); }
});

nodeTest('real preview + MOTION CLI export with SVG layers: MP4 valid, layer visible, no UNSAFE_SVG', { skip: realSkip, timeout: 240_000 }, async () => {
  const work = await mkdtemp(path.join(os.tmpdir(), 'tod-svg-real-'));
  let browser;
  try {
    const W = 360, H = 640, FPS = 20, FRAMES = 60;
    const grid = svgLayer('s1_grid', {
      content: '', x: 0, y: 0.55, width: 1, height: 0.45, opacity: 0.9, color: '#00D1FF',
      component_data: { svg_generator: { kind: 'perspective_grid', color: '#00D1FF', stroke_width: 4 } },
      animation: { effect: 'fade_in', easing: 'ease_out', duration_sec: 0.5, delay_sec: 0 },
      tracks: [{ property: 'y', keyframes: [{ time: 0, value: 0.6 }, { time: 1, value: 0.55 }], easing: 'ease_out' }],
    });
    const badge = svgLayer('badge', { x: 0.3, y: 0.1, width: 0.4, height: 0.2, z_index: 2 });
    const withSvg = comp([grid, badge], W, H, FPS);
    const withoutSvg = comp([], W, H, FPS);
    withoutSvg.scenes[0].layers = [{ id: 'blank', layer_type: 'shape', name: 'b', content: '', start_time: 0, duration_sec: 3, x: 0, y: 0, width: 0.01, height: 0.01, opacity: 0, scale: 1, rotation: 0, color: '#0B0F10', background_color: '#0B0F10', z_index: 0 }];

    assert.equal((await validateComposition(withSvg, { coreRoot })).status, 'PASS');
    const exported = await compositionToMotionHtml(withSvg, { coreRoot });
    const preview = await compositionToMotionHtml(withSvg, { coreRoot, preview: true });
    const htmlPath = path.join(work, 'composition.html'); const framesDir = path.join(work, 'frames');
    await writeFile(htmlPath, exported.html);
    const { stdout, stderr } = await run(process.execPath, [motionCli, 'render', 'frames', htmlPath, framesDir,
      `--frames=${FRAMES}`, `--fps=${FPS}`, `--width=${W}`, `--height=${H}`, '--seed=1'], { env: process.env, maxBuffer: 1 << 26, timeout: 200_000 });
    assert.doesNotMatch(stdout + stderr, /UNSAFE_SVG|"status":\s*"FAIL"/);
    const mp4 = path.join(work, 'svg.mp4');
    await run('ffmpeg', ['-v', 'error', '-y', '-framerate', String(FPS), '-start_number', '0', '-i', path.join(framesDir, '%04d.png'), '-c:v', 'libx264', '-crf', '18', '-pix_fmt', 'yuv420p', mp4]);
    const probe = JSON.parse((await run('ffprobe', ['-v', 'error', '-count_frames', '-select_streams', 'v:0', '-show_entries', 'stream=codec_name,width,height,nb_read_frames,pix_fmt:format=duration', '-of', 'json', mp4])).stdout);
    assert.equal(probe.streams[0].codec_name, 'h264');
    assert.equal(probe.streams[0].pix_fmt, 'yuv420p');
    assert.equal(`${probe.streams[0].width}x${probe.streams[0].height}`, `${W}x${H}`);
    assert.equal(Number(probe.streams[0].nb_read_frames), FRAMES);
    assert.ok(Math.abs(Number(probe.format.duration) - 3) < 0.05);

    // Layer presence: same frame with and without the SVG layers differs strongly.
    const blankHtml = path.join(work, 'blank.html'); const blankFrames = path.join(work, 'blank-frames');
    await writeFile(blankHtml, (await compositionToMotionHtml(withoutSvg, { coreRoot })).html);
    await run(process.execPath, [motionCli, 'render', 'frames', blankHtml, blankFrames, '--frames=1', `--fps=${FPS}`, `--width=${W}`, `--height=${H}`, '--seed=1'], { env: process.env, maxBuffer: 1 << 26, timeout: 200_000 });
    const lit = await readPng(path.join(framesDir, '0040.png'));
    const dark = await readPng(path.join(blankFrames, '0000.png'));
    assert.ok(diff(lit, dark, 24).strongFraction > 0.03, `SVG layers visible: ${JSON.stringify(diff(lit, dark, 24))}`);
    // The grid really sits in the lower part: cyan pixels below 55% height.
    let cyan = 0;
    for (let y = Math.floor(H * 0.6); y < H; y++) for (let x = 0; x < W; x++) {
      const i = (y * W + x) * 4; if (lit.data[i] < 80 && lit.data[i + 1] > 150 && lit.data[i + 2] > 180) cyan++;
    }
    assert.ok(cyan > 500, `perspective grid lines present (${cyan} cyan px)`);

    // Preview uses the same validated composition and matches the export.
    browser = await openBrowser();
    const page = await browser.newPage({ viewport: { width: W, height: H }, deviceScaleFactor: 1 });
    const errors = []; page.on('pageerror', (e) => errors.push(e.message));
    await page.setContent(preview.html, { waitUntil: 'load' });
    await page.evaluate(async () => { await window.__MOTION_READY__; });
    await page.evaluate(async (s) => { window.__MOTION__ = s; await window.__onFrame__(s); await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))); },
      { frame: 40, time: 2, progress: 40 / FRAMES, fps: FPS, totalFrames: FRAMES, seed: 1 });
    const shot = decodePng(await page.screenshot());
    const d = diff(shot, lit, 24);
    assert.ok(d.mean <= 1.5 && d.strongFraction <= 0.01, `preview vs export: ${JSON.stringify(d)}`);
    assert.deepEqual(errors, []);
  } finally {
    await browser?.close();
    await rm(work, { recursive: true, force: true });
  }
});

unit('icons are validated per layer with a lucide suggestion (second defect of the real project)', async () => {
  const icon = (id, content) => ({ id, layer_type: 'icon', name: id, content, start_time: 0, duration_sec: 3, x: 0.4, y: 0.1, width: 0.2, height: 0.1, opacity: 1, scale: 1, rotation: 0, color: '#FFFFFF', z_index: 3 });
  const report = await validateComposition(comp([icon('s2_icon_link', 'link'), icon('ok', 'lucide:user'), icon('none', 'not-an-icon-xyz')]), { coreRoot });
  assert.deepEqual(report.issues.map((i) => [i.code, i.layer_id, i.suggested_icon ?? null]), [
    ['INVALID_ICON', 's2_icon_link', 'lucide:link'],
    ['INVALID_ICON', 'none', null],
  ]);
  assert.deepEqual(report.issues[0].recovery, ['use_suggested_icon', 'remove_layer']);
});
