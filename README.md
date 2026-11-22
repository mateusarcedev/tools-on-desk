<div align="center">

<img src="./public/logo-toolsondesk.svg" alt="ToolsOnDesk" width="360" />

### Sua suíte desktop multiferramentas offline-first. Um só lugar.

**Converta, processe, crie e produza — direto do seu desktop.**

[![Versão](https://img.shields.io/badge/vers%C3%A3o-0.1.0-15F5BA?style=flat-square&labelColor=141A1C)](#status-do-projeto)
[![Tauri](https://img.shields.io/badge/Tauri-2-15F5BA?style=flat-square&labelColor=141A1C)](https://tauri.app/)
[![License: GPL-3.0-only](https://img.shields.io/badge/License-GPL--3.0--only-15F5BA?style=flat-square&labelColor=141A1C)](./LICENSE)
[![Rust](https://img.shields.io/badge/Rust-native-15F5BA?style=flat-square&labelColor=141A1C)](https://www.rust-lang.org/)
[![React](https://img.shields.io/badge/React-19-15F5BA?style=flat-square&labelColor=141A1C)](https://react.dev/)
[![Testes](https://img.shields.io/badge/testes-89%20aprovados-15F5BA?style=flat-square&labelColor=141A1C)](#desenvolvimento)
[![Windows](https://img.shields.io/badge/Windows-validado%20em%20sistema%20real-15F5BA?style=flat-square&labelColor=141A1C)](#plataformas)
[![Linux](https://img.shields.io/badge/Linux-compilado%20%26%20testado-15F5BA?style=flat-square&labelColor=141A1C)](#plataformas)
[![macOS](https://img.shields.io/badge/macOS-implementado%20(CI)-15F5BA?style=flat-square&labelColor=141A1C)](#plataformas)
[![Android](https://img.shields.io/badge/Android-contratos%20preparados-8C9B96?style=flat-square&labelColor=141A1C)](#roadmap)

**[Download](#download-versão-portátil-para-testes) · [Site Oficial (Landing Page)](https://tools.mateusarce.dev/) · [Visão Geral](#o-que-%C3%A9-o-toolsondesk) · [Recursos](#o-que-voc%C3%AA-pode-fazer) · [Plataformas](#plataformas) · [Desenvolvimento](#desenvolvimento) · [Roadmap](#roadmap)**

<p align="center">
  <br />
  <a href="https://github.com/mateusarcedev/tools-on-desk/releases/download/v0.1.0/toolsondesk.exe">
    <img src="https://img.shields.io/badge/⬇%20Baixar%20toolsondesk.exe-Portátil%20(14.6%20MB)-15F5BA?style=for-the-badge&logo=windows&logoColor=0B0F10&labelColor=141A1C" alt="Baixar toolsondesk.exe" />
  </a>
  &nbsp;&nbsp;
  <a href="https://github.com/mateusarcedev/tools-on-desk/releases/download/v0.1.0/toolsondesk-windows-x64-portable.zip">
    <img src="https://img.shields.io/badge/⬇%20Baixar%20Pacote%20ZIP-Portátil%20(6.6%20MB)-15F5BA?style=for-the-badge&logo=zip&logoColor=15F5BA&labelColor=141A1C" alt="Baixar pacote ZIP" />
  </a>
</p>

</div>

---

> [!NOTE]
> **Histórico do Projeto:** O aplicativo foi fundado, testado e estabilizado ao longo das Missões 01 a 06 sob o nome **Arce Tools**. A partir da **Missão 07**, o produto evoluiu para a marca de trabalho **ToolsOnDesk** (`com.toolsondesk.desktop`), com camada unificada de caminhos (`PathManager`), proteção nativa de credenciais via Windows DPAPI e rotina de migração transacional. Na **Missão 21**, o aplicativo teve todas as funcionalidades de inteligência artificial removidas para restaurar o foco exclusivo em utilitários locais de alto desempenho; a produção audiovisual orientada por agentes passou a ser desenvolvida no projeto independente **Motion Studio**.

---

## O que é o ToolsOnDesk?

O **ToolsOnDesk** é uma suíte desktop multiferramentas offline-first e de alta fidelidade visual que reúne ferramentas utilitárias essenciais do dia a dia em uma única interface coesa. Converta documentos, processe imagens, trabalhe com áudio e vídeo, crie pôsteres para impressão e baixe mídias autorizadas — sem depender de dezenas de sites lentos ou aplicativos dispersos.

Construído sobre a arquitetura moderna do **Tauri 2, Rust e React 19**, o projeto prioriza integração profunda com o sistema operacional, execução local de alto desempenho sempre que possível, tarefas assíncronas em segundo plano com controle de cancelamento e uma experiência simples até para quem não possui conhecimentos técnicos.

> **Estado atual:** versão `0.1.0` em homologação multiplataforma rumo à versão `1.0.0`. O instalador **Windows x64 (NSIS)** está validado em sistema real. Os pacotes **Linux (`.deb` e `.AppImage`)** foram compilados e testados com sucesso via WebKitGTK 4.1 e XDG Base Directory. Os pacotes **macOS (Apple Silicon arm64 e Intel x64, `.dmg`)** foram implementados com integração ao Apple Keychain e esteira automatizada no GitHub Actions.

---

## O que você pode fazer

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>↓ Downloads</h3>
      <p>Gerencie downloads de mídias autorizadas em 13+ plataformas via yt-dlp, extraia áudios em alta fidelidade (MP3/FLAC/WAV/OPUS), com defesa ativa contra SSRF e limpeza de arquivos temporários.</p>
    </td>
    <td width="50%" valign="top">
      <h3>▧ Documentos & PDF</h3>
      <p>Inspecione metadados, una múltiplos PDFs com renumeração de objetos, divida por intervalos ou blocos, reorganize páginas e comprima com algoritmo Deflate. Conversão DOCX/PDF integrada via LibreOffice.</p>
    </td>
  </tr>
  <tr>
    <td valign="top">
      <h3>♫ Áudio & Conversão</h3>
      <p>Converta contêineres e codecs de áudio/vídeo, recorte trechos temporais com precisão, normalize volumes pelo padrão EBU R128 e extraia frames em alta definição.</p>
    </td>
    <td valign="top">
      <h3>▶ Vídeo</h3>
      <p>Converta contêineres e codecs de vídeo, comprima arquivos com controle de taxa de bits e codec, recorte com precisão temporal e extraia faixas de áudio nativamente com FFmpeg.</p>
    </td>
  </tr>
  <tr>
    <td valign="top">
      <h3>◫ Imagens</h3>
      <p>Converta e redimensione imagens com amostragem Lanczos3 em lote, ajuste formatos e qualidade, ou junte coleções de imagens em um único arquivo PDF.</p>
    </td>
    <td valign="top">
      <h3>✦ Poster Studio</h3>
      <p>Prepare pôsteres em múltiplas folhas com geometria milimétrica, sobreposição (overlap), retícula halftone, pontilhismo e silhueta humana proporcional de 1,80 m.</p>
    </td>
  </tr>
</table>

---

## Plataformas

O objetivo do ToolsOnDesk é oferecer uma experiência **desktop nativa em Windows, Linux e macOS**, compartilhando a mesma identidade visual, projetos e banco de dados local — adaptando integrações específicas de cada sistema operacional.

| Sistema Operacional | Distribuição Pretendida | Estado Atual |
| :-- | :-- | :-- |
| **Windows 11 / x64** | Instalador `.exe` via NSIS (`currentUser`) | **Build interno gerado e testado; homologação concluída (Referência)** |
| **Linux / x64** | Pacotes `.AppImage`, `.deb` e `.rpm` | **Compilado e testado (WebKitGTK 4.1 + Secret Service fail-closed)** |
| **macOS / Apple Silicon e Intel** | Aplicativo `.app` e instalador `.dmg` | **Implementado para CI (`macos-latest` e `macos-15-intel`, Keychain `security -i`, Native Overlay)** |
| **Android** | Aplicativo móvel adaptado | **Contratos e serviços desacoplados para futuro porte** |

### O que significa “nativo” aqui?

- **Windows:** executável Rust compilado com toolchain MSVC + WebView2 Runtime do sistema e instalador NSIS.
- **Linux:** executável Rust integrado a WebKitGTK e pacotes nativos da distribuição (`.deb` / `.AppImage`).
- **macOS:** app bundle compilado contra o WebKit do macOS, com requisitos de assinatura digital Apple e notarização.
- **Android (futuro):** interface e capacidades reconstruídas com foco nos padrões ergonômicos e restrições de permissão de dispositivos móveis.

---

## Download (Versão Portátil para Testes)

Para que qualquer pessoa possa testar o **ToolsOnDesk** imediatamente sem precisar passar pelo instalador do Windows, a versão portátil auto-contida está disponível para download direto:

| Arquivo | Formato | Tamanho | Descrição | Link de Download |
|---|:---:|:---:|---|:---:|
| **`toolsondesk.exe`** | Executável Windows (x64) | **14,6 MB** | Executável único standalone. Não requer instalação, basta baixar e abrir. | [**⬇ Baixar .exe direto**](https://github.com/mateusarcedev/tools-on-desk/releases/download/v0.1.0/toolsondesk.exe) |
| **`toolsondesk-windows-x64-portable.zip`** | Pacote ZIP | **6,67 MB** | Arquivo compactado contendo o executável e o manual de testes rápidos. | [**⬇ Baixar Pacote .zip**](https://github.com/mateusarcedev/tools-on-desk/releases/download/v0.1.0/toolsondesk-windows-x64-portable.zip) |

#### Como Executar e Testar:
1. Baixe o executável **[`toolsondesk.exe`](https://github.com/mateusarcedev/tools-on-desk/releases/download/v0.1.0/toolsondesk.exe)**.
2. Dê um duplo clique no arquivo para abrir o aplicativo.
3. **Não requer privilégios de administrador (UAC)** e não faz alterações no Registro do sistema operacional.
4. Toda a interface visual, fontes Geist e motores nativos estão 100% incorporados no executável.
5. Seus dados, banco SQLite, tarefas e projetos são salvos com segurança em `%LOCALAPPDATA%\ToolsOnDesk\`.
6. Se você já usava o Arce Tools, seus dados serão migrados automaticamente na primeira abertura.

---

## Instalação e Testes Avançados

### Opções de Execução

- **Versão Portátil (Recomendada para Testes):** Disponível para download direto acima ou localmente na pasta `release-standalone/toolsondesk.exe`.
- **Instalador Completo NSIS (Para Validação do Instalador):** Disponível no repositório em `src-tauri/target/release/bundle/nsis/ToolsOnDesk_0.1.0_x64-setup.exe` (instalação por usuário dispensando UAC, com criação de atalhos no Menu Iniciar).

#### Primeiro Uso e Configuração:
- O **MigrationModal** confirma a migração transparente caso existam dados legados.
- O **Setup Center** guiará o diagnóstico e a instalação opcional de utilitários externos (`FFmpeg`, `ffprobe`, `yt-dlp`, `LibreOffice`).

### Linux e macOS (Missão 08)

O ToolsOnDesk é multiplataforma nativo:
- **Linux:** Pacotes `.deb` (Debian/Ubuntu) e `.AppImage` (Universal). Suporta servidores Wayland e X11, WebKitGTK 4.1 e XDG Base Directory.
- **macOS:** Pacotes `.app` e instaladores `.dmg` para Apple Silicon (arm64) e Intel (x86_64). Utiliza WKWebView nativo e cofre integrado ao Apple Keychain.
- **Automação CI/CD:** Esteiras de integração e compilação multiplataforma via GitHub Actions (`.github/workflows/desktop-ci.yml` e `desktop-build.yml`). Consulte [docs/PLATFORM-SUPPORT.md](./docs/PLATFORM-SUPPORT.md) para a matriz completa.

### Hospedagem da Landing Page (Vercel)

A landing page em `landing/` está pré-configurada com `vercel.json` para publicação instantânea na Vercel:

[![Deploy with Vercel](https://vercel.com/button)](https://vercel.com/new/clone?repository-url=https%3A%2F%2Fgithub.com%2Fmateusarcedev%2Ftools-on-desk&project-name=tools-on-desk-landing&root-directory=landing)

- **Configuração Automática:** O arquivo `vercel.json` na raiz direciona as rotas diretamente para a pasta estática `landing/`, dispensando builds pesados.
- **Deploy em 1 Clique:** Basta importar o repositório no dashboard da Vercel para obter uma URL global rápida (ex: `tools-on-desk.vercel.app`).

---

## Projetado para trabalhar localmente (Offline-First)

```mermaid
flowchart LR
  U["Interface React 19\n(Geist / Tokens CSS)"] --> T["Tauri 2 IPC\n(Comandos Tipados)"]
  T --> R["Core Nativo Rust\n(Tokio / TaskManager)"]
  R --> D[("SQLite WAL\n(toolsondesk.db)")]
  R --> P["PathManager\n(Dados do Usuário)"]
  R --> L["Ferramentas Locais\n(FFmpeg / yt-dlp / PDF / Imagens)"]
```

- **Interface:** React 19, TypeScript em modo estrito, Vite 8 e tipografia local `Geist` / `Geist Mono`.
- **Desktop Shell:** Tauri 2, barra de título frameless customizada com controles integrados e tema Dark/Light.
- **Core Nativo:** Rust (Tokio), fila de tarefas concorrente assíncrona com tokens de cancelamento.
- **Dados:** SQLite em modo WAL com transações atômicas e **SQLite Online Backup API** para snapshots.
- **Caminhos Centralizados:** Gestão unificada via `PathManager` respeitando convenções nativas de cada sistema operacional.

---

## Métricas Reais do Pacote Oficial (Windows 11 x64)

Medições realizadas em ambiente de homologação com os binários gerados pela toolchain MSVC:

| Indicador Técnico | Medição Real | Referência de Engenharia |
|---|:---:|:---:|
| **Instalador Oficial NSIS** | **5.061.863 bytes (4,83 MiB)** | `ToolsOnDesk_0.1.0_x64-setup.exe` |
| **Hash SHA-256 do Instalador** | `A0CE89249AA8BE4DCFC79E602B5513AA060F53BE991279B04B2044D4D90894CE` | Verificado via PowerShell |
| **Executável Principal** | **14.662.144 bytes (13,98 MiB)** | `toolsondesk.exe` |
| **Hash SHA-256 do Executável** | `CCE9A3CE1E80EEC8ABCF604BC8A6E573FE40D6EA91B8A44D2E1368FF465CEC68` | Verificado via PowerShell |
| **Tempo de Inicialização a Frio** | **1,69 s** | < 3,00 s |
| **Tempo de Inicialização a Quente** | **0,93 s** | < 1,50 s |
| **Memória RAM — Processo Rust** | **~28 MB** | < 40 MB |
| **Memória RAM — Total em Repouso** | **~141 MB** | < 180 MB |
| **Taxa de Quadros da Interface & Player** | **60 FPS estáveis** | 60 FPS |

---

## Desenvolvimento

**Pré-requisitos:** Node.js 20+, pnpm 10+, Rust stable com toolchain `x86_64-pc-windows-msvc`, Microsoft C++ Build Tools e WebView2 Runtime.

```bash
# 1. Instalar dependências do frontend
pnpm install

# 2. Executar testes automatizados do frontend (38 testes Vitest em 9 suítes)
pnpm test

# 3. Compilar frontend de forma estrita (TypeScript + Vite)
pnpm build

# 4. Executar testes automatizados do backend Rust (51 testes nativos)
cargo test --manifest-path src-tauri/Cargo.toml --lib

# 5. Compilar o executável de produção release
cargo build --release --manifest-path src-tauri/Cargo.toml

# 6. Gerar o instalador oficial Windows (NSIS)
cargo tauri build --bundles nsis
```

### Estrutura de Diretórios

```text
.
├── public/                 # Identidade visual, logos SVG e fontes Geist/Geist Mono
├── src/                    # Interface React 19, telas, componentes e serviços
│   ├── components/         # Shell, Poster Studio, Setup Center, Migração, Telas
│   ├── services/           # Camada de comunicação IPC tipada com o Tauri
│   ├── styles/             # Tokens CSS oficiais (cores, tipografia, elevações)
│   └── types/              # Interfaces estritas TypeScript
├── src-tauri/              # Backend nativo em Rust
│   ├── icons/              # Conjunto completo de ícones (ICO, ICNS, PNG)
│   └── src/
│       ├── commands/       # Handlers de comandos IPC (mídia, tarefas, migração, sistema)
│       ├── engines/        # Motores: Poster, Imagem, Áudio, Vídeo, Documentos, DependencyManager
│       ├── storage/        # Banco de dados SQLite, migrações e auditoria
│       └── utils/          # PathManager, Vault, Sanitizer e identificação
├── docs/                   # Documentação técnica e registros de engenharia
└── README.md
```

---

## Documentação Técnica do Projeto

| Documento | Descrição |
|---|---|
| [Arquitetura do Sistema](./docs/ARCHITECTURE.md) | Especificação de IPC, subsistemas Rust, ciclo de vida e remoção da IA |
| [Arquitetura Multiplataforma](./docs/CROSS-PLATFORM-ARCHITECTURE.md) | Camada `PlatformServices`, abstração de caminhos e processos |
| [Matriz de Suporte por Plataforma](./docs/PLATFORM-SUPPORT.md) | Status por OS, formatos de distribuição e compatibilidade |
| [Porte Nativo Linux](./docs/LINUX-PORT.md) | WebKitGTK 4.1, XDG Base Directory, Wayland/X11 e Secret Service |
| [Porte Nativo macOS](./docs/MACOS-PORT.md) | Apple Silicon/Intel, WKWebView, Apple Keychain e Traffic Lights |
| [Portabilidade do Cofre de Credenciais](./docs/CREDENTIAL-STORE-PORTABILITY.md) | DPAPI, Keychain, Secret Service e proteção de memória volátil |
| [Portabilidade da Supervisão de Processos](./docs/PROCESS-MANAGEMENT-PORTABILITY.md) | Process groups POSIX, flags headless e cancelamento limpo |
| [Esteira de CI/CD Multiplataforma](./docs/MULTIPLATFORM-CI.md) | Matriz GitHub Actions, compilação de pacotes e hashing |
| [Artefatos de Compilação](./docs/BUILD-ARTIFACTS.md) | Formatos de saída (.exe, .deb, .AppImage, .dmg) e checksums |
| [Roteiro Arquitetural para Android](./docs/ANDROID-ROADMAP.md) | Preparação de contratos, FFI e Scoped Storage para versão mobile |
| [Relatório de Testes (M08)](./docs/TEST-REPORT-M08.md) | Validação completa de 65 testes automatizados (100% aprovados) |
| [Decisões de Arquitetura (ADRs)](./docs/DECISIONS.md) | Registros formais de decisões técnicas de ADR 001 a ADR 030 |
| [Plano de Rebranding e Migração](./docs/REBRANDING-MIGRATION-PLAN.md) | Estratégia completa da transição Arce Tools $\to$ ToolsOnDesk |
| [Migração de Dados](./docs/DATA-MIGRATION.md) | Detalhes da máquina de estados e SQLite Online Backup |
| [Cofre de Credenciais e DPAPI](./docs/CREDENTIAL-MIGRATION.md) | Arquitetura criptográfica da Windows Data Protection API |
| [Estratégia de Upgrade Windows (NSIS)](./docs/WINDOWS-UPGRADE-STRATEGY.md) | Comportamento de coexistência, atalhos e desinstalação |
| [Relatório de Testes de Migração](./docs/MIGRATION-TEST-REPORT.md) | Matriz completa cobrindo os 21 cenários de teste |
| [Creative Studio](./docs/CREATIVE-STUDIO.md) | *(Histórico — descontinuado na Missão 21)* |
| [Biblioteca de Skills Criativas](./docs/CREATIVE-SKILLS.md) | *(Histórico — descontinuado na Missão 21)* |
| [Gerenciador de Dependências](./docs/DEPENDENCY-MANAGER.md) | Descoberta, integridade SHA-256 e Zip Slip protection |
| [Central de Erros e Diagnósticos](./docs/ERROR-DIAGNOSTICS.md) | Persistência SQLite, sanitização em 7 camadas e filtros |
| [Validação do Instalador Windows](./docs/INSTALLER-VALIDATION.md) | Medições do pacote gerado pelo empacotador NSIS |
| [Critérios de Prontidão (M07)](./docs/RELEASE-READINESS-M07.md) | Checklist de conformidade técnica e homologação |

---

## Roadmap

- [x] Fundação desktop com Tauri 2, React 19 e Rust MSVC.
- [x] Conversores reais de mídia, downloads (yt-dlp), Document Engine e Poster Studio avançado.
- [x] Central de Erros persistente, histórico relacional e Setup Center interativo.
- [x] Rebranding para ToolsOnDesk com `PathManager`, cofre Windows DPAPI e migração transacional.
- [x] Geração e validação do instalador oficial Windows NSIS (`currentUser`).
- [x] **Portabilidade e builds nativos para Linux**, com pacotes `.AppImage` e `.deb` validados.
- [x] **Portabilidade e builds nativos para macOS**, com binários Apple Silicon/Intel e `.dmg`.
- [x] Pipeline de CI/CD automatizado para builds multiplataforma no GitHub Actions (`desktop-ci.yml` e `desktop-build.yml`).
- [x] Preparação de contratos arquiteturais para futuro porte Android (`docs/ANDROID-ROADMAP.md`).
- [x] **Missão 21:** Remoção integral de IA/agentes/MOTION Core, restaurando foco utilitário e simplicidade arquitetural.
- [ ] Homologação formal em máquina Windows limpa com usuário convidado.
- [ ] Depósito de registro da marca ToolsOnDesk no INPI (Classes 09 e 42) e domínio web.
- [ ] Aquisição de certificado digital comercial EV/OV para assinatura Authenticode do Windows e Developer ID da Apple.
- [ ] Sistema de atualização silenciosa assinada (`@tauri-apps/plugin-updater`).
- [ ] Implementação do cliente mobile Android baseado nos contratos desacoplados da Missão 08.

---

## Status do Projeto e Governança

**`v0.1.0` · Homologação Interna · Desenvolvimento Ativo (Rumo à v1.0.0)**

Os resultados de testes automatizados e builds reportados representam validações técnicas de desenvolvimento. O aplicativo **não deve ser publicado externamente** até a conclusão do processo marcário junto ao INPI, compra do domínio corporativo e obtenção de certificado comercial de assinatura de código.

## Segurança, Serviços e Licenças

- **Operação 100% Offline-First:** Todo o processamento (áudio, vídeo, documentos, pôsteres, imagens e histórico) opera 100% localmente sem qualquer dependência de IA externa ou APIs de terceiros.
- **Proteção de Dados:** Credenciais e preferências são tratadas de forma segura e buffers sensíveis são higienizados com `zeroize_bytes`.
- **Proteção de Dados:** Credenciais são cifradas nativamente via Windows DPAPI e buffers de memória são higienizados com `zeroize_bytes`.
- **Softwares de Terceiros:** FFmpeg (LGPL/GPL), yt-dlp (The Unlicense), LibreOffice (MPL v2.0) e outros utilitários são invocados como subprocessos externos isolados em estrita conformidade com suas respectivas licenças.
- **Licença do Código:** O código autoral do ToolsOnDesk está licenciado sob **GNU GPL v3.0 (somente versão 3; SPDX: `GPL-3.0-only`)**. Consulte [LICENSE](./LICENSE). Redistribuições e modificações devem cumprir os requisitos dessa licença, inclusive os relativos à disponibilização do código-fonte quando aplicáveis.
- **Marcas e Terceiros:** A GPL não concede direitos de marca sobre o nome e logotipo ToolsOnDesk. Bibliotecas, fontes e ferramentas de terceiros mantêm suas próprias licenças e avisos de atribuição. Consulte [Checklist Jurídico](./docs/BRAND-LEGAL-CHECKLIST.md).

---

<div align="center">

**ToolsOnDesk**

*Menos aplicativos abertos. Mais ideias realizadas.*

**Create · Convert · Make**

</div>
