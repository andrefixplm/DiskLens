$ErrorActionPreference = 'Stop'

$Root = Split-Path -Parent $PSScriptRoot
$RepoSlug = 'andrefixplm/DiskLens'
$RemoteUrl = "https://github.com/$RepoSlug.git"
$PagesUrl = 'https://andrefixplm.github.io/DiskLens/'
$Version = '1.0.0'
$Tag = "v$Version"

Write-Host "=== DiskLens Publicacao & Release ($RepoSlug) ===" -ForegroundColor Cyan

Push-Location $Root
try {
    Write-Host '[1/6] Conferindo remote origin...' -ForegroundColor Yellow
    $currentOrigin = (git remote get-url origin 2>$null)
    if ($LASTEXITCODE -ne 0 -or -not $currentOrigin) {
        git remote add origin $RemoteUrl
    } elseif ($currentOrigin.Trim() -ne $RemoteUrl) {
        git remote set-url origin $RemoteUrl
    }

    Write-Host '[2/6] Compilando release, portatil ZIP e instalador...' -ForegroundColor Yellow
    & (Join-Path $PSScriptRoot 'build_installer.ps1')
    if ($LASTEXITCODE -ne 0) {
        throw "build_installer.ps1 falhou com codigo $LASTEXITCODE"
    }

    Write-Host '[3/6] Atualizando screenshot oficial em docs\assets\screenshot.png...' -ForegroundColor Yellow
    $ReleaseExe = Join-Path $Root 'app\target\release\disklens.exe'
    $ShotPath = Join-Path $Root 'docs\assets\screenshot.png'
    & $ReleaseExe --screenshot $ShotPath
    if ($LASTEXITCODE -ne 0) {
        Write-Host 'Aviso: captura automatica retornou codigo nao-zero; mantendo screenshot existente.' -ForegroundColor Yellow
    }

    Write-Host '[4/6] Preparando commit e enviando para o GitHub...' -ForegroundColor Yellow
    $Branch = (git rev-parse --abbrev-ref HEAD).Trim()
    if (-not $Branch) { $Branch = 'master' }

    git add -A
    $staged = git diff --cached --name-only
    if ($staged) {
        git commit -m "feat: Orbital Telemetry UI, bespoke icon, Windows installer & GitHub Pages v$Version"
        if ($LASTEXITCODE -ne 0) {
            throw "git commit falhou com codigo $LASTEXITCODE"
        }
    } else {
        Write-Host 'Nenhuma alteracao pendente para commit.' -ForegroundColor DarkGray
    }

    git push -u origin $Branch
    if ($LASTEXITCODE -ne 0) {
        throw "git push falhou com codigo $LASTEXITCODE"
    }

    Write-Host '[5/6] Verificando GitHub CLI (gh)...' -ForegroundColor Yellow
    $ghCmd = Get-Command gh -ErrorAction SilentlyContinue
    $ghReady = $false
    if ($ghCmd) {
        gh auth status 2>$null | Out-Null
        if ($LASTEXITCODE -eq 0) {
            $ghReady = $true
        }
    }

    if (-not $ghReady) {
        Write-Host ''
        Write-Host 'Push concluido! Como o GitHub CLI (gh) nao esta instalado/autenticado aqui,' -ForegroundColor Yellow
        Write-Host 'finalize estes 3 passos no navegador:' -ForegroundColor Yellow
        Write-Host "  1. Settings -> Danger Zone -> Change visibility -> Public: https://github.com/$RepoSlug/settings" -ForegroundColor White
        Write-Host "  2. Settings -> Pages -> Branch '$Branch' + pasta '/docs': https://github.com/$RepoSlug/settings/pages" -ForegroundColor White
        Write-Host "  3. Releases -> Draft a new release ($Tag) e anexe os arquivos de dist\: https://github.com/$RepoSlug/releases/new" -ForegroundColor White
        exit 0
    }

    Write-Host '[6/6] Tornando repositorio publico, ativando Pages (/docs) e publicando Release...' -ForegroundColor Yellow
    gh repo edit $RepoSlug --visibility public --accept-visibility-change-consequences
    gh repo edit $RepoSlug `
        --description 'Analisador de espaco em disco nativo para Windows em Rust + egui (Orbital Telemetry, Treemap 2D, clusters 4 KB)' `
        --homepage $PagesUrl `
        --add-topic rust `
        --add-topic egui `
        --add-topic windows `
        --add-topic disk-analyzer `
        --add-topic treemap `
        --add-topic storage

    # Habilita GitHub Pages na pasta /docs (ignora 409 caso ja esteja ativo)
    $prevEAP = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    gh api "repos/$RepoSlug/pages" -X POST -f "source[branch]=$Branch" -f "source[path]=/docs" 2>$null | Out-Null
    $ErrorActionPreference = $prevEAP

    $SetupExe = Join-Path $Root "dist\DiskLens-Setup-$Version.exe"
    $PortableZip = Join-Path $Root "dist\DiskLens-Portable-$Version-win64.zip"
    $ReleaseNotes = @"
## DiskLens $Tag — Orbital Telemetry

- **Interface Orbital Telemetry** escura nativa em Rust (`egui 0.32` / `eframe`) com medidores radiais de 270°, faixa de telemetria unificada e dock analítico de 5 abas.
- **Ícone exclusivo multi-resolução** embutido no executável e na janela do Windows.
- **Instalador Windows (`DiskLens-Setup-$Version.exe`)** com opção de menu de contexto *"Analisar com DiskLens"* no Explorer.
- **Versão Portátil (`DiskLens-Portable-$Version-win64.zip`)** pronta para executar sem instalação.
"@

    $ErrorActionPreference = 'Continue'
    gh release view $Tag --repo $RepoSlug 2>$null | Out-Null
    $releaseExists = ($LASTEXITCODE -eq 0)
    $ErrorActionPreference = $prevEAP

    if ($releaseExists) {
        gh release upload $Tag $SetupExe $PortableZip --repo $RepoSlug --clobber
    } else {
        gh release create $Tag $SetupExe $PortableZip --repo $RepoSlug --title "DiskLens $Tag" --notes $ReleaseNotes
    }

    Write-Host ''
    Write-Host 'Publicacao concluida!' -ForegroundColor Green
    Write-Host "  - Repositorio: https://github.com/$RepoSlug" -ForegroundColor Cyan
    Write-Host "  - GitHub Pages: $PagesUrl" -ForegroundColor Cyan
    Write-Host "  - Release:     https://github.com/$RepoSlug/releases/tag/$Tag" -ForegroundColor Cyan
}
finally {
    Pop-Location
}
