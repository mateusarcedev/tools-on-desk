# MOTION Studio ToolsOnDesk Integration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Use the local, pinned MOTION Studio 1.1.1 runtime as the Creative Studio's real preview, frame renderer, FFmpeg compositor, and QA engine.

**Architecture:** Setup installs the four official MOTION packages at exact version 1.1.1 under a PathManager-owned workspace, plus the matching Playwright Chromium. A validated adapter converts the editable `MotionComposition` source to an HTML/SVG composition using MOTION's public frame and SVG-motion contracts. Tauri submits renders to the existing TaskManager; the MOTION CLI runs through ProcessManager with progress, cancellation, and output verification. Agent output remains structured JSON, and preview/export use the same generated composition.

**Tech Stack:** React/TypeScript, Tauri 2/Rust, Node ESM, `@technomanceer/motion-core@1.1.1`, `@technomanceer/motion-cli@1.1.1`, `@technomanceer/motion-studio@1.1.1`, `@technomanceer/motion-studio-skills@1.1.1`, Playwright/Chromium, FFmpeg, SQLite, TaskManager, ProcessManager.

**Spec:** `docs/superpowers/specs/2026-11-21-motion-studio-integration-design.md`

## Global Constraints

- Pin all four npm packages to `1.1.1`; no global installs, no user Skill overwrite, no MOTION repository edits.
- Use only PathManager-resolved persistent paths and ProcessManager-supervised subprocesses; never shell-interpolate user input.
- Support the Core object callback and Skill positional callback through one tested frame-normalization contract.
- Keep briefing, storyboard, Scene Graph, assets, and `MotionComposition` editable and versioned.
- The MOTION CLI is the only final MP4 renderer; no silent legacy fallback.
- Keep generated HTML out of the privileged Tauri WebView; confine assets to project-approved files and reject traversal/symlink escape.
- Preserve all current worktree edits; no destructive Git commands, push, or release.
- Homologate only after actual frame/video output and visual inspection. `WARN` QA is reported; renderer, determinism, required asset, frame-count, or media-metadata failures block acceptance.

## Review Focus

1. **Frame contract drift:** Core object state vs Skill positional arguments; both signatures must normalize to the same frame/time/progress and outputs.
2. **Cancel/failure cleanup:** cancel during frame capture or FFmpeg encode must terminate the process tree and remove incomplete frames/MP4 without removing the saved source.
3. **Managed install safety:** wrong package versions, missing Node, network/install failure, and already-existing user Skills must not write globally or overwrite user data.
4. **Assets and composition isolation:** traversal, external/symlink assets, unsupported layer/component types, and remote fetches must fail closed without Tauri IPC exposure.
5. **Preview/export parity:** after editing and reopening the same project, the preview and full export must use the same source composition, frame time, image assets, and fonts.

---

### Task 1: Frame callback contract and first real 60-frame MOTION smoke

**Files:**
- Create: `scripts/motion_frame_contract.mjs`
- Create: `tests/motion_frame_contract.test.mjs`
- Create: `tests/fixtures/motion_60_frame_smoke.html`
- Create: `tests/motion_cli_smoke.mjs`
- Output: `exports/mission_10_3/smoke/`

**Interfaces:**
- Produce `normalizeMotionFrameArgs(...args) -> { frame, totalFrames, fps, time, progress, seed }`.
- The Core object form preserves supplied state; Skill positional `(frame, totalFrames, fps)` computes time and progress from frame index.

- [x] **Step 1: Write failing normalization tests** for Core object, Skill positional arguments, malformed values, and stable repeated frames.
- [x] **Step 2: Run `node --test tests/motion_frame_contract.test.mjs`** and confirm the missing helper fails.
- [x] **Step 3: Implement the helper** and embed/use the same contract in generated HTML.
- [x] **Step 4: Re-run the focused test** and require all contract cases to pass.
- [x] **Step 5: Install packages only under a temporary ToolsOnDesk test runtime** at exact 1.1.1 with `--ignore-scripts`; run `motion --version` and `motion doctor` against matching Playwright Chromium revision 1255.
- [x] **Step 6: Run the real CLI smoke**: `motion render frames` for exactly 60 fresh 640×360 frames at 30 FPS, then `motion render video` for a 2-second H.264 MP4. Confirm frame 0/30/59 differ spatially and output is nonempty.
- [x] **Step 7: Generate and inspect a contact sheet** via MOTION Core and decode representative MP4 frames; save source, commands, package versions, frames, contact sheet, MP4, FFprobe and hashes in `exports/mission_10_3/smoke/`.

### Task 2: Managed MOTION runtime in PathManager and Setup

**Files:**
- Modify: `src-tauri/src/platform/paths.rs`
- Modify: `src-tauri/src/domain/dependency.rs`
- Modify: `src-tauri/src/engines/dependency_manager.rs`
- Modify: `src-tauri/src/commands/dependencies.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src/types/dependencies.ts`
- Modify: `src/components/setup/SetupCenterModal.tsx`
- Modify: `src/services/tauri.ts`
- Tests: `src-tauri/src/tests.rs`, `src/tests/setupCenterModal.test.tsx`

**Interfaces:**
- `PathManager::motion_runtime_dir()` resolves the managed install and `PathManager::motion_browser_dir()` resolves Playwright browsers under cache.
- `DependencyManager::install_motion_studio(app, cancel)` installs exact packages locally, installs the selected `interactive` Skill profile inside that managed workspace, installs the matching Chromium, then verifies the doctor result.
- Dependency identifier is `motion-studio`; its reported version is `1.1.1` and origin is managed.

- [x] **Step 1: Add failing tests** for PathManager subpaths, package version pin/command arguments, and Setup card visibility/actions.
- [x] **Step 2: Run the focused Rust/UI tests** and confirm they fail on the missing dependency.
- [x] **Step 3: Implement managed install/status/remove** with Node >=20 preflight, npm `--ignore-scripts`, exact package versions, isolated install profile, matching browser cache, progress phase events, and safe removal limited to the exact managed directory.
- [x] **Step 4: Add `motion-studio` to dependency status, install/update/remove/verify IPC, Setup UI and first-run readiness.** Never run the installer in the ToolsOnDesk repository or user home Skill roots.
- [x] **Step 5: Re-run focused Rust/UI tests** and verify diagnostics reports managed `1.1.1` after a local install.

### Task 3: Scene Graph to MOTION composition adapter

**Files:**
- Create: `scripts/motion_composition_adapter.mjs`
- Create: `tests/motion_composition_adapter.test.mjs`
- Modify: `src/types/creative.ts`
- Modify: `src-tauri/src/domain/creative.rs`
- Modify: `src-tauri/src/commands/creative.rs`

**Interfaces:**
- `compositionToMotionHtml(composition, options) -> { html, manifest }` accepts the existing editable Scene Graph and emits a self-contained project HTML using MOTION `createMotionDriver` / `createSvgMotion` APIs.
- Layer IDs map to stable `data-motion-*` selectors; supported primitive/image/text and Core component types are explicit. Unsupported types return a structured error rather than disappearing.
- `normalizeMotionFrameArgs` is shared by generated HTML and the contract tests.

- [x] **Step 1: Add failing adapter tests** for text, shape, gradient, screenshot/image, SVG data, arrays/charts represented by supported data layers, Core components, unknown types, and image path escape/symlink rejection.
- [x] **Step 2: Run `node --test tests/motion_composition_adapter.test.mjs`** and confirm unsupported adapter behavior fails.
- [x] **Step 3: Implement HTML/SVG serialization** with escaped text, local approved asset references, CSP restricting remote resources, no agent-authored executable JS, and deterministic frame callbacks delegated to MOTION Core's public SVG-motion driver.
- [x] **Step 4: Validate Core component configs with `listMotionComponents` / `validateComponentConfig`;** use MOTION components where a public component matches the layer and fail visibly for unsupported data.
- [x] **Step 5: Re-run adapter tests** and render representative adapter output using the real MOTION CLI.

### Task 4: Tauri render job, queue, progress, cancellation and evidence

**Files:**
- Create: `src-tauri/src/engines/motion_studio.rs`
- Modify: `src-tauri/src/engines/mod.rs`
- Modify: `src-tauri/src/tasks/manager.rs`
- Modify: `src-tauri/src/commands/creative.rs`
- Modify: `src-tauri/src/commands/mod.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/src/engines/renderer/mod.rs`
- Tests: `src-tauri/tests/m103_motion_studio_smoke.rs`

**Interfaces:**
- `MotionStudioManager::render_to_mp4(options, output_dir, cancel, progress)` writes source/HTML/QA/evidence and calls `node <managed motion.mjs> render frames ...` then `render video ...` through ProcessManager.
- `TaskJob::MotionRender(RenderMotionOptions)` is executed by the existing central TaskManager; the IPC call returns task ID, and completion stores the output path on history/project.
- Remove `render_motion_project`'s implicit or explicit legacy renderer selection; unsupported format or quality fails before task submission.

- [x] **Step 1: Add failing tests** for CLI argument isolation, no legacy fallback, progress parsing, missing frames, cancellation cleanup, and package absence.
- [x] **Step 2: Run focused Rust tests** and verify failures identify unimplemented MOTION execution.
- [x] **Step 3: Implement manager and TaskJob** with ProcessManager tree supervision, per-phase progress from actual MOTION output, sanitized diagnostics, cooperative cancellation, and partial-artifact cleanup.
- [x] **Step 4: Persist editable project source, versions, exact commands, outputs, Core QA, contact sheet, stills, FFprobe data and SHA-256 manifest** beneath PathManager project/export paths; update the CreativeProject record after success.
- [x] **Step 5: Re-run Rust tests and the actual 60-frame smoke through the Tauri manager**; verify no legacy renderer call appears.

### Task 5: Creative Studio agent, editing, reopening and MOTION preview

**Files:**
- Modify: `src/components/creative/motion/MotionStudioFlow.tsx`
- Modify: `src/components/creative/motion/MotionPlayer.tsx`
- Modify: `src/components/screens/creative/CreativeStudioScreen.tsx`
- Modify: `src/services/tauri.ts`
- Modify: `src-tauri/src/commands/creative.rs`
- Tests: `src/tests/creativeStudio.test.tsx`, `src/tests/motionCanvasRenderer.test.tsx`

**Interfaces:**
- The agent returns `MotionDirectorPlan` JSON only, guided by the managed `explainer-motion` Skill; Rust validates and persists it with the briefing and Scene Graph.
- Preview invokes the same adapter/Core renderer at preview dimensions and 30 FPS; `MotionPlayer` plays the actual MOTION preview MP4 rather than drawing a second Canvas implementation.
- Reopening a project restores the original structured source and assets, and an edit produces a new preview/render from that source.

- [x] **Step 1: Add failing UI/service tests** for authenticated-agent selection, malformed agent JSON, preview render invocation, re-open/edit/re-render and video player source.
- [x] **Step 2: Run focused Vitest tests** and confirm the existing Canvas-only flow fails the parity assertions.
- [x] **Step 3: Implement Skill-guided structured output, source envelope persistence, project reopening, real preview render, progress/cancel controls, and MOTION output playback.** Do not fabricate success in non-Tauri mode.
- [x] **Step 4: Re-run focused tests and `npm run build`.**

### Task 6: Big O 60-second homologation

**Files:**
- Create: `exports/mission_10_3/big-o/BRIEF.md`
- Create: `exports/mission_10_3/big-o/STORYBOARD.md`
- Create: `exports/mission_10_3/big-o/composition.json`
- Create: `exports/mission_10_3/big-o/composition.html`
- Create: generated frames, MP4, QA, contact sheet, selected decoded frames, FFprobe and SHA-256 manifest.

- [x] **Step 1: Author a new vertical explainer** with algorithmically correct O(1), O(log n), O(n), O(n log n), O(n²) and O(2ⁿ) examples, arrays/curves/counters and readable 9:16 safe zones.
- [x] **Step 2: Render 1800 actual MOTION frames** at 1080×1920 / 30 FPS through the installed CLI and TaskManager path.
- [x] **Step 3: Run Core determinism/safe-zone/precheck and media QA**; compare duration, frame count and frame hashes.
- [x] **Step 4: Inspect contact sheet and representative full-resolution frames**; revise and rerender until visually acceptable. Keep every final source and report alongside the MP4.

### Task 7: ToolsOnDesk commercial homologation

**Files:**
- Create: `exports/mission_10_3/toolsondesk-ad/BRIEF.md`
- Create: `exports/mission_10_3/toolsondesk-ad/STORYBOARD.md`
- Create: `exports/mission_10_3/toolsondesk-ad/composition.json`
- Create: `exports/mission_10_3/toolsondesk-ad/composition.html`
- Create: generated screenshots, frames, MP4, QA, contact sheet, selected decoded frames, FFprobe and SHA-256 manifest.

- [x] **Step 1: Capture real ToolsOnDesk screenshots and use the real logo** from authorized local app assets; create a 4-scene Codex-authored commercial storyboard.
- [x] **Step 2: Render 600 actual MOTION frames** at 1920×1080 / 30 FPS with visible screenshots, cards, transitions and CTA.
- [x] **Step 3: Run QA and inspect visual evidence**; revise/rerender until acceptable. Save the agent, MOTION version, commands, fonts/assets and source provenance.

### Task 8: Regression, issue updates and final evidence index

**Files:**
- Modify: relevant Rust/Vitest integration tests and MOTION documentation.
- Create: `exports/mission_10_3/README.md`

- [ ] **Step 1: Run focused Rust, Vitest, TypeScript/build and all three MOTION render paths** (60-frame smoke, Big O, ToolsOnDesk commercial).
- [ ] **Step 2: Inspect all MP4s/contact sheets after the final rerender** and verify manifests/hashes, dimensions, CFR, duration and preview source identity.
- [ ] **Step 3: Record actual outcomes in PP-100–PP-112.** Update only M10.3 issues from demonstrated evidence; leave unrelated completed DevHub issues unchanged.
- [ ] **Step 4: Write the evidence index** with package versions, commands/API, files, tests, visual inspection notes and unverified platform limitations.
- [ ] **Step 5: Review Git status/diff** and ensure no pre-existing content was dropped, no package or Skill was installed globally, and no push/release occurred.
