# Builds SoundWheel and the files of a release in releases/: SoundWheel-<version>-Setup.exe,
# SoundWheel-<version>-Portable.zip and SHA256SUMS.txt.
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot
$output = Join-Path $root 'releases'
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$stage = Join-Path $target 'package'
$platform = 'x86_64-pc-windows-msvc'
$version = (Select-String "$root\Cargo.toml" -Pattern '^version = "(.+)"' |
    Select-Object -First 1).Matches[0].Groups[1].Value

$compiler = @(
    (Get-Command iscc -ErrorAction SilentlyContinue).Source
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $compiler) { throw 'Inno Setup 6 was not found: https://jrsoftware.org/isinfo.php' }

& "$root\native\build.ps1" -RunTests

# Error messages contain the paths of source files. This keeps the name of the user
# and the folders of this computer out of the program. The last match counts.
$remap = ("$env:USERPROFILE=~", "$root=SoundWheel", "$target=target" |
    ForEach-Object { "'--remap-path-prefix=$_'" }) -join ', '
# cargo reports progress on stderr, which must not count as an error.
$ErrorActionPreference = 'Continue'
cargo build --release --locked -p soundwheel --manifest-path "$root\Cargo.toml" `
    --config "$root\.cargo\config.toml" --config "target.$platform.rustflags=[$remap]"
if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
$ErrorActionPreference = 'Stop'

$program = Join-Path $target 'release\SoundWheel.exe'
$found = (Get-Item $program).VersionInfo.ProductVersion
if ($found -ne $version) { throw "SoundWheel.exe says $found, but Cargo.toml says $version." }

if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force "$stage\licenses", $output | Out-Null
Copy-Item $program, "$root\native\bin\x64\SoundWheelApo.dll" $stage
Copy-Item "$root\LICENSE" "$stage\LICENSE.txt"
Copy-Item "$root\native\third_party\rnnoise\COPYING" "$stage\licenses\RNNoise.txt"
& "$PSScriptRoot\collect-licenses.ps1" "$stage\licenses\Rust packages.txt"

$portable = Join-Path $output "SoundWheel-$version-Portable.zip"
$setup = Join-Path $output "SoundWheel-$version-Setup.exe"
Compress-Archive "$stage\*" $portable -Force
& $compiler /Qp "/DAppVersion=$version" "/DSourceDir=$stage" "/O$output" "$root\installer.iss"
if ($LASTEXITCODE -ne 0) { throw 'The installer could not be built.' }

Get-FileHash $setup, $portable -Algorithm SHA256 |
    ForEach-Object { '{0}  {1}' -f $_.Hash.ToLower(), (Split-Path -Leaf $_.Path) } |
    Set-Content "$output\SHA256SUMS.txt" -Encoding ascii
Get-Content "$output\SHA256SUMS.txt"
