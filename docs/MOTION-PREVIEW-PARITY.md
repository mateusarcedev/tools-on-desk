# Preview parity with MOTION Core 1.1.1 (M13)

## Catalog (read from `listMotionComponents()` of the real runtime)

All components: `version 1`, defaults `duration 8 s`, `fps 30`, `aspectRatio 9:16`, theme tokens
(`primary, accent, background, surface, text, muted`), `transparent`, `instanceId`. Time is driven by
`createMotionDriver` (frame/time/progress): each component's HTML is self-contained and seekable.

| Core id | Own parameters (schema) | Limits | External resource |
|---|---|---|---|
| `animated-counter` | `label, from, value, decimals, prefix, suffix` | | none |
| `animated-ranking` | `title, max, items[{label,value,detail?}]` | 1–12 items | none |
| `comparison-panel` | `title, max, items[{label,value,detail?}]` | 2–6 items | none |
| `timeline-sequence` | `title, events[{time,label,detail?}]` | 1–12 events | none |
| `progress-gauge` | `label, value, max, suffix` | | none |
| `kinetic-text-reveal` | `text, revealBy` (word default) | | none |
| `image-reveal` | `src, alt, focalPoint` | `src` ≤ 2048 chars | **picture**: the adapter requires an approved `asset_id` and injects it as a `data:` URL (page CSP allows only `data:`); paths/URLs are refused with `ASSET_NOT_MAPPED` |
| `data-callout` | `value, label, detail` | | none |

Legacy canvas ids (12, lowercase): `animatedgrid animatedarray animatedchart progresscounter animatedbar
diagramnode animatedconnector featurecard screenshotshowcase logoreveal shapereveal comparisonchart`
(+ canvas-only `animatedtext`). **No Core equivalent exists for any of them** (the Core covers counters,
rankings, comparisons, timelines, gauges, text and image reveals, callouts; the legacy set draws grids,
arrays, nodes/connectors, feature cards, logo/shape reveals). They are therefore not mapped; no new ids
were invented.

## Architecture: the preview IS the export page

No second implementation. `compositionToMotionHtml(..., { preview: true })` produces the exporter's
exact HTML; the only differences are (a) the two Core modules (`frame.js`, `svg-motion.js`) are embedded
instead of resolved by the CLI's import map and (b) `__MOTION_DRIVEN__`/`__MOTION__` are pre-set like the
renderer does. The desktop backend command `motion_preview_html` runs that through the managed Node
with the same approved-asset copying as the export; `MotionPlayer` shows it in a sandboxed iframe at
native size (CSS-scaled) and seeks `window.__onFrame__({frame,time,progress,fps,totalFrames,seed})` from
the timeline time. Seeks are coalesced (last requested time wins) and stateless.

Fallback (browser, runtime not prepared, engine error): the legacy canvas, clearly labelled
"Prévia aproximada". The canvas never imitates a Core component: it draws a labelled marker and lists a
diagnostic. Unknown ids are preserved and flagged, never rewritten.

Also fixed in the adapter: `__MOTION_READY__` resolved on the iframe's initial `about:blank`; it now waits
for the component's `__onFrame__` (affects export too, removing a race).

## Evidence (`tests/motion_preview_parity.test.mjs`, real Chromium + real MOTION CLI + FFmpeg)

Per component (640×360, 25 fps, 50 frames, 2 s): real `motion render frames` (the export path) → FFmpeg
H.264 CRF 18 yuv420p → ffprobe (h264, 640×360, 50 frames, 2.00 s). Preview screenshots at frames
0/12/25/49 vs exported PNGs (mean |Δ| ≤ 0.25/255, ≤ 0.1 % pixels with Δ>8) and vs decoded MP4 frames
(mean ≤ 4/255, ≤ 2 % pixels with Δ>48: H.264/yuv420p tolerance); animation must progress; seeking
25 → 40 → 3 → 25 reproduces the first frame 25 **exactly** (determinism). All 8 pass.

## Known differences and limits

* Legacy-id layers: the **export** (adapter) renders them as plain text/shape/image with a
  `LEGACY_COMPONENT_RENDERED_NATIVELY` diagnostic, while the canvas fallback still draws the legacy
  component graphics. With the engine preview active the user sees the export result; only the fallback
  differs. Mapping legacy visuals into the Core is not possible (no equivalents).
* Not compared: audio, layers other than shape+component in the parity project (the other layer kinds
  use the same adapter code path in both modes), resolutions other than 640×360 (the preview is
  native-size + CSS scale; scaling changes rasterization only), the Tauri GUI itself (no desktop GUI run
  was possible in this environment; the Rust command is covered by compilation, a unit test for its
  error path and the CLI JSON contract).
* Preview rebuild cost: every (debounced 400 ms) composition change re-runs the adapter and copies
  approved assets; fine for small projects, not optimized for large images.
* **MOTION's `assembleVideo` / `motion render video` runs `python3`** (stdlib). The M12 claim of
  "no manual dependencies" is therefore incomplete: the MP4 assembly step needs Python 3 on the user's
  machine. Either replace that step with the managed FFmpeg (as the parity test does) or bundle Python.
  Not changed here.

## Errors the user can tell apart

`classifyMotionError` maps engine codes: unknown component, legacy component without Core equivalent,
invalid parameters, missing/invalid resource, runtime unavailable, desktop required, preview error and
export error — each with a plain title and a next step.

## Mocks

`TauriService` stand-ins that fabricate success (fake task ids, fake generated image/video, fake agent
reply, fake remotion export, fake project/layer ids) now run only when `import.meta.env.MODE === 'test'`;
elsewhere they throw `DesktopRequiredError`. Status/list stand-ins (empty lists, "web" diagnostics) are
unchanged: they describe an absent backend rather than claim a finished operation.
