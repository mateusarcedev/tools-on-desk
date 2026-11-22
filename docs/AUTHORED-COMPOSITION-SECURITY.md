# Authored compositions — security model and real limits (M18)

An *authored composition* is a motion design page written for one briefing by a producer agent
(Claude Code, Codex, Antigravity or OpenCode) guided by a MOTION Studio Skill from the managed
`@technomanceer/motion-studio-skills@1.1.1` package (hash-verified). It contains code (JavaScript),
so it is treated as **untrusted**.

## Pipeline

1. **Generation (explicit, consumes quota).** The agent CLI runs with tools disabled (`claude -p
   --tools ""`, `codex exec -s read-only`, `agy -p --sandbox`) in an empty working directory and
   returns text only: a `toolsondesk-authored@1` JSON package `{styles, markup, script, …}`. The
   app never asks the agent to run, install or read anything.
2. **Static validation** (`validateAuthoredPackage`, scripts/motion_authored.mjs). Rejects:
   network APIs, `import`/`require`, `eval`/`Function`, timers, `requestAnimationFrame`, `Date`,
   `performance`, `Math.random`, storage/cookies/`navigator`/`location`, cross-window access,
   workers/Blob/object URLs, HTML injection (`innerHTML`, `insertAdjacentHTML`, `document.write`),
   event listeners/handlers, active elements in markup (`script`, `iframe`, `object`, `embed`,
   `foreignObject`, `form`…), `on*` attributes, `javascript:`, external URLs/`@import`/`@font-face`,
   assets other than `asset:ID` of approved assets; size limits (script 200 KiB, markup 512 KiB,
   styles 128 KiB; duration ≤ 180 s). It is a deny-list on raw text: defense in depth, **not** a
   proof of safety (obfuscation can evade a text scan).
3. **Page assembly by the app** (`buildAuthoredHtml`). The agent never writes the document: the app
   writes `<head>` with the CSP first, then the styles, the markup inside `#stage`, and the script
   wrapped in a closure that must return `onFrame`. Approved assets are embedded as data URLs.
4. **CSP** — `default-src 'none'; img-src data:; font-src data:; media-src data:; style-src
   'unsafe-inline'; script-src 'unsafe-inline' http://127.0.0.1:*; connect-src 'none'; frame-src
   'none'; child-src 'none'; worker-src 'none'; object-src 'none'; base-uri 'none'; form-action
   'none'`. A later `<meta>` CSP can only tighten it. `127.0.0.1` script loading exists only for the
   MOTION CLI's local import map of the Core modules.
5. **Sandboxed execution before anything else** (`checkAuthoredInBrowser`): a disposable headless
   Chromium (renderer sandbox, no Node/filesystem, `--max-old-space-size=768`), load/ready
   timeouts, per-frame budget (1.5 s, hard timeout 6 s → the browser is killed), determinism check
   (frame A, then B and 3, then A must be pixel-identical), page errors, text clipping/safe area,
   empty intervals, near-static output. Only a package that passes is previewed or rendered.
6. **Preview** in the app: `<iframe sandbox="allow-scripts">` (opaque origin, no same-origin, no
   top navigation, no forms, no popups) inside the WebView, plus the CSP above.
7. **Export**: the MOTION CLI renders the same assembled page in its own headless Chromium; the
   managed FFmpeg assembles the MP4.

## What this protects against

Network exfiltration (CSP `connect-src/img-src/…`), access to the filesystem/OS (browser renderer
sandbox; no Node integration), navigation/popups/forms (CSP + iframe sandbox), runaway CPU in the
pre-check (timeouts kill the browser), memory blow-up in the pre-check (V8 heap cap), unapproved
assets (only `asset:ID` of approved files are embedded), non-deterministic output (determinism
check).

## Real limits (not hidden)

* The static scan can be evaded by obfuscation; the CSP and renderer sandbox are the boundaries.
* The app preview runs in the WebView's web process (WebKitGTK/WebView2/WKWebView): a package that
  passed the pre-check but behaves differently later (e.g. time-dependent heavy work beyond the
  sampled frames) could slow the preview; the pre-check samples every 0.5 s, not every frame.
* The MOTION CLI's Chromium flags are owned by the Core; the app does not add a heap cap there. The
  export runs under the render task's cancellation, not under a per-frame budget.
* Renderer sandbox strength depends on the platform (Linux namespaces/seccomp, Windows AppContainer,
  macOS seatbelt) and on running Chromium with its sandbox enabled.
* Nothing is executed automatically after generation: the user starts the sandbox check, the
  preview and the export.
