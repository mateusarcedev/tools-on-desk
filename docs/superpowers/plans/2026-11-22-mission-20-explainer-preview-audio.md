# Mission 20 Explainer Preview and Audio Implementation Plan

> **For agentic workers:** Implement natively in the existing `main` checkout. Do not create branches or worktrees. Keep large media and render artifacts outside Git.

**Goal:** Make authored explainers reviewable, persistent, fact-grounded, audible when narration is supplied, and faithful between the Tauri timeline preview and exported MP4.

**Architecture:** Persist the exact authored package and provenance in the existing versioned project source envelope, restore it when opening a saved project, and make preview readiness depend on a successful first-frame handshake with visible timeout/error states. Require an approved narrative plan before authored production, keep spoken script, screen copy, visual direction, and audio tracks as distinct data, and route imported audio through managed FFmpeg. The direct Motion Studio A/B production uses its documented CLI and official `motion-director` plus `explainer-motion` Skills; it is gated on explicit quota approval and the Studio's human approval stages.

**Tech Stack:** React + strict TypeScript, Tauri/Rust, managed Motion Studio CLI 1.1.1, FFmpeg/ffprobe, WebKitGTK for the desktop preview.

**Spec:** Mission 20 supplied in the user request on 2026-11-22.

## Global Constraints

- Work on `main`; preserve existing local changes; do not branch, push, rewrite history, reset, clean, or tag/release 1.0.0.
- Keep the existing Tauri identifier and the authored-code security boundary (opaque-origin iframe, CSP, no network, static validation, sandbox critic).
- Do not substitute static templates for a chosen authored composition.
- Do not consume agent or paid-provider quota without prior user authorization.
- Do not download assets or models for this comparison; imported/local assets must be authorized and have recorded provenance.
- Do not commit MP4s, extracted frames, browser captures, or other large render artifacts.
- A silent explanatory export requires an explicit user choice; never claim narration exists without an audio stream.
- Chromium validation is not evidence that the real WebKitGTK desktop preview works.

## Review Focus

- A reopened authored project must retain its original package and must not silently preview its empty Scene Graph.
- A failed or stalled iframe initialization must become an actionable error, not a dark canvas presented as a successful preview.
- Seeking and frame counts must agree at 0, 5, 10, 15, 17.69, 20, 25, and 29 seconds.
- A broad topic must not become a place-name montage without an approved causal narrative and verified facts.
- Narration, music, sound effects, and screen text must not be conflated; missing voice audio must be explicit.

---

### Task 1: Preserve Mission 20 audit evidence and baseline A

**Files:**
- Create outside Git: `/tmp/mission20/briefing.txt`, `/tmp/mission20/tools-on-desk.mp4`, `/tmp/mission20/a/` evidence.
- Create: `docs/evidence/mission-20-audit.md` (small factual audit only; no large media).

**Interfaces:**
- Input: saved Tools on Desk row `f16a6aa8-17b7-4202-aebc-73a63fac730c` and its existing MP4.
- Output: exact prompt, known saved fields, `ffprobe` manifest, contact sheet, and a clear list of missing artifacts/logs.

- [ ] Record the exact prompt, saved dimensions, agent/model values, project state, scene graph, audio state, assets, storyboard, and generation history.
- [ ] Copy the existing MP4 outside Git and create contact-sheet frames at the requested times.
- [ ] Do not infer unavailable plan, author package, audio instructions, or renderer logs; state which are absent.

### Task 2: Run the official direct Motion Studio comparison

**Files:**
- Create outside Git: `/tmp/mission20/motion-studio-direct/` project and delivery artifacts.
- Create: `docs/evidence/mission-20-ab-report.md`.

**Interfaces:**
- Input: the exact saved prompt and the authorized source facts from official SUFRAMA/MDIC pages.
- Output: Motion Studio `BRIEF.md`, `STYLE.md`, `STORYBOARD.md`, source composition, final MP4, contact sheet, QA, critic findings, and render manifest.
- Pipeline: documented `motion create video`, `motion render frames`, `motion render video`, and `motion qa` commands; `motion-director` + one producer Skill (`explainer-motion`); separate critic context.

- [ ] Run only after the user authorizes the requested Codex agent quota.
- [ ] Keep the same 30 s, 1080×1920, 30 fps, exact briefing, network restriction, authorized facts, and available Codex model selection.
- [ ] Observe Motion Studio's brief/style gates before production and its critic/repair gate before delivery.
- [ ] Record objective metrics separately from artistic judgment; do not label artistic quality approved automatically.
- [ ] If authorization or a required human gate is absent, record the concrete blocker and do not replace the production with a mock.

### Task 3: Restore authored source and fail visibly in the preview

**Files:**
- Modify: `src/components/creative/motion/MotionPlayer.tsx`.
- Modify: `src/components/creative/motion/MotionStudioFlow.tsx`.
- Modify: `src/services/motionProjects.ts`.
- Modify: `src/types/creative.ts` and `src-tauri/src/domain/creative.rs`.
- Modify: `scripts/motion_authored.mjs` and, if necessary, `src-tauri/src/engines/motion_studio.rs`.
- Test: `src/tests/motionPreview.test.tsx`, `src/tests/svgRecovery.test.tsx`, authored renderer tests.

**Interfaces:**
- `MotionProjectSource.authored` stores the complete `toolsondesk-authored@1` package and producer provenance.
- `OpenedMotionProject` restores authored source and any existing rendered video path.
- Preview bridge reports first-frame success/failure and exact acknowledged frame IDs over `postMessage` for opaque-origin frames.

- [ ] Add a failing save/reopen test proving the authored package survives and remains the preview input.
- [ ] Add failing player tests for missing readiness, initial-frame exceptions, seek acknowledgement, timeout, and empty compositions.
- [ ] Persist agent ID, selected model when present, enabled producer Skills, briefing, storyboard, and authored JSON together.
- [ ] Restore the package on reopen; for legacy projects whose source is missing but MP4 exists, show the MP4 as a clearly labeled final-render preview; otherwise show an actionable source-missing error.
- [ ] Make first-frame initialization fail visibly and never treat iframe existence or font readiness alone as success.
- [ ] Keep authored CSP and opaque-origin sandbox protections unchanged.
- [ ] Run applicable TypeScript/Vitest and Rust tests after the failing tests have been observed.

### Task 4: Require a reviewable explainer script and add truthful audio handling

**Files:**
- Modify: `src/components/creative/motion/MotionStudioFlow.tsx`, `AuthoredPanel.tsx`, plan/storyboard review components.
- Modify: `src/types/creative.ts`, `src-tauri/src/domain/creative.rs`, `src-tauri/src/engines/motion_authored.rs`, `src-tauri/src/engines/motion_studio.rs`.
- Add focused tests for plan gates, audio import metadata, FFmpeg mixes, and silent-export confirmation.

**Interfaces:**
- Keep the original user prompt separate from an editable, sourced narration script, on-screen copy, visual descriptions, narration recording, music, and timed SFX.
- Support importing a local recorded narration without requiring a paid API; keep voice generation disabled unless a configured, licensed engine is installed and selected.
- Export audio tracks with managed FFmpeg; verify the final audio stream with ffprobe.

- [ ] Remove the route that generates an authored package from the unplanned briefing screen; require an approved plan/storyboard first.
- [ ] Let the user review/edit spoken copy and factual sources before composition generation.
- [ ] Add local recording import and distinct audio roles; keep current legacy single-track projects readable.
- [ ] If no narration audio exists for an explainer, require a conscious silent-export choice and show that the timeline preview is silent when audio playback is unavailable.
- [ ] Do not invoke TTS or download model weights in this mission; record the local environment's missing TTS runtime and the licenses/setup needed for an optional future provider.
- [ ] Verify audio duration, stream presence, timing, and mix behavior with ffprobe/FFmpeg tests.

### Task 5: Correct fact grounding and authored production handoff

**Files:**
- Modify: `src-tauri/src/engines/motion_authored.rs`, `src-tauri/src/engines/motion_director.rs`, `src/components/creative/motion/PlanReviewPanel.tsx` as needed.
- Add factual source data and a narrow content regression test.

**Interfaces:**
- Fact set: definition as a regional-development model; conditional tax incentives; Manaus Industrial Pole; regional development objective. Sources: official SUFRAMA and MDIC pages, no unverified statistics.
- Story output: explicit purpose and relationship for any mention of Tefé/Médio Solimões.

- [ ] Ground the 30-second script in the approved facts and cited official sources.
- [ ] Require each scene's visual device to explain its narrated beat; reject keyword-only sequences and unexplained Tefé focus.
- [ ] Keep authored HTML/Canvas/SVG, timeline motion, and independent critic/repair available; do not fall back silently to Scene Graph cards.

### Task 6: Verify, launch Tauri, and commit narrowly

**Files:**
- Focused Rust, TypeScript, Vitest, Node, FFmpeg/ffprobe, and MOTION QA coverage.
- Small coherent code/docs commits only.

**Interfaces:**
- Automated preview parity uses the real generated author page for frame mapping; WebKitGTK behavior must be manually checked in the launched Tauri app if no WebKitGTK automation is available.
- Final manual checkpoints: 0, 5, 10, 15, 17.69, 20, 25, and 29 seconds.

- [ ] Run the user-requested Rust, TypeScript, Vitest, Node, MOTION CLI, render, audio, factual, and cancellation/error checks available in this environment.
- [ ] Launch the Tauri app under WSLg for the user's manual visual review; do not use automated screenshots as a substitute for that review.
- [ ] Report pending WebKitGTK/manual results honestly, plus artifact paths, tests, commits, and remaining blockers.
- [ ] Do not tag, release, or push.
