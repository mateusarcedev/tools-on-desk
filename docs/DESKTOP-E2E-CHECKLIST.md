# Desktop E2E homologation (manual, reproducible)

**Status (M14): NOT executed through the window.** The Tauri app starts and renders under WSLg
(screenshot taken), but this environment has no input injection (no `xdotool`/XTEST; a synthetic
`XSendEvent` click is ignored by WebKitGTK), so the steps below could not be driven. Everything the
window calls was exercised through the same Rust entry points by `tests/m14_export_e2e.rs`; that is
**not** a substitute for this checklist.

## Prepare a clean run (no global tools)

```bash
S=$(mktemp -d); mkdir -p $S/{data,cache,config,home}
cd src-tauri && cargo build            # after `pnpm build` in the repo root
env -i DISPLAY=$DISPLAY WAYLAND_DISPLAY=$WAYLAND_DISPLAY XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR \
    XDG_DATA_HOME=$S/data XDG_CACHE_HOME=$S/cache XDG_CONFIG_HOME=$S/config HOME=$S/home \
    PATH=/nonexistent TOOLSONDESK_MANAGED_TOOLS_ONLY=1 ./target/debug/toolsondesk
```

## Steps (record result, screenshot and log for each)

1. App opens; Setup assistant shows (first run).
2. Setup → Tools: Motion card lists Node.js, MOTION Core, npm packages, Chromium, FFmpeg, ffprobe as
   missing, says ~500 MB, no Node/npm/FFmpeg/Chromium needed.
3. "Preparar Motion Studio": real progress bar; try **Cancelar** once, then run again to the end.
4. Card says "Pronto para gerar vídeos."; "Testar renderização" reports success.
5. Creative Studio → Motion Design: create a project, add scenes and layers: an `animated-counter`
   component and an `image-reveal` with an approved image.
6. Edit parameters; preview shows "Prévia fiel"; play, pause, scrub back and forth; picture matches.
7. "Renderizar MP4": progress advances; wait for completion; open the MP4.
8. `ffprobe` (from `$S/data/ToolsOnDesk/binaries/`): h264, yuv420p, size/fps/frames/duration as set.
   `sha256sum` the file.
9. `$S/data/ToolsOnDesk/projects/motion/<id>/renders/<run>/`: no `frames/`, manifest `complete`,
   no `python` in `commands`.
10. Failure: use an unknown `component_type` → readable error, manifest `failed`, no MP4.
11. Cancel: start a long render, press cancel → "cancelado", no MP4, `ps` shows no node/chrome/ffmpeg.
12. `KEEP_FRAMES=1` run keeps `frames/` after success.

Do not add the produced MP4/frames to git.
