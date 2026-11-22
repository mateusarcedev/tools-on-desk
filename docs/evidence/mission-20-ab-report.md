# Missão 20 — Comparação A/B e estado da correção

## Escopo e briefing

Ambos os vídeos partiram do briefing original, sem edição:

> Faça um vídeo sobre o impacto da zona franca de manaus para a região norte e o médio solimões, como tefé

Formato mantido nos dois casos: 30 s, vertical 9:16, 1080×1920, 30 fps, 900 frames. Nenhum asset externo foi usado. O modelo salvo na execução A está ausente; o Motion Studio direto B foi executado com `gpt-6-luna`. Não é possível provar paridade de modelo. Os dois fluxos registraram `motion-director` e a Skill produtora `explainer-motion`; o projeto A não guardou versões/hash das Skills inseridas no prompt.

## Artefatos

Os vídeos, folhas de contato e evidências grandes ficam em `/tmp/mission20`, fora do Git:

| Artefato | Caminho |
|---|---|
| Vídeo A — export original do Tools on Desk | [`tools-on-desk.mp4`](/tmp/mission20/tools-on-desk.mp4) |
| Vídeo B — Motion Studio direto, render final revisado | [`motion-studio-direct.mp4`](/tmp/mission20/motion-studio-direct.mp4) |
| Contato A | [`contact-sheet.png`](/tmp/mission20/a/contact-sheet.png) |
| Contato B | [`motion-studio-direct-contact-final.png`](/tmp/mission20/motion-studio-direct-contact-final.png) |
| Briefing e evidências A | [`tools-on-desk-project.json`](/tmp/mission20/tools-on-desk-project.json), [`tools-on-desk-render-manifest.json`](/tmp/mission20/tools-on-desk-render-manifest.json) |
| Projeto e evidências B | [`zona-franca-manaus-direct/`](/tmp/mission20/zona-franca-manaus-direct/) |
| Manifesto B final | [`render-manifest.json`](/tmp/mission20/zona-franca-manaus-direct/render-manifest.json) |
| Roteiro/storyboard B | [`narration.md`](/tmp/mission20/zona-franca-manaus-direct/narration.md), [`STORYBOARD.md`](/tmp/mission20/zona-franca-manaus-direct/STORYBOARD.md) |
| Composição HTML/SVG B | [`composition.html`](/tmp/mission20/zona-franca-manaus-direct/composition.html) |
| Revisão de defeitos objetivos B | [`findings.md`](/tmp/mission20/zona-franca-manaus-direct/reviews/findings.md) |

SHA-256: A `a6233107eec2fe4c8c5b7c2d79b5026903f15f6df8283d3c2dfa8b0054d25125`; B `d40577eec48d1c841a14a13634aba9d8a25e47c4b16ee0f2f9a69ed8dcfbecfa`.

## O que foi produzido

| Aspecto | A — Tools on Desk | B — Motion Studio independente |
|---|---|---|
| Estrutura persistida | Projeto sem storyboard útil (`storyboard: []`) e sem plano salvo; o storyboard do render tinha apenas cabeçalho. | `STORYBOARD.md`, `narration.md`, `STYLE.md`, `temporal-context.json` e HTML/SVG autoral editável. |
| Narrativa | Cinco blocos tipográficos (“Região Norte”, “Médio Solimões”, “Tefé”, “impacto” e encerramento), sem definir a Zona Franca nem desenvolver a relação entre esses lugares e ela. | Cinco etapas conectadas: localização, incentivos fiscais, Polo Industrial, polos administrados pela SUFRAMA e objetivo de desenvolvimento regional. Roteiro falado escrito com 67 palavras. |
| Escopo local | Tefé recebeu cena própria por aparecer como exemplo no briefing; sua relação com a ZFM não foi explicada. | Evita afirmar sem fonte que Tefé ou o Médio Solimões integram a ZFM. Também não detalha impactos específicos nessas localidades; a lacuna permanece para revisão factual do usuário. |
| Conteúdo factual | Nenhum conceito, explicação dos incentivos ou fonte factual no pacote. | Explica o conceito geral, o papel dos incentivos, o Polo Industrial de Manaus e o objetivo regional. Nenhuma estatística, data, valor ou promessa. As referências oficiais fornecidas são [SUFRAMA](https://www.gov.br/suframa/) e [MDIC](https://www.gov.br/mdic/); o produtor executou offline e não visitou as URLs. |
| Recursos visuais | Tipografia e vetores autorais, 5 cenas; sem imagens externas, mapa factual ou composição de áudio. | Mapa abstrato sem fronteiras, diagrama causal, módulos esquemáticos para o Polo Industrial, rede radial dos três polos administrados e diagrama de propósito regional. Arte autoral inline, sem imagens/fontes/serviços externos. |
| Movimento | QA A acusou repetição/trechos quase congelados; a QA é heurística. | Câmera SVG, revelações, traços e transições autorais. A QA confirmou quadros mudando, mas também acusou repetição heurística em 85% dos frames; isso é risco técnico, não nota artística. |
| Preview | O preview Tauri do projeto salvo mostrava composição escura/vazia; exportação mostrava o pacote autoral que não foi persistido. | Renderização e QA pelo CLI oficial em Chromium. O experimento B não tem preview nativo Tauri comparável. |
| Áudio | Sem faixa de áudio; o comando usou `-an`. | Roteiro escrito, sem voz, trilha ou SFX. O MP4 silencioso foi autorizado explicitamente pelo usuário. Não é apresentado como narrado. |

Esta comparação mede arquivos, estrutura, streams e relatórios automatizados. Clareza/estética, ritmo, legibilidade em tela e preferência visual continuam sendo avaliações humanas; não declaramos que B é artisticamente melhor.

## Pipeline e capacidades

- **A:** execução interna de `motion-director` com `explainer-motion`, composição HTML/SVG autoral e MOTION 1.1.1. O export usou o adapter e o CLI gerenciado, mas persistiu no projeto apenas um scene graph vazio e perdeu o pacote autoral. Não há plano/storyboard aprovável antes da composição nem um registro de ciclo independente critic/repair para esse render.
- **B:** projeto direto criado e produzido no repositório independente, com `motion-director` e Skill `explainer-motion`, arquivos de autoria separados, composição HTML/CSS/SVG livre e comandos oficiais `motion render frames`, `motion render video` e `motion qa`. O primeiro render revelou conflito real entre `opacity:0` no CSS e atributos SVG do controlador. O reparo removeu o conflito. A QA de safe zones encontrou sobreposição entre rótulos; novo ajuste e rerender corrigiram a geometria. A crítica foi técnica/heurística, sem agente Crítico independente e sem aprovação estética.
- **Integração que faltava no A:** persistência/restauração de pacotes autorais, briefing e proveniência; um estado narrativo revisável separado de texto em tela; importação e sincronização de faixas gravadas; erro de inicialização e ack real do primeiro frame/seek no preview. Essas partes foram implementadas no Tools on Desk.
- **Limite restante:** o modo autoral agora preserva HTML/SVG e tem contrato de prontidão, mas ainda não importa Skills e ciclo de projeto do Motion Studio como pacote completo independente. A autoria passa pelas capacidades existentes do app; os comandos avançados de QA do Motion Studio direto não são automaticamente reproduzidos no preview do desktop.

## Preview Tauri: causa e patch

A causa da divergência original foi comprovada no material persistido: o render recebeu `authored_json` em memória, mas a fonte salva omitia o pacote e guardava um `scene_graph` sem camadas. Ao reabrir, o preview renderizava esse stub escuro enquanto o MP4 conservava a composição HTML/SVG. O problema de dados vinha acompanhado de um risco de protocolo: erros assíncronos do bridge não chegavam ao host, não havia timeout de inicialização e o host não confirmava o primeiro frame válido.

O patch salva e restaura o pacote e a proveniência; projetos antigos podem recuperar o pacote da última execução concluída guardada localmente. O bridge agora envia confirmação de inicialização, primeiro frame e seek com frame/ID; captura erros e rejeições e permite timeout com mensagem explícita. O `MotionPlayer` valida a fonte das mensagens do iframe isolado.

**Ainda falta a homologação manual no Tauri/WebKitGTK.** Testes de React/Rust validam o contrato do componente/bridge, não a igualdade raster entre WebKitGTK e Chromium. O usuário deve comparar preview e MP4 nos oito pontos abaixo; nenhum teste Chromium foi tratado como prova do runtime desktop.

## Narração e áudio

O Tools on Desk e o Motion Studio direto não têm TTS PT-BR integrado. FFmpeg local expõe o filtro `flite`, mas suas vozes instaladas são `awb`, `kal`, `kal16`, `rms` e `slt`; nenhuma é voz portuguesa. `espeak-ng`, `espeak`, `festival`, `flite`, `piper` e `spd-say` não estão instalados como executáveis. Por isso, não sintetizamos nem simulamos voz.

O app agora diferencia o roteiro falado (`narration`), cópia em tela, assets visuais e trilhas `narration`/`music`/`sfx`. Permite importar faixas gravadas, definir início, duração, volume, fades e loop, faz a mixagem pelo FFmpeg gerenciado e exige confirmação explícita se o usuário exportar sem narração ou sem qualquer áudio. O preview de edição continua silencioso e avisa isso. A voz gravada importada não é reproduzida no preview atual.

Uma alternativa local futura é avaliar Piper com voz PT-BR. O motor Piper é GPL-3.0-or-later e a licença dos modelos vem da cadeia de dados de treinamento; a documentação oficial lista hoje `pt_BR-cadu-medium` e `pt_BR-jeff-medium` na relação de vozes CC0 para uso comercial, mas exige conferir o `MODEL_CARD` e a versão exata baixada. Não baixamos nem testamos nenhuma voz, então não integramos nem declaramos uma voz aprovada. Um provedor remoto pode ser opcional/configurado pelo usuário no futuro, sem chave paga obrigatória; este patch não acrescenta serviço externo. Referências do projeto: [licenciamento de vozes](https://github.com/OHF-Voice/piper1-gpl/blob/main/docs/LICENSING.md) e [uso comercial e cadeia das vozes](https://github.com/OHF-Voice/piper1-gpl/blob/main/docs/COMMERCIAL_USE.md).

## Medições finais

- **A:** H.264, 1080×1920, CFR 30 fps, 900 frames, 30,000 s; sem áudio. Render original classificado complete. QA A: 10 PASS/1 WARN para mídia e 5 PASS/1 WARN para frames; a heurística marcou trechos de frames quase congelados.
- **B:** H.264, 1080×1920, CFR 30 fps, 900 frames, 30,000 s; sem áudio autorizado. Motion media QA: 11 PASS. Determinismo final: frames 0, 450 e 899 pixel-idênticos em duas sessões Chromium. Safe-zone QA: 61/61 amostras aprovadas sem sobreposição. Frames QA: 5 PASS/1 WARN: sem frames vazios/escuros, animação presente e WARN heurístico de repetição (85% de gêmeos não adjacentes; 7/12 pares adjacentes iguais). Nenhum desses resultados substitui revisão artística.
- **Tempo/recursos:** o render final B reportou 75,93 s para os 900 frames (11,9 fps no ambiente medido), mais a codificação H.264. O tempo comparável do render A não foi registrado pelo manifesto; não fazemos alegação de velocidade relativa. B usou Chromium/Playwright local; exportação A usou o runtime MOTION gerenciado. Ambos sem downloads de assets ou geração de áudio.

## Teste manual solicitado

O aplicativo está aberto no WSLg por `GDK_BACKEND=x11 npm run tauri dev`; a janela `ToolsOnDesk` foi confirmada na árvore X11 com 1200×800. O backend X11 roda sob WSLg/XWayland e continua usando Tauri/WebKitGTK, não Chromium. O console emitiu avisos EGL/DRI3 de aceleração gráfica, sem encerrar o processo. Reabrir `Zona Franca de Manaus — impacto` e procurar um frame reconhecidamente composto. Na timeline, comparar o preview e o frame correspondente do MP4 em:

| Posição da timeline | Frame CFR mais próximo em 30 fps |
|---:|---:|
| 0 s | 0 |
| 5 s | 150 |
| 10 s | 300 |
| 15 s | 450 |
| 17,69 s | 531 (17,70 s, amostra mais próxima) |
| 20 s | 600 |
| 25 s | 750 |
| 29 s | 870 |

Também verificar que exportação/reabertura não perde o HTML autoral e que falhas do motor aparecem como erro, não como tela vazia. Se o bridge não inicializar, coletar a mensagem da interface e logs do Tauri; não aprovar a paridade com base somente no contato. O julgamento de estética, clareza e áudio permanece com o usuário.
