import { execFile } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, readdirSync, existsSync } from 'node:fs';
import path from 'node:path';
import { promisify } from 'node:util';
import { artifactsDir, dataRoot } from './wdio.conf.mjs';

const run = promisify(execFile);

export const xpathText = (tag, text) => `//${tag}[contains(normalize-space(.), "${text}")]`;

export async function shot(name) {
  mkdirSync(artifactsDir, { recursive: true });
  const file = path.join(artifactsDir, `${name}.png`);
  await browser.saveScreenshot(file);
  return file;
}

/** Waits for a visible element matching `selector` and clicks it (real WebDriver click). */
export async function clickWhenReady(selector, timeout = 20_000) {
  const el = await $(selector);
  await el.waitForDisplayed({ timeout });
  await el.waitForClickable({ timeout });
  await el.click();
}

export const button = (text) => xpathText('button', text);

/**
 * Read-only backend probe through the real Tauri IPC. Used ONLY to verify what the interface
 * shows against the backend's truth; it never performs a user action.
 */
export async function ipc(command, args = {}) {
  return browser.executeAsync((cmd, payload, done) => {
    window.__TAURI_INTERNALS__.invoke(cmd, payload).then((value) => done({ ok: true, value }), (error) => done({ ok: false, error: String(error) }));
  }, command, args);
}

export function managedTool(name) {
  return path.join(dataRoot, 'binaries', name);
}

export async function ffprobeVideo(file) {
  const { stdout } = await run(managedTool('ffprobe'), ['-v', 'error', '-count_frames', '-select_streams', 'v:0',
    '-show_entries', 'stream=codec_name,pix_fmt,width,height,r_frame_rate,nb_read_frames:format=duration', '-of', 'json', file], { env: {} });
  return JSON.parse(stdout);
}

export const sha256 = (file) => createHash('sha256').update(readFileSync(file)).digest('hex');

export function processesMentioning(needle) {
  return readdirSync('/proc').filter((pid) => /^\d+$/.test(pid)).filter((pid) => {
    try { return readFileSync(`/proc/${pid}/cmdline`, 'utf8').includes(needle); } catch { return false; }
  }).length;
}

/** Newest run directory of a MOTION project, if any. */
export function latestRun(projectId) {
  const renders = path.join(dataRoot, 'projects', 'motion', projectId, 'renders');
  if (!existsSync(renders)) return null;
  const runs = readdirSync(renders).map((name) => path.join(renders, name));
  return runs.sort().at(-1) ?? null;
}

export function allMotionProjects() {
  const root = path.join(dataRoot, 'projects', 'motion');
  return existsSync(root) ? readdirSync(root) : [];
}

import { execFileSync } from 'node:child_process';
import { statSync } from 'node:fs';

/** Newest .mp4 below `root` (the app writes exports under the isolated HOME). */
export function newestMp4(root) {
  const out = execFileSync('find', [root, '-name', '*.mp4', '-type', 'f'], { encoding: 'utf8' }).split('\n').filter(Boolean);
  return out.sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)[0] ?? null;
}

/** Luma statistics of one decoded frame (managed ffmpeg): proves the video is not blank. */
export async function frameStats(file, seconds) {
  const { stderr, stdout } = await run(managedTool('ffmpeg'), ['-v', 'error', '-ss', String(seconds), '-i', file, '-frames:v', '1',
    '-vf', 'signalstats,metadata=print:file=-', '-f', 'null', '-'], { env: {} });
  const text = `${stdout}${stderr}`;
  const pick = (key) => Number(text.match(new RegExp(`lavfi.signalstats.${key}=([0-9.]+)`))?.[1]);
  return { yavg: pick('YAVG'), ymin: pick('YMIN'), ymax: pick('YMAX') };
}

export async function setField(label, value) {
  const input = await $(`//label[normalize-space()="${label}"]/following-sibling::input`);
  await input.waitForDisplayed({ timeout: 15_000 });
  // Real keystrokes: select the current content and type over it (setValue does not clear
  // React-controlled number inputs, producing e.g. "1080360").
  await input.click();
  await browser.keys(['Control', 'a']);
  await browser.keys(String(value).split(''));
  await browser.waitUntil(async () => (await input.getValue()) === String(value), { timeout: 5_000, timeoutMsg: `${label} did not take ${value}` });
}

/** Drives briefing -> plan -> storyboard -> composition through the real UI. */
export async function buildComposition(description) {
  await clickWhenReady(button('Creative Studio'));
  await clickWhenReady(button('Motion Design'));
  await clickWhenReady(button('Publicidade'));
  const textarea = await $('textarea');
  await textarea.waitForDisplayed({ timeout: 20_000 });
  await textarea.setValue(description);
  await clickWhenReady(button('Criar Storyboard com IA'));
  await clickWhenReady(button('Próximo: Estilo'));
  await clickWhenReady(button('Próximo: Mensagem'));
  await clickWhenReady(button('Estruturar Projeto no Estúdio'));
  await clickWhenReady(button('Aprovar Plano e Ir para Storyboard'), 90_000);
  await clickWhenReady(button('Aprovar Todas as Cenas'));
  await clickWhenReady(button('Converter para Composição'));
  await $('//label[normalize-space()="Largura"]').waitForDisplayed({ timeout: 30_000 });
}

export const renderPanel = '//*[@role="status"][contains(., "render MOTION") or contains(., "Render MOTION")]';

export async function startRender() {
  await clickWhenReady(button('Preview Final'));
  await clickWhenReady(button('Renderizar MP4 (MOTION Studio)'));
  await $(renderPanel).waitForDisplayed({ timeout: 60_000 });
}

export async function waitRenderEnd(timeout = 5 * 60_000) {
  let last = '';
  await browser.waitUntil(async () => {
    last = await (await $(renderPanel)).getText().catch(() => last);
    return last.includes('Render MOTION concluído') || last.includes('Falha no render');
  }, { timeout, interval: 500, timeoutMsg: `render did not end: ${last}` });
  return last;
}

export function countMp4(root) {
  return execFileSync('find', [root, '-name', '*.mp4', '-type', 'f'], { encoding: 'utf8' }).split('\n').filter(Boolean).length;
}

export function lastRunManifest(projectId) {
  const run = latestRun(projectId);
  return run ? { run, manifest: JSON.parse(readFileSync(path.join(run, 'render-manifest.json'), 'utf8')) } : null;
}
