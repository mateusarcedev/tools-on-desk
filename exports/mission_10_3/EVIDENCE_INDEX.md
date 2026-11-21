# Missão 10.3 — Índice de evidências (retomada 2026-11-21)

MOTION Studio 1.1.1 (core/cli/studio/skills), exato, `--ignore-scripts`, instalado localmente (sem global).

| Vídeo | Arquivo | Resultado ffprobe | QA Core |
|---|---|---|---|
| Smoke Tauri | homologation/tauri-adapter-smoke/motion-adapter-tauri-c72c5ee9.mp4 | h264 640x360 30fps 60 frames 2s | — |
| Big O | homologation/big-o-final/big-o-visual-guide-60s-final.mp4 | h264 1080x1920 30fps 1800 frames 60s | frames/media WARN, 0 FAIL |
| ToolsOnDesk | homologation/toolsondesk-commercial/toolsondesk-commercial-20s.mp4 | h264 1920x1080 30fps 600 frames 20s | frames/media WARN, 0 FAIL |

Cada pasta tem `source-and-evidence/` (briefing, storyboard, scene-graph, composition.html, manifests, contact sheet, frames first/middle/last, qa-*.json, ffprobe.json).

Verificado na retomada: node tests 11/11, vitest 44/44, tsc limpo, `npm run build` ok, `cargo test --lib` 52/52 (após corrigir teste de asset).
Não re-executado: testes `#[ignore]` de render pesado (saídas anteriores validadas por ffprobe).
Não verificado: Windows/macOS.
Observação: `homologation/big-o/` (1ª tentativa) e `big_o/`, `promo/` (legado, versionados no git) mantidos; nada removido.

## Armazenamento (adendo PP-99)
Espaço livre inicial/final: 850 GB / 849 GB (`/`). `/tmp` é tmpfs 2.9 GB (RAM) — runtime de teste movido para `~/.cache/ToolsOnDesk/motion-test-runtime` (84 MB, usar `MOTION_RUNTIME_DIR`).
Nenhuma renderização nova; nenhum temporário removido além da cópia de asset do teste; 0 frames intermediários restantes.
