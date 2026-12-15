$ErrorActionPreference = 'Stop'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch {}

$root = $PSScriptRoot
Set-Location $root
$bin = Join-Path $root 'bin'
$models = Join-Path $root 'models'
$logs = Join-Path $root 'logs'
$output = Join-Path $root 'output'
foreach ($d in @($bin, $models, $logs, $output)) {
    New-Item -ItemType Directory -Force -Path $d | Out-Null
}

$ffmpeg = Join-Path $bin 'ffmpeg.exe'
if (-not (Test-Path $ffmpeg)) {
    Write-Host "Скачивание ffmpeg (~100 МБ)..." -ForegroundColor Cyan
    $tools = Join-Path $root 'tools'
    New-Item -ItemType Directory -Force -Path $tools | Out-Null
    $zip = Join-Path $tools 'ffmpeg.zip'
    $unpack = Join-Path $tools 'ffmpeg-unpack'
    $urls = @(
        'https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip',
        'https://github.com/GyanD/codexffmpeg/releases/latest/download/ffmpeg-release-essentials.zip'
    )
    $ok = $false
    foreach ($url in $urls) {
        if (Test-Path $zip) { Remove-Item $zip -Force }
        & curl.exe -L --fail --retry 5 --retry-delay 2 -o $zip $url
        if ($LASTEXITCODE -eq 0 -and (Test-Path $zip)) { $ok = $true; break }
    }
    if (-not $ok) { throw "Не удалось скачать ffmpeg. Проверьте интернет/VPN." }
    if (Test-Path $unpack) { Remove-Item -Recurse -Force $unpack }
    New-Item -ItemType Directory -Force -Path $unpack | Out-Null
    & tar.exe -xf $zip -C $unpack
    if ($LASTEXITCODE -ne 0) { throw "Не удалось распаковать архив ffmpeg." }
    $ff = Get-ChildItem $unpack -Recurse -Filter ffmpeg.exe | Select-Object -First 1
    if (-not $ff) { throw "ffmpeg.exe не найден в архиве." }
    Copy-Item $ff.FullName $ffmpeg -Force
    $fp = Get-ChildItem $unpack -Recurse -Filter ffprobe.exe | Select-Object -First 1
    if ($fp) { Copy-Item $fp.FullName (Join-Path $bin 'ffprobe.exe') -Force }
    Remove-Item -Recurse -Force $unpack -ErrorAction SilentlyContinue
    Remove-Item -Force $zip -ErrorAction SilentlyContinue
    Write-Host "ffmpeg установлен: $ffmpeg" -ForegroundColor Green
} else {
    Write-Host "ffmpeg уже установлен." -ForegroundColor Green
}

if (-not (Test-Path (Join-Path $root 'v2t.exe'))) {
    Write-Host "v2t.exe ещё не собран — выполните build.bat" -ForegroundColor Yellow
}
