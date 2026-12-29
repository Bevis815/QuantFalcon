# SPDX-License-Identifier: GPL-3.0-only
# Builds dist\QuantFalcon-setup.exe: a self-contained Windows installer.
#
# The installer ships the QuantFalcon app together with the local QuantFalcon
# data directory (configuration, saved login files, code tables, history, ...),
# placed at <install dir>\data. The native core resolves its data home from that
# folder, so a fresh machine gets live login and local history without setup.
param(
    [string]$DataSource = $env:QUANTFALCON_DATA_SOURCE,
    [string]$OutDir = ".nsh\installer-build",
    [string]$DistDir = "dist",
    [string]$Iscc = ""
)

$ErrorActionPreference = "Stop"
if ([string]::IsNullOrWhiteSpace($DataSource)) { $DataSource = "D:\wh6通用版" }
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Find-Iscc([string]$Hint) {
    $candidates = @()
    if (-not [string]::IsNullOrWhiteSpace($Hint)) { $candidates += $Hint }
    if (-not [string]::IsNullOrWhiteSpace($env:ISCC)) { $candidates += $env:ISCC }
    $cmd = Get-Command iscc -ErrorAction SilentlyContinue
    if ($cmd) { $candidates += $cmd.Source }
    $candidates += @(
        "D:\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    )
    foreach ($item in $candidates) {
        if (-not [string]::IsNullOrWhiteSpace($item) -and (Test-Path -LiteralPath $item)) {
            return (Resolve-Path -LiteralPath $item).Path
        }
    }
    throw "ISCC.exe not found. Install Inno Setup 6 or pass -Iscc <path>."
}

if (-not (Test-Path -LiteralPath $DataSource)) {
    throw "QuantFalcon data directory not found: $DataSource (set -DataSource or QUANTFALCON_DATA_SOURCE)."
}
$dataSource = (Resolve-Path -LiteralPath $DataSource).Path
$isccPath = Find-Iscc $Iscc

Write-Host "[1/4] nsh package -> $OutDir"
$outAbs = Join-Path $root $OutDir
if (-not (Test-Path -LiteralPath $outAbs)) { New-Item -ItemType Directory -Path $outAbs | Out-Null }
& nsh package --target windows -o $OutDir
if ($LASTEXITCODE -ne 0) { throw "nsh package failed ($LASTEXITCODE)" }

$appDir = Join-Path $outAbs "QuantFalcon"
$issPath = Join-Path $outAbs "QuantFalcon.iss"
if (-not (Test-Path -LiteralPath (Join-Path $appDir "QuantFalcon.exe"))) {
    throw "Packaged app not found: $appDir\QuantFalcon.exe"
}
if (-not (Test-Path -LiteralPath $issPath)) {
    throw "Installer script not generated: $issPath"
}

Write-Host "[2/4] Stage data from $dataSource -> $(Join-Path $appDir 'data')"
$dataDir = Join-Path $appDir "data"
if (Test-Path -LiteralPath $dataDir) { Remove-Item -Recurse -Force -LiteralPath $dataDir }
New-Item -ItemType Directory -Path $dataDir | Out-Null

$rootFiles = @(
    "wenhua.ini", "NewsServer.ini", "Option.ini", "TASServer.ini", "DeltaMethod.ini",
    "config.ini", "PassWord.ini", "LoginType.ini", "newsclass.ini", "newslink.json",
    "ADNewsClass.json", "GlobalCom.dll", "mytrader_whsp.exe"
)
foreach ($name in $rootFiles) {
    $src = Join-Path $dataSource $name
    if (-not (Test-Path -LiteralPath $src)) { throw "Missing required data file: $src" }
    Copy-Item -LiteralPath $src -Destination (Join-Path $dataDir $name)
}
Get-ChildItem -LiteralPath $dataSource -Filter "*.dat" -File | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination $dataDir
}

$syncSource = Join-Path $dataSource "syncfile"
if (Test-Path -LiteralPath $syncSource) {
    $syncDir = Join-Path $dataDir "syncfile"
    New-Item -ItemType Directory -Path $syncDir | Out-Null
    Get-ChildItem -LiteralPath $syncSource -Filter "*Weight.dat" -File | ForEach-Object {
        Copy-Item -LiteralPath $_.FullName -Destination $syncDir
    }
}

foreach ($dir in @("page", "sys", "WHData", "Data")) {
    $src = Join-Path $dataSource $dir
    if (-not (Test-Path -LiteralPath $src)) { throw "Missing required data directory: $src" }
    Copy-Item -LiteralPath $src -Destination (Join-Path $dataDir $dir) -Recurse
}

Write-Host "[3/4] Compile installer with $isccPath"
& $isccPath /Q $issPath
if ($LASTEXITCODE -ne 0) { throw "ISCC failed ($LASTEXITCODE)" }

$setup = Join-Path $outAbs "Output\QuantFalcon-setup.exe"
if (-not (Test-Path -LiteralPath $setup)) {
    $found = Get-ChildItem -LiteralPath $outAbs -Recurse -Filter "QuantFalcon-setup.exe" -File | Select-Object -First 1
    if (-not $found) { throw "Installer exe not produced under $outAbs" }
    $setup = $found.FullName
}

Write-Host "[4/4] Publish -> $DistDir"
$distAbs = Join-Path $root $DistDir
if (-not (Test-Path -LiteralPath $distAbs)) { New-Item -ItemType Directory -Path $distAbs | Out-Null }
$target = Join-Path $distAbs "QuantFalcon-setup.exe"
Copy-Item -LiteralPath $setup -Destination $target -Force
$hash = (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash
$size = (Get-Item -LiteralPath $target).Length
Write-Host ("Done: {0} ({1:N1} MB, SHA256 {2})" -f $target, ($size / 1MB), $hash)
