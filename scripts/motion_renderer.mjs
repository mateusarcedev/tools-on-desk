#!/usr/bin/env node
/**
 * ToolsOnDesk Headless HTML/Canvas Motion Renderer (Mission 10.3)
 * Captures real canvas frames deterministically and encodes them to MP4 via FFmpeg.
 */

import { chromium } from 'playwright-core';
import fs from 'fs';
import path from 'path';
import { spawn } from 'child_process';
import { fileURLToPath } from 'url';
import { createHash } from 'crypto';

const __dirname = path.dirname(fileURLToPath(import.meta.url));

// Parse CLI arguments
function parseArgs() {
  const args = process.argv.slice(2);
  const options = {
    composition: null,
    output: null,
    framesDir: null,
    assetRoots: [],
    fps: 30,
    quality: 'high',
    saveFrames: true,
    ffmpeg: 'ffmpeg',
  };

  for (let i = 0; i < args.length; i++) {
    if (args[i] === '--composition' && args[i + 1]) {
      options.composition = args[++i];
    } else if (args[i] === '--output' && args[i + 1]) {
      options.output = args[++i];
    } else if (args[i] === '--frames-dir' && args[i + 1]) {
      options.framesDir = args[++i];
    } else if (args[i] === '--asset-root' && args[i + 1]) {
      options.assetRoots.push(args[++i]);
    } else if (args[i] === '--fps' && args[i + 1]) {
      options.fps = parseInt(args[++i], 10);
    } else if (args[i] === '--quality' && args[i + 1]) {
      options.quality = args[++i];
    } else if (args[i] === '--save-frames' && args[i + 1]) {
      options.saveFrames = args[++i] === 'true';
    } else if (args[i] === '--ffmpeg' && args[i + 1]) {
      options.ffmpeg = args[++i];
    }
  }

  return options;
}

function hasTraversalSegment(value) {
  return value.split(/[\\/]+/).some((segment) => segment === '..');
}

function resolveWithinDirectory(candidate, directory, label) {
  if (!candidate || hasTraversalSegment(candidate)) {
    throw new Error(`${label} contains an invalid path segment`);
  }
  const resolved = path.resolve(candidate);
  const base = path.resolve(directory);
  const relative = path.relative(base, resolved);
  if (relative === '' || relative.startsWith('..') || path.isAbsolute(relative)) {
    if (relative === '') return resolved;
    throw new Error(`${label} must stay inside the render output directory`);
  }
  return resolved;
}

function validateComposition(composition, requestedFps) {
  if (!composition || typeof composition !== 'object' || Array.isArray(composition)) {
    throw new Error('Composition must be a JSON object');
  }

  const width = Number(composition.width);
  const height = Number(composition.height);
  const fps = Number(requestedFps || composition.fps);
  const durationSec = Number(composition.duration_sec);
  if (!Number.isInteger(width) || width < 320 || width > 3840) {
    throw new Error('Composition width must be an integer between 320 and 3840 pixels');
  }
  if (!Number.isInteger(height) || height < 240 || height > 2160) {
    throw new Error('Composition height must be an integer between 240 and 2160 pixels');
  }
  if (!Number.isInteger(fps) || fps < 15 || fps > 60 || fps !== Number(composition.fps)) {
    throw new Error('Composition FPS must be an integer between 15 and 60 and match the export FPS');
  }
  if (!Number.isFinite(durationSec) || durationSec < 0.5 || durationSec > 180) {
    throw new Error('Composition duration must be between 0.5 and 180 seconds');
  }
  const totalFrames = Math.round(durationSec * fps);
  if (totalFrames < 1 || totalFrames > 10_800 || Math.abs(durationSec - totalFrames / fps) > 0.5 / fps) {
    throw new Error('Composition duration does not fit the configured frame rate or frame limit');
  }
  if (width * height * totalFrames > 5_000_000_000) {
    throw new Error('Composition exceeds the render pixel budget; reduce resolution or duration');
  }
  if (!/^#[\da-f]{6}(?:[\da-f]{2})?$/i.test(composition.background_color || '')) {
    throw new Error('Composition background_color must be a hex color');
  }
  if (!Array.isArray(composition.scenes) || composition.scenes.length === 0 || composition.scenes.length > 100) {
    throw new Error('Composition must contain between 1 and 100 scenes');
  }
  let totalLayers = 0;
  for (const scene of composition.scenes) {
    if (!Array.isArray(scene.layers)) throw new Error(`Scene ${scene.id || '(unnamed)'} has no valid layer list`);
    totalLayers += scene.layers.length;
    if (totalLayers > 500) throw new Error('Composition exceeds the 500-layer render limit');
  }

  return { width, height, fps, durationSec, totalFrames };
}

function resolveAuthorizedAsset(rawPath, allowedRoots) {
  if (typeof rawPath !== 'string' || !rawPath || hasTraversalSegment(rawPath)) {
    throw new Error('Asset path is empty or contains a traversal segment');
  }
  if (rawPath.startsWith('data:')) return null;

  const resolved = fs.realpathSync(path.resolve(rawPath));
  const isAllowed = allowedRoots.some((root) => {
    const relative = path.relative(root, resolved);
    return relative === '' || (!relative.startsWith('..') && !path.isAbsolute(relative));
  });
  if (!isAllowed) throw new Error('Asset is outside the authorized ToolsOnDesk asset directories');
  const stat = fs.statSync(resolved);
  if (!stat.isFile() || stat.size > 25 * 1024 * 1024) {
    throw new Error('Asset must be a file smaller than 25 MB');
  }
  return resolved;
}

function getSafeMimeType(filePath) {
  const ext = path.extname(filePath).toLowerCase();
  switch (ext) {
    case '.png': return 'image/png';
    case '.jpg':
    case '.jpeg': return 'image/jpeg';
    case '.svg': return 'image/svg+xml';
    case '.webp': return 'image/webp';
    default: return 'application/octet-stream';
  }
}

async function main() {
  const options = parseArgs();

  if (!options.composition || !options.output) {
    console.error('Usage: node motion_renderer.mjs --composition <json_file|json_str> --output <output.mp4> [--frames-dir <dir>] [--fps <30>]');
    process.exit(1);
  }

  // Load composition JSON
  let composition;
  if (fs.existsSync(options.composition)) {
    const raw = fs.readFileSync(options.composition, 'utf-8');
    composition = JSON.parse(raw);
  } else {
    try {
      composition = JSON.parse(options.composition);
    } catch (e) {
      console.error('Invalid composition JSON or path:', e.message);
      process.exit(1);
    }
  }

  const { width, height, fps, durationSec, totalFrames } = validateComposition(composition, options.fps || composition.fps);
  const outputPath = path.resolve(options.output);
  const outputDir = path.dirname(outputPath);
  const framesDir = resolveWithinDirectory(options.framesDir || path.join(outputDir, 'frames'), outputDir, 'Frame directory');
  const compositionFile = fs.existsSync(options.composition) ? path.resolve(options.composition) : null;
  if (compositionFile && path.dirname(compositionFile) !== outputDir) {
    throw new Error('Composition source must be inside the render output directory');
  }
  if (path.extname(outputPath).toLowerCase() !== '.mp4') {
    throw new Error('WebRenderer output must use the .mp4 extension');
  }
  fs.mkdirSync(outputDir, { recursive: true });

  if (options.saveFrames) {
    fs.mkdirSync(framesDir, { recursive: true });
  }

  // Ensure motion canvas bundle exists
  const bundlePath = path.join(__dirname, 'dist', 'motion_canvas.js');
  if (!fs.existsSync(bundlePath)) {
    console.log('Building motion_canvas.js bundle...');
    const { bundleMotionCanvas } = await import('./bundle_motion_canvas.mjs');
    await bundleMotionCanvas();
  }

  let bundleCode = '';
  if (fs.existsSync(bundlePath)) {
    bundleCode = fs.readFileSync(bundlePath, 'utf-8');
  } else {
    console.error('Bundle not found at', bundlePath);
    process.exit(1);
  }

  // Load local font binaries for deterministic offline rendering
  const publicFontsDir = path.resolve(__dirname, '..', 'public', 'fonts');
  let geistBase64 = '';
  let geistMonoBase64 = '';
  const geistPath = path.join(publicFontsDir, 'Geist.woff2');
  const geistMonoPath = path.join(publicFontsDir, 'GeistMono.woff2');
  if (fs.existsSync(geistPath)) {
    geistBase64 = fs.readFileSync(geistPath).toString('base64');
  }
  if (fs.existsSync(geistMonoPath)) {
    geistMonoBase64 = fs.readFileSync(geistMonoPath).toString('base64');
  }

  // Only application-managed assets and explicit data:image URIs enter the browser.
  const allowedAssetRoots = options.assetRoots
    .map((root) => {
      try {
        return fs.realpathSync(path.resolve(root));
      } catch {
        return null;
      }
    })
    .filter(Boolean);
  const imageMap = {};
  let registeredAssetBytes = 0;
  function registerImage(rawPath) {
    if (!rawPath || typeof rawPath !== 'string') {
      throw new Error('An image layer must reference an authorized asset');
    }
    if (rawPath.startsWith('data:')) {
      if (!/^data:image\/(?:png|jpeg|webp|svg\+xml);base64,/i.test(rawPath) || rawPath.length > 35 * 1024 * 1024) {
        throw new Error('Embedded image must use an allowed image MIME type and stay below 25 MB');
      }
      imageMap[rawPath] = rawPath;
      return;
    }
    const resolved = resolveAuthorizedAsset(rawPath, allowedAssetRoots);
    const mime = getSafeMimeType(resolved);
    if (!['image/png', 'image/jpeg', 'image/svg+xml', 'image/webp'].includes(mime)) {
      throw new Error('Image asset must be PNG, JPEG, SVG, or WebP');
    }
    const buf = fs.readFileSync(resolved);
    registeredAssetBytes += buf.length;
    if (registeredAssetBytes > 250 * 1024 * 1024) {
      throw new Error('Composition exceeds the 250 MB total image asset limit');
    }
    const uri = `data:${mime};base64,${buf.toString('base64')}`;
    imageMap[rawPath] = uri;
    imageMap[resolved] = uri;
  }

  for (const scene of composition.scenes || []) {
    for (const layer of scene.layers || []) {
      const lType = (layer.layer_type || '').toLowerCase();
      const compType = (layer.component_type || '').toLowerCase();
      if (
        lType === 'image' ||
        lType === 'screenshot' ||
        compType === 'screenshotshowcase' ||
        compType === 'logoreveal' ||
        (layer.content && (layer.content.endsWith('.png') || layer.content.endsWith('.jpg') || layer.content.endsWith('.jpeg') || layer.content.endsWith('.svg') || layer.content.endsWith('.webp')))
      ) {
        registerImage(layer.content);
      }
    }
  }

  if (composition.audio_track?.file_path) {
    const audioPath = resolveAuthorizedAsset(composition.audio_track.file_path, allowedAssetRoots);
    const audioExtension = path.extname(audioPath).toLowerCase();
    if (!['.mp3', '.wav', '.m4a', '.aac', '.ogg', '.flac'].includes(audioExtension)) {
      throw new Error('Audio track must use a supported audio file inside a ToolsOnDesk asset directory');
    }
    composition.audio_track.file_path = audioPath;
  }

  let browser = null;
  let ffmpegProc = null;
  let ffmpegFailure = null;
  let renderComplete = false;
  const cleanup = async () => {
    if (ffmpegProc && ffmpegProc.exitCode === null && ffmpegProc.signalCode === null) {
      ffmpegProc.kill('SIGKILL');
    }
    if (browser) {
      await browser.close().catch(() => {});
      browser = null;
    }
  };
  const onSigint = () => void cleanup().finally(() => process.exit(130));
  const onSigterm = () => void cleanup().finally(() => process.exit(143));
  process.once('SIGINT', onSigint);
  process.once('SIGTERM', onSigterm);

  try {
    browser = await chromium.launch({
      headless: true,
      chromiumSandbox: true,
      args: [
        '--disable-dev-shm-usage',
        '--disable-extensions',
        '--disable-background-networking',
        '--disable-default-apps',
        '--disable-sync',
      ],
    });

    const page = await browser.newPage({
      viewport: { width, height },
      deviceScaleFactor: 1,
      serviceWorkers: 'block',
    });

    await page.route('**', (route) => {
      if (route.request().url().startsWith('data:')) route.continue();
      else route.abort();
    });

    const fontStyles = `
      @font-face {
        font-family: 'Geist';
        src: url('data:font/woff2;base64,${geistBase64}') format('woff2');
        font-weight: 100 900;
        font-style: normal;
      }
      @font-face {
        font-family: 'Geist Mono';
        src: url('data:font/woff2;base64,${geistMonoBase64}') format('woff2');
        font-weight: 100 900;
        font-style: normal;
      }
    `;

    const htmlContent = `<!DOCTYPE html>
<html>
<head>
  <meta charset="utf-8">
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; font-src data:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'none'; media-src 'none'; object-src 'none'; frame-src 'none'; base-uri 'none'">
  <style>
    ${fontStyles}
    * { margin: 0; padding: 0; box-sizing: border-box; }
    body { background: ${composition.background_color}; overflow: hidden; width: ${width}px; height: ${height}px; font-family: 'Geist', sans-serif; }
    #canvas { display: block; width: ${width}px; height: ${height}px; }
  </style>
</head>
<body>
  <canvas id="canvas" width="${width}" height="${height}"></canvas>
  <script>${bundleCode}</script>
  <script>
    window.COMPOSITION = null;
    window.CANVAS = document.getElementById('canvas');
    window.CTX = window.CANVAS.getContext('2d', { willReadFrequently: true });
    window.initEnvironment = async function(images) {
      if (document.fonts && document.fonts.ready) await document.fonts.ready;
      if (window.ToolsOnDeskMotion && window.ToolsOnDeskMotion.preloadImage) {
        for (const [origPath, dataUri] of Object.entries(images)) {
          await window.ToolsOnDeskMotion.preloadImage(origPath, dataUri);
        }
      }
    };
    window.renderFrame = function(timeSec) {
      if (!window.COMPOSITION || !window.CTX) throw new Error('Renderer composition or Canvas is unavailable');
      if (!window.ToolsOnDeskMotion || !window.ToolsOnDeskMotion.renderMotionCanvasFrame) {
        throw new Error('Motion Canvas bundle did not register renderMotionCanvasFrame');
      }
      window.ToolsOnDeskMotion.renderMotionCanvasFrame(window.CTX, window.COMPOSITION, timeSec, ${width}, ${height});
    };
  </script>
</body>
</html>`;

    await page.setContent(htmlContent, { waitUntil: 'load' });
    await page.evaluate((value) => {
      window.COMPOSITION = value;
    }, composition);
    await page.evaluate(async (images) => window.initEnvironment(images), imageMap);

    const crf = options.quality === 'ultra' ? '16' : options.quality === 'standard' ? '23' : '20';
    const ffmpegArgs = [
      '-y',
      '-f', 'image2pipe',
      '-vcodec', 'png',
      '-framerate', String(fps),
      '-i', '-',
    ];
    if (composition.audio_track?.file_path) {
      ffmpegArgs.push('-i', composition.audio_track.file_path, '-c:a', 'aac', '-b:a', '192k', '-shortest');
    }
    ffmpegArgs.push(
      '-frames:v', String(totalFrames),
      '-c:v', 'libx264',
      '-pix_fmt', 'yuv420p',
      '-preset', 'fast',
      '-crf', crf,
      '-fps_mode', 'cfr',
      outputPath,
    );

    ffmpegProc = spawn(options.ffmpeg, ffmpegArgs, { stdio: ['pipe', 'inherit', 'inherit'] });
    const ffmpegDone = new Promise((resolve, reject) => {
      ffmpegProc.once('error', (error) => {
        ffmpegFailure = error;
        reject(new Error(`FFmpeg could not start: ${error.message}`));
      });
      ffmpegProc.once('close', (code, signal) => {
        if (code === 0) resolve();
        else reject(new Error(`FFmpeg exited before completing the frame stream (code=${code}, signal=${signal || 'none'})`));
      });
    });
    ffmpegDone.catch(() => {});

    const startTime = Date.now();
    const frameHashes = {};
    for (let frame = 0; frame < totalFrames; frame++) {
      if (ffmpegFailure) throw ffmpegFailure;
      const timeSec = frame / fps;
      await page.evaluate((time) => window.renderFrame(time), timeSec);
      const buffer = await page.locator('#canvas').screenshot({ type: 'png' });
      if (!Buffer.isBuffer(buffer) || buffer.length < 8 || !buffer.subarray(0, 8).equals(Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]))) {
        throw new Error(`Browser returned an invalid PNG for frame ${frame}`);
      }

      const frameFilename = `frame_${String(frame).padStart(6, '0')}.png`;
      fs.writeFileSync(path.join(framesDir, frameFilename), buffer, { flag: 'wx' });
      if ([0, Math.floor(totalFrames / 2), totalFrames - 1].includes(frame)) {
        frameHashes[frame] = createHash('sha256').update(buffer).digest('hex');
      }

      await new Promise((resolve, reject) => {
        const writable = ffmpegProc.stdin;
        const onError = (error) => reject(new Error(`FFmpeg stopped accepting frame ${frame}: ${error.message}`));
        writable.once('error', onError);
        if (writable.write(buffer)) {
          writable.off('error', onError);
          resolve();
        } else {
          writable.once('drain', () => {
            writable.off('error', onError);
            resolve();
          });
        }
      });

      if (frame % 15 === 0 || frame === totalFrames - 1) {
        console.log(`PROGRESS:${JSON.stringify({ status: 'rendering', frame: frame + 1, totalFrames, progress: Number(((frame + 1) / totalFrames).toFixed(3)) })}`);
      }
    }

    const capturedFrames = fs.readdirSync(framesDir).filter((name) => /^frame_\d{6}\.png$/.test(name));
    if (capturedFrames.length !== totalFrames) {
      throw new Error(`Browser frame capture is incomplete: expected ${totalFrames}, received ${capturedFrames.length}`);
    }

    ffmpegProc.stdin.end();
    await ffmpegDone;
    const outputStat = fs.statSync(outputPath);
    if (!outputStat.isFile() || outputStat.size < 1) throw new Error('FFmpeg produced an empty MP4');

    const compositionBytes = Buffer.from(JSON.stringify(composition));
    const outputHash = createHash('sha256').update(fs.readFileSync(outputPath)).digest('hex');
    const manifest = {
      renderer: 'ToolsOnDesk WebRenderer / Playwright Chromium Canvas capture',
      browserVersion: await browser.version(),
      width,
      height,
      fps,
      durationSec: totalFrames / fps,
      frameCount: totalFrames,
      sourceSha256: createHash('sha256').update(compositionBytes).digest('hex'),
      mp4Sha256: outputHash,
      representativeFrameSha256: frameHashes,
      generatedAt: new Date().toISOString(),
    };
    fs.writeFileSync(path.join(framesDir, 'render_manifest.json'), JSON.stringify(manifest, null, 2), { flag: 'wx' });
    renderComplete = true;
    console.log(`PROGRESS:${JSON.stringify({ status: 'complete', frameCount: totalFrames, fps, durationSec: totalFrames / fps, elapsedMs: Date.now() - startTime })}`);
  } finally {
    process.off('SIGINT', onSigint);
    process.off('SIGTERM', onSigterm);
    await cleanup();
    if (!renderComplete && fs.existsSync(outputPath)) fs.rmSync(outputPath, { force: true });
  }
}

main().catch((err) => {
  const message = err instanceof Error ? err.message : String(err);
  console.error(`Render error: ${message.replace(/(?:sk-[A-Za-z0-9_-]{20,}|nvapi-[A-Za-z0-9_-]{20,})/gi, '[REDACTED_CREDENTIAL]')}`);
  process.exit(1);
});
