$ErrorActionPreference = 'Stop'

$Root = Split-Path -Parent $PSScriptRoot
$AppDir = Join-Path $Root 'app'
$DistDir = Join-Path $Root 'dist'
$IssPath = Join-Path $PSScriptRoot 'disklens.iss'
$Version = '1.0.0'

Write-Host '=== DiskLens Release & Installer Builder ===' -ForegroundColor Cyan

Push-Location $AppDir
try {
    Write-Host '[1/4] Compilando release + gerando icone multi-resolucao...' -ForegroundColor Yellow
    cargo build --release
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release falhou com codigo $LASTEXITCODE"
    }
}
finally {
    Pop-Location
}

$ExePath = Join-Path $AppDir 'target\release\disklens.exe'
$IcoPath = Join-Path $AppDir 'assets\disklens.ico'
if (-not (Test-Path $ExePath)) {
    throw "Executavel nao encontrado em: $ExePath"
}
if (-not (Test-Path $IcoPath)) {
    throw "Icone nao encontrado em: $IcoPath"
}

if (-not (Test-Path $DistDir)) {
    New-Item -ItemType Directory -Path $DistDir | Out-Null
}

Write-Host '[2/4] Gerando pacote portatil ZIP...' -ForegroundColor Yellow
$PortableZip = Join-Path $DistDir "DiskLens-Portable-$Version-win64.zip"
if (Test-Path $PortableZip) {
    Remove-Item $PortableZip -Force
}
$LicensePath = Join-Path $Root 'LICENSE'
$ZipItems = @($ExePath)
if (Test-Path $LicensePath) {
    $ZipItems += $LicensePath
}
Compress-Archive -Path $ZipItems -DestinationPath $PortableZip -CompressionLevel Optimal
Write-Host "OK: $PortableZip" -ForegroundColor Green

Write-Host '[3/4] Procurando Inno Setup 6 (ISCC.exe)...' -ForegroundColor Yellow
$IsccCandidates = @(
    (Get-Command iscc.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -ErrorAction SilentlyContinue),
    (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
    (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'),
    (Join-Path $env:LocalAppData 'Programs\Inno Setup 6\ISCC.exe')
) | Where-Object { $_ -and (Test-Path $_) }

$Iscc = $IsccCandidates | Select-Object -First 1
if (-not $Iscc) {
    Write-Host ''
    Write-Host 'Inno Setup 6 (ISCC.exe) nao encontrado nesta maquina.' -ForegroundColor Red
    Write-Host 'Para instalar rapidamente e gerar o Setup.exe, execute:' -ForegroundColor Yellow
    Write-Host '  winget install JRSoftware.InnoSetup' -ForegroundColor White
    Write-Host 'Depois rode novamente: .\installer\build_installer.ps1' -ForegroundColor Yellow
    exit 1
}

Write-Host "[4/4] Compilando instalador via $Iscc..." -ForegroundColor Yellow
& $Iscc $IssPath
if ($LASTEXITCODE -ne 0) {
    throw "ISCC.exe falhou com codigo $LASTEXITCODE"
}

$SetupPath = Join-Path $DistDir "DiskLens-Setup-$Version.exe"
Write-Host ''
Write-Host 'Build completo!' -ForegroundColor Green
Write-Host "  - Instalador: $SetupPath" -ForegroundColor Cyan
Write-Host "  - Portatil:   $PortableZip" -ForegroundColor Cyan
