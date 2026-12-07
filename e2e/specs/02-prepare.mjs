import assert from 'node:assert/strict';
import { button, clickWhenReady, ipc, shot } from '../helpers.mjs';

async function openTools() {
  await clickWhenReady(button('Verificar meu computador'));
  await $('//*[contains(normalize-space(.), "Verificação do Sistema")]').waitForDisplayed({ timeout: 30_000 });
  await clickWhenReady(button('Continuar para Ferramentas'));
  await $('[data-testid="motion-components"]').waitForDisplayed({ timeout: 60_000 });
}

describe('02 prepare Motion Studio through the Setup Center (real downloads, real progress)', () => {
  it('prepares the managed runtime from the UI (or confirms it is already ready)', async () => {
    await browser.waitUntil(async () => browser.execute(() => '__TAURI_INTERNALS__' in window), { timeout: 30_000 });
    await openTools();
    const before = (await ipc('get_motion_readiness')).value;
    if (!before.ready) {
      assert.ok(await (await $(button('Preparar Motion Studio'))).isDisplayed(), 'offers the preparation');
      await clickWhenReady(button('Preparar Motion Studio'));
      // Real progress: a determinate bar whose percentage grows while the backend works.
      const seen = new Set();
      await browser.waitUntil(async () => {
        const text = await browser.execute(() => document.body.innerText);
        const match = text.match(/(\d{1,3})%/g);
        match?.forEach((m) => seen.add(Number.parseInt(m, 10)));
        const ready = (await ipc('get_motion_readiness')).value.ready;
        return ready;
      }, { timeout: 25 * 60_000, interval: 2_000, timeoutMsg: 'preparation did not finish' });
      assert.ok(seen.size >= 3, `progress percentage must advance in the UI (saw ${[...seen].sort((a, b) => a - b)})`);
    }
    const after = (await ipc('get_motion_readiness')).value;
    assert.ok(after.ready, JSON.stringify(after.components));
    for (const component of after.components) assert.equal(component.status, 'ready', component.id);
    assert.ok(after.components.find((c) => c.id === 'node').detail.includes('gerenciado'));
    assert.ok(after.components.find((c) => c.id === 'ffmpeg').detail.includes('gerenciado'), 'FFmpeg must be the managed one');
  });

  it('shows "Pronto para gerar vídeos." and the render probe succeeds', async () => {
    // Re-evaluate readiness in the visible card.
    await clickWhenReady(button('Verificar novamente')).catch(() => {});
    const line = await $('[data-testid="motion-readiness"]');
    await browser.waitUntil(async () => (await line.getText()).includes('Pronto para gerar vídeos.'), { timeout: 60_000 }).catch(async () => {
      // The card was rendered before the install finished: reopen the tools step to refresh it.
      await browser.refresh();
      await openTools();
    });
    await browser.waitUntil(async () => (await (await $('[data-testid="motion-readiness"]')).getText()).includes('Pronto para gerar vídeos.'), { timeout: 60_000 });
    await shot('02-ready');
    await clickWhenReady(button('Testar renderização'));
    const probe = await $('[data-testid="motion-probe"]');
    await probe.waitForDisplayed({ timeout: 120_000 });
    await browser.waitUntil(async () => (await probe.getText()).length > 0, { timeout: 120_000 });
    const text = await probe.getText();
    assert.ok(text.startsWith('✓'), `real probe (headless Chromium + H.264 encode) must pass: ${text}`);
    await shot('02-probe');
  });

  it('finishes the first-run assistant', async () => {
    await clickWhenReady(button('Concluir Configuração'));
    await clickWhenReady(button('Começar a usar o ToolsOnDesk'));
    await $('//*[contains(normalize-space(.), "Vamos preparar seu ToolsOnDesk")]').waitForDisplayed({ reverse: true, timeout: 20_000 });
    assert.equal((await ipc('get_first_run_status')).value?.isCompleted ?? true, true);
  });
});
