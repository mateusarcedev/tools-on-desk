// Desktop E2E against the REAL ToolsOnDesk Tauri window (WebdriverIO -> tauri-driver ->
// WebKitWebDriver -> WebKitGTK). Nothing here ships with the app; run on demand:
//   cd e2e && npm install && npm test
//
// Environment (all optional, defaults shown):
//   E2E_HOME            ~/.cache/ToolsOnDesk-e2e   isolated HOME/XDG tree (reused between runs so the
//                                                  ~500 MB managed runtime is downloaded only once)
//   TAURI_DRIVER        $E2E_HOME/tools/tauri-driver      (cargo install tauri-driver)
//   NATIVE_DRIVER       $E2E_HOME/tools/WebKitWebDriver   (Debian/Ubuntu: package webkitgtk-webdriver)
//   TOOLSONDESK_BIN     ../src-tauri/target/debug/toolsondesk (built after `pnpm build`)
//   E2E_SPEC            run a single spec file name, e.g. 01-startup
import { spawn } from 'node:child_process';
import { mkdirSync, existsSync, rmSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
export const E2E_HOME = process.env.E2E_HOME ?? path.join(os.homedir(), '.cache', 'ToolsOnDesk-e2e');
const tauriDriver = process.env.TAURI_DRIVER ?? path.join(E2E_HOME, 'tools', 'tauri-driver');
const nativeDriver = process.env.NATIVE_DRIVER ?? path.join(E2E_HOME, 'tools', 'WebKitWebDriver');
const application = process.env.TOOLSONDESK_BIN ?? path.resolve(here, '../src-tauri/target/debug/toolsondesk');

// The app under test sees only this isolated tree and its own managed tools.
export const appEnv = {
  DISPLAY: process.env.DISPLAY ?? ':0',
  WAYLAND_DISPLAY: process.env.WAYLAND_DISPLAY ?? '',
  XDG_RUNTIME_DIR: process.env.XDG_RUNTIME_DIR ?? '',
  GDK_BACKEND: 'x11',
  HOME: path.join(E2E_HOME, 'home'),
  XDG_DATA_HOME: path.join(E2E_HOME, 'data'),
  XDG_CACHE_HOME: path.join(E2E_HOME, 'cache'),
  XDG_CONFIG_HOME: path.join(E2E_HOME, 'config'),
  PATH: '/nonexistent',
  TOOLSONDESK_MANAGED_TOOLS_ONLY: '1',
  WEBKIT_DISABLE_COMPOSITING_MODE: '1',
  LIBGL_ALWAYS_SOFTWARE: '1',
};

export const dataRoot = path.join(appEnv.XDG_DATA_HOME, 'ToolsOnDesk');
export const artifactsDir = path.join(E2E_HOME, 'artifacts');

let driverProcess;

export const config = {
  runner: 'local',
  specs: [process.env.E2E_SPEC ? `./specs/${process.env.E2E_SPEC}*.mjs` : './specs/*.mjs'],
  maxInstances: 1,
  hostname: '127.0.0.1',
  port: 4444,
  path: '/',
  capabilities: [{
    browserName: 'wry',
    // WebKitWebDriver has no BiDi: without this wdio v9 asks for webSocketUrl and the session is refused.
    'wdio:enforceWebDriverClassic': true,
    'tauri:options': { application },
  }],
  framework: 'mocha',
  reporters: ['spec'],
  logLevel: 'warn',
  waitforTimeout: 15_000,
  connectionRetryTimeout: 120_000,
  connectionRetryCount: 2,
  mochaOpts: { ui: 'bdd', timeout: 20 * 60_000 },

  onPrepare() {
    for (const dir of ['home', 'data', 'cache', 'config', 'artifacts']) mkdirSync(path.join(E2E_HOME, dir), { recursive: true });
    if (!existsSync(application)) throw new Error(`Build the app first (pnpm build && cargo build): ${application} not found`);
    for (const tool of [tauriDriver, nativeDriver]) {
      if (!existsSync(tool)) throw new Error(`Missing ${tool}. See e2e/README.md`);
    }
    if (process.env.E2E_RESET_DATA === '1') {
      for (const dir of ['data', 'cache']) rmSync(path.join(E2E_HOME, dir), { recursive: true, force: true });
      for (const dir of ['data', 'cache']) mkdirSync(path.join(E2E_HOME, dir), { recursive: true });
    }
    // Fresh app state every run (first-run assistant, empty database/projects) while the managed
    // runtime (motion/, binaries/, cache/) is kept so the ~500 MB download happens only once.
    for (const dir of ['database', 'projects', 'workspace', 'logs', 'vault', 'assets']) {
      rmSync(path.join(dataRoot, dir), { recursive: true, force: true });
    }
    driverProcess = spawn(tauriDriver, ['--native-driver', nativeDriver], {
      stdio: ['ignore', 'inherit', 'inherit'],
      env: appEnv,
    });
    driverProcess.on('error', (error) => { throw error; });
    return new Promise((resolve) => setTimeout(resolve, 1500));
  },

  onComplete() {
    driverProcess?.kill('SIGTERM');
  },

  afterTest: async function (test, _context, { passed }) {
    if (!passed) {
      const name = test.title.replace(/[^a-z0-9]+/gi, '-').slice(0, 60);
      mkdirSync(artifactsDir, { recursive: true });
      await browser.saveScreenshot(path.join(artifactsDir, `FAIL-${name}.png`)).catch(() => {});
    }
  },
};
