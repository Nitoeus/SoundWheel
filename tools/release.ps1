<#
.SYNOPSIS
    Builds both Portable (.zip) and Setup (.exe) release artifacts into dist/releases/.

.DESCRIPTION
    1. Publishes self-contained single-file SoundWheel.exe (+ SoundWheelApo.dll) with the target version.
    2. Packages dist/releases/SoundWheel-Portable-<version>.zip.
    3. Compiles tools/SoundWheel.iss with Inno Setup 6 (ISCC.exe) to produce
       dist/releases/SoundWheel-Setup-<version>.exe.

    Usage:
        powershell -ExecutionPolicy Bypass -File tools/release.ps1
        powershell -ExecutionPolicy Bypass -File tools/release.ps1 -Version 1.0.1
#>
param(
    [string]$Version,
    [switch]$SkipSetup
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$project = Join-Path $root 'src\SoundWheel\SoundWheel.csproj'
$propsFile = Join-Path $root 'Directory.Build.props'

if ([string]::IsNullOrWhiteSpace($Version)) {
    [xml]$props = Get-Content $propsFile
    $Version = $props.Project.PropertyGroup.Version.Trim()
}
$Version = $Version.TrimStart('v', 'V')
if ([string]::IsNullOrWhiteSpace($Version)) {
    throw "Could not determine version."
}

Write-Host "==> Building SoundWheel v$Version release artifacts..." -ForegroundColor Cyan

$selfContainedDir = Join-Path $root 'dist\self-contained'
$releasesDir = Join-Path $root 'dist\releases'
New-Item -ItemType Directory -Force -Path $releasesDir | Out-Null

if (Test-Path $selfContainedDir) {
    Remove-Item -Path $selfContainedDir -Recurse -Force
}

$publishArgs = @(
    'publish', $project,
    '-c', 'Release',
    '-r', 'win-x64',
    '--self-contained=true',
    "-p:Version=$Version",
    '-p:PublishSingleFile=true',
    '-p:PublishReadyToRun=true',
    '-p:DebugType=none',
    '-p:IncludeNativeLibrariesForSelfExtract=true',
    '-p:EnableCompressionInSingleFile=true',
    '-o', $selfContainedDir
)

& dotnet @publishArgs
if ($LASTEXITCODE -ne 0) { throw "dotnet publish failed ($LASTEXITCODE)" }

# ---- 1. Portable ZIP ----
$portableZip = Join-Path $releasesDir "SoundWheel-Portable-$Version.zip"
if (Test-Path $portableZip) { Remove-Item $portableZip -Force }

$portableStaging = Join-Path $releasesDir "_portable_stage"
if (Test-Path $portableStaging) { Remove-Item $portableStaging -Recurse -Force }
New-Item -ItemType Directory -Force -Path $portableStaging | Out-Null

Copy-Item (Join-Path $selfContainedDir 'SoundWheel.exe') $portableStaging
$apoDll = Join-Path $selfContainedDir 'SoundWheelApo.dll'
if (Test-Path $apoDll) {
    Copy-Item $apoDll $portableStaging
}
$readme = Join-Path $root 'README.md'
if (Test-Path $readme) {
    Copy-Item $readme $portableStaging
}
$license = Join-Path $root 'LICENSE'
if (Test-Path $license) {
    Copy-Item $license (Join-Path $portableStaging 'LICENSE.txt')
}

Compress-Archive -Path (Join-Path $portableStaging '*') -DestinationPath $portableZip -CompressionLevel Optimal
Remove-Item $portableStaging -Recurse -Force
Write-Host "  [OK] Portable: $portableZip" -ForegroundColor Green

# ---- 2. Inno Setup Installer (.exe) ----
if (-not $SkipSetup) {
    $iscc = $null
    $cmd = Get-Command 'iscc' -ErrorAction SilentlyContinue
    if ($cmd) {
        $iscc = $cmd.Source
    } else {
        $candidates = @(
            'C:\Program Files (x86)\Inno Setup 6\ISCC.exe',
            'C:\Program Files\Inno Setup 6\ISCC.exe',
            (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
        )
        foreach ($c in $candidates) {
            if (Test-Path $c) { $iscc = $c; break }
        }
    }

    if (-not $iscc) {
        throw "Inno Setup 6 (ISCC.exe) not found. Install it with: winget install JRSoftware.InnoSetup"
    }

    $issScript = Join-Path $root 'tools\SoundWheel.iss'
    & $iscc "/DMyAppVersion=$Version" "/DSourceDir=$selfContainedDir" "/DOutputDir=$releasesDir" $issScript
    if ($LASTEXITCODE -ne 0) { throw "ISCC failed ($LASTEXITCODE)" }

    $setupExe = Join-Path $releasesDir "SoundWheel-Setup-$Version.exe"
    Write-Host "  [OK] Setup:    $setupExe" -ForegroundColor Green
}

Write-Host ""
Write-Host "Release artifacts ready:" -ForegroundColor Cyan
Get-ChildItem $releasesDir -File | ForEach-Object {
    '{0}  ({1:N1} MB)' -f $_.FullName, ($_.Length / 1MB)
}
