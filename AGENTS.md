# Instruções para Agentes de IA e Desenvolvedores — ToolsOnDesk (ex-Arce Tools)

Este documento define regras obrigatórias de arquitetura, padrões de código, estilo visual e procedimentos para qualquer IA ou desenvolvedor que for manter ou expandir o **ToolsOnDesk** (Missões 01 a 07).

> [!NOTE]
> **Histórico de Identidade:** O aplicativo foi desenvolvido e estabilizado das Missões 01 a 06 com o nome **Arce Tools**. A partir da **Missão 07**, o produto evoluiu para o nome de trabalho **ToolsOnDesk**, com identificador `com.toolsondesk.desktop`, migração automática de dados e proteção de credenciais nativa via Windows DPAPI. Todas as diretrizes visuais e arquiteturais originais foram 100% mantidas.

---

## 1. Diretrizes Visuais Inegociáveis (Design System)

- **Fidelidade Visual Absoluta**: A referência visual oficial é o protótipo `Arce Tools (standalone).html` e o `mateusarce.dev Design System.html`. **NUNCA substitua os componentes por frameworks genéricos (Tailwind padrão, Bootstrap, MUI, shadcn sem estilização customizada)**.
- **Tipografia**: O aplicativo utiliza exclusivamente:
  - `Geist` para textos, rótulos, botões, modais e títulos.
  - `Geist Mono` para códigos, atalhos de teclado (ex: `Ctrl+K`), métricas de arquivos, dimensões e especificações técnicas.
  - Ambas as fontes devem sempre ser carregadas localmente a partir de `/public/fonts/`. Não use CDNs.
- **Paleta de Cores**:
  - Dark Theme: Fundo `#0B0F10`, Superfície `#141A1C`, Borda `#1F292B`, Acento Menta `#15F5BA`, Texto Primário `#F3F4F6`.
  - Light Theme: Fundo `#F8FAFC`, Superfície `#FFFFFF`, Borda `#E2E8F0`, Acento Menta `#076B39`, Texto Primário `#0F172A`.
  - Todas as cores devem ser consumidas via variáveis CSS definidas em `src/styles/tokens.css` (`var(--bg)`, `var(--mint)`, `var(--surface)`, `var(--line)`).
- **Janela e Barra de Título (Frameless)**:
  - `"decorations": false` no `tauri.conf.json`.
  - A barra superior do aplicativo utiliza `data-tauri-drag-region` e botões de controle de janela nativos customizados. Não adicione decorações do Windows que dupliquem a barra.
- **Atalhos e Microinterações**:
  - Preservar o menu lateral recolhível (expandido 230px, recolhido 64px com tooltip).
  - Preservar a paleta de comandos `Ctrl+K` e o drawer de tarefas ativas `Ctrl+J`.
  - Preservar transições rápidas (150ms-200ms) e estados visuais hover/active/focus-visible em mint.

---

## 2. Princípios de Arquitetura e Engenharia

### 2.1 Backend Rust (`src-tauri/`)
1. **Tratamento de Erros**:
   - Utilize a enum tipada `AppError` em `src-tauri/src/error.rs` que implementa `thiserror::Error` e `serde::Serialize`.
   - **NUNCA use `.unwrap()` ou `.expect()` em código de produção ou manipuladores de comandos IPC**. Propague erros com o operador `?`.
2. **Supervisão de Motores Externos (FFmpeg, ffprobe, yt-dlp)**:
   - Toda execução de binários externos deve passar por `ExternalToolManager::run_with_cancellation` ou `tokio::process::Command::new(binary_path).args(arg_vec)`.
   - **NUNCA execute comandos por interpolação ou concatenação de strings em shells (`cmd.exe /c` ou `powershell -Command` são expressamente proibidos)**.
   - Sempre utilize a flag de processo `CREATE_NO_WINDOW = 0x08000000` no Windows.
   - Encerre o processo filho (`child.kill()`) imediatamente quando o `CancellationToken` for acionado.
   - Limpe arquivos temporários ou corrompidos gerados por cancelamentos.
3. **Defesa contra SSRF (Server-Side Request Forgery)**:
   - Toda URL recebida para download ou inspeção deve ser validada preventivamente:
     - Bloquear esquemas não-HTTP/HTTPS.
     - Bloquear `localhost`, `127.0.0.1`, `::1`.
     - Bloquear redes privadas RFC 1918 (`10.*`, `172.16-31.*`, `192.168.*`) e RFC 3927 (`169.254.*`).
4. **Poster Studio — Regras Matemáticas e Geometria**:
   - Margens não-imprimíveis e sobreposição física (*overlap*): $SW = CW - OV$. A largura total montada é $C \cdot SW + OV$.
   - A silhueta humana de referência deve sempre ter altura calculada matematicamente proporcional a 1,80 m (1800 mm).
   - Efeitos de retícula e pontilhismo (halftone, Floyd-Steinberg) devem ser calculados com amostragem física no Rust com antialiasing.
5. **Persistência SQLite e Integridade**:
   - Utilize transações para operações em lote e modo WAL (`PRAGMA journal_mode=WAL`).
   - Mantenha o `TaskManager` como fila única centralizada para todas as operações do sistema.
   - Previna colisões de arquivos no disco gerando sufixos numéricos (`arquivo (1).ext`).
6. **Respeito a Direitos Autorais e DRM**:
   - É expressamente proibida qualquer implementação de bypass de DRM ou violação de criptografia de fluxos de mídia.
7. **Armazenamento Seguro de Credenciais e Sanitização**:
   - Criptografe credenciais via `CredentialStore` utilizando algoritmo com derivação de chave e entropia da máquina local (Windows DPAPI, macOS Keychain, Linux Secret Service).
   - **NUNCA emita chaves de API ou segredos em logs ou saídas IPC**. Aplique sanitização automática preventiva substituindo padrões sensíveis por máscaras protegidas.
   - *(Nota histórica: As integrações com provedores de IA como NVIDIA NIM foram descontinuadas na Missão 21).*
8. **Processamento de Áudio e Vídeo Nativo**:
   - Mantenha todo o processamento de áudio e vídeo 100% nativo em Rust e FFmpeg gerenciado (conversão de formatos, compressão, corte, extração de faixas e normalização de volume).
   - O player de áudio/vídeo opera de forma nativa e leve sem dependências desnecessárias.
   - *(Nota histórica: O Arce Motion Engine experimental e exportação para Remotion foram transferidos para o projeto independente Motion Studio na Missão 21).*
9. **Isolamento de Processos Externos**:
   - Toda execução de binários externos (FFmpeg, ffprobe, yt-dlp) deve passar exclusivamente por `ProcessManager` e `ExternalToolManager` com cancelamento limpo e flags seguras (`CREATE_NO_WINDOW = 0x08000000` no Windows; PGID no POSIX).
   - *(Nota histórica: Motores de agentes locais como OpenCode, Claude Code, Codex e Antigravity foram descontinuados na Missão 21).*

10. **Resolução Centralizada de Caminhos (`PathManager`) e Migração de Dados (Missão 07)**:
   - **NUNCA codifique caminhos absolutos ou strings de diretórios persistentes no código**. Todos os acessos a bancos, pastas de trabalho, projetos, assets, credenciais e binários DEVEM passar pelo `PathManager` (`src-tauri/src/utils/paths.rs`).
   - Todos os dados novos residem exclusivamente em `%LOCALAPPDATA%\ToolsOnDesk\`.
   - Dados legados em `%LOCALAPPDATA%\com.mateusarcedev.arce-tools\` e `%LOCALAPPDATA%\ArceTools\` NUNCA devem ser deletados automaticamente.
   - Qualquer migração deve ser transacional, idempotente e verificável via hash SHA-256 e manifesto de auditoria (`manifest.json`).
11. **Proteção de Credenciais com Windows DPAPI (Missão 07)**:
   - Credenciais de API são protegidas via Windows Data Protection API (`CryptProtectData`/`CryptUnprotectData` via `crypt32.dll`) com entropia suplementar (`TOOLSONDESK_DPAPI_ENTROPY_v1`).
   - Buffers de memória contendo segredos em texto puro devem ser sobrescritos (`zeroize_bytes`) imediatamente após o uso.

12. **Portabilidade Nativa e Camada `ProcessManager` (Missão 08)**:
   - Toda invocação e término de subprocessos DEVE passar por `ProcessManager` (`src-tauri/src/platform/processes.rs`).
   - No Windows: utilizar `CREATE_NO_WINDOW = 0x08000000` e término de árvore via `taskkill /F /T /PID`.
   - No Linux e macOS: utilizar grupos de processos POSIX (`cmd.process_group(0)`), sinal `SIGTERM` inicial para o grupo `-pgid`, polling gracioso de até 300 ms, `SIGKILL` timeout e ceifa com `child.wait().await` para eliminar zumbis.
   - **NUNCA execute `taskkill` no Linux ou macOS**.

13. **Resolução de Diretórios e Credenciais Multiplataforma (Missão 08)**:
   - No Linux: seguir a especificação XDG Base Directory (`$XDG_DATA_HOME`, `$XDG_CONFIG_HOME`, `$XDG_CACHE_HOME`).
   - No macOS: seguir convenções da Apple (`~/Library/Application Support/ToolsOnDesk/`, `~/Library/Caches/ToolsOnDesk/`).
   - Credenciais: Windows (DPAPI), macOS (Apple Keychain via `/usr/bin/security`), Linux (FreeDesktop Secret Service com fallback baseado em entropia de hardware).

### 2.2 Frontend React (`src/`)
1. **TypeScript Estrito**:
   - `strict: true` ativado no `tsconfig.json`.
   - Todas as chamadas Tauri devem ter interfaces de solicitação e resposta tipadas em `src/types/`.
2. **Gerenciamento de Memória e Desempenho**:
   - **NÃO armazene buffers binários ou vídeos/áudios grandes no estado React**. O backend deve processar diretamente os caminhos de arquivos (`filepath`).
   - Metadados de mídia (duração, dimensões, codecs) devem ser obtidos pelo backend via `probeMedia` (`ffprobe`).
3. **Sem Mocks Fictícios de Sucesso**:
   - A interface nunca deve simular operações fictícias ou fingir que um download ou conversão ocorreu sem o motor real ter processado.
4. **Fidelidade de Plataforma no Frontend**:
   - Utilizar `src/services/platform.ts` para formatação de atalhos (`⌘` no macOS, `Ctrl` no Windows/Linux).
   - Manter controles de janela nativos (*Traffic Lights*) à esquerda no macOS e à direita no Windows/Linux.

14. **Restauração do Foco Utilitário e Remoção Definitiva de IA (Missão 21)**:
   - O **ToolsOnDesk NÃO POSSUI inteligência artificial, agentes locais ou geração de vídeo por IA**.
   - Toda produção audiovisual orientada por agentes é exclusiva do projeto independente Motion Studio.
   - O foco absoluto do aplicativo são suas 9 telas utilitárias offline-first: Início, Downloads, Documentos, Áudio, Vídeo, Imagens, Pôsteres, Histórico e Configurações.
   - Preservar integridade transacional do SQLite sem `DROP TABLE` e manter compatibilidade com diretórios de usuário existentes.

---

## 3. Ambiente e Procedimentos de Build

- **Ambiente Primário**: Windows 11 x64 nativo com toolchain MSVC (`x86_64-pc-windows-msvc`).
- **Dev Tools no Windows**:
  - Node.js e pnpm instalados.
  - Rust stable MSVC instalado via `rustup`.
  - Microsoft C++ Build Tools (Visual Studio 2022).
  - Windows 11 SDK.
  - WebView2 Runtime.
- **Ambiente Linux**:
  - Ubuntu 22.04+ / Debian 12+.
  - Dependências: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`.
- **Ambiente macOS**:
  - macOS 12+ (Apple Silicon `aarch64` e Intel `x86_64`).
  - WKWebView embutido no sistema.
  - Runners GitHub Actions: `macos-latest` (arm64) e `macos-13` (x86_64).
- **Compilação e Assets Embutidos**:
  - O `Cargo.toml` possui `[features] default = ["custom-protocol"]` para garantir que `tauri-codegen` sempre incorpore os arquivos estáticos de `../dist` diretamente no executável binário final.
  - Para compilar no Windows host a partir do repositório compartilhado WSL2:
    ```powershell
    $env:CARGO_TARGET_DIR = "C:\Users\marce\AppData\Local\Temp\arce-target"
    $env:CARGO_INCREMENTAL = "0"
    cargo test
    cargo build --release
    ```
- **Testes Automatizados Obrigatórios**:
  - Frontend: `pnpm test` (38 testes Vitest em 9 suítes)
  - Backend: `cargo test --lib` (51 testes nativos)
