import { chromium } from 'playwright-core';
import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const outputDir = path.join(repoRoot, 'exports/mission_10_3/assets');
await mkdir(outputDir, { recursive: true });

const browser = await chromium.launch({ headless: true, args: ['--no-sandbox', '--disable-setuid-sandbox', '--disable-gpu'] });
try {
  const page = await browser.newPage({ viewport: { width: 1600, height: 900 }, deviceScaleFactor: 1 });
  await page.addInitScript(() => {
    const callbacks = new Map();
    let nextCallback = 1;
    window.__TAURI_INTERNALS__ = {
      transformCallback(callback) {
        const id = nextCallback++;
        callbacks.set(id, callback);
        return id;
      },
      unregisterCallback(id) { callbacks.delete(id); },
      runCallback(id, payload) { callbacks.get(id)?.(payload); },
      invoke: async (command, args = {}) => {
        if (command === 'plugin:event|listen') return args.handler;
        if (command === 'plugin:event|unlisten' || command === 'plugin:event|emit') return null;
        if (command === 'get_system_info') return { os: 'linux', defaultDownloadFolder: '/tmp/Downloads', defaultExportFolder: '/tmp/ToolsOnDesk/Exportados' };
        if (command === 'get_first_run_status') return { isFirstRun: false, completed: true, dismissed: false, allEssentialReady: true };
        if (command === 'get_migration_status') return { hasLegacyData: false, isMigrated: true, currentStep: 'COMPLETED', message: 'OK', progressPercent: 100, preservedProjectsCount: 0, preservedAssetsCount: 0, preservedTasksCount: 0, preservedHistoryCount: 0, preservedErrorLogsCount: 0, credentialsMigrated: false, binariesReused: false };
        if (command === 'get_nvidia_key_status') return { has_key: false, masked_key: null, validated: false, last_validated_at: null };
        if (command === 'get_tasks' || command === 'get_history' || command === 'list_nvidia_models' || command === 'list_creative_projects' || command === 'list_creative_assets' || command === 'list_creative_templates' || command === 'get_creative_skills' || command === 'list_image_model_capabilities') return [];
        if (command === 'get_preference') return null;
        return null;
      },
    };
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_event, id) => callbacks.delete(id) };
    window.__TAURI__ = { core: { invoke: window.__TAURI_INTERNALS__.invoke } };
  });

  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto('http://127.0.0.1:1420/', { waitUntil: 'networkidle' });
  await page.locator('nav').getByRole('button').filter({ hasText: 'Creative Studio' }).click();
  await page.getByRole('heading', { name: 'Creative Studio', exact: true }).waitFor();
  await page.screenshot({ path: path.join(outputDir, 'creative-studio-overview.png') });
  await page.getByRole('button', { name: /Motion Design/ }).click();
  await page.getByText('Crie Motion Design Profissional', { exact: true }).waitFor();
  await page.screenshot({ path: path.join(outputDir, 'creative-studio-motion.png'), fullPage: true });
  if (errors.length) throw new Error(`Creative Studio UI failed to render: ${errors.join('; ')}`);
  const metadata = {
    schema: 'toolsondesk-motion-ad-assets@1',
    captured_at: new Date().toISOString(),
    viewport: { width: 1600, height: 900 },
    source: 'Local ToolsOnDesk Vite build; rendered React screens with inert local Tauri IPC responses for read-only UI loading.',
    files: ['creative-studio-overview.png', 'creative-studio-motion.png'],
  };
  await writeFile(path.join(outputDir, 'asset-capture.json'), JSON.stringify(metadata, null, 2));
  process.stdout.write(`${JSON.stringify(metadata)}\n`);
} finally {
  await browser.close();
}
