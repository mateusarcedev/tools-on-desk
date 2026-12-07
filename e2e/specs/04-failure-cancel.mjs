import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import path from 'node:path';
import { allMotionProjects, buildComposition, button, clickWhenReady, countMp4, ipc, lastRunManifest, processesMentioning, renderPanel, setField, shot, startRender, waitRenderEnd } from '../helpers.mjs';
import { E2E_HOME } from '../wdio.conf.mjs';

describe('04 failure, retry and cancellation through the real UI', () => {
  let mp4Start;
  before(async () => {
    await browser.waitUntil(async () => browser.execute(() => '__TAURI_INTERNALS__' in window), { timeout: 30_000 });
    assert.ok((await ipc('get_motion_readiness')).value.ready, 'run spec 02 first');
    const later = await $(button('Configurar depois'));
    if (await later.isDisplayed().catch(() => false)) await later.click();
    await buildComposition('Teste E2E de falha e cancelamento.');
    mp4Start = countMp4(E2E_HOME);
  });

  it('a resolution below the engine limit fails with a readable message and produces no video', async () => {
    await setField('Largura', 100);
    await setField('Altura', 640);
    await setField('FPS', 15);
    await setField('Duração (s)', 2);
    await startRender();
    const text = await waitRenderEnd();
    assert.ok(text.includes('Falha no render'), text);
    assert.match(text, /fora dos limites|Entrada inválida/i, 'message explains the cause');
    assert.ok(!/\n\s+at |stack/i.test(text), 'no stack trace shown to the user');
    assert.equal(countMp4(E2E_HOME), mp4Start, 'no video may be presented for a failed export');
    await shot('04-failure');
  });

  it('the UI stays usable and the user can fix the value and retry successfully', async () => {
    await clickWhenReady(button('Voltar para Edição'));
    await setField('Largura', 360);
    await startRender();
    const text = await waitRenderEnd();
    assert.ok(text.includes('Render MOTION concluído'), `retry must succeed: ${text}`);
    assert.equal(countMp4(E2E_HOME), mp4Start + 1);
    await shot('04-retry-ok');
  });

  it('cancels a running export from the task drawer: no video, cancelled manifest, no orphan processes', async () => {
    await clickWhenReady(button('Voltar para Edição'));
    await setField('Duração (s)', 20);          // 300 frames: long enough to cancel mid-render
    const mp4Before = countMp4(E2E_HOME);
    await startRender();
    // wait until frames are really being captured, then open the drawer (Ctrl+J) and cancel
    await browser.waitUntil(async () => /\b([1-9]\d?)%/.test(await (await $(renderPanel)).getText()), { timeout: 120_000, interval: 300 });
    await browser.keys(['Control', 'j']);
    await clickWhenReady(button('Cancelar'), 30_000);
    const project = allMotionProjects().at(-1);
    await browser.waitUntil(() => lastRunManifest(project)?.manifest.status === 'cancelled', { timeout: 60_000, interval: 500, timeoutMsg: 'run did not end as cancelled' });
    const { run } = lastRunManifest(project);
    assert.equal(countMp4(E2E_HOME), mp4Before, 'no incomplete video may be left or presented');
    assert.ok(existsSync(path.join(run, 'frames')), 'frames kept for diagnosis after cancellation');
    await browser.pause(2_000);
    assert.equal(processesMentioning(run), 0, 'no node/chrome/ffmpeg process of the run may survive');
    await shot('04-cancelled');
    // UI still responsive: close the drawer and go back to editing.
    await browser.keys(['Escape']);
    await clickWhenReady(button('Voltar para Edição'));
    assert.ok(await (await $('//label[normalize-space()="Largura"]')).isDisplayed());
  });
});
