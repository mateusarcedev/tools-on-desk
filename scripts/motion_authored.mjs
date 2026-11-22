// Authored compositions (M18) — a producer agent writes a composition specific to the briefing.
//
// Security model (see docs/AUTHORED-COMPOSITION-SECURITY.md):
// * The agent never runs code here: it returns a JSON *package* (styles, markup, script) as text,
//   produced with tools disabled. This module assembles the page itself, so the agent cannot
//   choose the document head, the CSP or where its script runs.
// * The page runs only inside Chromium/WebKit renderer sandboxes (no Node, no filesystem), under a
//   CSP with no network (`default-src 'none'`), no frames, no forms, no base, data: images only.
// * Static validation rejects network/storage/timer/eval/HTML-injection APIs, event-handler
//   attributes, external URLs and non-deterministic sources before anything executes.
// * Execution happens first in a disposable headless Chromium with a JS heap cap and per-frame
//   time budget, plus a determinism check (seek A, B, A must give identical pixels). Only a package
//   that passes is previewed in the app (iframe sandbox="allow-scripts", no same-origin) or
//   rendered by the MOTION CLI.
// The static scan is defense in depth, not a proof of safety; the CSP and the renderer sandbox
// are the real boundaries. Their limits are documented, not hidden.

import { createHash } from 'node:crypto';
import { motionFrameContractSource } from './motion_frame_contract.mjs';
import { inlineCoreModule, loadCore, resolveApprovedAsset } from './motion_composition_adapter.mjs';

export const AUTHORED_SCHEMA = 'toolsondesk-authored@1';
export const LIMITS = { script: 200 * 1024, markup: 512 * 1024, styles: 128 * 1024, frameBudgetMs: 1500, maxDuration: 180 };
export const AUTHORED_CSP = "default-src 'none'; img-src data:; font-src data:; style-src 'unsafe-inline'; script-src 'unsafe-inline' http://127.0.0.1:*; connect-src 'none'; frame-src 'none'; child-src 'none'; worker-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; media-src data:";

const ASSET_TOKEN = /asset:([A-Za-z0-9_-]{1,64})/g;

// Forbidden in the script: network, storage, timers, eval, HTML injection, navigation, workers,
// cross-window access and non-deterministic sources. Matched on the code with strings and
// comments left in, so an occurrence anywhere is rejected (no attempt to parse around it).
const SCRIPT_DENY = [
  [/\bfetch\b/, 'rede (fetch)'], [/\bXMLHttpRequest\b/, 'rede (XMLHttpRequest)'], [/\bWebSocket\b/, 'rede (WebSocket)'],
  [/\bEventSource\b/, 'rede (EventSource)'], [/\bsendBeacon\b/, 'rede (sendBeacon)'], [/\bimport\s*\(/, 'import dinâmico'],
  [/(^|[^.\w])import\s+[\w{*]/m, 'import estático'], [/\brequire\s*\(/, 'require'], [/\beval\b/, 'eval'],
  [/\bFunction\s*\(/, 'construtor Function'], [/\bset(?:Timeout|Interval)\b/, 'temporizadores (não determinístico)'],
  [/\brequestAnimationFrame\b/, 'requestAnimationFrame (não determinístico)'], [/\bDate\b/, 'Date (não determinístico)'],
  [/\bperformance\b/, 'performance (não determinístico)'], [/\bMath\s*\.\s*random\b/, 'Math.random (use o seed do frame)'],
  [/\bcrypto\b/, 'crypto'], [/\b(?:local|session)Storage\b/, 'armazenamento'], [/\bindexedDB\b/, 'armazenamento'],
  [/\bcookie\b/, 'cookies'], [/\bnavigator\b/, 'navigator'], [/\blocation\b/, 'navegação'], [/\bopen\s*\(/, 'window.open'],
  [/\b(?:parent|top|opener|frames)\b/, 'acesso a outras janelas'], [/\bpostMessage\b/, 'postMessage'],
  [/\b(?:Shared|Service)?Worker\b/, 'workers'], [/\bBlob\b/, 'Blob'], [/\bcreateObjectURL\b/, 'URLs de objeto'],
  [/\b(?:inner|outer)HTML\b/, 'injeção de HTML'], [/\binsertAdjacentHTML\b/, 'injeção de HTML'], [/\bdocument\s*\.\s*write/, 'document.write'],
  [/\bsetAttribute\s*\(\s*['"`]\s*on/i, 'atributo de evento'], [/\.on[a-z]+\s*=/, 'handler de evento'], [/\baddEventListener\b/, 'listeners de evento'],
  [/\bcreateElement\s*\(\s*['"`](?:script|iframe|object|embed|link|meta|base|form)/i, 'elemento ativo'],
  [/javascript\s*:/i, 'URL javascript:'], [/https?:\/\/(?!www\.w3\.org\/(?:2000\/svg|1999\/xlink|1999\/xhtml)\b)/i, 'URL externa'], [/\bwindow\s*\[/, 'acesso dinâmico a window'], [/\bglobalThis\b/, 'globalThis'],
  [/\b__proto__\b|\bconstructor\s*\[/, 'manipulação de protótipo'], [/<\/?script/i, 'tag script'],
];
const MARKUP_DENY = [
  [/<\s*(script|iframe|object|embed|link|meta|base|form|input|button|textarea|foreignObject|audio|video|portal|frame|frameset|applet)\b/i, 'elemento ativo ou incorporado'],
  [/\son[a-z]+\s*=/i, 'atributo de evento'], [/javascript\s*:/i, 'URL javascript:'], [/data\s*:\s*text\/html/i, 'data URI HTML'],
  [/\b(?:href|src|xlink:href)\s*=\s*["']\s*(?!#|asset:)[^"']+["']/i, 'referência externa (use #id ou asset:ID)'],
  [/@import/i, '@import'], [/url\(\s*["']?\s*(?!#|asset:)/i, 'url() externa'],
];
const STYLE_DENY = [
  [/@import/i, '@import'], [/url\(\s*["']?\s*(?!#|asset:)/i, 'url() externa'], [/expression\s*\(/i, 'expression()'],
  [/-moz-binding|behavior\s*:/i, 'binding'], [/@font-face/i, '@font-face (use fontes do sistema/aprovadas)'], [/<\/?style/i, 'tag style'],
];

const issue = (code, field, message, extra = {}) => ({ code, field, message, ...extra });

/** Pure static validation of a package; nothing runs. */
export function validateAuthoredPackage(pkg, { assets = [] } = {}) {
  const issues = [];
  if (!pkg || typeof pkg !== 'object') return { status: 'FAIL', issues: [issue('AUTHORED_INVALID', null, 'O pacote autoral não é um objeto JSON.')] };
  if (pkg.schema !== AUTHORED_SCHEMA) issues.push(issue('AUTHORED_SCHEMA', 'schema', `schema deve ser "${AUTHORED_SCHEMA}".`));
  const int = (v, min, max) => Number.isInteger(v) && v >= min && v <= max;
  if (!int(pkg.width, 320, 3840) || !int(pkg.height, 240, 3840)) issues.push(issue('AUTHORED_DIMENSIONS', 'width/height', 'Largura/altura inteiras entre 320 e 3840.'));
  if (!int(pkg.fps, 15, 60)) issues.push(issue('AUTHORED_DIMENSIONS', 'fps', 'fps inteiro entre 15 e 60.'));
  if (!(Number.isFinite(pkg.duration_sec) && pkg.duration_sec > 0 && pkg.duration_sec <= LIMITS.maxDuration)) issues.push(issue('AUTHORED_DIMENSIONS', 'duration_sec', `Duração entre 0 e ${LIMITS.maxDuration}s.`));
  if (!/^#[\da-f]{6}$/i.test(String(pkg.background ?? ''))) issues.push(issue('AUTHORED_INVALID', 'background', 'background deve ser #RRGGBB.'));
  for (const [field, max] of [['script', LIMITS.script], ['markup', LIMITS.markup], ['styles', LIMITS.styles]]) {
    const v = pkg[field] ?? '';
    if (typeof v !== 'string') issues.push(issue('AUTHORED_INVALID', field, `${field} deve ser texto.`));
    else if (Buffer.byteLength(v, 'utf8') > max) issues.push(issue('AUTHORED_TOO_LARGE', field, `${field} excede ${max / 1024} KiB.`));
  }
  const scan = (field, rules) => {
    const text = String(pkg[field] ?? '');
    for (const [re, what] of rules) {
      const m = re.exec(text);
      if (m) {
        const line = text.slice(0, m.index).split('\n').length;
        issues.push(issue('AUTHORED_FORBIDDEN', field, `${what} não é permitido (${field}, linha ${line}).`, { line }));
      }
    }
  };
  scan('script', SCRIPT_DENY);
  scan('markup', MARKUP_DENY);
  scan('styles', STYLE_DENY);
  if (!/\bfunction\s+onFrame\s*\(/.test(String(pkg.script ?? ''))) issues.push(issue('AUTHORED_CONTRACT', 'script', 'O script precisa declarar function onFrame(t, frame) { ... }.'));
  const approved = new Set(assets.map((a) => String(a.id)));
  const used = new Set();
  for (const field of ['markup', 'styles', 'script']) for (const m of String(pkg[field] ?? '').matchAll(ASSET_TOKEN)) used.add(m[1]);
  for (const id of used) if (!approved.has(id)) issues.push(issue('AUTHORED_ASSET', null, `asset:${id} não é um asset aprovado deste projeto.`, { asset_id: id }));
  return { status: issues.length ? 'FAIL' : 'PASS', issues, assets_used: [...used] };
}

/** Assembles the page. preview=true embeds the Core modules (no import map), like the adapter. */
export async function buildAuthoredHtml(pkg, options = {}) {
  const report = validateAuthoredPackage(pkg, options);
  if (report.status !== 'PASS') {
    const first = report.issues[0];
    const error = new Error(`${first.message}${report.issues.length > 1 ? ` (+${report.issues.length - 1} outro(s))` : ''}`);
    error.code = first.code; error.details = { issues: report.issues };
    throw error;
  }
  const core = await loadCore(options.coreRoot);
  const manifest = { schema: AUTHORED_SCHEMA, title: String(pkg.title ?? 'Composição autoral'), producer_skill: pkg.producer_skill ?? null, assets: [], dimensions: { width: pkg.width, height: pkg.height, fps: pkg.fps, duration_sec: pkg.duration_sec } };
  const dataUrls = new Map();
  for (const id of report.assets_used) {
    dataUrls.set(id, await resolveApprovedAsset({ id: `authored-${id}`, asset_id: id, layer_type: 'image', content: '' }, options, core, manifest));
  }
  const sub = (text) => String(text ?? '').replace(ASSET_TOKEN, (_, id) => dataUrls.get(id));
  const script = sub(pkg.script).replace(/<\/(script)/gi, '<\\/$1');
  const styles = sub(pkg.styles);
  const markup = sub(pkg.markup);
  const total = Math.round(pkg.duration_sec * pkg.fps);
  let imports = "import { createMotionDriver } from '@technomanceer/motion-core/frame';import { createSvgMotion, easings, lerp, progressAt } from '@technomanceer/motion-core/svg-motion';";
  let driveInit = '';
  const previewErrorBridge = options.preview
    ? `<script>const reportMotionError=(message,phase='initialization')=>{if(window.parent!==window)window.parent.postMessage({type:'motion-error',phase,message:String(message||'Falha ao inicializar o preview autoral')},'*')};window.addEventListener('error',e=>reportMotionError(e.message));window.addEventListener('unhandledrejection',e=>reportMotionError(e.reason&&e.reason.message||e.reason));</script>`
    : '';
  let first = 'window.__onFrame__({frame:0,time:0,progress:0,fps:FPS,totalFrames:TOTAL,seed:0});';
  if (options.preview) {
    const frame = await inlineCoreModule(options.coreRoot, 'design-system/frame.js', '__motionFrameModule', ['createMotionDriver']);
    const svg = await inlineCoreModule(options.coreRoot, 'design-system/svg-motion.js', '__motionSvgModule', ['createSvgMotion', 'easings', 'lerp', 'progressAt']);
    imports = `${frame}${svg}const {createMotionDriver}=__motionFrameModule;const {createSvgMotion,easings,lerp,progressAt}=__motionSvgModule;`;
    driveInit = `<script>window.__MOTION_DRIVEN__=true;window.__MOTION__={fps:${pkg.fps},totalFrames:${total},seed:1,frame:0,time:0,progress:0};</script>`;
    // Host-owned message bridge: the app previews authored pages in an opaque-origin iframe
    // (sandbox="allow-scripts", no same-origin), so it seeks frames by postMessage only and the
    // package can never reach the app window. Only messages from the embedding parent are accepted.
    first = "const report=(message,phase='initialization',requestId)=>{if(window.parent!==window)window.parent.postMessage({type:'motion-error',phase,requestId,message:String(message&&message.message||message||'Falha no preview autoral')},'*')};window.__MOTION_READY__.then(async()=>{await window.__onFrame__({frame:0,time:0,progress:0,fps:FPS,totalFrames:TOTAL,seed:0});if(!window.__MOTION_STATE__||window.__MOTION_STATE__.frame!==0)throw new Error('O primeiro frame autoral não foi confirmado.');if(window.parent!==window)window.parent.postMessage({type:'motion-ready',frame:0,initialized:true},'*');}).catch(err=>report(err,'initialization'));let seekQueue=Promise.resolve();window.addEventListener('message',e=>{if(e.source!==window.parent||!e.data||e.data.type!=='motion-seek')return;const requestId=e.data.requestId;seekQueue=seekQueue.then(async()=>{await window.__onFrame__(e.data.state);const frame=Number(e.data.state&&e.data.state.frame);if(!window.__MOTION_STATE__||window.__MOTION_STATE__.frame!==frame)throw new Error('O runtime não confirmou o frame solicitado.');if(window.parent!==window)window.parent.postMessage({type:'motion-seeked',requestId,frame:window.__MOTION_STATE__.frame},'*')}).catch(err=>report(err,'seek',requestId));});";
  }
  const html = `<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${AUTHORED_CSP}"><meta name="viewport" content="width=${pkg.width},initial-scale=1"><title>${String(manifest.title).replace(/[<>&]/g, '')}</title>${driveInit}<style>html,body{margin:0;padding:0;background:${pkg.background};overflow:hidden}#stage{position:relative;width:${pkg.width}px;height:${pkg.height}px;overflow:hidden;transform-origin:0 0}</style><style>${styles}</style></head><body><div id="stage" data-motion-authored="${createHash('sha256').update(String(pkg.script)).digest('hex').slice(0, 16)}">${markup}</div><script>${motionFrameContractSource()}</script>${previewErrorBridge}<script type="module">${imports}const FPS=${pkg.fps},TOTAL=${total};const stage=document.getElementById('stage');const fit=()=>{const k=Math.min(innerWidth/${pkg.width},innerHeight/${pkg.height});stage.style.transform='scale('+k+')';};fit();window.MotionKit=Object.freeze({easings,lerp,progressAt,createSvgMotion,clamp01:(x)=>Math.min(1,Math.max(0,x)),stage,width:${pkg.width},height:${pkg.height},fps:FPS,duration:${pkg.duration_sec}});const authoredOnFrame=(function(MotionKit){${script}\nreturn onFrame;})(window.MotionKit);window.__MOTION_READY__=document.fonts.ready;window.__onFrame__=async(...args)=>{const state=window.__normalizeMotionFrameArgs(...args);const driver=createMotionDriver({frame:state.frame,time:state.time,fps:state.fps,totalFrames:state.totalFrames,seed:state.seed});await authoredOnFrame(driver.t,state);window.__MOTION_STATE__={...state,time:driver.t,authored:true};};${first}</script></body></html>`;
  manifest.sha256 = createHash('sha256').update(html).digest('hex');
  return { html, manifest };
}

/** Executes the package in a disposable headless Chromium with limits; returns a report. */
export async function checkAuthoredInBrowser(pkg, options = {}) {
  const report = validateAuthoredPackage(pkg, options);
  if (report.status !== 'PASS') return { status: 'FAIL', stage: 'static', issues: report.issues };
  const { html } = await buildAuthoredHtml(pkg, { ...options, preview: true });
  const { openCriticBrowser, decodePng, safeAreaFor } = await import('./motion_critic.mjs');
  const browser = options.browserInstance ?? await openCriticBrowser(options.coreRoot);
  const issues = [];
  const W = pkg.width, H = pkg.height, total = Math.round(pkg.duration_sec * pkg.fps);
  const scale = Math.min(1, 540 / W);
  const withTimeout = (promise, ms, what) => Promise.race([promise, new Promise((_, reject) => setTimeout(() => reject(Object.assign(new Error(`${what} excedeu ${ms} ms`), { code: 'AUTHORED_TIMEOUT' })), ms))]);
  try {
    const page = await browser.newPage({ viewport: { width: Math.round(W * scale), height: Math.round(H * scale) }, deviceScaleFactor: 1 });
    const errors = []; page.on('pageerror', (e) => errors.push(e.message));
    page.on('request', (r) => { if (!r.url().startsWith('data:') && !r.url().startsWith('about:')) errors.push(`requisição bloqueada esperada: ${r.url()}`); });
    await withTimeout(page.setContent(html, { waitUntil: 'load' }), 15_000, 'Carregamento');
    await withTimeout(page.evaluate(async () => { await window.__MOTION_READY__; }), 10_000, 'Preparação');
    const seek = (frame) => withTimeout(page.evaluate(async ([f, total, fps]) => { const t0 = Date.now(); await window.__onFrame__({ frame: f, time: f / fps, progress: f / total, fps, totalFrames: total, seed: 1 }); return Date.now() - t0; }, [frame, total, pkg.fps]), LIMITS.frameBudgetMs * 4, `Frame ${frame}`);
    const safe = safeAreaFor({ safe_area: pkg.safe_area });
    const step = Math.max(1, Math.round(pkg.fps / 2));
    let previous = null; let emptyStart = null; let slowest = 0; let changes = 0, samples = 0;
    const bg = [1, 3, 5].map((i) => parseInt(pkg.background.slice(i, i + 2), 16));
    const intentional = (t) => t < 0.6 || pkg.duration_sec - t < 0.6 || (pkg.holds ?? []).some((h) => h.intentional && t >= h.start && t <= h.end);
    for (let f = 0; f < total; f += step) {
      const ms = await seek(f);
      slowest = Math.max(slowest, ms);
      if (ms > LIMITS.frameBudgetMs) issues.push(issue('AUTHORED_SLOW_FRAME', 'script', `Frame ${f} levou ${ms} ms (limite ${LIMITS.frameBudgetMs} ms).`, { severity: 'error' }));
      const texts = await page.evaluate(() => {
        const stage = document.getElementById('stage'); const sr = stage.getBoundingClientRect(); const k = sr.width / stage.offsetWidth;
        const out = [];
        const walker = document.createTreeWalker(stage, NodeFilter.SHOW_TEXT);
        for (let n = walker.nextNode(); n; n = walker.nextNode()) {
          if (!n.textContent.trim()) continue;
          const el = n.parentElement; let o = 1, hidden = false;
          for (let e = el; e && e !== stage; e = e.parentElement) { const cs = getComputedStyle(e); if (cs.visibility === 'hidden' || cs.display === 'none') hidden = true; o *= Number(cs.opacity); }
          if (hidden || o < 0.05) continue;
          const range = document.createRange(); range.selectNodeContents(n); const r = range.getBoundingClientRect();
          if (!r.width) continue;
          out.push({ text: n.textContent.trim().slice(0, 40), box: [(r.left - sr.left) / k, (r.top - sr.top) / k, (r.right - sr.left) / k, (r.bottom - sr.top) / k], noClip: Boolean(el.closest('[data-allow-offscreen]')) });
        }
        return out;
      });
      const t = f / pkg.fps;
      for (const tx of texts) {
        if (tx.noClip) continue;
        const [x0, y0, x1, y1] = tx.box;
        const over = Math.max(-x0, x1 - W, -y0, y1 - H);
        if (over > 1 && !intentional(t)) issues.push(issue('TEXT_CLIPPED', 'markup', `Texto "${tx.text}" cortado (${Math.round(over)} px) em ${t.toFixed(2)}s.`, { severity: 'error', time: t }));
        else if (Math.max(safe.left * W - x0, x1 - safe.right * W, safe.top * H - y0, y1 - safe.bottom * H) > 2 && !intentional(t)) issues.push(issue('TEXT_OUTSIDE_SAFE_AREA', 'markup', `Texto "${tx.text}" fora da área segura em ${t.toFixed(2)}s.`, { severity: 'warning', time: t }));
      }
      const png = decodePng(await page.screenshot());
      let content = 0;
      for (let i = 0; i < png.data.length; i += 16) if (Math.max(Math.abs(png.data[i] - bg[0]), Math.abs(png.data[i + 1] - bg[1]), Math.abs(png.data[i + 2] - bg[2])) > 24) content++;
      const frac = content / (png.data.length / 16);
      if (frac < 0.005 && !intentional(t)) { if (emptyStart === null) emptyStart = t; }
      else if (emptyStart !== null) { issues.push(issue('EMPTY_INTERVAL', 'markup', `Quadro sem conteúdo de ${emptyStart.toFixed(2)}s a ${t.toFixed(2)}s.`, { severity: 'warning', time_range: [emptyStart, t] })); emptyStart = null; }
      if (previous) { samples++; let d = 0; for (let i = 0; i < png.data.length; i += 16) d += Math.abs(png.data[i] - previous.data[i]); if (d / (png.data.length / 16) > 0.5) changes++; }
      previous = png;
    }
    // Determinism: the picture must depend only on time.
    const a = Math.min(total - 1, Math.round(total * 0.4)), b = Math.min(total - 1, Math.round(total * 0.8));
    await seek(a); const first = await page.screenshot();
    await seek(b); await seek(3 % total); await seek(a); const again = await page.screenshot();
    if (!first.equals(again)) issues.push(issue('AUTHORED_NONDETERMINISTIC', 'script', `O frame ${a} mudou depois de visitar outros frames: o estado deve ser função pura do tempo.`, { severity: 'error' }));
    for (const e of errors) issues.push(issue(e.startsWith('requisição') ? 'AUTHORED_NETWORK' : 'AUTHORED_RUNTIME_ERROR', 'script', e, { severity: 'error' }));
    if (samples && changes / samples < 0.5) issues.push(issue('AUTHORED_STATIC', 'script', `Só ${changes}/${samples} amostras mudam: a composição é quase estática.`, { severity: 'warning' }));
    await page.close();
    // Same problem at consecutive samples → one issue with a time range.
    const grouped = [];
    for (const it of issues) {
      const key = `${it.code}|${it.message.replace(/ em [\d.]+s\.$/, '').replace(/\(\d+ px\)/, '')}`;
      const prev = grouped.find((g) => g._key === key);
      if (prev && it.time !== undefined) { prev.time_range[1] = it.time; prev.count++; continue; }
      grouped.push({ ...it, _key: key, time_range: it.time_range ?? (it.time !== undefined ? [it.time, it.time] : null), count: 1 });
    }
    const final = grouped.map(({ _key, ...rest }) => rest);
    const errorsCount = final.filter((i) => i.severity === 'error').length;
    return { status: errorsCount ? 'FAIL' : final.length ? 'WARN' : 'PASS', stage: 'sandbox', issues: final, slowest_frame_ms: slowest, note: 'Verificações determinísticas; não são aprovação estética.' };
  } catch (error) {
    return { status: 'FAIL', stage: 'sandbox', issues: [issue(error.code ?? 'AUTHORED_RUNTIME_ERROR', 'script', String(error.message ?? error), { severity: 'error' })] };
  } finally {
    if (!options.browserInstance) await browser.close().catch(() => {});
  }
}
