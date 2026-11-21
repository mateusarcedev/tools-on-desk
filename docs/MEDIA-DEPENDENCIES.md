# Managed media dependencies: FFmpeg, ffprobe, Chromium, Node.js (v1.0.0)

The Motion Studio renders with four tools the app prepares itself, in app-owned directories, without
administrator rights and without touching anything installed globally. All pins live in source
(`src-tauri/src/engines/{motion_node,ffmpeg_manager,chromium_manager}.rs`); changing a pin is a code
review event.

## What is downloaded, from where, and how it is verified

| Component | Version | Source (HTTPS only) | Integrity |
|---|---|---|---|
| Node.js | 24.22.3 LTS | `nodejs.org/dist/v24.22.3/` | SHA-256 per platform pinned in source (from the official `SHASUMS256.txt`) |
| npm packages | 4 `@technomanceer/*@1.1.1` + 21 deps | `registry.npmjs.org` through `npm ci --ignore-scripts` | lockfile embedded in the binary, SHA-512 `integrity` on every entry |
| Chromium | Chrome for Testing 159.0.8154.6 (Playwright 1.65.1, revision 1255) | `storage.googleapis.com/chrome-for-testing-public/159.0.8154.6/…` | SHA-256 per platform pinned in source; Playwright's own downloader is **not** used (it checks no hash) |
| FFmpeg + ffprobe, Linux/Windows | n8.1.3-39-g660b5aa7db, `gpl` static builds | `github.com/BtbN/FFmpeg-Builds`, release tag `autobuild-2026-11-21-12-37` | SHA-256 per platform from the release's `checksums.sha256`; Linux x64 re-verified by hand |
| FFmpeg + ffprobe, macOS | 9.1 release builds | `ffmpeg.martin-riedl.de/download/macos/{arm64,amd64}/<id>_9.1/` | SHA-256 from the `.sha256` file next to each artifact; arm64 `ffmpeg.zip` re-verified by hand |

Every download goes through one function: HTTPS required, redirects followed only over HTTPS (max 5),
size capped, streamed to disk and hashed while downloading, deleted on mismatch, cancellable, with
progress. Extraction is shared and defensive (`managed_archive.rs`): no `..`/absolute/prefixed paths,
symlinks only when relative and inside the destination, no hard links/devices, entry-count and size caps,
setuid/setgid/sticky never applied, selective extraction (FFmpeg: only `ffmpeg`, `ffprobe` and the license).

Installs are staged next to the destination and activated by rename (rollback on failure; the previous
install survives any failed attempt). A cross-process lock file prevents concurrent installs of the same
component (stale locks older than 2 h are taken over). Leftover staging/download directories older than
1 h are removed on the next run. Manifests carry a pin serial: an install made by a *newer* app is never
overwritten by an older one (downgrade protection).

FFmpeg/ffprobe are validated by **running** them: `-version` banner, then a real libx264 encode that
ffprobe must read back as `h264` with the expected frame count. Node is validated with `node --version`
(must equal the pin). Chromium is validated by a real headless launch through the pinned `playwright-core`
using the managed Node (`probe_motion_render`), which also proves Playwright resolves *our* browser.

Resolution does not depend on `PATH`: managed paths come from the app data directory; child processes get
the managed Node/FFmpeg directories prepended to `PATH` (also when `PATH` is empty). A working system
FFmpeg is kept and used (never replaced); an unusable one (cannot encode H.264) is not trusted.

## Licensing and redistribution

ToolsOnDesk is GPL-3.0-only and **does not redistribute** any of these files: each user's app downloads
them from the upstream distributor. That keeps source-offer duties with the upstream, but do not rely on
that if installers ever bundle them.

| Component | License | Notes |
|---|---|---|
| FFmpeg builds | **GPL-3.0-or-later** (`--enable-gpl --enable-version3`; libx264, libx265, libvpx, …) | Needed for H.264. An LGPL build has no libx264. Compatible with a GPL-3.0 app. If bundled: ship the GPL text, the exact upstream build/source reference or a written offer. A `FFMPEG-NOTICE.txt` and the upstream `LICENSE.txt` are installed next to the binaries. The mac builds mention patent-encumbered codecs (H.264/H.265): the user/distributor is responsible for local patent licensing. |
| Chromium / Chrome for Testing | BSD-3-Clause + many bundled third-party licenses | Google distributes it for automated testing. The Linux/mac/Windows zips include Google-proprietary components (e.g. Widevine CDM); we use it only headless for rendering, not for browsing. Review Google's terms before bundling. |
| Node.js | MIT (+ bundled deps, npm: Artistic-2.0) | |
| `@technomanceer/motion-{core,cli,studio}` | Apache-2.0 | |
| `@technomanceer/motion-studio-skills` | "SEE LICENSE IN LICENSES.md" | **Unreviewed**; resolve before shipping. |
| `playwright-core` | Apache-2.0 | |

## Linux system libraries

Chromium needs system libraries (`libnss3`, `libatk-1.0`, `libgbm`, …) that only an administrator can
install. The app never runs `sudo`. Before declaring the browser ready it runs `ldd` on the Chromium
executable; missing libraries make the component **blocked** (Motion Studio not ready) and the Setup
Center shows distro-specific commands (apt / dnf / pacman) for an administrator. The "Preparar" button is
hidden for a blocked component, since downloading cannot fix it. A static/self-contained Chromium build
would remove this dependency but none is available from a trusted pinned source today.

Officially supported distributions for 1.0.0 (the ones Playwright ships Chromium for): Ubuntu 22.04,
24.04, 26.04 and Debian 12, 13, on x64 and arm64. Other distributions get a warning when the libraries
are present and an unambiguous "blocked" message when not.

## Compatibility matrix

Legend: **Tested** = executed for real on that platform; **Pinned** = implemented, hashes pinned, logic
unit-tested on Linux but never executed there; **Blocked / Unsupported** as stated.

| Platform | Node.js | npm packages | FFmpeg/ffprobe | Chromium | Overall |
|---|---|---|---|---|---|
| Linux x64 (Ubuntu 26.04, WSL2) | Tested | Tested | Tested (live download, encode, ffprobe) | Tested (install, `ldd`, headless launch) | **Tested** |
| Linux x64, other distros incl. Ubuntu 22.04/24.04, Debian 12/13 | Pinned | Pinned | Pinned (static, needs glibc only) | Pinned (libs checked at runtime) | Not tested |
| Linux arm64 | Pinned | Pinned | Pinned | Pinned | Not tested |
| macOS x64 / arm64 | Pinned | Pinned | Pinned (Martin Riedl) | Pinned | Not tested |
| Windows x64 | Pinned | Pinned | Pinned (BtbN win64) | Pinned | Not tested |
| Windows arm64 | Pinned | Pinned | Pinned (BtbN winarm64) | **Unsupported** (no validated Chromium) | Motion Studio blocked |

Real runs required before claiming macOS/Windows: `cargo test --test m12_media_runtime -- --ignored
--nocapture` (and `m11_managed_runtime`) on each OS/arch, a full Setup Center preparation, a short render,
all on a clean VM without developer tools, plus the OS-security checks below.

## OS security behavior (analysis only, not tested outside Linux)

* **Windows**: files written by the app carry no Mark-of-the-Web, so SmartScreen does not prompt, but
  Defender/AV may scan or quarantine them. Node.exe (OpenJS) and Chrome (Google) are signed; the BtbN
  FFmpeg builds are **unsigned** and may trigger AV false positives. Never ask users to disable AV.
* **macOS**: HTTP clients do not set `com.apple.quarantine`, so Gatekeeper does not block them, but Apple
  Silicon refuses unsigned arm64 code. Node's official tarball and Chrome for Testing are signed; whether
  the Martin Riedl binaries carry a valid (ad-hoc or Developer ID) signature was **not verified**. If one
  is rejected, the user must not be told to bypass Gatekeeper; ship signed/notarized binaries instead.
  Chrome for Testing.app needs its internal symlinks (handled by the extractor) and executable bits.
* **Linux**: executables are written with explicit modes; noexec mounts of the app data directory would
  block execution (reported as "não executa neste computador").

## Security review: findings

Done: HTTPS-only origins and redirects; pinned SHA-256 for Node, FFmpeg, Chromium; npm integrity via
lockfile; path-traversal/symlink/hardlink/zip-bomb guards; atomic activation with rollback; version pins
and downgrade protection; install locks; stale-file cleanup; no `sudo`, no shell strings; honest
readiness (real executions).

Residual risks that block a public release until resolved:

1. **Pinned URLs can disappear**: BtbN removes old `autobuild-*` tags and martin-riedl.de rotates builds.
   Mirror the exact pinned artifacts to storage we control (e.g. a GitHub release of this project) and
   point the pins there; then a deleted upstream file cannot break first-run installs.
2. **No authenticity beyond hashes**: hashes were copied over HTTPS from the upstreams (`SHASUMS256.txt`
   GPG signature, the BtbN attestations and the Google bucket signatures were not verified).
3. **macOS/Windows execution unproven**: signature/Gatekeeper/AV behavior above.
4. **Linux system libraries** need an administrator on minimal installs.
5. **FFmpeg GPL builds and patents** (H.264/H.265) need a legal decision before any bundling.
6. **Skills package license** unreviewed.
7. Windows ARM64 has no Chromium; Linux/macOS arm64 are untested.
