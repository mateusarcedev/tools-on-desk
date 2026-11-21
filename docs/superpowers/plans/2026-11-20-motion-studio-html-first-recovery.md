# Motion Studio HTML-First Recovery Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Prove and harden the actual Motion Studio export path so deterministic Canvas frames feed FFmpeg, with explicit failure instead of silent legacy rendering.

**Architecture:** Keep the existing declarative `MotionComposition` contract and shared `renderMotionCanvasFrame` renderer. The UI calls `render_motion_project`, Rust selects `WebRenderer` unless the caller explicitly selects `legacy_ffmpeg`, Node launches the versioned Playwright Chromium runtime, Chromium renders frames at `frameIndex / fps`, and FFmpeg encodes those PNG bytes. Generated compositions remain declarative; network and filesystem access are restricted to application-approved assets.

**Tech Stack:** React/TypeScript, Tauri 2/Rust, Node.js, Playwright, Chromium, FFmpeg, SQLite, existing `PathManager` and `ProcessManager`.

## Files and responsibilities

- `src-tauri/tests/m103_web_renderer_smoke.rs` — real 60-frame output and pixel/motion assertions in persistent app storage.
- `src-tauri/src/engines/renderer/mod.rs` — invoke the web renderer, validate output, and coordinate cancellation and evidence.
- `src-tauri/src/engines/renderer/commands.rs` and `src-tauri/src/commands/creative.rs` — explicit Tauri entry point and actionable renderer errors.
- `scripts/motion_renderer.mjs` — isolated browser frame capture and FFmpeg streaming, with strict assets, resource limits, frame accounting, and process cleanup.
- `src/services/motionCanvasRenderer.ts` and `src/components/creative/motion/MotionPlayer.tsx` — shared frame state for preview and export.
- `src-tauri/tests/` and `src/test/` — regression, determinism, cancellation, and declarative component coverage.
- `exports/mission_10_3/` under `PathManager` — generated MP4s, source compositions, sample frames, contact sheets, and SHA-256 manifests.

## Tasks

### Phase A — Real WebRenderer smoke path

1. Add the failing 1280×720, 30 FPS, 2-second integration test and run it to establish the current failure.
2. Install declared local dependencies with the existing lockfile, then make the end-to-end test pass through `render_motion_project`'s WebRenderer path.
3. Fix concrete capture/encoding defects: missing-frame checks, stream backpressure, explicit Chromium failures, CFR frame count, and output validation.
4. Save source JSON, the 60 browser captures, MP4, selected decoded frames, and hashes in the ToolsOnDesk persistent project directory.

### Phase B — Component rendering and runtime restrictions

1. Exercise each supported visual component through the same browser capture and report unknown component/layer types as errors.
2. Restrict assets to `PathManager::assets_dir()` and the owning project; reject traversal, symlinks outside roots, network access, oversized assets, and arbitrary executable source.
3. Use `ProcessManager` for Node, Chromium lifecycle through Playwright, and FFmpeg cancellation; document OS sandbox limits honestly.

### Phase C — Determinism and preview parity

1. Define frame-index time as the shared preview/export contract and remove wall-clock-dependent drawing.
2. Compare isolated and sequential Canvas frames by pixel hash; compare browser PNGs with decoded H.264 frames within measured tolerance.
3. Validate progress, cancellation, failure cleanup, CFR duration, and font/asset load behavior.

### Phase D — Visual homologation

1. After Phase A passes, create a new Big O 60-second composition with algorithm-driven array, matrix, curve, and counter states; render it through the real UI/backend path.
2. Create a new four-scene ToolsOnDesk 20-second promo from an authenticated Codex plan and real app logo/screenshots; render through the same path.
3. Inspect decoded MP4 contact sheets and representative full-resolution frames before recording any visual acceptance.

### Phase E — Persistence and evidence

1. Persist editable source, storyboard/plan, authorized assets, settings, render history, MP4, contact sheet, stills, FFprobe output, and SHA-256 manifest.
2. Reopen and edit a project, re-render it, and document the pixel difference.
3. Update Linear only for criteria proven by real execution and visual inspection; leave all other issues explicitly incomplete.

## Verification

- Run the smoke test first and stop expansion if it fails.
- Run Rust, Vitest, TypeScript/build, integration, and visual-output checks after relevant changes.
- Inspect actual decoded MP4 frames; FFprobe metadata and test pass status alone do not constitute visual acceptance.
- Preserve the current branch and user work; do not push or release.
