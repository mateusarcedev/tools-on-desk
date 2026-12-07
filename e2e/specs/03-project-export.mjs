import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync, existsSync, writeFileSync, mkdirSync } from 'node:fs';
import path from 'node:path';
import { button, clickWhenReady, ffprobeVideo, frameStats, ipc, latestRun, allMotionProjects, newestMp4, sha256, shot } from '../helpers.mjs';
import { E2E_HOME, artifactsDir } from '../wdio.conf.mjs';

const WIDTH = 360, HEIGHT = 640, FPS = 15, DURATION = 2;
const evidence = { scenario: '03 project -> preview -> export' };

async function setField(label, value) {
  const input = await $(`//label[normalize-space()="${label}"]/following-sibling::input`);
  await input.waitForDisplayed({ timeout: 15_000 });
  // Real keystrokes: select the current content and type over it (setValue does not clear
  // React-controlled number inputs, producing e.g. "1080360").
  await input.click();
  await browser.keys(['Control', 'a']);
  await browser.keys(String(value).split(''));
  await browser.waitUntil(async () => (await input.getValue()) === String(value), { timeout: 5_000, timeoutMsg: `${label} did not take ${value}` });
}

describe('03 Motion Studio journey through the real UI: project -> preview -> export -> validate', () => {
  before(async () => {
    await browser.waitUntil(async () => browser.execute(() => '__TAURI_INTERNALS__' in window), { timeout: 30_000 });
    const readiness = (await ipc('get_motion_readiness')).value;
    assert.ok(readiness.ready, 'run spec 02 first (managed runtime must be ready)');
    // The first-run assistant may still be open on a fresh database.
    const later = await $(button('Configurar depois'));
    if (await later.isDisplayed().catch(() => false)) await later.click();
  });

  it('opens Creative Studio > Motion Design and creates a project from a briefing', async () => {
    await clickWhenReady(button('Creative Studio'));
    await clickWhenReady(button('Motion Design'));
    // The briefing form only becomes editable after a project type is chosen (state.briefing starts null).
    await clickWhenReady(button('Publicidade'));
    const textarea = await $('textarea');
    await textarea.waitForDisplayed({ timeout: 20_000 });
    await textarea.setValue('Vídeo curto de teste E2E do ToolsOnDesk com texto animado.');
    await clickWhenReady(button('Criar Storyboard com IA'));
    await clickWhenReady(button('Próximo: Estilo'));
    await clickWhenReady(button('Próximo: Mensagem'));
    await clickWhenReady(button('Estruturar Projeto no Estúdio'));
    await $(button('Aprovar Plano e Ir para Storyboard')).waitForDisplayed({ timeout: 90_000 });
    await shot('03-plan');
  });

  it('approves the storyboard and converts it into a composition', async () => {
    await clickWhenReady(button('Aprovar Plano e Ir para Storyboard'));
    await clickWhenReady(button('Aprovar Todas as Cenas'));
    await clickWhenReady(button('Converter para Composição'));
    await $('//label[normalize-space()="Largura"]').waitForDisplayed({ timeout: 30_000 });
    await shot('03-composition');
  });

  it('edits resolution, FPS and duration in the composition inspector', async () => {
    await setField('Largura', WIDTH);
    await setField('Altura', HEIGHT);
    await setField('FPS', FPS);
    await setField('Duração (s)', DURATION);
    const dims = await $(`//*[contains(normalize-space(.), "${WIDTH} × ${HEIGHT}")]`);
    await dims.waitForDisplayed({ timeout: 10_000 });
    assert.ok((await $(`//*[contains(normalize-space(.), "${FPS} fps")]`).isDisplayed()), 'fps shown');
  });

  it('shows the faithful engine preview and seeks the timeline deterministically', async () => {
    const stage = await $('[data-testid="motion-engine-frame"]');
    await stage.waitForDisplayed({ timeout: 90_000 });
    await $('//*[contains(normalize-space(.), "Prévia fiel")]').waitForDisplayed({ timeout: 30_000 });
    const slider = await $('input[type="range"]');
    const size = await slider.getSize();
    const stateOf = () => browser.execute(() => {
      const w = document.querySelector('[data-testid="motion-engine-frame"]').contentWindow;
      return w.__MOTION_STATE__ ? { frame: w.__MOTION_STATE__.frame, time: w.__MOTION_STATE__.time } : null;
    });
    // Real pointer clicks on the slider track: 25%, 75%, back to 25%.
    const clickAt = async (ratio) => { await slider.click({ x: Math.round(size.width * ratio - size.width / 2), y: 0 }); await browser.pause(1200); };
    await clickAt(0.25);
    const first = await stateOf();
    const shotA = await stage.saveScreenshot(path.join(artifactsDir, '03-preview-25.png'));
    await clickAt(0.75);
    const mid = await stateOf();
    assert.ok(mid.frame > first.frame, `forward seek advances the picture (${first.frame} -> ${mid.frame})`);
    await clickAt(0.25);
    const again = await stateOf();
    const shotB = await stage.saveScreenshot(path.join(artifactsDir, '03-preview-25-again.png'));
    assert.equal(again.frame, first.frame, 'seeking back lands on the same frame');
    const hash = (buf) => createHash('sha256').update(buf).digest('hex');
    assert.equal(hash(shotA), hash(shotB), 'same timeline time => identical picture (no accumulated state)');
    evidence.previewFrames = { first, mid, again };
  });

  it('exports the MP4 from the UI with real progress and a success message', async () => {
    await clickWhenReady(button('Preview Final'));
    await clickWhenReady(button('Renderizar MP4 (MOTION Studio)'));
    // The render panel is the role=status block that mentions "render MOTION" (the preview issue
    // banner is also a role=status element, so a bare [role=status] selector is ambiguous).
    const panelSelector = '//*[@role="status"][contains(., "render MOTION") or contains(., "Render MOTION")]';
    const status = await $(panelSelector);
    await status.waitForDisplayed({ timeout: 60_000 });
    const percents = new Set();
    let last = '';
    await browser.waitUntil(async () => {
      last = await (await $(panelSelector)).getText().catch(() => last);
      const match = last.match(/(\d{1,3})%/);
      if (match) percents.add(Number(match[1]));
      return last.includes('Render MOTION concluído') || last.includes('Falha no render');
    }, { timeout: 12 * 60_000, interval: 700, timeoutMsg: 'export did not complete' });
    assert.ok(last.includes('Render MOTION concluído'), `export failed in the UI: ${last}`);
    assert.ok(percents.size >= 3, `progress advanced in the UI: ${[...percents]}`);
    evidence.progressPercents = [...percents].sort((a, b) => a - b);
    await shot('03-export-done');
    await $('video').waitForExist({ timeout: 30_000 });
  });

  it('produced a valid MP4 (ffprobe), not blank, with frames cleaned up', async () => {
    const video = newestMp4(E2E_HOME);
    assert.ok(video, 'an MP4 exists under the isolated home');
    const probe = await ffprobeVideo(video);
    const s = probe.streams[0];
    assert.equal(s.codec_name, 'h264');
    assert.equal(s.pix_fmt, 'yuv420p');
    assert.equal(`${s.width}x${s.height}`, `${WIDTH}x${HEIGHT}`);
    assert.equal(s.r_frame_rate, `${FPS}/1`);
    assert.equal(s.nb_read_frames, String(FPS * DURATION));
    assert.ok(Math.abs(Number(probe.format.duration) - DURATION) < 0.1, probe.format.duration);
    const stats = await frameStats(video, 1);
    assert.ok(stats.yavg > 5 && stats.ymax - stats.ymin > 40, `decoded mid frame must have content: ${JSON.stringify(stats)}`);
    const projects = allMotionProjects();
    assert.ok(projects.length >= 1, 'a project was created by the export');
    const run = latestRun(projects[0]);
    assert.ok(run && !existsSync(path.join(run, 'frames')), 'frames removed after a validated success');
    const manifest = JSON.parse(readFileSync(path.join(run, 'render-manifest.json'), 'utf8'));
    assert.equal(manifest.status, 'complete');
    assert.ok(!JSON.stringify(manifest.commands).includes('python'));
    Object.assign(evidence, { video, sha256: sha256(video), ffprobe: probe, frameStats: stats, run, projectId: projects[0] });
    mkdirSync(artifactsDir, { recursive: true });
    writeFileSync(path.join(artifactsDir, '03-evidence.json'), JSON.stringify(evidence, null, 2));
  });
});
