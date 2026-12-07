import assert from 'node:assert/strict';
import { button, clickWhenReady, ipc, shot } from '../helpers.mjs';

describe('01 startup (real Tauri window, real IPC)', () => {
  it('connects the frontend to the Tauri backend', async () => {
    await browser.waitUntil(async () => (await browser.execute(() => '__TAURI_INTERNALS__' in window)), { timeout: 30_000 });
    const info = await ipc('get_motion_readiness');
    assert.ok(info.ok, `IPC must answer: ${JSON.stringify(info)}`);
    assert.ok(Array.isArray(info.value.components) && info.value.components.length === 6);
    assert.match(info.value.platform, /linux/);
  });

  it('shows the first-run Setup assistant', async () => {
    const title = await $('//*[contains(normalize-space(.), "Vamos preparar seu ToolsOnDesk")]');
    await title.waitForDisplayed({ timeout: 30_000 });
    await shot('01-setup-welcome');
    await clickWhenReady(button('Verificar meu computador'));
    await $('//*[contains(normalize-space(.), "Verificação do Sistema")]').waitForDisplayed({ timeout: 30_000 });
  });

  it('lists the six Motion Studio components exactly as the backend reports them', async () => {
    await clickWhenReady(button('Continuar para Ferramentas'));
    const list = await $('[data-testid="motion-components"]');
    await list.waitForDisplayed({ timeout: 60_000 });
    const backend = (await ipc('get_motion_readiness')).value;
    for (const component of backend.components) {
      const row = await $(`[data-testid="motion-component-${component.id}"]`);
      await row.waitForDisplayed({ timeout: 10_000 });
      const text = await row.getText();
      assert.ok(text.includes(component.name), `${component.id} row shows its name`);
      const marker = component.status === 'ready' ? '✓' : component.status === 'missing' ? '•' : '!';
      assert.ok(text.startsWith(marker), `${component.id}: backend says ${component.status}, UI shows "${text.slice(0, 40)}"`);
    }
    const line = await (await $('[data-testid="motion-readiness"]')).getText();
    assert.equal(line.includes('Pronto para gerar vídeos.'), backend.ready, `UI claim must equal backend readiness (${backend.ready}): ${line}`);
    await shot('01-setup-tools');
  });
});
