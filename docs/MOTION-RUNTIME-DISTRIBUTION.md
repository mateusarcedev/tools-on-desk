# MOTION runtime distribution (v1.0.0)

Goal: a user installs ToolsOnDesk and prepares Motion Studio **without installing Node.js, npm,
Chromium or FFmpeg by hand and without setting environment variables**.

## Before (until M11)

`DependencyManager::run_motion_install` needed a **system** Node.js >= 20 and npm on `PATH`, network
access to the npm registry (`npm install` of 4 packages, ranges resolved at install time) and to the
Playwright CDN (Chromium). `motion_node_binary()` returned the system Node. FFmpeg/ffprobe: managed
download exists only for Windows (gyan.dev); Linux/macOS need a system install.

## Alternatives evaluated

| Option | Size impact | Offline first run | Integrity | Verdict |
|---|---|---|---|---|
| A. Bundle Node + packages + Chromium in each installer | +250-450 MB per OS/arch (6 targets) | yes | signed with the app | Rejected for 1.0.0: huge installers, per-target CI builds not available yet, redistribution of Chromium/Node to track. Stays a future option. |
| B. Tauri sidecar/resources with Node only | +40-90 MB per target | partly (Chromium still downloaded) | signed with the app | Rejected for now: needs per-target build/sign pipeline (no CI yet); would still need a downloader for Chromium. Can reuse the same resolution order later. |
| **C. Managed download, pinned and verified (chosen)** | installer unchanged | no: one-time download | SHA-256 pinned in source (Node), npm lockfile SHA-512 (packages) | **Chosen**: one code path for all 6 targets, no admin rights, runtime updatable independently of the app, nothing redistributed by us. |
| D. Keep system Node | none | no | none | Rejected: violates the requirement. Kept only as a fallback for runtimes installed by older app versions. |

## Chosen design

1. **Node.js** (`src-tauri/src/engines/motion_node.rs`): pinned LTS `24.22.3`. The official archive for
   the current OS/arch is downloaded over HTTPS from `nodejs.org`, **rejected unless its SHA-256 equals
   the value pinned in the source** (copied from the official `SHASUMS256.txt`), extracted with
   path-traversal / symlink / hard-link / zip-bomb guards into a staging directory, validated by running
   `node --version` (must equal the pin), marked complete and swapped in atomically. A failed or
   interrupted install never replaces a working one; stale staging is cleaned on the next run.
2. **npm packages**: `npm ci --ignore-scripts` with the lockfile embedded in the binary
   (`src-tauri/resources/motion-runtime/`). Exactly the 4 official `@technomanceer/*@1.1.1` packages and
   their 21 dependencies, every entry with a SHA-512 `integrity`, all from `registry.npmjs.org`. npm comes
   from the managed Node archive; the npm cache lives under the app cache directory.
3. **Chromium**: `playwright-core install chromium` (the version pinned by the lockfile) run with the
   managed Node into an app-owned directory. Integrity is whatever Playwright enforces (not pinned by us).
4. **Resolution order** (`DependencyManager::motion_node_binary`): managed Node first; a system Node
   only when no managed one exists (keeps runtimes created by earlier versions working; nothing forced).
5. Child processes get the managed Node directory prepended to `PATH`, also when `PATH` is empty.
6. Everything lives under the OS app-data dirs (`PathManager`): no administrator rights, no global
   installs. Existing projects, settings and previous runtimes are never touched; uninstalling Motion
   Studio removes only the managed Node, runtime and browser directories.
7. After the first preparation everything runs **offline**.

First run (Setup Center → "Preparar Motion Studio"): progress bar with real bytes for the Node download
(3-14%), then npm (15-55%), Chromium (55-78%), Skill/validation. Cancel is honored in every step.
The card tells the user, before clicking, that ~300-400 MB are downloaded once with integrity checks
and that Node.js/npm are not needed. It says "Pronto para gerar vídeos." only when MOTION **and**
FFmpeg/ffprobe are ready.

## Platform status

| Target | Node archive pinned | Automated tests run | Real run |
|---|---|---|---|
| Linux x64 | yes | unit + real network install (WSL2 Ubuntu) | **yes** (this machine) |
| Linux arm64 | yes | unit only (table, extraction logic) | no |
| macOS x64 / arm64 | yes | unit only | no |
| Windows x64 / arm64 | yes (zip) | zip extraction unit test on Linux | no |

Not claimed: any behavior on Windows or macOS. Required real tests there: run
`cargo test --test m11_managed_runtime -- --ignored --nocapture` on each OS/arch, then a full Setup
Center preparation and a short render, on a clean VM **without** Node.js installed.

## Remaining dependencies and risks

* **FFmpeg/ffprobe on Linux and macOS**: no managed download yet (Windows only). Users there still
  must install FFmpeg; the UI states it. Needs a pinned, hash-verified source per target.
* **Chromium system libraries on Linux** (nss, etc.) may be missing on a minimal install; fixing needs
  root (`playwright install-deps`), so it must be a documented prerequisite or a package dependency.
* Chromium download integrity is delegated to Playwright. The Node hashes come from nodejs.org over
  HTTPS; the GPG-signed `SHASUMS256.txt` was not verified.
* `@technomanceer/motion-studio-skills` is licensed "SEE LICENSE IN LICENSES.md": review before
  distribution. We do not redistribute it, Node or Chromium (they are downloaded by the user's app).
* Updating Node or the packages means changing the pins in `motion_node.rs` and the embedded lockfile.
* Download sources are online services (nodejs.org, registry.npmjs.org, Playwright CDN): a mirror or
  bundled offline pack (option A/B) is the fallback if offline installs become a requirement.
