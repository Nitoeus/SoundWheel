<#
.SYNOPSIS
    Builds the release executable into dist/.

.DESCRIPTION
    dist/SoundWheel.exe
        Single file, needs the .NET 8 Desktop Runtime.
    dist/self-contained/SoundWheel.exe
        Single file with the runtime included (larger). Built with -SelfContained.

    Run from the repository root:
        powershell -ExecutionPolicy Bypass -File tools/publish.ps1
        powershell -ExecutionPolicy Bypass -File tools/publish.ps1 -SelfContained
#>
param(
    [switch]$SelfContained
)

$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..')
$project = Join-Path $root 'src/SoundWheel/SoundWheel.csproj'
$dist = Join-Path $root 'dist'

function Publish-SoundWheel([string]$output, [bool]$withRuntime) {
    $publishArgs = @(
        'publish', $project,
        '-c', 'Release',
        '-r', 'win-x64',
        "--self-contained=$($withRuntime.ToString().ToLower())",
        '-p:PublishSingleFile=true',
        '-p:PublishReadyToRun=true',
        '-p:DebugType=none',
        '-o', $output
    )
    if ($withRuntime) {
        $publishArgs += '-p:IncludeNativeLibrariesForSelfExtract=true'
        $publishArgs += '-p:EnableCompressionInSingleFile=true'
    }
    & dotnet @publishArgs
    if ($LASTEXITCODE -ne 0) { throw "dotnet publish failed ($LASTEXITCODE)" }
}

Publish-SoundWheel $dist $false
if ($SelfContained) {
    Publish-SoundWheel (Join-Path $dist 'self-contained') $true
}

Get-ChildItem $dist -Recurse -Filter *.exe | ForEach-Object {
    '{0}  ({1:N1} MB)' -f $_.FullName, ($_.Length / 1MB)
}
