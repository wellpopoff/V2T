$ErrorActionPreference = 'Stop'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch {}

$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

function Ensure-File($path, $description) {
    if (-not (Test-Path $path)) { throw "Не найден $description : $path" }
}

# 0. Иконка (при отсутствии генерируем)
if (-not (Test-Path (Join-Path $root 'assets\v2t.ico')) -or -not (Test-Path (Join-Path $root 'assets\icon_128.rgba'))) {
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'make_icon.ps1')
    if ($LASTEXITCODE -ne 0) { throw "Не удалось сгенерировать иконку" }
}

# 1. Распространяемые библиотеки MSVC (app-local)
$redist = Join-Path $PSScriptRoot 'redist'
New-Item -ItemType Directory -Force -Path $redist | Out-Null
foreach ($dll in @('msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll')) {
    $dst = Join-Path $redist $dll
    if (-not (Test-Path $dst)) {
        $src = Join-Path $env:WINDIR "System32\$dll"
        if (-not (Test-Path $src)) { throw "Не найден $src" }
        Copy-Item $src $dst -Force
    }
}

# 2. Проверка состава установщика
$required = @(
    'v2t.exe',
    'cublas64_13.dll', 'cublasLt64_13.dll', 'cudart64_13.dll', 'DirectML.dll',
    'bin\ffmpeg.exe',
    'models\gigaam-v4\ctc-e2e\model.int8.onnx',
    'models\gigaam-v4\ctc-e2e\preprocessor.onnx',
    'models\gigaam-v4\ctc-e2e\tokens.txt',
    'models\gigaam-v4\LICENSE',
    'models\ggml-silero-v5.1.2.bin',
    'models\ggml-small-q5_1.bin',
    'config.json', 'README.md',
    'installer\redist\msvcp140.dll', 'installer\redist\msvcp140_1.dll',
    'installer\redist\vcruntime140.dll', 'installer\redist\vcruntime140_1.dll',
    'THIRD_PARTY_NOTICES.txt',
    'assets\v2t.ico', 'assets\icon_128.rgba'
)
foreach ($f in $required) { Ensure-File (Join-Path $root $f) $f }

# 3. NSIS
$makensis = Join-Path $root 'tools\nsis\nsis-3.10\makensis.exe'
if (-not (Test-Path $makensis)) {
    $zip = Join-Path $root 'tools\nsis-3.10.zip'
    if (-not (Test-Path $zip)) {
        New-Item -ItemType Directory -Force -Path (Join-Path $root 'tools') | Out-Null
        Write-Host "Скачивание NSIS 3.10..." -ForegroundColor Cyan
        & curl.exe -sL --fail --retry 3 -o $zip 'https://sourceforge.net/projects/nsis/files/NSIS%203/3.10/nsis-3.10.zip/download'
        if ($LASTEXITCODE -ne 0) { throw "Не удалось скачать NSIS" }
    }
    $nsisDir = Join-Path $root 'tools\nsis'
    New-Item -ItemType Directory -Force -Path $nsisDir | Out-Null
    & tar.exe -xf $zip -C $nsisDir
    if ($LASTEXITCODE -ne 0) { throw "Не удалось распаковать NSIS" }
    if (-not (Test-Path $makensis)) { throw "makensis.exe не найден после распаковки NSIS" }
}

# 4. Сборка установщика (версия берётся из installer\V2T.nsi)
$nsiText = Get-Content (Join-Path $PSScriptRoot 'V2T.nsi') -Raw -Encoding UTF8
if ($nsiText -match '!define APP_VERSION "([^"]+)"') { $version = $Matches[1] } else { throw 'Не найдена APP_VERSION в V2T.nsi' }
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force -Path $dist | Out-Null
$outFile = Join-Path $dist "V2T-Setup-$version.exe"
if (Test-Path $outFile) { Remove-Item $outFile -Force }

Write-Host "Сборка установщика V2T (NSIS)..." -ForegroundColor Cyan
& $makensis /V3 (Join-Path $PSScriptRoot 'V2T.nsi')
if ($LASTEXITCODE -ne 0) { throw "makensis завершился с ошибкой $LASTEXITCODE" }

if (-not (Test-Path $outFile)) { throw "Установщик не создан: $outFile" }
$item = Get-Item $outFile
$hash = (Get-FileHash $outFile -Algorithm SHA256).Hash
Write-Host ("Готово: {0} ({1:N1} МБ)" -f $outFile, ($item.Length / 1MB)) -ForegroundColor Green
Write-Host "SHA256: $hash"
