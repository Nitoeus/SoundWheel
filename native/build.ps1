<#
.SYNOPSIS
    Builds the microphone APO (SoundWheelApo.dll) and its unit test with MSVC.

.DESCRIPTION
    Needs Visual Studio (2022 or newer) with "Desktop development with C++" and a
    Windows 10/11 SDK. Output: native/bin/x64/SoundWheelApo.dll and MixReaderTest.exe.

        powershell -ExecutionPolicy Bypass -File native/build.ps1 [-Configuration Debug] [-RunTests]
#>
param(
    [ValidateSet('Release', 'Debug')]
    [string]$Configuration = 'Release',
    [switch]$RunTests
)

$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$src = Join-Path $here 'SoundWheelApo'
$out = Join-Path $here 'bin\x64'
$obj = Join-Path $here "obj\x64\$Configuration"
New-Item -ItemType Directory -Force $out, $obj | Out-Null

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & "$vswhere" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'Visual Studio with C++ tools not found.' }
$vcvars = Join-Path $vs 'VC\Auxiliary\Build\vcvars64.bat'

$common = '/nologo /std:c++17 /W4 /WX /EHsc /permissive- /DUNICODE /D_UNICODE /DWIN32_LEAN_AND_MEAN /utf-8'
$opt = if ($Configuration -eq 'Release') { '/O2 /MT /DNDEBUG' } else { '/Od /MTd /Zi' }

# RNNoise (third-party C code, BSD-3): compiled on its own, without our warning rules.
$rnSrc = Join-Path $here 'third_party\rnnoise\src'
$rnInc = Join-Path $here 'third_party\rnnoise\include'
$rnObj = Join-Path $obj 'rnnoise'
New-Item -ItemType Directory -Force $rnObj | Out-Null
$rnFiles = 'denoise.c', 'rnn.c', 'rnn_data.c', 'celt_lpc.c', 'kiss_fft.c', 'pitch.c'
$rnSources = ($rnFiles | ForEach-Object { "`"$rnSrc\$_`"" }) -join ' '
$rnObjects = ($rnFiles | ForEach-Object { "`"$rnObj\$([IO.Path]::ChangeExtension($_, 'obj'))`"" }) -join ' '
$rnnoise = "cl /nologo /c /TC /W0 $opt /D_USE_MATH_DEFINES /I`"$rnInc`" $rnSources /Fo`"$rnObj\\`""

$res = "rc /nologo /fo `"$obj\SoundWheelApo.res`" `"$src\SoundWheelApo.rc`""
$dll = "cl $common $opt /LD `"$src\SoundWheelApo.cpp`" $rnObjects /Fo`"$obj\\`" /Fe`"$out\SoundWheelApo.dll`" /link /DEF:`"$src\SoundWheelApo.def`" `"$obj\SoundWheelApo.res`" ole32.lib advapi32.lib"
$test = "cl $common $opt `"$here\tests\MixReaderTest.cpp`" $rnObjects /I`"$src`" /Fo`"$obj\\`" /Fe`"$out\MixReaderTest.exe`""

# vcvars64.bat runs vswhere.exe by name; without it on PATH it prints an error to stderr,
# which $ErrorActionPreference = 'Stop' would turn into a failure in some PowerShell hosts.
$env:Path = "$(Split-Path $vswhere);$env:Path"
$ErrorActionPreference = 'Continue'
cmd /c "`"$vcvars`" >nul 2>&1 && $rnnoise && $res && $dll && $test" 2>&1 | ForEach-Object { "$_" }
$ErrorActionPreference = 'Stop'
if ($LASTEXITCODE -ne 0) { throw "Native build failed ($LASTEXITCODE)" }

Get-ChildItem $out -Filter *.dll | ForEach-Object { 'Built {0} ({1:N0} KB)' -f $_.FullName, ($_.Length / 1KB) }

if ($RunTests) {
    & (Join-Path $out 'MixReaderTest.exe')
    if ($LASTEXITCODE -ne 0) { throw "MixReaderTest failed ($LASTEXITCODE)" }
}
