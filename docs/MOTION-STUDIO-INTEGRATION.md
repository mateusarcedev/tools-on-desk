# Motion Studio × Tools on Desk — integration audit (M16)

## What the independent MOTION Studio is

`~/projetos/motion-studio` (1.1.1) is an **agent-driven production framework**: a director Skill
(`motion-director`) runs brief → style → storyboard → animation → render → critic → repair; a
*producer* Skill (explainer-motion, hyperframes, lemo-opuscar, video-shotcraft…) then **writes a
bespoke, frame-driven HTML/Canvas/SVG composition in code** for each film. The packages
(`motion-core`, `motion-cli`, `motion-studio`, `motion-studio-skills`) provide the deterministic
renderer (`render_frames`), frame driver (`frame.js`), `svg-motion` (14 effects + 11 easings), 8
reusable components, icons/SVG tooling, QA (frames/media/determinism), delivery packaging, and 11
public Skills (51 local Skills in the repo).

## What Tools on Desk did before M16

The app never ran a producer Skill. Its planner emits a JSON plan, `plan_to_composition` turned it
into a fixed Scene Graph and the adapter mapped every layer onto **one entrance effect**
(fade/translate/pop/pulse/reveal). Dropped silently: keyframe tracks (only the first track's easing
was read), exits, scene transitions, camera moves, kinetic typography; `glow` was rendered as a fade;
`delay_sec = layer.start_time` double-offset entrances. Result: rectangles and text that appear once
and then stand still. The 16 "Skills" in the UI are app-internal pt-BR summaries (`skills.rs`),
**not** the MOTION Studio Skills.

## Integrated now (real, tested)

| Capability | Where | Evidence |
|---|---|---|
| Keyframe tracks x / y / scale / rotation / opacity, Core easings | adapter runtime (`motionTimelineRuntime`) | `tests/motion_direction_features.test.mjs` |
| Exits fade/slide/zoom | adapter | same + demo |
| Kinetic typography words/chars/lines × rise/fade/pop/type (measured layout, wrapping) | adapter | same + demo |
| Scene transitions fade, slide ×4, zoom, wipe ×4 (clip path) | adapter | same + demo |
| Camera push_in, pull_out, pan, tilt, drift, ken_burns | adapter | same + demo |
| Plan → composition fidelity notes (realized / approximated / unsupported) | `engines/motion_fidelity.rs` | `motion_fidelity::tests` |
| Official `motion-director` Skill (storyboard + asset rules) injected in the planner prompt, SHA-256 verified against `public-skills.json` of the managed runtime | `engines/motion_skills.rs` | `motion_skills::tests` (incl. real runtime) |
| Approved-asset contract (no invented ids; composition blocked while pending) | `audit_plan_assets`, `convert_plan_to_composition` | Rust + `planReview.test.tsx` |
| Briefing fidelity: facts vs suggestions vs open questions; invented claims flagged | prompt + `audit_claims` + `PlanReviewPanel` | Rust + Vitest |
| Audio volume/loop in export | managed FFmpeg | real FFmpeg test |

All features are deterministic functions of time, so preview (WebKit) and export (MOTION CLI +
Chromium) render the same page; the features test compares preview vs exported frames.

## Still missing (not claimed)

* Producer Skills that **write bespoke compositions** (hyperframes, lemo-opuscar, explainer-motion,
  video-shotcraft): the app renders its own Scene Graph vocabulary, it does not run an agent that
  codes a film. This is the main architectural gap; it needs a sandboxed "agent writes
  composition.html → MOTION QA → render" path with review gates.
* Critic / repair loop (Stage 6–7), multi-format delivery package, determinism QA in the app flow.
* Path morph, draw-on strokes, parallax depth, orbit, gradient-shift, color tweens (available in
  `svg-motion`, not exposed in the Scene Graph yet); 3D; video layers; audio fades/offset/multi-track.
* Fonts: export pages embed no font files (CSP `font-src data:`); Geist falls back to the system sans.
* The canvas fallback preview (used only when the engine preview fails) does not draw the new
  features; it is labelled "prévia aproximada".

## Demo

`cargo test --test m16_motion_demo -- --ignored --nocapture` — fictional briefing (declared in the
test), 720×1280, 30 fps, 7.5 s, approved image, 3 scenes; validates codec/size/fps/frames/duration,
visible change across the timeline, transitions at scene boundaries, no unexpected black frames,
the asset on screen; writes MP4 + contact sheet under `src-tauri/target/tmp/m16_motion_demo/`.

## M17 — inline SVG contract and pre-render validation

**Root cause of `s1_grid`:** the agent planner wrote a prose description ("Perspective neon grid
floor: …", 109 bytes, no `<`) into `content` of `svg` layers (`s1_grid`, `s3_particles`, `s4_orbit`).
Nothing checked the contract; the Core's XML parser failed at byte 1 ("Non-whitespace before first
tag") and the adapter reported every SVG failure as `UNSAFE_SVG`, which the UI showed as "pick an
approved image". Only the first broken layer was ever reported.

**Contract** (adapter `resolveInlineSvg`, single authority for preview, export and validation): an
`svg` layer is exactly one of `asset_id` (approved file) · `component_data.svg_generator`
(`perspective_grid | line_grid | dot_grid | particle_field | orbit_rings`, deterministic markup) ·
`content` = one complete `<svg>…</svg>` document (BOM/whitespace trim and an XML declaration are the
only accepted extras). Rejected before the Core with precise codes: `SVG_MISSING`, `SVG_NOT_MARKUP`,
`SVG_MARKDOWN`, `SVG_TEXT_BEFORE_ROOT`, `SVG_DATA_URI`, `SVG_ESCAPED`, `SVG_TRUNCATED`,
`SVG_TOO_LARGE` (512 KiB), `SVG_GENERATOR_INVALID`. Then the Core's strict `validateSvg` runs on
every inline SVG (generated ones included): `UNSAFE_SVG` = security finding (script, `on*`, external
or `javascript:` reference), `SVG_MALFORMED` = parse/structure error. Nothing is stripped to force a
pass.

**Validation:** adapter `validateComposition` / CLI `validate` / Tauri `validate_motion_composition`
collect every issue (layer, scene, code, recovery `generate_svg | replace_with_asset | remove_layer |
use_suggested_icon`, suggested generator/icon). The composition action runs the same validation
first. The plan audit flags malformed `svg` layers before the composition exists. Export is blocked
in the UI until validation passes; saved projects reopen untouched ("Abrir no Motion Studio").

**Evidence:** `tests/motion_svg_contract.test.mjs` (real Chromium + MOTION CLI + ffprobe, layer
presence), `cargo test --test m17_svg_export -- --ignored` (real app pipeline). The user's real
project, once its 3 SVG layers use generators and its 3 icons use `lucide:` ids, validates and
renders (1080×1920, 600 frames, 20 s).

## M18 — quality defects, critic/repair and authored compositions

**Root causes in the real 40 s video (project `008e24c4`):** the agent wrote layer `x`/`y` as
centres (17/20 layers), while the Scene Graph uses the top-left corner — every layer slid half its
size right/down (titles clipped by 25–546 px, left half of the frame empty, backgrounds covering
half the canvas); text was a single unwrapped line; shapes printed `content` ("circle", "ring") as
text; icons lost the root `fill="none" stroke=…` attributes and rendered black.

**Fixed:** runtime text layout (measured wrap/fit/vertical centring, `data-fit-scale`), shape
semantics (`component_data.shape`, label/aria separate, legacy geometry words read as geometry),
inherited SVG root attributes, planner contract (top-left, pivot, 6% safe area, shapes).

**Critic (scripts/motion_critic.mjs, deterministic, not aesthetic):** static (ANCHOR_AS_CENTER,
SHAPE_LABEL, safe-area boxes, timing gaps, plan divergence) + real-browser timeline measurements
(TEXT_CLIPPED, TEXT_OUTSIDE_SAFE_AREA, TEXT_SHRUNK, LAYER_OUT_OF_FRAME, TEXT_OVERLAP,
EMPTY_INTERVAL with transition/intentional exemptions, ICON_LOW_CONTRAST on real pixels).
Repairs are pure patches: structural ones are safe (applied in ≤2 rounds when the user clicks),
the rest (anchor reinterpretation, colour, widening, large moves) need approval. The real project:
FAIL (anchor + 7 clipped titles) → after the approved anchor repair + safe repairs: WARN (glow
circle partly off-frame, two text boxes near the safe-area edge, one 0.5 s empty moment).

**Two paths:** (A) parameterised Scene Graph + MOTION Core components; (B) authored compositions:
a producer agent (tools disabled) writes a page for the briefing, guided by hash-verified Skills
of the managed package (`explainer-motion`, `shorts-director`, `story-studio` + `motion-director`).
Validation, CSP-locked assembly, sandboxed pre-execution and the isolated preview are described in
`docs/AUTHORED-COMPOSITION-SECURITY.md`. Preview, validation, critic and export use the same page.

**Still not integrated:** the critic is not an aesthetic judge; authored issues are fixed by
regenerating/editing the package (no automatic code repair loop); the repo-only producer Skills
(hyperframes, lemo-opuscar, video-shotcraft/Remotion) are not in the public package; no live agent
generation was exercised here (quota); fonts are still not embedded in Scene Graph exports.
