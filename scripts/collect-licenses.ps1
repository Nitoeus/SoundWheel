# Writes the licenses of all Rust packages in the programs into one file.
param([Parameter(Mandatory)][string]$Target)
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot
$platform = 'x86_64-pc-windows-msvc'

Push-Location $root
try {
    # What is only needed to build or test is not part of the programs.
    $used = cargo tree -p soundwheel -e normal --target $platform `
        --prefix none --locked -f '{p}' | ForEach-Object { ($_ -split ' ')[0, 1] -join ' ' }
    if ($LASTEXITCODE -ne 0) { throw 'cargo tree failed.' }
    $metadata = cargo metadata --format-version 1 --locked --filter-platform $platform | Out-String
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed.' }
}
finally {
    Pop-Location
}

# In some languages, such as Turkish, a small I is no other form of the capital one.
$isLicense = New-Object Text.RegularExpressions.Regex '^(licen[cs]e|copying|notice|copyright|unlicense)', 'IgnoreCase, CultureInvariant'
$used = [Collections.Generic.HashSet[string]][string[]]$used
# Too large for ConvertFrom-Json in Windows PowerShell.
Add-Type -AssemblyName System.Web.Extensions -ErrorAction SilentlyContinue
if ('System.Web.Script.Serialization.JavaScriptSerializer' -as [type]) {
    $reader = New-Object System.Web.Script.Serialization.JavaScriptSerializer
    $reader.MaxJsonLength = [int]::MaxValue
    $packages = $reader.DeserializeObject($metadata)['packages']
}
else {
    $packages = ($metadata | ConvertFrom-Json).packages
}

$lines = New-Object Collections.Generic.List[string]
$lines.Add('SoundWheel contains these packages. Texts that several of them share are printed once.')
$lines.Add('')
$texts = [ordered]@{}
foreach ($package in $packages | Sort-Object { $_.name }, { $_.version }) {
    $title = '{0} v{1}' -f $package.name, $package.version
    if (-not $package.source -or -not $used.Contains($title)) { continue }
    $lines.Add(('{0} - {1} - {2}' -f $title, $package.license, $package.repository))
    $files = Get-ChildItem (Split-Path $package.manifest_path) -File |
        Where-Object { $isLicense.IsMatch($_.Name) }
    foreach ($file in $files) {
        $text = ([IO.File]::ReadAllText($file.FullName) -replace "`r`n", "`n").Trim()
        if (-not $texts.Contains($text)) { $texts[$text] = New-Object Collections.Generic.List[string] }
        $texts[$text].Add($title)
    }
}
if ($lines.Count -lt 100) { throw 'Packages are missing from the list of licenses.' }
foreach ($text in $texts.Keys) {
    $lines.Add('')
    $lines.Add('=' * 80)
    $lines.Add(($texts[$text] | Select-Object -Unique) -join ', ')
    $lines.Add('-' * 80)
    $lines.Add($text)
}
$content = ($lines -join "`n") -replace "`n", "`r`n"
[IO.File]::WriteAllText($Target, $content + "`r`n", (New-Object Text.UTF8Encoding $false))
