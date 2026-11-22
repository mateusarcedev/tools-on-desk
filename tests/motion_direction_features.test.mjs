// M16 — Motion Studio direction features realised by the adapter, verified in a real browser:
// keyframe tracks, exits, kinetic typography, scene transitions (fade/slide/wipe), camera moves,
// approved image asset. Then the export path (real MOTION CLI frames) must match the preview.
// Needs MOTION_RUNTIME_DIR (managed runtime) + pinned Chromium + ffmpeg; otherwise skipped with a
// reason (MOTION_PARITY_REQUIRED=1 turns the skip into a failure).
import nodeTest from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, rm, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { compositionToMotionHtml } from '../scripts/motion_composition_adapter.mjs';
import { coreRoot, decodePng, detectRealTools, diff, makePngDataUrl, meanLuma, motionCli, openBrowser, readPng, run } from './helpers/motion_test_kit.mjs';

const skipReason = await detectRealTools();
const skip = skipReason && process.env.MOTION_PARITY_REQUIRED !== '1' ? skipReason : false;
const coreSkip = !coreRoot ? 'MOTION runtime not found (set MOTION_RUNTIME_DIR)' : false;
const test = (name, fn) => nodeTest(name, { skip, timeout: 240_000 }, fn);

const W = 360, H = 640, FPS = 20, DURATION = 3, FRAMES = DURATION * FPS;

function composition() {
  const base = { opacity: 1, scale: 1, rotation: 0, color: '#F3F4F6', z_index: 1 };
  return {
    id: 'direction-demo', title: 'Direction features', width: W, height: H, fps: FPS, duration_sec: DURATION, background_color: '#101820',
    scenes: [
      {
        id: 's1', title: 'Abertura', start_time: 0, duration_sec: 1.5,
        camera: { kind: 'push_in', intensity: 1.5, easing: 'inOutSine' },
        transition_in: { kind: 'fade', duration_sec: 0.4, easing: 'outCubic' },
        transition_out: { kind: 'wipe_left', duration_sec: 0.4, easing: 'inOutCubic' },
        layers: [
          { ...base, id: 'bg1', layer_type: 'gradient', name: 'Fundo', content: '', start_time: 0, duration_sec: 1.5, x: 0, y: 0, width: 1, height: 1,
            gradient: { type: 'linear', angle: 90, stops: [{ color: '#1E3A5F', position: 0 }, { color: '#F59E0B', position: 1 }] } },
          { ...base, id: 'hero', layer_type: 'image', name: 'Foto aprovada', content: '', asset_id: 'img1', start_time: 0, duration_sec: 1.5, x: 0.15, y: 0.12, width: 0.7, height: 0.4, z_index: 2,
            tracks: [
              { property: 'scale', keyframes: [{ time: 0, value: 1 }, { time: 1, value: 1.25 }], easing: 'ease_in_out' },
              { property: 'x', keyframes: [{ time: 0, value: 0.15 }, { time: 1, value: 0.05 }], easing: 'linear' },
            ] },
          { ...base, id: 'title', layer_type: 'text', name: 'Título', content: 'Café fresco todo dia', font_size: 40, text_align: 'center', start_time: 0.2, duration_sec: 1.3, x: 0.08, y: 0.6, width: 0.84, height: 0.2, z_index: 3,
            text_animation: { mode: 'words', effect: 'rise', stagger_sec: 0.12, duration_sec: 0.4, easing: 'ease_out' },
            exit: { effect: 'fade_out', duration_sec: 0.3, easing: 'ease_in' } },
        ],
      },
      {
        id: 's2', title: 'Fecho', start_time: 1.5, duration_sec: 1.5,
        camera: { kind: 'pan_right', intensity: 1, easing: 'linear' },
        transition_in: { kind: 'slide_left', duration_sec: 0.4, easing: 'outCubic' },
        layers: [
          { ...base, id: 'bg2', layer_type: 'shape', name: 'Fundo 2', content: '', start_time: 0, duration_sec: 1.5, x: 0, y: 0, width: 1, height: 1, background_color: '#0F766E', border_radius: 0 },
          { ...base, id: 'badge', layer_type: 'circle', name: 'Selo', content: '', start_time: 0, duration_sec: 1.5, x: 0.3, y: 0.2, width: 0.4, height: 0.225, background_color: '#FDE68A', z_index: 2,
            animation: { effect: 'zoom_in', easing: 'spring', duration_sec: 0.5, delay_sec: 0 },
            exit: { effect: 'zoom_out', duration_sec: 0.4, easing: 'ease_in' },
            tracks: [{ property: 'rotation', keyframes: [{ time: 0, value: 0 }, { time: 1, value: 30 }], easing: 'linear' }] },
          { ...base, id: 'cta', layer_type: 'text', name: 'Chamada', content: 'Visite a loja', font_size: 36, text_align: 'center', start_time: 0.3, duration_sec: 1.2, x: 0.1, y: 0.62, width: 0.8, height: 0.12, z_index: 3,
            text_animation: { mode: 'chars', effect: 'pop', stagger_sec: 0.03, duration_sec: 0.3, easing: 'outBack' } },
        ],
      },
    ],
  };
}

async function fixture(work) {
  const assetRoot = path.join(work, 'assets'); await mkdir(assetRoot, { recursive: true });
  const assetFile = path.join(assetRoot, 'foto.png');
  await writeFile(assetFile, Buffer.from(makePngDataUrl(160).split(',')[1], 'base64'));
  return { coreRoot, assetRoot, assets: [{ id: 'img1', name: 'foto.png', file_path: assetFile }] };
}

async function seekTime(page, t) {
  const frame = Math.min(FRAMES - 1, Math.round(t * FPS));
  await page.evaluate(async (state) => {
    window.__MOTION__ = state;
    await window.__onFrame__(state);
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  }, { frame, time: frame / FPS, progress: frame / FRAMES, fps: FPS, totalFrames: FRAMES, seed: 1 });
}

const attr = (page, selector, name) => page.evaluate(([s, n]) => document.querySelector(s)?.getAttribute(n), [selector, name]);
const scaleOf = (transform) => Number(/scale\(([-\d.]+)\)/.exec(transform ?? '')?.[1] ?? NaN);

nodeTest('manifest records every realised direction feature (plan ↔ composition contract)', { skip: coreSkip }, async () => {
  const work = await mkdtemp(path.join(os.tmpdir(), 'tod-dir-'));
  try {
    const { manifest } = await compositionToMotionHtml(composition(), await fixture(work));
    const realized = manifest.realized.map((r) => `${r.id}:${r.feature}`).sort();
    assert.deepEqual(realized, [
      'badge:entrance:zoom_in', 'badge:exit:zoom_out', 'badge:tracks:rotation',
      'cta:text_animation:chars:pop',
      'hero:tracks:scale,x',
      's1:camera:push_in', 's1:transition_in:fade', 's1:transition_out:wipe_left',
      's2:camera:pan_right', 's2:transition_in:slide_left',
      'title:exit:fade_out', 'title:text_animation:words:rise',
    ].sort());
    assert.equal(manifest.assets.length, 1, 'the approved image is embedded');
  } finally { await rm(work, { recursive: true, force: true }); }
});

nodeTest('unsupported direction instructions fail with structured codes (never rendered as static boxes)', { skip: coreSkip }, async () => {
  const work = await mkdtemp(path.join(os.tmpdir(), 'tod-dir-'));
  try {
    const opts = await fixture(work);
    const cases = [
      [(c) => { c.scenes[0].camera = { kind: 'orbit' }; }, 'UNSUPPORTED_CAMERA'],
      [(c) => { c.scenes[0].transition_in = { kind: 'page_curl' }; }, 'UNSUPPORTED_TRANSITION'],
      [(c) => { c.scenes[0].layers[1].tracks = [{ property: 'color', keyframes: [{ time: 0, value: 0 }, { time: 1, value: 1 }] }]; }, 'UNSUPPORTED_TRACK'],
      [(c) => { c.scenes[0].layers[2].text_animation = { mode: 'sentences' }; }, 'UNSUPPORTED_TEXT_ANIMATION'],
      [(c) => { c.scenes[0].layers[2].exit = { effect: 'shatter' }; }, 'UNSUPPORTED_ANIMATION'],
    ];
    for (const [mutate, code] of cases) {
      const c = composition(); mutate(c);
      await assert.rejects(compositionToMotionHtml(c, opts), (e) => e.code === code, code);
    }
  } finally { await rm(work, { recursive: true, force: true }); }
});

test('preview animates tracks, typography, camera, transitions and exits; export frames match the preview', async () => {
  const work = await mkdtemp(path.join(os.tmpdir(), 'tod-dir-'));
  let browser;
  try {
    const opts = await fixture(work);
    const preview = await compositionToMotionHtml(composition(), { ...opts, preview: true });
    const exported = await compositionToMotionHtml(composition(), opts);
    browser = await openBrowser();
    const page = await browser.newPage({ viewport: { width: W, height: H }, deviceScaleFactor: 1 });
    const errors = []; page.on('pageerror', (e) => errors.push(e.message));
    await page.setContent(preview.html, { waitUntil: 'load' });
    await page.evaluate(async () => { await window.__MOTION_READY__; });

    // Fade-in transition: scene 1 starts transparent and is opaque after 0.4 s.
    await seekTime(page, 0);
    assert.ok(Number(await attr(page, '[data-motion-transition="s1"]', 'opacity')) < 0.05);
    const shot0 = decodePng(await page.screenshot());
    await seekTime(page, 0.45);
    assert.equal(Number(await attr(page, '[data-motion-transition="s1"]', 'opacity')), 1);

    // Kinetic typography: one token per word, revealed in sequence.
    const words = await page.evaluate(() => Array.from(document.querySelectorAll('[data-motion-token]')).filter((n) => /Café|fresco|todo|dia/.test(n.textContent)).map((n) => Number(n.getAttribute('opacity'))));
    assert.equal(words.length, 4, 'Café fresco todo dia → 4 tokens');
    assert.ok(words[0] > words[3], `stagger: first word ahead of the last (${words})`);

    // Camera push-in and image track scale grow over the scene.
    const camA = scaleOf(await attr(page, '[data-motion-camera="s1"]', 'transform'));
    const trackA = await attr(page, '[data-motion-track]', 'transform');
    const shotA = decodePng(await page.screenshot());
    await seekTime(page, 1.0);
    const camB = scaleOf(await attr(page, '[data-motion-camera="s1"]', 'transform'));
    const trackB = await attr(page, '[data-motion-track]', 'transform');
    assert.ok(camB > camA, `push_in grows (${camA} → ${camB})`);
    assert.notEqual(trackA, trackB, 'image keyframe track moves');
    const shotB = decodePng(await page.screenshot());
    assert.ok(diff(shotA, shotB, 8).mean > 1, 'the picture changes while the scene plays');

    // Exit of the title and wipe-out of the scene near its end.
    await seekTime(page, 1.45);
    const titleExit = await page.evaluate(() => Number(document.querySelector('[data-motion-exit]')?.getAttribute('opacity')));
    assert.ok(titleExit < 0.5, `title fades out (${titleExit})`);
    const clipW = Number(await page.evaluate(() => document.querySelector('#clip-scene-0 rect').getAttribute('width')));
    assert.ok(clipW < W * 0.5, `wipe_left is hiding scene 1 (clip width ${clipW})`);

    // Scene 2 slides in from the right, the camera pans, the badge rotates then zooms out.
    await seekTime(page, 1.55);
    const slide = await attr(page, '[data-motion-transition="s2"]', 'transform');
    assert.match(slide, /^translate\((\d+(\.\d+)?) 0\)/);
    assert.ok(Number(/^translate\(([\d.]+)/.exec(slide)[1]) > W * 0.3, `slide_left starts off-screen (${slide})`);
    await seekTime(page, 2.95);
    const exitBadge = await page.evaluate(() => Array.from(document.querySelectorAll('[data-motion-exit]')).map((n) => Number(n.getAttribute('opacity'))));
    assert.ok(Math.min(...exitBadge) < 0.2, `badge zooms out at the end (${exitBadge})`);

    // No unexpected black frames across the timeline, and the timeline really changes.
    const lumas = [];
    let previous = null, changes = 0;
    for (let f = 0; f < FRAMES; f += 5) {
      await seekTime(page, f / FPS);
      const shot = decodePng(await page.screenshot());
      lumas.push(meanLuma(shot));
      if (previous && diff(previous, shot, 8).mean > 0.5) changes++;
      previous = shot;
    }
    assert.ok(lumas.slice(1).every((l) => l > 12), `no black frames after the fade-in: ${lumas.map((l) => l.toFixed(0))}`);
    assert.ok(changes >= 9, `the picture evolves through the timeline (${changes} visible changes in 11 steps)`);
    assert.ok(meanLuma(shot0) <= 25, 'frame 0 is the intentional fade-from-background');
    assert.deepEqual(errors, [], 'preview without page errors');

    // Export path: the real MOTION CLI renders the export HTML; sampled frames match the preview.
    const htmlPath = path.join(work, 'composition.html'); const framesDir = path.join(work, 'frames');
    await writeFile(htmlPath, exported.html);
    const { stdout } = await run(process.execPath, [motionCli, 'render', 'frames', htmlPath, framesDir,
      `--frames=${FRAMES}`, `--fps=${FPS}`, `--width=${W}`, `--height=${H}`, '--seed=1'], { env: process.env, maxBuffer: 1 << 26, timeout: 200_000 });
    assert.doesNotMatch(stdout, /"status":\s*"FAIL"/);
    for (const frame of [9, 20, 31, 45, 58]) {
      await seekTime(page, frame / FPS);
      const shot = decodePng(await page.screenshot());
      const exportedPng = await readPng(path.join(framesDir, `${String(frame).padStart(4, '0')}.png`));
      const d = diff(shot, exportedPng, 24);
      assert.ok(d.mean <= 1.5 && d.strongFraction <= 0.01, `frame ${frame} preview vs export: ${JSON.stringify(d)}`);
    }

    // Determinism: picture depends only on time.
    await seekTime(page, 2.2); const first = decodePng(await page.screenshot());
    await seekTime(page, 0.1); await seekTime(page, 2.9); await seekTime(page, 2.2);
    assert.equal(diff(first, decodePng(await page.screenshot()), 0).mean, 0);
  } finally {
    await browser?.close();
    await rm(work, { recursive: true, force: true });
  }
});
