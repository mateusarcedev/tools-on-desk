# Export pipeline without Python (M14)

## Pipeline

Frontend `renderMotionProject` → Tauri `render_motion_project` → `TaskManager` (`TaskJob::MotionRender`)
→ `MotionStudioManager::render_to_mp4`:

1. validate options → load project source → copy **approved** assets into the run directory;
2. adapter (`motion_adapter_cli.mjs composition`, managed Node) → `composition.html` (+ manifest);
3. **MOTION CLI** `render frames` (managed Node + managed Chromium) → `NNNN.png` frames
   (4-digit, `0000.png`…); `verify_frame_set` requires the whole grid `0..N-1`;
4. MOTION CLI `qa frames`;
5. **assembly: managed FFmpeg** (`assemble_mp4_args`) → `render.mp4`, progress from
   `-progress pipe:1`;
6. managed ffprobe + MOTION `qa media`; contact sheet (managed FFmpeg `tile`); decoded stills;
7. move to the export folder, manifest `complete`, `cleanup_frames_if_output_valid`.

Failure or cancel at any step ⇒ `render-manifest.json` ends `failed`/`cancelled` with the sanitized
reason (`record_run_failure`), frames are kept, no `.mp4` is left in the export folder.

## Where Python was used (audit)

| Place | Python use | Owner | Status |
|---|---|---|---|
| `motion render video` → `assembleVideo` → `assemble_video.py` | wraps `ffmpeg` (stdlib only): frame-grid check, even dims, H.264/yuv420p/CRF/faststart, optional AAC audio; **also** WebM VP9 alpha validation | MOTION Core | **replaced** by `MotionStudioManager::assemble_mp4_args` + `run_process` |
| adapter CLI `contact-sheet` → `core.buildContactSheet` → `python3` | contact-sheet PNG | MOTION Core via our adapter | **replaced** by FFmpeg `tile` (`contact_sheet_args`); the CLI action was deleted |
| `motion-studio init --strict` → `collectDoctor` | marks **Python 3** and a PATH FFmpeg as *required* engines and exits 3 | MOTION CLI installer | **`--strict` removed** from `motion_studio_init_args`; the app validates its real needs in `motion_readiness` |
| `motion doctor`, `generateManifest`, delivery/zip, transitions, `qa static` helpers | `python3` | MOTION Core | not used by the app flow; dev/CLI tooling only |
| `scripts/motion_cli_smoke.mjs` (`render video`) | via CLI | repo dev script | dev-only, documented |

Python was **not** only a frame concatenator: the doctor check (installer) and the contact sheet were
separate hard dependencies, found by running the whole flow with an empty `PATH`.

No third-party package is patched; the replacements live in the app (versioned, tested).

## Encoding contract (unchanged)

`-framerate FPS -start_number 0 -i frames/%04d.png [-i audio] -vf fps=FPS -c:v libx264 -crf {23|18|15}
-pix_fmt yuv420p [-c:a aac -b:a 192k -shortest | -an] -movflags +faststart out.mp4`. Odd frame sizes are
reduced to even (`scale=…:flags=lanczos`) as before. Audio mix (M16): `loop_audio` ⇒ `-stream_loop -1`
before the audio input (cut by `-shortest`); `volume ≠ 1.0` ⇒ `-af volume=V` (0.0–1.0, validated). This
is done by the managed FFmpeg, **not** by the MOTION CLI 1.1.1 (which has no such controls). The preview
is silent and says so (`audio_export_only` note). Not implemented: audio fades/offset, WebM/alpha,
PNG sequence output (the export UI only offers MP4).

## Hidden dependencies found by the hermetic run

* `ExternalToolManager::find_executable` also looks in fixed system directories (`/usr/bin`, Homebrew…)
  — so an empty `PATH` is **not** enough to prove independence. New switch
  `TOOLSONDESK_MANAGED_TOOLS_ONLY=1` restricts the search to the app's own tools.
* `ldd` was spawned by name (Chromium library check): now resolved from absolute system paths.
* `motion-studio init` needed Python/FFmpeg on `PATH` (above).
* Not Motion-related but present: `platform/credentials.rs` calls `which`/`secret-tool` on Linux (Secret
  Service); `taskkill` on Windows. They are optional integrations, not part of export.

## Verification

* Unit/real tests in `engines::motion_studio::tests` (real FFmpeg/ffprobe): args contract, odd/even
  sizes, Unicode/space paths, frames/FPS/duration/pix_fmt, progress, invalid frames/audio, **cancellation
  leaves no ffmpeg process**, audio (H.264 + AAC, `-shortest`), contact sheet, frame-grid gaps.
* `tests/m14_export_e2e.rs` (ignored; ~500 MB download): isolated `XDG_*`/`HOME`, empty `PATH`,
  managed-only tools; installs everything, readiness, render probe, preview, **real export** (2 s,
  640×360, 25 fps, Core component + approved image, Unicode export path) validated by managed ffprobe
  (h264, yuv420p, 50 frames, 2.00 s), run manifest has no `python` and uses the managed FFmpeg, frames
  removed; unknown component ⇒ `failed` manifest, no video; cancel mid-render ⇒ `Canceled`, `cancelled`
  manifest, frames kept, no orphan process.

## Not verified here

Windows/macOS subprocess behavior (job objects, `taskkill`, Gatekeeper), the Tauri window flow (see
`docs/DESKTOP-E2E-CHECKLIST.md`), audio volume/loop, WebM.
