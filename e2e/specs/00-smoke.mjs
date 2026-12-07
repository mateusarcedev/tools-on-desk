describe('driver smoke', () => {
  it('controls the real Tauri window', async () => {
    const title = await browser.getTitle();
    console.log('window title:', title);
    const hasTauri = await browser.execute(() => '__TAURI_INTERNALS__' in window);
    console.log('tauri internals:', hasTauri);
    await browser.saveScreenshot('/tmp/claude-1000/wk/smoke.png');
  });
});
