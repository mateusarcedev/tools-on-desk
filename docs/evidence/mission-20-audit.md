# Missão 20 — Auditoria do projeto salvo e baseline A

## Registro e briefing

- Projeto: `Zona Franca de Manaus — impacto`
- ID: `f16a6aa8-17b7-4202-aebc-73a63fac730c`
- Estado salvo atual: `failed`; o render MP4 ligado ao registro pertence a uma execução anterior concluída. Uma tentativa posterior aparece como cancelada pelo usuário.
- Tipo e estilo: `explainer`, `Editorial`
- Formato: 1080×1920, 9:16, 30 fps, 30 segundos.
- Briefing original (copiado sem edição):

  > Faça um vídeo sobre o impacto da zona franca de manaus para a região norte e o médio solimões, como tefé

O campo de modelo do projeto e `source.agent.id` dizem `motion-director`. `source.agent.name` registra `Composição autoral (codex)`, e a Skill produtora é `explainer-motion`. O modelo selecionado não foi persistido (`null`), então não é possível identificar seu nome. O `run-manifest.json` também registra `model: null`. O registro geral `skills_used` contém Skills criativas internas, mas não guarda as versões/hashes efetivamente inseridos no prompt daquela execução.

## Plano, storyboard e pacote autoral

O registro `data_json` tem `storyboard: []`; `storyboard.md` contém só o cabeçalho. Não há plano Motion Director salvo. O pacote autoral foi recuperado do `adapter-input.json` do render concluído e conferido com o snapshot guardado nas opções da tarefa cancelada. O `producer_skill` do pacote é `explainer-motion`.

| Cena autoral | Intervalo | Propósito guardado no pacote |
|---|---:|---|
| `abertura` | 0–5,8 s | Apresentar a Zona Franca e o tema do impacto |
| `impacto` | 5,1–11,6 s | Dar destaque tipográfico à palavra “impacto” |
| `escalas` | 10,8–19 s | Apresentar região Norte, Médio Solimões e Tefé |
| `tefe` | 18,2–25,4 s | Trazer Tefé ao foco visual |
| `encerramento` | 24,7–30 s | Retomar o tema e os nomes do briefing |

As cenas usam sobreposições para transição. O pacote contém tipografia e elementos vetoriais originais, sem assets externos. Ele não contém narração, música, efeitos sonoros, texto de roteiro narrado ou fonte factual.

Tefé ganhou uma cena própria porque o briefing a cita como exemplo (“como tefé”), e o produtor converteu cada escala geográfica mencionada em uma batida visual. As finalidades salvas para essas cenas repetem os nomes e dizem “trazer Tefé ao foco”; não explicam a relação entre Tefé e a Zona Franca. O briefing não fornecia fatos sobre incentivos, o Polo Industrial ou o objetivo de desenvolvimento, e a instrução do produtor restringia afirmações aos fatos fornecidos. O pipeline permitiu gerar a composição sem passar pelo plano/storyboard revisável que poderia ter solicitado ou fornecido essa base factual.

## Render, preview e logs

Baseline A: `/tmp/mission20/tools-on-desk.mp4` (SHA-256 `a6233107eec2fe4c8c5b7c2d79b5026903f15f6df8283d3c2dfa8b0054d25125`). O `ffprobe` confirma H.264, 1080×1920, 30/1 fps, 900 frames, 30,000 s e nenhum stream de áudio. O comando de montagem registrado contém `-an`.

O manifesto do render concluído está preservado em `/tmp/mission20/tools-on-desk-render-manifest.json`; os QA originais estão em `~/.local/share/ToolsOnDesk/projects/motion/f16a6aa8-17b7-4202-aebc-73a63fac730c/renders/203b25d5-a306-4951-84ee-20ff4f79f0a8/evidence/`.

- `render-manifest.json`: `complete`; runtime MOTION 1.1.1; 900 frames.
- `qa-media.json`: 10 PASS, 1 WARN. O áudio foi classificado como opcional, logo a ausência não bloqueou o render. A heurística de cenas congeladas marcou 0,77–5,07 s, 5,80–10,87 s, 12,83–18,27 s, 19,37–24,63 s e 26,20–29,47 s.
- `qa-frames.json`: 5 PASS, 1 WARN. A heurística encontrou alta repetição de frames; o relatório declara que isso não substitui aprovação estética.
- A execução seguinte foi cancelada às 13:25 locais com “Cancelado pelo usuário”; essa tarefa explica o estado `failed` do projeto, não o MP4 concluído às 12:51.
- Há dois registros anteriores de tentativas de 20 s que falharam na etapa `source`, ambos por SVG inválido/texto no lugar de SVG. São eventos anteriores e não a causa da divergência atual.
- O banco não guarda histórico de geração para o projeto (`creative_generation_history` vazio). Não há log de aprovação de Crítico independente.

## Causa comprovada do preview escuro ao reabrir

O MP4 foi renderizado com o pacote autoral enviado em memória (`RenderMotionOptions.authored_json`). Porém, o JSON persistido do projeto salva o briefing e um `scene_graph` substituto com uma cena sem camadas, e não salva o pacote autoral. `openMotionProject()` lê apenas esse `scene_graph`; `MotionStudioFlow` reabre com `authored: null`; `MotionPlayer` então desenha ou pré-visualiza a cena vazia sobre o fundo escuro. O MP4 conserva a composição HTML/SVG gerada no render.

Isso explica a diferença entre o preview salvo e o vídeo sem depender de uma hipótese de incompatibilidade WebKitGTK/Chromium. O diretório do render concluído ainda conserva `adapter-input.json` com o pacote, portanto existe material local para recuperação. Ainda falta reproduzir o projeto dentro do Tauri/WebKitGTK após a correção. Um segundo risco independente permanece no bridge: a inicialização autoral pode rejeitar o primeiro `__onFrame__` sem enviar `motion-error`, e o host não tem timeout de prontidão.

## Artefatos de auditoria fora do Git

- `/tmp/mission20/briefing.txt`
- `/tmp/mission20/tools-on-desk-project.json`
- `/tmp/mission20/authored-package.json`
- `/tmp/mission20/tools-on-desk.mp4`
- `/tmp/mission20/tools-on-desk-render-manifest.json`
- `/tmp/mission20/a/contact-sheet.png` (frames 0, 5, 10, 15, 17,69, 20, 25 e 29 s)
- `/tmp/mission20/a/motion-studio-generated-contact-sheet.png`
- `/tmp/mission20/a/frame-17.69.png` (frame 530, equivalente ao seek de 17,69 s a 30 fps)

Os MP4s, frames e pacotes de render permanecem fora do Git.

## Correção aplicada e verificação ainda necessária

- A exportação agora persiste o pacote autoral completo, o briefing original e a proveniência do agente/modelo em `MotionProjectSource`. Reabrir o projeto usa esse pacote. Para projetos históricos sem o campo novo, o comando Rust recupera o pacote da execução concluída mais recente e ignora tentativas canceladas ou incompletas.
- O bridge autoral comunica inicialização, primeiro frame desenhado, confirmação de seek, falhas de `__onFrame__`, erros de janela e rejeições não tratadas. O host aguarda confirmação real, aplica timeout e mostra erro em vez de marcar um canvas escuro como pronto. Cada seek é confirmado pelo frame correspondente.
- `MotionPlayer` verifica a origem esperada das mensagens do iframe e identifica a origem opaca exata do frame isolado; a mera existência do iframe não indica prontidão.
- Regressões de restauração, readiness/seek e propagação de erro passaram em Vitest/Rust.

A execução A do projeto salvo ocorreu antes da correção e continua sendo o baseline; MP4 e frames A foram preservados. **A validação visual do preview nativo WebKitGTK continua pendente:** os testes automatizados realizados não substituem a avaliação dentro do Tauri. Os passos e os oito instantes para homologação estão no [relatório A/B da Missão 20](mission-20-ab-report.md). A paridade entre preview e exportação não é declarada aprovada até essa homologação.
