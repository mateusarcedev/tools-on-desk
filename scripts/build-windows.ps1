<#
.SYNOPSIS
    Script de build nativo Windows x64 MSVC para ToolsOnDesk (Missão 24.2).
.DESCRIPTION
    Verifica pré-requisitos locais, clona a revisão exata de um Git bundle em NTFS (evitando 9P/wsl.localhost),
    compila o bundle Vite, o executável standalone e o instalador NSIS per-user, e reúne os artefatos com SHA-256.
.PARAMETER BundlePath
    Caminho do arquivo .bundle do Git. Se omitido, procura em locais padrão ou usa o repositório atual.
.PARAMETER TargetDir
    Diretório temporário em NTFS para compilação. Padrão: $env:LOCALAPPDATA\Temp\toolsondesk-build.
.PARAMETER OutputDir
    Diretório final de entrega dos artefatos. Padrão: .\dist-windows.
#>

[CmdletBinding()]
param (
    [string]$BundlePath = "",
    [string]$TargetDir = "$env:LOCALAPPDATA\Temp\toolsondesk-build",
    [string]$OutputDir = ".\dist-windows",
    [switch]$SkipClone = $false
)

$ErrorActionPreference = "Stop"

function Write-Step {
    param([string]$Message)
    Write-Host "`n=== [ToolsOnDesk Build] $Message ===" -ForegroundColor Cyan
}

function Write-Success {
    param([string]$Message)
    Write-Host "[OK] $Message" -ForegroundColor Green
}

function Write-Fail {
    param([string]$Message)
    Write-Host "[ERRO] $Message" -ForegroundColor Red
    exit 1
}

Write-Step "1. Verificação do Ambiente e Pré-Requisitos Windows"

# 1.1 Node.js
try {
    $nodeVer = (node -v).Trim()
    Write-Success "Node.js detectado: $nodeVer"
} catch {
    Write-Fail "Node.js não encontrado no PATH. Instale o Node.js 18+ para continuar."
}

# 1.2 pnpm
try {
    $pnpmVer = (pnpm -v).Trim()
    Write-Success "pnpm detectado: v$pnpmVer"
} catch {
    Write-Fail "pnpm não encontrado. Execute 'npm install -g pnpm' ou utilize o Corepack."
}

# 1.3 Rustc e Cargo
try {
    $rustcVer = (rustc -V).Trim()
    $cargoVer = (cargo -V).Trim()
    Write-Success "Rust detectado: $rustcVer / $cargoVer"
} catch {
    Write-Fail "Rust/Cargo não encontrado. Instale o Rust via rustup (https://rustup.rs)."
}

# 1.4 Target x86_64-pc-windows-msvc
try {
    $targets = (rustup target list --installed)
    if ($targets -notcontains "x86_64-pc-windows-msvc") {
        Write-Host "Target x86_64-pc-windows-msvc ausente. Instalando via rustup..." -ForegroundColor Yellow
        rustup target add x86_64-pc-windows-msvc
    }
    Write-Success "Target x86_64-pc-windows-msvc verificado."
} catch {
    Write-Host "Aviso: Não foi possível checar rustup target. Prosseguindo..." -ForegroundColor Yellow
}

# 1.5 Visual Studio C++ Build Tools
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if (Test-Path $vswhere) {
    $vsPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ($vsPath) {
        Write-Success "Visual Studio MSVC Build Tools localizado em: $vsPath"
    } else {
        Write-Host "Aviso: vswhere não encontrou o componente VC.Tools.x86.x64 explicitamente. Se a compilação falhar, instale as C++ Build Tools no VS Installer." -ForegroundColor Yellow
    }
} else {
    Write-Host "Aviso: vswhere.exe não encontrado em $vswhere. Presumindo MSVC configurado no PATH." -ForegroundColor Yellow
}

# 1.6 WebView2 Runtime
$wv2Paths = @(
    "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application",
    "${env:ProgramFiles}\Microsoft\EdgeWebView\Application",
    "${env:LOCALAPPDATA}\Microsoft\EdgeUpdate"
)
$wv2Found = $false
foreach ($p in $wv2Paths) {
    if (Test-Path $p) {
        $wv2Found = $true
        Write-Success "WebView2 Runtime detectado em: $p"
        break
    }
}
if (-not $wv2Found) {
    Write-Host "Aviso: Diretório padrão do WebView2 não localizado. No Windows 11 o runtime é integrado ao sistema." -ForegroundColor Yellow
}

Write-Step "2. Preparação do Workspace em NTFS"

if (-not $SkipClone) {
    # Localizar Git Bundle se não informado
    if ([string]::IsNullOrWhiteSpace($BundlePath)) {
        $possibleBundles = @(
            "$PSScriptRoot\..\toolsondesk-mission24.bundle",
            "$PSScriptRoot\..\toolsondesk.bundle",
            ".\toolsondesk-mission24.bundle"
        )
        foreach ($b in $possibleBundles) {
            if (Test-Path $b) {
                $BundlePath = (Resolve-Path $b).Path
                break
            }
        }
    }

    if ($BundlePath -and (Test-Path $BundlePath)) {
        Write-Host "Usando Git bundle para cópia limpa e isolada: $BundlePath" -ForegroundColor Cyan
        if (Test-Path $TargetDir) {
            Write-Host "Limpando diretório temporário anterior: $TargetDir" -ForegroundColor Yellow
            Remove-Item -Recurse -Force $TargetDir
        }
        New-Item -ItemType Directory -Path $TargetDir -Force | Out-Null

        git clone $BundlePath $TargetDir
        Set-Location $TargetDir
    } else {
        Write-Host "Nenhum Git bundle informado. Utilizando diretório corrente: $PWD" -ForegroundColor Yellow
        $TargetDir = $PWD.Path
    }
} else {
    Write-Host "Opção -SkipClone ativada. Operando no diretório: $TargetDir" -ForegroundColor Yellow
    Set-Location $TargetDir
}

$commitSha = (git rev-parse HEAD).Trim()
$commitShort = (git rev-parse --short HEAD).Trim()
Write-Success "Commit base para o build: $commitSha ($commitShort)"

Write-Step "3. Instalação de Dependências e Build do Frontend"

Write-Host "Instalando pacotes npm com pnpm..." -ForegroundColor Cyan
pnpm install

Write-Host "Compilando assets estáticos do Vite (TypeScript + CSS)..." -ForegroundColor Cyan
pnpm build
if (-not (Test-Path "dist\index.html")) {
    Write-Fail "Falha na geração de dist/index.html!"
}
Write-Success "Bundle frontend gerado em dist/ com sucesso."

Write-Step "4. Compilação do Backend Tauri (x86_64-pc-windows-msvc)"

$env:CARGO_INCREMENTAL = "0"
$env:RUST_BACKTRACE = "1"

# Configurar diretório de target em NTFS dedicado para performance máxima
$cargoTarget = "$TargetDir\target-win"
$env:CARGO_TARGET_DIR = $cargoTarget

Write-Host "Executando 'pnpm tauri build --target x86_64-pc-windows-msvc'..." -ForegroundColor Cyan
pnpm tauri build --target x86_64-pc-windows-msvc

Write-Step "5. Coleta, Validação e Hashes dos Artefatos"

$outResolved = [System.IO.Path]::GetFullPath($OutputDir)
if (-not (Test-Path $outResolved)) {
    New-Item -ItemType Directory -Path $outResolved -Force | Out-Null
}

# Localizar o executável compilado
$exeSources = @(
    "$cargoTarget\x86_64-pc-windows-msvc\release\toolsondesk.exe",
    "$TargetDir\src-tauri\target\x86_64-pc-windows-msvc\release\toolsondesk.exe",
    "$TargetDir\src-tauri\target\release\toolsondesk.exe"
)
$exePath = $null
foreach ($src in $exeSources) {
    if (Test-Path $src) {
        $exePath = $src
        break
    }
}

if (-not $exePath) {
    Write-Fail "Executável 'toolsondesk.exe' não foi encontrado após o build!"
}

# Localizar o instalador NSIS
$nsisPattern = "*setup.exe"
$nsisSearchDirs = @(
    "$cargoTarget\x86_64-pc-windows-msvc\release\bundle\nsis",
    "$TargetDir\src-tauri\target\x86_64-pc-windows-msvc\release\bundle\nsis",
    "$TargetDir\src-tauri\target\release\bundle\nsis"
)
$nsisPath = $null
foreach ($dir in $nsisSearchDirs) {
    if (Test-Path $dir) {
        $found = Get-ChildItem -Path $dir -Filter $nsisPattern -File | Select-Object -First 1
        if ($found) {
            $nsisPath = $found.FullName
            break
        }
    }
}

# Copiar para OutputDir
$destExe = Join-Path $outResolved "toolsondesk.exe"
Copy-Item -Path $exePath -Destination $destExe -Force
$exeHash = (Get-FileHash -Path $destExe -Algorithm SHA256).Hash
$exeSize = (Get-Item $destExe).Length

$destNsis = $null
$nsisHash = "NÃO GERADO"
$nsisSize = 0
if ($nsisPath) {
    $nsisFilename = [System.IO.Path]::GetFileName($nsisPath)
    $destNsis = Join-Path $outResolved $nsisFilename
    Copy-Item -Path $nsisPath -Destination $destNsis -Force
    $nsisHash = (Get-FileHash -Path $destNsis -Algorithm SHA256).Hash
    $nsisSize = (Get-Item $destNsis).Length
}

# Gerar Manifesto de Homologação
$manifestPath = Join-Path $outResolved "MANIFEST.txt"
$buildDate = (Get-Date).ToString("yyyy-MM-dd HH:mm:ss UTCzz")

$manifestContent = @"
================================================================================
TOOLSONDESK — MANIFESTO DE HOMOLOGAÇÃO WINDOWS NATIVO (MISSÃO 24.2)
================================================================================
Data de Compilação: $buildDate
Commit Git:         $commitSha
Toolchain:          x86_64-pc-windows-msvc (Rust $rustcVer)
Frontend Runtime:   Node.js $nodeVer / pnpm v$pnpmVer
Sistema Operacional: Windows 11 (x64)

ARTEFATOS GERADOS:
--------------------------------------------------------------------------------
1. Executável Standalone de Homologação:
   Arquivo: toolsondesk.exe
   Tamanho: $exeSize bytes ($([Math]::Round($exeSize / 1MB, 2)) MB)
   SHA-256: $exeHash
   Notas:   Não requer instalação. Utiliza dados em %LOCALAPPDATA%\ToolsOnDesk\.

2. Instalador Oficial NSIS (CurrentUser):
   Arquivo: $(if ($destNsis) { [System.IO.Path]::GetFileName($destNsis) } else { "NÃO DISPONÍVEL" })
   Tamanho: $nsisSize bytes ($([Math]::Round($nsisSize / 1MB, 2)) MB)
   SHA-256: $nsisHash
   Modo:    currentUser (não exige privilégios de Administrador/UAC)

REQUISITOS DE SISTEMA:
--------------------------------------------------------------------------------
- Windows 10 (1809+) ou Windows 11 x64
- WebView2 Runtime (nativo no Windows 11)
- Armazenamento de dados do usuário: %LOCALAPPDATA%\ToolsOnDesk\
- Destino de exportações de pôsteres: %USERPROFILE%\Downloads\ToolsOnDesk\
================================================================================
"@

Set-Content -Path $manifestPath -Value $manifestContent -Encoding UTF8

Write-Step "Build Windows Concluído com Sucesso!"

Write-Host "Pasta de Saída: $outResolved" -ForegroundColor Green
Write-Host "1. Executável: $destExe" -ForegroundColor Green
Write-Host "   SHA-256:   $exeHash" -ForegroundColor Gray
if ($destNsis) {
    Write-Host "2. Instalador: $destNsis" -ForegroundColor Green
    Write-Host "   SHA-256:   $nsisHash" -ForegroundColor Gray
} else {
    Write-Host "2. Instalador: Não foi gerado pelo Tauri bundle." -ForegroundColor Yellow
}
Write-Host "3. Manifesto:  $manifestPath" -ForegroundColor Green
