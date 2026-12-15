$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$root = Split-Path $PSScriptRoot -Parent
$assets = Join-Path $root 'assets'
New-Item -ItemType Directory -Force -Path $assets | Out-Null

function New-RoundedRect([System.Drawing.RectangleF]$r, [float]$rad) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $rad * 2
    $p.AddArc($r.X, $r.Y, $d, $d, 180, 90)
    $p.AddArc($r.Right - $d, $r.Y, $d, $d, 270, 90)
    $p.AddArc($r.Right - $d, $r.Bottom - $d, $d, $d, 0, 90)
    $p.AddArc($r.X, $r.Bottom - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    return $p
}

function New-IconBitmap([int]$S) {
    $bmp = New-Object System.Drawing.Bitmap($S, $S, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAlias
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)

    $k = [float]($S / 256.0)
    $m = [float](8 * $k)
    $w = [float]($S - 2 * $m)
    $rect = New-Object System.Drawing.RectangleF($m, $m, $w, $w)
    $path = New-RoundedRect $rect ([float](54 * $k))

    $bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        $rect,
        [System.Drawing.Color]::FromArgb(255, 32, 38, 48),
        [System.Drawing.Color]::FromArgb(255, 14, 17, 21),
        [float]90.0)
    $g.FillPath($bg, $path)

    $border = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 48, 55, 69), [float](6 * $k))
    $border.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
    $g.DrawPath($border, $path)

    # Тонкая зелёная подсветка в верхней части
    $glowRect = New-Object System.Drawing.RectangleF(([float]($m + 14 * $k)), ([float]($m + 10 * $k)), ([float]($w - 28 * $k)), ([float](26 * $k)))
    $glow = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(26, 34, 197, 94))
    $g.FillEllipse($glow, $glowRect)

    # Надпись V2T
    $fontSize = [float](88 * $k)
    $font = New-Object System.Drawing.Font("Segoe UI", $fontSize, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $fmt = [System.Drawing.StringFormat]::GenericTypographic.Clone()
    $fmt.FormatFlags = $fmt.FormatFlags -bor [System.Drawing.StringFormatFlags]::NoWrap
    $white = [System.Drawing.Color]::FromArgb(255, 232, 234, 239)
    $green = [System.Drawing.Color]::FromArgb(255, 34, 197, 94)
    $chars = @(
        @{ C = 'V'; Col = $white },
        @{ C = '2'; Col = $green },
        @{ C = 'T'; Col = $white }
    )
    $spacing = [float](-3 * $k)
    $widths = @()
    $total = 0.0
    foreach ($ch in $chars) {
        $sz = $g.MeasureString($ch.C, $font, [System.Drawing.PointF]::Empty, $fmt)
        $ww = [float]$sz.Width
        $widths += $ww
        $total += $ww + $spacing
    }
    $total -= $spacing
    $x = [float](($S - $total) / 2.0)
    $y = [float](0.16 * $S)
    for ($i = 0; $i -lt $chars.Count; $i++) {
        $brush = New-Object System.Drawing.SolidBrush($chars[$i].Col)
        $g.DrawString($chars[$i].C, $font, $brush, (New-Object System.Drawing.PointF($x, $y)), $fmt)
        $x += $widths[$i] + $spacing
        $brush.Dispose()
    }

    # Звуковая волна под надписью
    $heights = @(14, 26, 42, 54, 34, 22, 14)
    $barW = [float](12 * $k)
    $gap = [float](8 * $k)
    $n = $heights.Count
    $totalW = $n * $barW + ($n - 1) * $gap
    $bx = [float](($S - $totalW) / 2.0)
    $centerY = [float](198 * $k)
    $barBrush = New-Object System.Drawing.SolidBrush($green)
    for ($i = 0; $i -lt $n; $i++) {
        $h = [float]($heights[$i] * $k)
        if ($h -lt 1.0) { $h = 1.0 }
        $by = [float]($centerY - $h / 2.0)
        $br = New-RoundedRect (New-Object System.Drawing.RectangleF($bx, $by, $barW, $h)) ([float]($barW / 2.0))
        $g.FillPath($barBrush, $br)
        $br.Dispose()
        $bx += $barW + $gap
    }

    $g.Dispose()
    $font.Dispose()
    $bg.Dispose()
    $border.Dispose()
    $glow.Dispose()
    $barBrush.Dispose()
    $path.Dispose()
    return $bmp
}

$sizes = @(256, 128, 64, 48, 32, 24, 16)
$pngData = @{}
$rgbaData = @{}
foreach ($s in $sizes) {
    $bmp = New-IconBitmap $s
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $pngData[$s] = $ms.ToArray()
    if ($s -eq 256) { $bmp.Save((Join-Path $assets 'v2t_256.png'), [System.Drawing.Imaging.ImageFormat]::Png) }
    if ($s -eq 128) {
        # Сырые RGBA-пиксели для окна egui
        $rect = New-Object System.Drawing.Rectangle(0, 0, $s, $s)
        $data = $bmp.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        $bytes = New-Object byte[] ($s * $s * 4)
        [System.Runtime.InteropServices.Marshal]::Copy($data.Scan0, $bytes, 0, $bytes.Length)
        $bmp.UnlockBits($data)
        $rgba = New-Object byte[] ($s * $s * 4)
        for ($i = 0; $i -lt $bytes.Length; $i += 4) {
            $rgba[$i] = $bytes[$i + 2]
            $rgba[$i + 1] = $bytes[$i + 1]
            $rgba[$i + 2] = $bytes[$i]
            $rgba[$i + 3] = $bytes[$i + 3]
        }
        [System.IO.File]::WriteAllBytes((Join-Path $assets 'icon_128.rgba'), $rgba)
    }
    $bmp.Dispose()
    $ms.Dispose()
}

# Сборка ICO: крупные размеры PNG, маленькие (<=48) — BMP DIB для совместимости
$entries = @()
foreach ($s in $sizes) {
    if ($s -ge 64) {
        $blob = $pngData[$s]
        $entries += ,@{ Size = $s; Blob = $blob }
    } else {
        $bmp = New-IconBitmap $s
        $rect = New-Object System.Drawing.Rectangle(0, 0, $s, $s)
        $lock = $bmp.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        $pix = New-Object byte[] ($s * $s * 4)
        [System.Runtime.InteropServices.Marshal]::Copy($lock.Scan0, $pix, 0, $pix.Length)
        $bmp.UnlockBits($lock)
        $bmp.Dispose()
        $ms = New-Object System.IO.MemoryStream
        $bw = New-Object System.IO.BinaryWriter($ms)
        # BITMAPINFOHEADER
        $bw.Write([uint32]40)
        $bw.Write([int32]$s)
        $bw.Write([int32]($s * 2))
        $bw.Write([uint16]1)
        $bw.Write([uint16]32)
        $bw.Write([uint32]0)
        $bw.Write([uint32]0)
        $bw.Write([int32]0); $bw.Write([int32]0)
        $bw.Write([uint32]0); $bw.Write([uint32]0)
        # XOR pixels bottom-up BGRA (в памяти уже BGRA)
        for ($y = $s - 1; $y -ge 0; $y--) {
            $off = $y * $s * 4
            $bw.Write($pix, $off, $s * 4)
        }
        # AND mask (всё непрозрачное)
        $maskRow = [int]([Math]::Floor(($s + 31) / 32) * 4)
        $zeros = New-Object byte[] ($maskRow * $s)
        $bw.Write($zeros, 0, $zeros.Length)
        $bw.Flush()
        $entries += ,@{ Size = $s; Blob = $ms.ToArray() }
        $bw.Dispose(); $ms.Dispose()
    }
}

$icoMs = New-Object System.IO.MemoryStream
$icoBw = New-Object System.IO.BinaryWriter($icoMs)
$icoBw.Write([uint16]0)
$icoBw.Write([uint16]1)
$icoBw.Write([uint16]$entries.Count)
$offset = 6 + 16 * $entries.Count
foreach ($e in $entries) {
    $szByte = if ($e.Size -ge 256) { 0 } else { $e.Size }
    $icoBw.Write([byte]$szByte)
    $icoBw.Write([byte]$szByte)
    $icoBw.Write([byte]0)
    $icoBw.Write([byte]0)
    $icoBw.Write([uint16]1)
    $icoBw.Write([uint16]32)
    $icoBw.Write([uint32]$e.Blob.Length)
    $icoBw.Write([uint32]$offset)
    $offset += $e.Blob.Length
}
foreach ($e in $entries) { $icoBw.Write($e.Blob) }
$icoBw.Flush()
[System.IO.File]::WriteAllBytes((Join-Path $assets 'v2t.ico'), $icoMs.ToArray())
$icoBw.Dispose(); $icoMs.Dispose()

# RC-файл для встраивания иконки в exe
$rc = "IDI_ICON1 ICON `"v2t.ico`"`r`n"
[System.IO.File]::WriteAllText((Join-Path $assets 'app.rc'), $rc, (New-Object System.Text.UTF8Encoding($false)))

Write-Host ("Иконка создана: {0} ({1} байт)" -f (Join-Path $assets 'v2t.ico'), (Get-Item (Join-Path $assets 'v2t.ico')).Length) -ForegroundColor Green
