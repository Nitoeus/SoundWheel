<#
.SYNOPSIS
    Renders the vector logo (src/SoundWheel/Assets/Logo.xaml) into Assets/SoundWheel.ico.

.DESCRIPTION
    Sizes 16-64 are stored as 32-bit bitmaps (read by every Windows API, including the
    tray), 128 and 256 as PNG. Optionally also writes a PNG preview of every size.

        powershell -ExecutionPolicy Bypass -File tools/make-icon.ps1 [-PreviewDir <folder>]
#>
param(
    [string]$PreviewDir
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationCore, PresentationFramework, WindowsBase

$root = Resolve-Path (Join-Path $PSScriptRoot '..')
$assets = Join-Path $root 'src/SoundWheel/Assets'
$dictionary = [Windows.Markup.XamlReader]::Parse([IO.File]::ReadAllText((Join-Path $assets 'Logo.xaml')))
$drawing = $dictionary['LogoImage'].Drawing
$small = $dictionary['LogoImageSmall'].Drawing   # 16-24 px: fewer details

function Render-Logo([int]$size) {
    $visual = New-Object Windows.Media.DrawingVisual
    $dc = $visual.RenderOpen()
    $dc.PushTransform((New-Object Windows.Media.ScaleTransform ($size / 256.0), ($size / 256.0)))
    $dc.DrawDrawing($(if ($size -le 24) { $small } else { $drawing }))
    $dc.Pop()
    $dc.Close()
    $bitmap = New-Object Windows.Media.Imaging.RenderTargetBitmap $size, $size, 96, 96, ([Windows.Media.PixelFormats]::Pbgra32)
    $bitmap.Render($visual)
    $bitmap.Freeze()
    return $bitmap
}

function Get-Png($bitmap) {
    $encoder = New-Object Windows.Media.Imaging.PngBitmapEncoder
    $encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
    $stream = New-Object IO.MemoryStream
    $encoder.Save($stream)
    return $stream.ToArray()
}

# Classic icon bitmap: BITMAPINFOHEADER, BGRA rows bottom-up (straight alpha), empty AND mask.
function Get-Dib($bitmap, [int]$size) {
    $straight = New-Object Windows.Media.Imaging.FormatConvertedBitmap $bitmap, ([Windows.Media.PixelFormats]::Bgra32), $null, 0
    $stride = $size * 4
    $pixels = New-Object byte[] ($stride * $size)
    $straight.CopyPixels($pixels, $stride, 0)
    $maskStride = [int]([Math]::Ceiling($size / 32.0) * 4)
    $stream = New-Object IO.MemoryStream
    $w = New-Object IO.BinaryWriter $stream
    $w.Write([int]40); $w.Write([int]$size); $w.Write([int]($size * 2))
    $w.Write([int16]1); $w.Write([int16]32); $w.Write([int]0)
    $w.Write([int]($stride * $size + $maskStride * $size))
    $w.Write([int]0); $w.Write([int]0); $w.Write([int]0); $w.Write([int]0)
    for ($y = $size - 1; $y -ge 0; $y--) { $w.Write($pixels, $y * $stride, $stride) }
    $w.Write((New-Object byte[] ($maskStride * $size)))
    $w.Flush()
    return $stream.ToArray()
}

$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$images = @()
foreach ($size in $sizes) {
    $bitmap = Render-Logo $size
    if ($size -le 64) { $data = Get-Dib $bitmap $size } else { $data = Get-Png $bitmap }
    $images += , @($size, $data)
    if ($PreviewDir) {
        New-Item -ItemType Directory -Force $PreviewDir | Out-Null
        [IO.File]::WriteAllBytes((Join-Path $PreviewDir "logo-$size.png"), (Get-Png $bitmap))
    }
}

$out = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter $out
$w.Write([int16]0); $w.Write([int16]1); $w.Write([int16]$images.Count)
$offset = 6 + 16 * $images.Count
foreach ($image in $images) {
    $size = $image[0]; $data = $image[1]
    $dim = if ($size -ge 256) { 0 } else { $size }
    $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([int16]1); $w.Write([int16]32); $w.Write([int]$data.Length); $w.Write([int]$offset)
    $offset += $data.Length
}
foreach ($image in $images) { $w.Write([byte[]]$image[1]) }
$w.Flush()
$target = Join-Path $assets 'SoundWheel.ico'
[IO.File]::WriteAllBytes($target, $out.ToArray())
'{0} ({1:N0} KB, {2} sizes)' -f $target, ($out.Length / 1KB), $images.Count
