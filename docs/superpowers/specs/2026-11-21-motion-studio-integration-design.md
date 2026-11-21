# Integração local do MOTION Studio — Design

**Data:** 2026-11-21  
**Escopo:** Missão 10.3 / PP-99 e issues PP-100–PP-112 relacionadas ao MOTION.

## Intenção

O Creative Studio do ToolsOnDesk será a interface de briefing, storyboard, edição, preview e exportação. O MOTION Studio, instalado localmente na versão 1.1.1, será o motor principal de renderização de frames, composição MP4, componentes e QA. O site público do MOTION serve como referência; não será chamado como serviço de renderização.

## Objetivos

- Reutilizar os pacotes npm públicos `@technomanceer/motion-core`, `motion-cli`, `motion-studio` e `motion-studio-skills`, todos fixados em `1.1.1`.
- Gerenciar o estúdio e o Chromium em diretórios privados do ToolsOnDesk resolvidos pelo `PathManager`; não instalar CLI globalmente nem alterar Skills já existentes do usuário.
- Usar o agente autenticado selecionado (Codex, Claude Code ou outro já suportado pelo `AgentManager`) para gerar briefing, storyboard e composição editável.
- Invocar `motion render frames` e `motion render video` pelo `ProcessManager`, sem shell e sem fallback silencioso para o renderizador anterior.
- Salvar fonte editável, assets aprovados, versões/comandos, relatórios QA, stills, MP4 e manifesto SHA-256 no projeto persistente.
- Homologar um Big O novo de 60 s / 1080×1920 / 30 FPS e um comercial ToolsOnDesk novo de 20 s / 1920×1080 / 30 FPS com screenshots reais.
- Atualizar no Linear apenas critérios demonstrados; não fazer push nem release.

## Fora do escopo

- Reimplementar Playwright, captura de frames, FFmpeg, determinismo, componentes ou QA do MOTION.
- Usar o site público como endpoint de renderização.
- Instalar dependências globalmente, executar `init` no repositório do usuário ou substituir Skills pessoais.
- Executar composição HTML na WebView privilegiada do Tauri.

## Abordagens consideradas

1. **Workspace isolado + CLI pelo `ProcessManager` (recomendação adotada).** Instalar o pacote `@technomanceer/motion-studio@1.1.1` no workspace gerenciado do ToolsOnDesk, chamar seu `init` ali com um perfil seletivo que inclui `explainer-motion`, e invocar a CLI versionada como subprocesso. Essa fronteira mantém comandos e versões auditáveis e deixa cancelamento/árvore de processos sob supervisão do Tauri.
2. **API Core por wrapper Node.** Importar `renderFrames`/`assembleVideo` em um wrapper do ToolsOnDesk. É um contrato público, mas o Core cria subprocessos Node/Python internamente; o ciclo de vida e os logs ficam menos diretos que com a CLI.
3. **Instalação global ou render remoto.** Excluída pela diretriz: não mantém dependências isoladas por usuário e não comprova que o site oferece uma API de renderização.

A rota 1 segue a exigência de instalação local e supervisão pelo Tauri. O ToolsOnDesk manterá composição/briefing próprios como dados editáveis, mas o render, captura de frames, componentes e QA serão realizados pelos pacotes MOTION.

## Evidência de compatibilidade antes da instalação

- O npm lista a versão `1.1.1` nos quatro pacotes; o Core publica `1.1.1` como `latest`.
- Contratos documentados incluem `motion doctor`, `motion components list`, `motion render frames`, `motion render video`, `motion transition`, `motion qa determinism`, `motion qa safe-zones`, `motion qa precheck` e `motion export`.
- O Core exporta `renderFrames`, `assembleVideo`, `createMotionDriver`, componentes, `qaMedia`, `qaFrames`, `qaProject`, `verifyDeterminism` e `exportDelivery`.
- `explainer-motion` recomenda 1080×1920 ou 1920×1080 a 30 FPS CFR, movimento orientado à narrativa e componentes como `animated-counter`, `timeline-sequence`, `data-callout`, `comparison-panel` e `progress-gauge`.
- O `motion-core@1.1.1` e os CLIs requerem Node `>=20`; este ambiente tem Node 24.16.0 / npm 11.13.0. O guia do MOTION requer Python 3.9+ (README: 3.10+); o ambiente tem Python 3.14.5. O guia requer FFmpeg 6+; há FFmpeg 8.0.1 com `libx264`.
- O `playwright-core@1.64.1` existente espera Chromium revision `1248`, presente no cache local. Codex CLI existe e `codex login status` informou sessão autenticada. Ainda não instalei os pacotes MOTION.
- Há uma diferença de contrato a absorver: a Skill descreve `__onFrame__(frame, totalFrames, fps)`, enquanto o renderizador Core 1.1.1 injeta `window.__MOTION__` e chama `__onFrame__(state)`. A composição gerada deve aceitar o objeto do Core e cobrir a assinatura da Skill em teste de compatibilidade.

## Arquitetura proposta

1. **DependencyManager / Setup:** pin de `1.1.1`; instalar localmente com o instalador oficial dentro de um workspace isolado resolvido pelo `PathManager`, usando somente um perfil seletivo com `explainer-motion` e diretores necessários. O perfil e a instalação nunca escrevem no `.agents` ou `.claude` pessoais ou na raiz do repositório. Diagnóstico mostra MOTION, Node, Python, FFmpeg e Chromium; o cache de browsers fica em `PathManager::cache_dir()`.
2. **Agente:** manter `AgentManager` como fonte de status/autenticação. O Creative Studio seleciona um agente autenticado e solicita dados estruturados de plano/storyboard/composição com a Skill oficial; validar JSON e paths antes de salvar.
3. **Projeto e preview:** usar o projeto existente do Creative Studio como modelo editável e persistir briefing, storyboard, composição-fonte e assets permitidos. Gerar/abrir o preview da mesma composição MOTION em contexto sem APIs Tauri; não usar o canvas artesanal como caminho de exportação.
4. **Render:** o adaptador Tauri salva a composição/HTML e resolve assets locais verificados; invoca CLI com argumentos separados, no diretório do projeto, e supervisiona stdout, progresso, cancelamento e processo inteiro por `ProcessManager`. `render frames` recebe dimensões, FPS e total de frames; `render video` monta o MP4 via FFmpeg. Um erro do MOTION encerra a tarefa como erro, sem fallback legado.
5. **Isolamento:** conteúdo de render nunca é aberto na WebView privilegiada. A composição e assets ficam dentro do projeto MOTION; validar caminhos reais, rejeitar symlinks fora da raiz e limitar os assets aos importados pelo usuário. Aplicar CSP de origem local/sem rede a composições geradas e manter qualquer acesso a rede bloqueado por padrão.
6. **Entrega e auditoria:** persistir fonte JSON/HTML, storyboard, assets, `motion doctor`, comandos/versionamento, QA determinístico/safe zones, stills/contact sheet, FFprobe e hashes. Reabrir o projeto, editar e fazer novo render atualizando o histórico e a referência ao output.

## Validação e issues

- Rodar o smoke de 60 frames exigindo invocação real da CLI, movimento em frames 0/30/59 e MP4 recém-criado.
- Renderizar e inspecionar visualmente os dois vídeos obrigatórios; metadata/FFprobe isolados não contam como aprovação visual.
- Demonstrar edição/reabertura e segundo render com origem no mesmo projeto; conferir hashes, duração, CFR e resolução.
- PP-100/101/103/105/106/108/110/112 cobrem o escopo MOTION. PP-102/104/107/109/111 são issues concluídas do projeto DevHub e não mudam como efeito colateral.

## Decisões de implementação

- Nomes exatos das novas funções Tauri e dos campos de metadados, seguindo convenções existentes.
- Como representar transições e componentes no formato de projeto atual, escolhendo APIs MOTION públicas onde se aplicarem.
- Formato de manifesto e layout dos arquivos de evidência, preservando interoperabilidade com o exportador MOTION e `PathManager`.
- Como expor Node/Python ausentes no Setup; o runtime MOTION e Chromium são locais/gerenciados, enquanto runtimes de sistema são detectados explicitamente e nunca presumidos.

### Decisões tomadas para fechar ambiguidades

- **Prioridade do motor:** a diretriz atual da Missão 10.3 substitui, para projetos Motion, a exigência anterior do `AGENTS.md` de render nativo/preview Canvas. Projetos já salvos continuam abrindo como `MotionComposition` estruturada e passam pelo adaptador MOTION; não haverá fallback silencioso para o renderer anterior.
- **Fonte editável:** briefing, storyboard e `MotionComposition` JSON são a fonte canônica. O HTML determinístico que o Core renderiza é derivado e regenerável; a UI existente segue permitindo edição estruturada antes e depois de reabrir o projeto. O preview será incorporado ao Creative Studio por iframe/local preview sem APIs Tauri, apontando para a mesma composição-fonte.
- **Agente:** `AgentManager` recebe a Skill e o briefing e retorna somente JSON estruturado. O Rust valida schema, valores, assets e caminhos antes de salvar. O agente não escreve arquivos nem fornece JavaScript arbitrário ao renderer.
- **Plataformas:** manter instalação/execução multiplataforma conforme `PathManager` e `ProcessManager` (Windows, Linux e macOS). Esta homologação de desenvolvimento roda no ambiente Linux disponível; não afirmar render validado em Windows/macOS sem execução real nesses sistemas.
- **Gates:** erros de render Core, controlador incompatível, frames ausentes, falha de asset essencial, falha de FFmpeg, dimensões/FPS/duração incorretos ou determinismo reprovado bloqueiam a entrega homologada. `WARN` heurístico de precheck/safe-zones fica visível para revisão humana; não é promovido a aprovação automática. Nenhum vídeo recebe status aprovado sem inspeção visual humana registrada.
