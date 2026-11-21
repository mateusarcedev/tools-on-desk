#!/usr/bin/env node
import os from 'node:os';
import { createHash } from 'node:crypto';
import { mkdir, readFile, readdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { motionFrameContractSource } from './motion_frame_contract.mjs';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const runtimeRoot = path.resolve(process.env.MOTION_RUNTIME_DIR || path.join(os.tmpdir(), 'toolsondesk-motion-smoke-runtime'));
const cliPath = path.join(runtimeRoot, 'node_modules/@technomanceer/motion-cli/bin/motion.mjs');
const corePath = path.join(runtimeRoot, 'node_modules/@technomanceer/motion-core/index.js');
const outputDir = path.resolve(process.argv[2] || path.join(repoRoot, 'exports/mission_10_3/smoke/replay'));
const frameDir = path.join(outputDir, 'frames');
const compositionPath = path.join(outputDir, 'composition.html');
const videoPath = path.join(outputDir, 'motion-smoke.mp4');
const contactSheetPath = path.join(outputDir, 'contact-sheet.png');

async function run(binary, args, { cwd = repoRoot, env = process.env } = {}) {
  return await new Promise((resolve, reject) => {
    const child = spawn(binary, args, { cwd, env, stdio: ['ignore', 'pipe', 'pipe'] });
    let stdout = '';
    let stderr = '';
    child.stdout.setEncoding('utf8').on('data', (chunk) => { stdout += chunk; });
    child.stderr.setEncoding('utf8').on('data', (chunk) => { stderr += chunk; });
    child.once('error', reject);
    child.once('close', (code, signal) => {
      if (code !== 0) reject(new Error(`${binary} exited ${code ?? signal}:\n${stderr}\n${stdout}`));
      else resolve({ stdout, stderr });
    });
  });
}

async function sha256(filePath) {
  const data = await readFile(filePath);
  return createHash('sha256').update(data).digest('hex');
}

async function saveLog(filename, result) {
  await writeFile(path.join(outputDir, filename), `${result.stdout}${result.stderr ? `\nSTDERR:\n${result.stderr}` : ''}`);
}

await mkdir(frameDir, { recursive: true });
const template = await readFile(path.join(repoRoot, 'tests/fixtures/motion_60_frame_smoke.html'), 'utf8');
if (!template.includes('/*MOTION_FRAME_CONTRACT*/')) throw new Error('Smoke fixture is missing the frame contract marker.');
const composition = template.replace('/*MOTION_FRAME_CONTRACT*/', motionFrameContractSource());
await writeFile(compositionPath, composition);

const packageNames = [
  '@technomanceer/motion-core',
  '@technomanceer/motion-cli',
  '@technomanceer/motion-studio',
  '@technomanceer/motion-studio-skills',
];
const packageVersions = {};
for (const name of packageNames) {
  const pkg = JSON.parse(await readFile(path.join(runtimeRoot, 'node_modules', name, 'package.json'), 'utf8'));
  packageVersions[name] = pkg.version;
  if (pkg.version !== '1.1.1') throw new Error(`${name} expected 1.1.1, got ${pkg.version}`);
}

const doctor = await run(process.execPath, [cliPath, 'doctor'], { env: process.env });
await saveLog('motion-doctor.log', doctor);
const frameCommand = [cliPath, 'render', 'frames', compositionPath, frameDir, '--frames=60', '--fps=30', '--width=640', '--height=360', '--seed=73'];
const frameRender = await run(process.execPath, frameCommand);
await saveLog('render-frames.log', frameRender);
const videoCommand = [cliPath, 'render', 'video', frameDir, videoPath, '--fps=30'];
const videoRender = await run(process.execPath, videoCommand);
await saveLog('render-video.log', videoRender);
const determinismDir = path.join(outputDir, 'qa-determinism');
const determinismCommand = [
  cliPath, 'qa', 'determinism', compositionPath,
  '--duration=2', '--fps=30', '--width=640', '--height=360', '--seed=73', `--output=${determinismDir}`,
];
const determinismRun = await run(process.execPath, determinismCommand);
await saveLog('qa-determinism.log', determinismRun);
const determinismReport = JSON.parse(determinismRun.stdout);
if (!determinismReport.passed || determinismReport.duration !== 2 || determinismReport.dimensions.width !== 640 || determinismReport.dimensions.height !== 360) {
  throw new Error(`MOTION Core determinism QA failed or returned the wrong render dimensions: ${determinismRun.stdout}`);
}

const frameNames = (await readdir(frameDir)).filter((name) => /^\d{4}\.png$/.test(name)).sort();
if (frameNames.length !== 60 || frameNames[0] !== '0000.png' || frameNames.at(-1) !== '0059.png') {
  throw new Error(`Expected exactly 60 freshly numbered frames; found ${frameNames.length}.`);
}
const requiredFrameHashes = await Promise.all(['0000.png', '0030.png', '0059.png'].map((name) => sha256(path.join(frameDir, name))));
if (new Set(requiredFrameHashes).size !== 3) throw new Error('The smoke render did not produce three distinct visual states.');

const { buildContactSheet } = await import(`file://${corePath}`);
await buildContactSheet(frameDir, contactSheetPath, { title: 'MOTION Studio 1.1.1 — 60 frames / 30 fps', cols: 6 });
const stills = [];
for (const [second, label] of [[0, '000'], [1, '030'], [1.966667, '059']]) {
  const stillPath = path.join(outputDir, `video-frame-${label}.png`);
  const result = await run('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-ss', String(second), '-i', videoPath, '-frames:v', '1', '-update', '1', stillPath]);
  stills.push({ path: path.basename(stillPath), sha256: await sha256(stillPath), log: result.stdout.trim() });
}

const ffprobe = await run('ffprobe', [
  '-v', 'error', '-select_streams', 'v:0', '-show_entries', 'stream=codec_name,width,height,r_frame_rate,avg_frame_rate,nb_frames,duration',
  '-show_entries', 'format=duration,size', '-of', 'json', videoPath,
]);
await writeFile(path.join(outputDir, 'ffprobe.json'), ffprobe.stdout);
const media = JSON.parse(ffprobe.stdout);
const stream = media.streams?.[0];
if (stream?.codec_name !== 'h264' || stream.width !== 640 || stream.height !== 360 || stream.nb_frames !== '60' || stream.duration !== '2.000000') {
  throw new Error(`Unexpected smoke MP4 metadata: ${ffprobe.stdout}`);
}

const commands = [
  { executable: process.execPath, args: [cliPath, 'doctor'] },
  { executable: process.execPath, args: frameCommand },
  { executable: process.execPath, args: videoCommand },
  { executable: process.execPath, args: determinismCommand },
  { executable: 'Core API', args: ['buildContactSheet', frameDir, contactSheetPath] },
];
const manifest = {
  schema: 'toolsondesk-motion-smoke@1',
  generatedAt: new Date().toISOString(),
  packageVersions,
  browser: doctor.stdout.match(/Chromium[^\n]*\n[^\n]*/)?.[0] || 'See motion-doctor.log',
  commands,
  outputs: {
    composition: { path: path.basename(compositionPath), sha256: await sha256(compositionPath) },
    frames: { directory: 'frames/', count: frameNames.length, first: frameNames[0], last: frameNames.at(-1), representativeSha256: requiredFrameHashes },
    contactSheet: { path: path.basename(contactSheetPath), sha256: await sha256(contactSheetPath) },
    video: { path: path.basename(videoPath), sha256: await sha256(videoPath), ffprobe: media },
    decodedVideoStills: stills,
    determinism: { passed: determinismReport.passed, reportPath: determinismReport.reportPath, samples: determinismReport.samples.map(({ frame, identical }) => ({ frame, identical })) },
  },
};
await writeFile(path.join(outputDir, 'manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`);
console.log(JSON.stringify({ outputDir, packageVersions, frameCount: frameNames.length, video: stream, manifest: path.join(outputDir, 'manifest.json') }, null, 2));
