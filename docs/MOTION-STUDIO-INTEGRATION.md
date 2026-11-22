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
