import nodeTest from 'node:test';
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { mkdtemp, mkdir, readFile, rm, symlink, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { compositionToMotionHtml } from '../scripts/motion_composition_adapter.mjs';

// The adapter needs the managed @technomanceer/motion-core 1.1.1 runtime laid out as
// <MOTION_RUNTIME_DIR>/node_modules/@technomanceer/motion-core. See docs/motion-runtime-testing.md.
// Without it these tests are skipped (with a reason); set MOTION_RUNTIME_REQUIRED=1 in CI to fail instead.
const coreRoot = process.env.MOTION_RUNTIME_DIR;
const coreAvailable = Boolean(coreRoot)
  && existsSync(path.resolve(coreRoot, 'node_modules/@technomanceer/motion-core/package.json'));
const skip = !coreAvailable && process.env.MOTION_RUNTIME_REQUIRED !== '1'
  ? 'MOTION Core runtime not found (set MOTION_RUNTIME_DIR)'
  : false;
const test = (name, fn) => nodeTest(name, { skip }, fn);

function composition(layers = []) {
  return {
    id: 'scene-graph-test', title: 'Scene Graph Test', width: 640, height: 360,
    fps: 30, duration_sec: 2, background_color: '#0B0F10',
    scenes: [{ id: 'scene-1', title: 'Scene 1', start_time: 0, duration_sec: 2, layers }],
  };
}

function layer(layer_type, overrides = {}) {
  return {
    id: 'layer-1', layer_type, name: 'Layer', content: 'Hello <MOTION>',
    start_time: 0, duration_sec: 2, x: 0.1, y: 0.2, width: 0.6, height: 0.3,
    opacity: 1, scale: 1, rotation: 0, color: '#15F5BA', z_index: 1,
    ...overrides,
  };
}

test('serializes editable text, shapes, gradients, and deterministic Core animation imports', async () => {
  const result = await compositionToMotionHtml(composition([
    layer('text', { id: 'headline', content: '<script>alert(1)</script>' }),
    layer('shape', { id: 'card', background_color: '#141A1C', border_radius: 18 }),
    layer('gradient', { id: 'gradient', gradient: { type: 'linear', angle: 45, stops: [
      { color: '#15F5BA', position: 0 }, { color: '#076B39', position: 1 },
    ] } }),
  ]), { coreRoot });

  assert.match(result.html, /@technomanceer\/motion-core\/frame/);
  assert.match(result.html, /@technomanceer\/motion-core\/svg-motion/);
  assert.match(result.html, /createMotionDriver/);
  assert.match(result.html, /createSvgMotion/);
  assert.match(result.html, /&lt;script&gt;alert\(1\)&lt;\/script&gt;/);
  assert.match(result.html, /linearGradient/);
  assert.deepEqual(result.manifest.layerIds, ['headline', 'card', 'gradient']);
});

test('resolves real image assets within the project asset root and embeds a deterministic data URL', async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'motion-adapter-assets-'));
  try {
    const assetRoot = path.join(root, 'assets');
    await mkdir(assetRoot);
    const imagePath = path.join(assetRoot, 'screen.png');
    const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/lT8AAAAASUVORK5CYII=', 'base64');
    await writeFile(imagePath, png);
    const result = await compositionToMotionHtml(composition([
      layer('screenshot', { id: 'shot', asset_id: 'screen-1', content: '' }),
    ]), { coreRoot, assetRoot, assets: [{ id: 'screen-1', file_path: imagePath }] });

    assert.match(result.html, /data:image\/png;base64,/);
    assert.equal(result.manifest.assets[0].id, 'screen-1');
    assert.equal(result.manifest.assets[0].sha256.length, 64);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('rejects asset traversal, symlink escape, remote URLs, and missing image mappings', async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'motion-adapter-boundary-'));
  try {
    const assetRoot = path.join(root, 'assets');
    const outside = path.join(root, 'outside.png');
    await mkdir(assetRoot);
    await writeFile(outside, Buffer.from('image'));
    await symlink(outside, path.join(assetRoot, 'linked.png'));
    for (const filePath of [outside, path.join(assetRoot, '..', 'outside.png'), path.join(assetRoot, 'linked.png'), 'https://example.invalid/screen.png']) {
      await assert.rejects(compositionToMotionHtml(composition([
        layer('image', { asset_id: 'asset-1', content: '' }),
      ]), { coreRoot, assetRoot, assets: [{ id: 'asset-1', file_path: filePath }] }), /asset|caminho|URL|seguro|raiz/i);
    }
    await assert.rejects(compositionToMotionHtml(composition([
      layer('image', { asset_id: 'missing', content: '' }),
    ]), { coreRoot, assetRoot }), /asset|mapeado/i);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('uses and validates MOTION Core reusable components for matching Scene Graph layers', async () => {
  const result = await compositionToMotionHtml(composition([
    layer('component', { component_type: 'animated-counter', component_data: { label: 'Big O', from: 1, value: 64, suffix: ' operations' } }),
    layer('chart', { id: 'array-chart', content: '', component_data: { items: [1, 2, 3, 4] } }),
  ]), { coreRoot });

  assert.match(result.html, /data-motion-component="animated-counter"/);
  assert.match(result.html, /motion-counter-value/);
  assert.match(result.html, /createMotionDriver/);
  assert.match(result.html, /data-chart-value/);
});

test('rejects unknown layer and component types as structured adapter errors', async () => {
  await assert.rejects(compositionToMotionHtml(composition([
    layer('particles', { id: 'unsupported' }),
  ]), { coreRoot }), (error) => error.code === 'UNSUPPORTED_LAYER' && /particles/.test(error.message));

  await assert.rejects(compositionToMotionHtml(composition([
    layer('component', { component_type: 'invented-widget', component_data: {} }),
  ]), { coreRoot }), (error) => error.code === 'UNSUPPORTED_COMPONENT' && /invented-widget/.test(error.message));
});

test('renders legacy component ids on native layers with a diagnostic and still rejects unknown ids', async () => {
  const legacy = await compositionToMotionHtml(composition([
    layer('text', { id: 'old-grid', content: 'Legacy title', component_type: 'animatedgrid' }),
    layer('component', { id: 'new-counter', component_type: 'animated-counter', component_data: { label: 'ok', from: 0, value: 1 } }),
  ]), { coreRoot });
  assert.match(legacy.html, /data-motion-text-layer="old-grid"/);
  assert.match(legacy.html, /data-motion-component="animated-counter"/);
  assert.equal(legacy.manifest.diagnostics.length, 1);
  assert.equal(legacy.manifest.diagnostics[0].code, 'LEGACY_COMPONENT_RENDERED_NATIVELY');
  assert.equal(legacy.manifest.components.length, 1, 'only the Core component is registered');

  await assert.rejects(compositionToMotionHtml(composition([
    layer('text', { id: 'bad', component_type: 'invented-widget' }),
  ]), { coreRoot }), (error) => error.code === 'UNSUPPORTED_COMPONENT' && /invented-widget/.test(error.message));

  // A legacy id on a "component" layer has no native rendering: structured error.
  await assert.rejects(compositionToMotionHtml(composition([
    layer('component', { id: 'bad2', component_type: 'animatedgrid', component_data: {} }),
  ]), { coreRoot }), (error) => error.code === 'UNSUPPORTED_COMPONENT');
});

test('image-reveal uses only approved assets and never loads paths or external URLs', async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'motion-adapter-reveal-'));
  try {
    const assetRoot = path.join(root, 'assets');
    await mkdir(assetRoot);
    const imagePath = path.join(assetRoot, 'photo.png');
    await writeFile(imagePath, Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/lT8AAAAASUVORK5CYII=', 'base64'));
    const reveal = (overrides = {}) => layer('component', { id: 'reveal', component_type: 'image-reveal', component_data: { alt: 'Foto' }, ...overrides });

    const ok = await compositionToMotionHtml(composition([reveal({ asset_id: 'photo-1' })]), { coreRoot, assetRoot, assets: [{ id: 'photo-1', file_path: imagePath }] });
    assert.match(ok.html, /data:image\/png;base64,/);
    assert.doesNotMatch(ok.html, /asset:photo-1/, 'the placeholder must not leak into the output');
    assert.equal(ok.manifest.components[0].component, 'image-reveal');
    assert.equal(ok.manifest.assets[0].id, 'photo-1');

    // No asset mapped: structured error, not a silently blank component.
    await assert.rejects(compositionToMotionHtml(composition([reveal()]), { coreRoot, assetRoot, assets: [] }),
      (error) => error.code === 'ASSET_NOT_MAPPED' && /layer reveal/.test(error.message));
    // A path or URL in component_data.src is ignored for loading (CSP would block it): still needs an asset.
    await assert.rejects(compositionToMotionHtml(composition([reveal({ component_data: { src: 'https://example.invalid/x.png' } })]), { coreRoot, assetRoot, assets: [] }),
      (error) => error.code === 'ASSET_NOT_MAPPED');
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('preview mode embeds the Core modules, needs no import map and keeps the export identical otherwise', async () => {
  const layers = [layer('shape', { id: 'card', background_color: '#141A1C' }), layer('component', { id: 'counter', component_type: 'animated-counter', component_data: { label: 'x', from: 0, value: 3 } })];
  const exported = await compositionToMotionHtml(composition(layers), { coreRoot });
  const preview = await compositionToMotionHtml(composition(layers), { coreRoot, preview: true });
  assert.match(exported.html, /from '@technomanceer\/motion-core\/frame'/);
  assert.doesNotMatch(preview.html, /from '@technomanceer\/motion-core/);
  assert.match(preview.html, /__MOTION_DRIVEN__=true/);
  assert.match(preview.html, /createMotionDriver/);
  assert.doesNotMatch(preview.html, /<\/script>[^<]*\*\//, 'embedded sources must not close the script block');
  assert.deepEqual(preview.manifest.components.map((c) => c.component), exported.manifest.components.map((c) => c.component));
  assert.deepEqual(preview.manifest.layerIds, exported.manifest.layerIds);
});

test('adapter CLI preview action reports PASS with the used components and FAIL with the structured code', async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'motion-cli-preview-'));
  const cli = path.resolve('scripts/motion_adapter_cli.mjs');
  const exec = promisify(execFile);
  try {
    const runPreview = async (layers, name) => {
      const input = path.join(root, `${name}.json`); const out = path.join(root, `${name}.html`);
      await writeFile(input, JSON.stringify({ source: { scene_graph: composition(layers) }, assets: [], asset_roots: [] }));
      const { stdout } = await exec(process.execPath, [cli, 'preview', coreRoot, input, out]);
      return { report: JSON.parse(stdout.trim().split('\n').at(-1)), out };
    };
    const ok = await runPreview([layer('component', { id: 'c1', component_type: 'data-callout', component_data: { value: '1', label: 'a', detail: 'b' } })], 'ok');
    assert.equal(ok.report.status, 'PASS');
    assert.deepEqual(ok.report.components, ['data-callout']);
    assert.match(await readFile(ok.out, 'utf8'), /__MOTION_DRIVEN__/);

    const unknown = await runPreview([layer('component', { id: 'c2', component_type: 'invented-widget', component_data: {} })], 'unknown');
    assert.equal(unknown.report.status, 'FAIL');
    assert.equal(unknown.report.code, 'UNSUPPORTED_COMPONENT');
    assert.match(unknown.report.message, /invented-widget/);
    assert.equal(unknown.report.layerId, 'c2');

    const invalid = await runPreview([layer('component', { id: 'c3', component_type: 'animated-counter', component_data: { value: 'not-a-number' } })], 'invalid');
    assert.equal(invalid.report.status, 'FAIL');
    assert.equal(invalid.report.code, 'INVALID_COMPONENT_CONFIG');
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('adapter CLI composition action prints one readable [CODE] line on failure, not a stack trace', async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'motion-cli-composition-'));
  const exec = promisify(execFile);
  try {
    const input = path.join(root, 'in.json');
    const bad = composition([layer('component', { id: 'c', component_type: 'invented-widget', component_data: {} })]);
    await writeFile(input, JSON.stringify({ source: { scene_graph: bad }, assets: [], asset_roots: [] }));
    await assert.rejects(exec(process.execPath, [path.resolve('scripts/motion_adapter_cli.mjs'), 'composition', coreRoot, input, path.join(root, 'o.html'), path.join(root, 'm.json')]), (error) => {
      assert.equal(error.code, 1);
      assert.match(error.stderr.trim(), /^\[UNSUPPORTED_COMPONENT\] /);
      assert.doesNotMatch(error.stderr, /\n\s+at /, 'no stack trace');
      return true;
    });
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('every effect the local plan generator can emit is mappable (no offline plan fails at export)', async () => {
  // fade_in, slide_up, slide_right, zoom_in, scale_in, spring: the presets used by MotionDirector.
  for (const effect of ['fade_in', 'slide_up', 'slide_right', 'zoom_in', 'scale_in', 'spring']) {
    const result = await compositionToMotionHtml(composition([
      layer('text', { id: 'h', animation: { effect, easing: 'spring', duration_sec: 0.5, delay_sec: 0 } }),
    ]), { coreRoot });
    assert.equal(result.manifest.timeline.length, 1, effect);
  }
});

test('slide_down/left/right map to the Core translate effect; move_* stays an explicit unsupported error', async () => {
  for (const effect of ['slide_down', 'slide_left', 'slide_right']) {
    const result = await compositionToMotionHtml(composition([
      layer('text', { id: 'headline', animation: { effect, easing: 'ease_out', duration_sec: 0.5, delay_sec: 0 } }),
    ]), { coreRoot });
    const entry = result.manifest.timeline.find((t) => t.effect === 'translate');
    assert.ok(entry, `${effect} produces a translate timeline entry`);
    assert.notDeepEqual(entry.from, [0, 0]);
    assert.deepEqual(entry.to, [0, 0]);
  }
  await assert.rejects(compositionToMotionHtml(composition([
    layer('text', { id: 'x', animation: { effect: 'move_right', easing: 'linear', duration_sec: 0.5, delay_sec: 0 } }),
  ]), { coreRoot }), (error) => error.code === 'UNSUPPORTED_ANIMATION' && /move_right/.test(error.message));
});

test('sanitizes inline SVG through MOTION Core and rejects active or remote content', async () => {
  const result = await compositionToMotionHtml(composition([
    layer('svg', { content: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M0 0L10 10" stroke="#15F5BA"/></svg>' }),
  ]), { coreRoot });
  assert.match(result.html, /data-inline-svg/);
  await assert.rejects(compositionToMotionHtml(composition([
    layer('svg', { content: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><script>alert(1)</script></svg>' }),
  ]), { coreRoot }), /SVG|unsafe|seguro|script/i);
});
