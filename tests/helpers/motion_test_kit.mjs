// Shared helpers for real-browser MOTION tests (PNG decode/diff, Chromium from the managed runtime).
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { existsSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { deflateSync, inflateSync } from 'node:zlib';
import { promisify } from 'node:util';

export const run = promisify(execFile);
export const coreRoot = process.env.MOTION_RUNTIME_DIR;
export const motionCli = coreRoot && path.resolve(coreRoot, 'node_modules/@technomanceer/motion-cli/bin/motion.mjs');
let playwright = null;
let chromiumExe = null;

/** null when everything needed is present, otherwise the reason to skip. */
export async function detectRealTools() {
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

export function openBrowser() {
  return playwright.chromium.launch({ executablePath: chromiumExe, headless: true, args: ['--use-gl=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
}

// --- minimal 8-bit PNG decoder (RGB / RGBA, non-interlaced) -------------------------------
export function decodePng(buffer) {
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
export async function readPng(file) { return decodePng(await readFile(file)); }
export function diff(a, b, strong = 48) {
  assert.equal(a.width, b.width); assert.equal(a.height, b.height);
  let sum = 0, strongPixels = 0;
  for (let i = 0; i < a.data.length; i += 4) {
    const d = Math.max(Math.abs(a.data[i] - b.data[i]), Math.abs(a.data[i + 1] - b.data[i + 1]), Math.abs(a.data[i + 2] - b.data[i + 2]));
    sum += d; if (d > strong) strongPixels++;
  }
  const pixels = a.data.length / 4;
  return { mean: sum / pixels, strongFraction: strongPixels / pixels };
}

export function makePngDataUrl(size = 96) {
  const crcTable = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
  const crc = (buf) => { let c = 0xffffffff; for (const byte of buf) c = crcTable[(c ^ byte) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
  const chunk = (type, data) => { const head = Buffer.alloc(8); head.writeUInt32BE(data.length, 0); head.write(type, 4, 'ascii'); const tail = Buffer.alloc(4); tail.writeUInt32BE(crc(Buffer.concat([head.subarray(4), data])), 0); return Buffer.concat([head, data, tail]); };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(size, 0); ihdr.writeUInt32BE(size, 4); ihdr[8] = 8; ihdr[9] = 6;
  const rows = [];
  for (let y = 0; y < size; y++) { const row = Buffer.alloc(1 + size * 4); for (let x = 0; x < size; x++) { const o = 1 + x * 4; row[o] = (x * 255 / size) | 0; row[o + 1] = (y * 255 / size) | 0; row[o + 2] = ((x ^ y) * 4) & 255; row[o + 3] = 255; } rows.push(row); }
  const png = Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(Buffer.concat(rows))), chunk('IEND', Buffer.alloc(0))]);
  return `data:image/png;base64,${png.toString('base64')}`;
}

/** Mean luminance 0..255 of a decoded PNG. */
export function meanLuma(png) {
  let sum = 0;
  for (let i = 0; i < png.data.length; i += 4) sum += 0.2126 * png.data[i] + 0.7152 * png.data[i + 1] + 0.0722 * png.data[i + 2];
  return sum / (png.data.length / 4);
}
