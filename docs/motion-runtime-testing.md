# MOTION Core runtime for tests

The MOTION composition adapter (`scripts/motion_composition_adapter.mjs`) and the Rust
`MotionStudioManager` need the npm packages `@technomanceer/*` at **exactly 1.1.1**.

## How the runtime is found

| Consumer | Location |
|---|---|
| Application (shipped) | Managed Node.js (pinned, hash-verified) in `PathManager::motion_node_dir()` + packages from the embedded lockfile in `PathManager::motion_runtime_dir()` = `<app data>/ToolsOnDesk/motion/{node,runtime}`. Prepared by `DependencyManager::install_motion_studio` (Setup Center, "Preparar Motion Studio"). **No system Node.js/npm needed.** See `docs/MOTION-RUNTIME-DISTRIBUTION.md`. |
| Node tests / scripts | `MOTION_RUNTIME_DIR` |

Expected layout: `$MOTION_RUNTIME_DIR/node_modules/@technomanceer/motion-core/{package.json,index.js}`
with `package.json` `name` = `@technomanceer/motion-core` and `version` = `1.1.1`. Any other version
fails with `MOTION_CORE_VERSION`; a missing runtime fails with `MOTION_CORE_REQUIRED`.

## Running the adapter tests

```bash
# Use an existing managed runtime (do not reinstall):
export MOTION_RUNTIME_DIR="$HOME/.cache/ToolsOnDesk/motion-test-runtime"
node --test tests/*.test.mjs
```

Without `MOTION_RUNTIME_DIR` the 7 adapter tests are **skipped** with a reason (the 5 frame-contract
tests still run). In CI set `MOTION_RUNTIME_REQUIRED=1` so a missing runtime **fails** instead.

To create a runtime from scratch (network access, not done automatically) use the same pinned
lockfile the app embeds:

```bash
mkdir -p "$HOME/.cache/ToolsOnDesk/motion-test-runtime" && cd "$_"
cp /path/to/repo/src-tauri/resources/motion-runtime/package*.json .
npm ci --ignore-scripts
```

Full proof without any system Node (downloads Node ~58 MB + packages ~85 MB, temp dir, self-cleaning):

```bash
cargo test --manifest-path src-tauri/Cargo.toml --test m11_managed_runtime -- --ignored --nocapture
```

## Component vocabularies

* **MOTION Core 1.1.1 catalog** (kebab-case, source of truth for new projects):
  `animated-counter`, `animated-ranking`, `comparison-panel`, `timeline-sequence`, `progress-gauge`,
  `kinetic-text-reveal`, `image-reveal`, `data-callout`.
* **Legacy canvas ids** (lowercase, read-only compatibility for old projects, never generated):
  `animatedgrid`, `animatedarray`, `animatedchart`, `progresscounter`, `animatedbar`, `diagramnode`,
  `animatedconnector`, `featurecard`, `screenshotshowcase`, `logoreveal`, `shapereveal`, `comparisonchart`.

`component_type` resolution (`resolve_component_type`, `src-tauri/src/engines/motion_director.rs`):

1. An explicit value always wins: Core ids as written; legacy ids normalized to lowercase; unknown ids
   kept verbatim with a diagnostic (never dropped, never replaced by an inference).
2. Without an explicit value: `LayerType::Chart` → `animatedchart`, `LayerType::Screenshot` →
   `screenshotshowcase`; otherwise a layer **name** word (split on whitespace, `_`, `-`, `.`) equal to
   exactly one legacy id selects it. No match stays unresolved; several different matches are ambiguous,
   stay unresolved and log a diagnostic. Layer content is never used.
3. In the adapter, a legacy id on a natively renderable layer (text, shape, image, chart, ...) renders
   natively and adds `LEGACY_COMPONENT_RENDERED_NATIVELY` to `manifest.diagnostics`. Any other
   non-catalog id, or a legacy id on a `component` layer, fails with `UNSUPPORTED_COMPONENT`.
