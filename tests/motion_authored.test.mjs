// M18 — authored composition path: static validation, CSP-locked assembly, sandboxed execution
// (timeouts, determinism, network) and export parity with the real MOTION CLI.
import nodeTest from 'node:test';
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { mkdtemp, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { validateAuthoredPackage, buildAuthoredHtml, checkAuthoredInBrowser, AUTHORED_CSP } from '../scripts/motion_authored.mjs';
import { PACKAGE } from '../examples/authored/noite-das-estrelas.mjs';
import { coreRoot, decodePng, detectRealTools, diff, makePngDataUrl, meanLuma, motionCli, openBrowser, readPng, run } from './helpers/motion_test_kit.mjs';

const skipReason = await detectRealTools();
const realSkip = skipReason && process.env.MOTION_PARITY_REQUIRED !== '1' ? skipReason : false;
const coreSkip = !coreRoot ? 'MOTION runtime not found (set MOTION_RUNTIME_DIR)' : false;
const real = (name, fn) => nodeTest(name, { skip: realSkip, timeout: 300_000 }, fn);

const base = (over = {}) => ({ schema: 'toolsondesk-authored@1', title: 't', width: 360, height: 640, fps: 20, duration_sec: 2, background: '#101820', styles: '', markup: '<div id="a" style="position:absolute;left:40px;top:200px;width:280px;height:120px;background:#15F5BA"></div>', script: "const a = document.getElementById('a'); function onFrame(t) { a.style.transform = 'translateX(' + (t * 20) + 'px)'; }", ...over });

async function fixture(work) {
  const assetRoot = path.join(work, 'assets'); await mkdir(assetRoot, { recursive: true });
  const file = path.join(assetRoot, 'lua.png'); await writeFile(file, Buffer.from(makePngDataUrl(128).split(',')[1], 'base64'));
  return { coreRoot, assetRoots: [assetRoot], assets: [{ id: 'demo-lua', name: 'lua.png', file_path: file }] };
}

nodeTest('static validation rejects every forbidden capability and accepts the SVG namespace', () => {
  const cases = [
    ['fetch("/x")', 'rede'], ['new XMLHttpRequest()', 'rede'], ['new WebSocket("x")', 'rede'], ['import("x")', 'import'],
    ['eval("1")', 'eval'], ['new Function("x")', 'Function'], ['setTimeout(f, 1)', 'temporizadores'], ['requestAnimationFrame(f)', 'requestAnimationFrame'],
    ['Date.now()', 'Date'], ['performance.now()', 'performance'], ['Math.random()', 'Math.random'], ['localStorage.x = 1', 'armazenamento'],
    ['document.cookie', 'cookies'], ['el.innerHTML = s', 'injeção'], ['document.write(s)', 'document.write'], ['el.addEventListener("x", f)', 'listeners'],
    ['el.onclick = f', 'handler'], ["el.setAttribute('onload', 'x')", 'atributo de evento'], ['window.open("x")', 'window.open'], ['parent.x', 'outras janelas'],
    ['location.href = "x"', 'navegação'], ['new Worker("x")', 'workers'], ['const u = "https://evil.example/x"', 'URL externa'], ['globalThis.x', 'globalThis'],
  ];
  for (const [code, what] of cases) {
    const r = validateAuthoredPackage(base({ script: `function onFrame(t) { ${code}; }` }));
    assert.equal(r.status, 'FAIL', code);
    assert.ok(r.issues.some((i) => i.code === 'AUTHORED_FORBIDDEN' && i.message.includes(what)), `${code}: ${JSON.stringify(r.issues)}`);
  }
  assert.equal(validateAuthoredPackage(base({ script: "const NS = 'http://www.w3.org/2000/svg'; function onFrame(t) {}" })).status, 'PASS');
});

nodeTest('markup/styles: active elements, handlers, external refs and unapproved assets are rejected', () => {
  for (const markup of ['<script>x</script>', '<iframe src="x"></iframe>', '<img src="https://x/y.png">', '<div onclick="x"></div>', '<svg><foreignObject></foreignObject></svg>', '<a href="javascript:alert(1)">x</a>', '<img src="data:text/html,x">']) {
    assert.equal(validateAuthoredPackage(base({ markup })).status, 'FAIL', markup);
  }
  for (const styles of ['@import url(x.css);', 'div{background:url(https://x/y.png)}', '@font-face{font-family:x;src:url(x.woff)}']) {
    assert.equal(validateAuthoredPackage(base({ styles })).status, 'FAIL', styles);
  }
  const r = validateAuthoredPackage(base({ markup: '<img src="asset:nao-aprovado">' }), { assets: [{ id: 'demo-lua' }] });
  assert.ok(r.issues.some((i) => i.code === 'AUTHORED_ASSET'));
  assert.ok(validateAuthoredPackage(base({ script: 'function notOnFrame(){}' })).issues.some((i) => i.code === 'AUTHORED_CONTRACT'));
  assert.ok(validateAuthoredPackage(base({ script: `function onFrame(t){}//${'x'.repeat(210 * 1024)}` })).issues.some((i) => i.code === 'AUTHORED_TOO_LARGE'));
  assert.ok(validateAuthoredPackage(base({ duration_sec: 999 })).issues.some((i) => i.code === 'AUTHORED_DIMENSIONS'));
});

nodeTest('the homologation example passes static validation', () => {
  assert.equal(validateAuthoredPackage(PACKAGE, { assets: [{ id: 'demo-lua' }] }).status, 'PASS');
});

nodeTest('the app writes the document: CSP first, assets embedded, script closed safely', { skip: coreSkip }, async () => {
  const work = await mkdtemp(path.join(os.tmpdir(), 'tod-auth-'));
  try {
    const opts = await fixture(work);
    await assert.rejects(buildAuthoredHtml(base({ script: "const s = '</script>'; function onFrame(t) {}" }), opts), (e) => e.code === 'AUTHORED_FORBIDDEN', 'a closing script tag in the code is rejected');
    const { html } = await buildAuthoredHtml(base({ markup: '<img id="i" src="asset:demo-lua" style="width:10px">' }), opts);
    const head = html.slice(0, html.indexOf('</head>'));
    assert.ok(head.indexOf('Content-Security-Policy') < head.indexOf('<style>'), 'CSP before anything the package controls');
    assert.ok(html.includes(AUTHORED_CSP));
    assert.match(html, /src="data:image\/png;base64,/);
    assert.doesNotMatch(html, /asset:demo-lua/);
    assert.equal((html.match(/<\/script>/g) ?? []).length, 2, 'the package cannot close the host script');
    await assert.rejects(buildAuthoredHtml(base({ script: 'function onFrame(t){ eval("x") }' }), opts), (e) => e.code === 'AUTHORED_FORBIDDEN');
    // Preview page: host-owned postMessage bridge that only trusts the embedding parent.
    const preview = await buildAuthoredHtml(base(), { ...opts, preview: true });
    assert.match(preview.html, /e\.source!==window\.parent/);
    assert.match(preview.html, /type:'motion-ready'/);
    assert.match(preview.html, /type:'motion-error'/, 'initialization failures reach the desktop host');
    assert.match(preview.html, /window\.__MOTION_READY__\.then[\s\S]*?\.catch/);
    assert.match(preview.html, /requestId/);
    assert.doesNotMatch(html, /motion-seek/, 'export page has no message bridge');
  } finally { await rm(work, { recursive: true, force: true }); }
});

real('sandbox: a hanging script is stopped by the time budget', async () => {
  const t0 = Date.now();
  const r = await checkAuthoredInBrowser(base({ script: 'function onFrame(t) { if (t > 0.4) { for (;;) {} } }' }), { coreRoot });
  assert.equal(r.status, 'FAIL');
  assert.ok(r.issues.some((i) => i.code === 'AUTHORED_TIMEOUT'), JSON.stringify(r.issues));
  assert.ok(Date.now() - t0 < 60_000);
});

real('sandbox: hidden state (output depends on history) is rejected as non-deterministic', async () => {
  const r = await checkAuthoredInBrowser(base({ script: "const a = document.getElementById('a'); let n = 0; function onFrame(t) { n++; a.style.opacity = (n % 2) ? '1' : '0.2'; }" }), { coreRoot });
  assert.ok(r.issues.some((i) => i.code === 'AUTHORED_NONDETERMINISTIC'), JSON.stringify(r.issues));
});

real('sandbox: an obfuscated network attempt that slips past the text scan is blocked by the CSP', async () => {
  let hits = 0;
  const server = createServer((req, res) => { hits++; res.end('x'); });
  await new Promise((r) => server.listen(0, '127.0.0.2', r));
  const port = server.address().port;
  try {
    const script = `const u = 'ht' + 'tp:/' + '/127.0.0.2:${port}/leak'; const img = document.createElement('img'); img.src = u; document.getElementById('a').appendChild(img); function onFrame(t) {}`;
    assert.equal(validateAuthoredPackage(base({ script })).status, 'PASS', 'the deny-list alone does not catch it');
    await checkAuthoredInBrowser(base({ script }), { coreRoot });
    assert.equal(hits, 0, 'no request reached the server');
  } finally { server.close(); }
});

real('homologation example: sandbox PASS, export frames from the real MOTION CLI match the preview', async () => {
  const work = await mkdtemp(path.join(os.tmpdir(), 'tod-auth-real-'));
  let browser;
  try {
    const opts = await fixture(work);
    const check = await checkAuthoredInBrowser(PACKAGE, opts);
    assert.notEqual(check.status, 'FAIL', JSON.stringify(check.issues));
    assert.equal(check.issues.filter((i) => i.code === 'TEXT_CLIPPED').length, 0);
    // Short render of the first 3 s at half size keeps the test fast but uses the real CLI.
    const small = { ...PACKAGE, duration_sec: 12 };
    const exported = await buildAuthoredHtml(small, opts);
    const htmlPath = path.join(work, 'authored.html'); const framesDir = path.join(work, 'frames');
    await writeFile(htmlPath, exported.html);
    const frames = [15, 45, 150, 300];
    const { stdout } = await run(process.execPath, [motionCli, 'render', 'frames', htmlPath, framesDir, `--frames=${frames.map(String).join(',')}`, '--fps=30', '--width=1080', '--height=1920', '--seed=1'], { env: process.env, maxBuffer: 1 << 26, timeout: 240_000 }).catch(async () =>
      run(process.execPath, [motionCli, 'render', 'frames', htmlPath, framesDir, '--frames=301', '--fps=30', '--width=1080', '--height=1920', '--seed=1'], { env: process.env, maxBuffer: 1 << 26, timeout: 280_000 }));
    assert.doesNotMatch(stdout, /"status":\s*"FAIL"/);
    const preview = await buildAuthoredHtml(small, { ...opts, preview: true });
    browser = await openBrowser();
    const page = await browser.newPage({ viewport: { width: 1080, height: 1920 } });
    await page.setContent(preview.html, { waitUntil: 'load' });
    await page.evaluate(async () => { await window.__MOTION_READY__; });
    for (const f of frames) {
      await page.evaluate(async (frame) => { await window.__onFrame__({ frame, time: frame / 30, progress: frame / 360, fps: 30, totalFrames: 360, seed: 1 }); await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))); }, f);
      const shot = decodePng(await page.screenshot());
      const exportedPng = await readPng(path.join(framesDir, `${String(f).padStart(4, '0')}.png`));
      const d = diff(shot, exportedPng, 24);
      assert.ok(d.mean <= 1.5 && d.strongFraction <= 0.01, `frame ${f} preview vs export ${JSON.stringify(d)}`);
      assert.ok(meanLuma(exportedPng) > 10, `frame ${f} not black`);
    }
  } finally {
    await browser?.close();
    await rm(work, { recursive: true, force: true });
  }
});

nodeTest('example JSON shipped with the app is in sync with the .mjs fixture', async () => {
  const json = JSON.parse(await readFile(new URL('../examples/authored/noite-das-estrelas.authored.json', import.meta.url), 'utf8'));
  assert.deepEqual(json, JSON.parse(JSON.stringify(PACKAGE)));
});
