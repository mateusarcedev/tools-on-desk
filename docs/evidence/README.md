# MOTION M10.3 homologation evidence

Evidence lives under `exports/mission_10_3/` on the developer machine and is **not** committed, except
small fixtures needed by scripts and tests:

* tracked: `exports/mission_10_3/sources/` (scene-graph inputs), `assets/` (small PNG/SVG inputs),
  `EVIDENCE_INDEX.md`, `AUDIT_MANIFEST.json`, the legacy `big_o/` and `promo/` results already in history;
* ignored (see `.gitignore`): every `*.mp4` and `frames/`, `frames_*/` directory plus the whole
  `homologation/` and `smoke/` output trees. Nothing is deleted; files stay on disk.

`m10-3-evidence-manifest.md` lists every video with scenario, size, SHA-256 and an `ffprobe` check.
Regenerate it with `node scripts/generate_evidence_manifest.mjs`. Several files are byte-identical copies
(same SHA-256), e.g. `render.mp4`, `video.mp4` and the named export inside one `source-and-evidence/`.

## Archiving (not yet automated)

Proposed: pack the ignored trees with `tar --zstd -cf m10-3-evidence.tar.zst -C exports mission_10_3`
and publish it as a GitHub Actions artifact (`actions/upload-artifact`) or as an asset of an internal
pre-release, keeping the manifest in git as the integrity reference.
