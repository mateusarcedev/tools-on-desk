// Preview-vs-export parity for the 8 official MOTION Core 1.1.1 components.
//
// The app's preview loads the SAME adapter HTML as the export (`preview: true` only embeds two
// Core modules instead of resolving them through the CLI's import map). This test proves it with
// real tools: for each component it
//   1. renders every frame with the real MOTION CLI (`motion render frames`) = the export path,
//   2. assembles an H.264 MP4 with FFmpeg and reads it back with ffprobe,
//   3. loads the preview HTML in Chromium and seeks the same frames by time,
//   4. compares preview vs exported PNG (rasterization tolerance only) and vs the decoded MP4
//      frame (codec tolerance), checks animation state and time-seek determinism.
// Needs: MOTION_RUNTIME_DIR (managed runtime), the pinned Chromium, ffmpeg/ffprobe.
// Skipped with a reason when missing; MOTION_PARITY_REQUIRED=1 turns that into a failure.
import nodeTest from 'node:test';
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdtemp, mkdir, rm, writeFile, readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { deflateSync, inflateSync } from 'node:zlib';
import { promisify } from 'node:util';
import { compositionToMotionHtml } from '../scripts/motion_composition_adapter.mjs';

const run = promisify(execFile);
const coreRoot = process.env.MOTION_RUNTIME_DIR;
const motionCli = coreRoot && path.resolve(coreRoot, 'node_modules/@technomanceer/motion-cli/bin/motion.mjs');
const FPS = 25, FRAMES = 50, WIDTH = 640, HEIGHT = 360;
const SAMPLES = [0, 12, 25, 49];

let chromiumExe = null;
let playwright = null;
let skipReason = null;
async function detect() {
  if (!coreRoot || !existsSync(motionCli)) return 'MOTION runtime not found (set MOTION_RUNTIME_DIR)';
  try {
    playwright = createRequire(path.join(coreRoot, 'package.json'))('playwright-core');
    chromiumExe = process.env.CHROME_PATH || playwright.chromium.executablePath();
  } catch (error) { return `playwright-core unavailable: ${error.message}`; }
  if (!chromiumExe || !existsSync(chromiumExe)) return 'pinned Chromium not installed (set PLAYWRIGHT_BROWSERS_PATH)';
  for (const tool of ['ffmpeg', 'ffprobe']) {
    try { await run(tool, ['-version']); } catch { return `${tool} not found on PATH`; }
  }
  return null;
}
skipReason = await detect();
const skip = skipReason && process.env.MOTION_PARITY_REQUIRED !== '1' ? skipReason : false;
const test = (name, fn) => nodeTest(name, { skip, timeout: 240_000 }, fn);

// --- minimal 8-bit PNG decoder (RGB / RGBA, non-interlaced) -------------------------------
function decodePng(buffer) {
  assert.equal(buffer.subarray(1, 4).toString(), 'PNG');
  let offset = 8, width = 0, height = 0, channels = 0; const idat = [];
  while (offset < buffer.length) {
    const length = buffer.readUInt32BE(offset); const type = buffer.toString('ascii', offset + 4, offset + 8);
    const data = buffer.subarray(offset + 8, offset + 8 + length);
    if (type === 'IHDR') {
      width = data.readUInt32BE(0); height = data.readUInt32BE(4);
      assert.equal(data[8], 8, 'bit depth'); assert.equal(data[12], 0, 'interlace');
      channels = ({ 2: 3, 6: 4 })[data[9]]; assert.ok(channels, `color type ${data[9]}`);
    } else if (type === 'IDAT') idat.push(data);
    offset += length + 12;
  }
  const raw = inflateSync(Buffer.concat(idat)); const stride = width * channels;
  const out = Buffer.alloc(width * height * 4);
  let prev = Buffer.alloc(stride);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)]; const line = Buffer.from(raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1)));
    for (let i = 0; i < stride; i++) {
      const a = i >= channels ? line[i - channels] : 0, b = prev[i], c = i >= channels ? prev[i - channels] : 0;
      let add = 0;
      if (filter === 1) add = a; else if (filter === 2) add = b; else if (filter === 3) add = (a + b) >> 1;
      else if (filter === 4) { const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c); add = pa <= pb && pa <= pc ? a : pb <= pc ? b : c; }
      line[i] = (line[i] + add) & 255;
    }
    for (let x = 0; x < width; x++) {
      const s = x * channels, d = (y * width + x) * 4;
      out[d] = line[s]; out[d + 1] = line[s + 1]; out[d + 2] = line[s + 2]; out[d + 3] = channels === 4 ? line[s + 3] : 255;
    }
    prev = line;
  }
  return { width, height, data: out };
}
async function readPng(file) { return decodePng(await readFile(file)); }
function diff(a, b, strong = 48) {
  assert.equal(a.width, b.width); assert.equal(a.height, b.height);
  let sum = 0, strongPixels = 0;
  for (let i = 0; i < a.data.length; i += 4) {
    const d = Math.max(Math.abs(a.data[i] - b.data[i]), Math.abs(a.data[i + 1] - b.data[i + 1]), Math.abs(a.data[i + 2] - b.data[i + 2]));
    sum += d; if (d > strong) strongPixels++;
  }
  const pixels = a.data.length / 4;
  return { mean: sum / pixels, strongFraction: strongPixels / pixels };
}

// --- the 8 official components, with parameters taken from their real schemas --------------
// A real 96x96 colourful PNG built here (CRC + zlib), so the test never depends on a hand-typed blob.
function makePngDataUrl(size = 96) {
  const crcTable = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
  const crc = (buf) => { let c = 0xffffffff; for (const byte of buf) c = crcTable[(c ^ byte) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
  const chunk = (type, data) => { const head = Buffer.alloc(8); head.writeUInt32BE(data.length, 0); head.write(type, 4, 'ascii'); const tail = Buffer.alloc(4); tail.writeUInt32BE(crc(Buffer.concat([head.subarray(4), data])), 0); return Buffer.concat([head, data, tail]); };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(size, 0); ihdr.writeUInt32BE(size, 4); ihdr[8] = 8; ihdr[9] = 6;
  const rows = [];
  for (let y = 0; y < size; y++) { const row = Buffer.alloc(1 + size * 4); for (let x = 0; x < size; x++) { const o = 1 + x * 4; row[o] = (x * 255 / size) | 0; row[o + 1] = (y * 255 / size) | 0; row[o + 2] = ((x ^ y) * 4) & 255; row[o + 3] = 255; } rows.push(row); }
  const png = Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(Buffer.concat(rows))), chunk('IEND', Buffer.alloc(0))]);
  return `data:image/png;base64,${png.toString('base64')}`;
}
const TINY_PNG = makePngDataUrl();
const COMPONENTS = {
  'animated-counter': { label: 'Requests', from: 0, value: 128, suffix: ' ms' },
  'animated-ranking': { title: 'Top', max: 100, items: [{ label: 'Alpha', value: 90 }, { label: 'Beta', value: 60, detail: 'meio' }, { label: 'Gamma', value: 30 }] },
  'comparison-panel': { title: 'Antes e depois', max: 100, items: [{ label: 'Antes', value: 40 }, { label: 'Depois', value: 85 }] },
  'timeline-sequence': { title: 'Roadmap', events: [{ time: 0, label: 'Início' }, { time: 1, label: 'Meio', detail: 'detalhe' }, { time: 1.8, label: 'Fim' }] },
  'progress-gauge': { label: 'Disponibilidade', value: 72, max: 100, suffix: '%' },
  'kinetic-text-reveal': { text: 'A prévia é igual ao vídeo exportado', revealBy: 'word' },
  'image-reveal': { alt: 'Gradiente', focalPoint: '50% 50%', __asset: true },
  'data-callout': { value: '42 ms', label: 'Mediana', detail: 'Amostra de teste' },
};

function compositionFor(componentId, data) {
  const base = { opacity: 1, scale: 1, rotation: 0, color: '#15F5BA', start_time: 0, duration_sec: 2 };
  return {
    id: `parity-${componentId}`, title: `Parity ${componentId}`, width: WIDTH, height: HEIGHT, fps: FPS, duration_sec: 2, background_color: '#0B0F10',
    scenes: [{ id: 'scene-1', title: 'Cena', start_time: 0, duration_sec: 2, layers: [
      { ...base, id: 'bg', layer_type: 'shape', name: 'Fundo', content: '', x: 0.02, y: 0.03, width: 0.96, height: 0.94, background_color: '#141A1C', border_radius: 16, z_index: 1 },
      { ...base, id: 'comp', layer_type: 'component', name: componentId, content: '', component_type: componentId, component_data: Object.fromEntries(Object.entries(data).filter(([key]) => key !== '__asset')), ...(data.__asset ? { asset_id: 'img1' } : {}), x: 0.05, y: 0.08, width: 0.9, height: 0.84, z_index: 2 },
    ] }],
  };
}

async function openBrowser() {
  return playwright.chromium.launch({ executablePath: chromiumExe, headless: true, args: ['--use-gl=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
}

async function seek(page, frame) {
  await page.evaluate(async (state) => {
    window.__MOTION__ = state;
    await window.__onFrame__(state);
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  }, { frame, time: frame / FPS, progress: frame / FRAMES, fps: FPS, totalFrames: FRAMES, seed: 1 });
}

for (const [componentId, data] of Object.entries(COMPONENTS)) {
  test(`preview matches the real export for ${componentId}`, async () => {
    const work = await mkdtemp(path.join(os.tmpdir(), `tod-parity-${componentId}-`));
    let browser;
    try {
      const composition = compositionFor(componentId, data);
      // Approved asset for components that need a picture (image-reveal).
      const assetRoot = path.join(work, 'assets'); await mkdir(assetRoot, { recursive: true });
      const assetFile = path.join(assetRoot, 'gradient.png');
      await writeFile(assetFile, Buffer.from(TINY_PNG.split(',')[1], 'base64'));
      const adapterOptions = { coreRoot, assetRoot, assets: [{ id: 'img1', name: 'gradient.png', file_path: assetFile }] };
      const exported = await compositionToMotionHtml(composition, adapterOptions);
      const preview = await compositionToMotionHtml(composition, { ...adapterOptions, preview: true });
      assert.doesNotMatch(preview.html, /from '@technomanceer\/motion-core/, 'preview must not need an import map');
      assert.deepEqual(preview.manifest.components.map((c) => c.component), [componentId]);

      // 1. Real export path: MOTION CLI renders every frame.
      const htmlPath = path.join(work, 'composition.html'); const framesDir = path.join(work, 'frames');
      await writeFile(htmlPath, exported.html);
      const { stdout } = await run(process.execPath, [motionCli, 'render', 'frames', htmlPath, framesDir,
        `--frames=${FRAMES}`, `--fps=${FPS}`, `--width=${WIDTH}`, `--height=${HEIGHT}`, '--seed=1'], { env: process.env, maxBuffer: 1 << 26, timeout: 200_000 });
      assert.doesNotMatch(stdout, /"status":\s*"FAIL"/);

      // 2. Real MP4: duration, frame count, codec.
      const mp4 = path.join(work, 'out.mp4');
      await run('ffmpeg', ['-v', 'error', '-y', '-framerate', String(FPS), '-i', path.join(framesDir, '%04d.png'),
        '-c:v', 'libx264', '-crf', '18', '-pix_fmt', 'yuv420p', mp4]);
      const probe = JSON.parse((await run('ffprobe', ['-v', 'error', '-count_frames', '-select_streams', 'v:0',
        '-show_entries', 'stream=codec_name,width,height,nb_read_frames:format=duration', '-of', 'json', mp4])).stdout);
      assert.equal(probe.streams[0].codec_name, 'h264');
      assert.equal(`${probe.streams[0].width}x${probe.streams[0].height}`, `${WIDTH}x${HEIGHT}`);
      assert.equal(Number(probe.streams[0].nb_read_frames), FRAMES);
      assert.ok(Math.abs(Number(probe.format.duration) - FRAMES / FPS) < 0.05, `duration ${probe.format.duration}`);

      // 3. Preview: same HTML engine, seeked by time.
      browser = await openBrowser();
      const page = await browser.newPage({ viewport: { width: WIDTH, height: HEIGHT }, deviceScaleFactor: 1 });
      const errors = []; page.on('pageerror', (e) => errors.push(e.message)); page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
      await page.setContent(preview.html, { waitUntil: 'load' });
      await page.evaluate(async () => { await window.__MOTION_READY__; });
      const shots = {};
      for (const frame of SAMPLES) { await seek(page, frame); shots[frame] = decodePng(await page.screenshot()); }
      assert.deepEqual(errors.filter((e) => !/sandbox attribute can escape/.test(e)), [], 'preview must run without page errors');
      const state = await page.evaluate(() => window.__MOTION_STATE__);
      assert.equal(state.components, 1);

      // 4a. Preview vs exported PNG: same engine => only rasterization noise allowed.
      for (const frame of SAMPLES) {
        const exportedPng = await readPng(path.join(framesDir, `${String(frame).padStart(4, '0')}.png`));
        const d = diff(shots[frame], exportedPng, 8);
        assert.ok(d.mean <= 0.25 && d.strongFraction <= 0.001, `frame ${frame} preview vs exported PNG: ${JSON.stringify(d)}`);
      }
      // 4b. Preview vs decoded MP4 frame: H.264 CRF 18 + yuv420p tolerance.
      for (const frame of SAMPLES) {
        const out = path.join(work, `mp4-${frame}.png`);
        await run('ffmpeg', ['-v', 'error', '-y', '-i', mp4, '-vf', `select=eq(n\\,${frame})`, '-vframes', '1', out]);
        const d = diff(shots[frame], await readPng(out), 48);
        assert.ok(d.mean <= 4 && d.strongFraction <= 0.02, `frame ${frame} preview vs MP4: ${JSON.stringify(d)}`);
      }
      // The animation really progresses (frame 0 differs from the last frame).
      assert.ok(diff(shots[0], shots[49], 8).mean > 0.3, 'component should animate between frame 0 and 49');

      // 5. Determinism: the picture depends only on the requested time, never on history.
      await seek(page, 40); await seek(page, 3); await seek(page, 25);
      const again = decodePng(await page.screenshot());
      const d = diff(again, shots[25], 0);
      assert.equal(d.mean, 0, `seeking 25 after 40 and 3 must equal the first seek of 25: ${JSON.stringify(d)}`);
    } finally {
      await browser?.close();
      await rm(work, { recursive: true, force: true });
    }
  });
}
