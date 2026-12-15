param([switch]$NoCopy)
$ErrorActionPreference = 'Stop'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch {}

$root = $PSScriptRoot
Set-Location $root
$tools = Join-Path $root 'tools'
$kit = Join-Path $tools 'cuda13\kit'
$cudaSrc = Join-Path $tools 'cuda13\nvidia'

function Find-First($base, $filter) {
    if (-not (Test-Path $base)) { return $null }
    return Get-ChildItem $base -Recurse -File -Filter $filter -ErrorAction SilentlyContinue | Select-Object -First 1
}

if (-not (Test-Path (Join-Path $kit 'bin\nvcc.exe'))) {
    Write-Host "Сборка CUDA toolkit из tools\cuda13..." -ForegroundColor Cyan
    if (-not (Test-Path $cudaSrc)) {
        throw "Не найден $cudaSrc. Установите CUDA-компоненты: pip install --target tools\cuda13 nvidia-cuda-nvcc nvidia-cuda-runtime nvidia-cuda-cccl nvidia-cublas"
    }
    $kitBin = Join-Path $kit 'bin'
    $kitInc = Join-Path $kit 'include'
    $kitLib = Join-Path $kit 'lib\x64'
    foreach ($d in @($kitBin, $kitInc, $kitLib, (Join-Path $kit 'nvvm'))) {
        New-Item -ItemType Directory -Force -Path $d | Out-Null
    }
    $nvcc = Find-First $cudaSrc 'nvcc.exe'
    if (-not $nvcc) { throw "nvcc.exe не найден в $cudaSrc" }
    Copy-Item (Join-Path $nvcc.DirectoryName '*') $kitBin -Recurse -Force
    $cicc = Find-First $cudaSrc 'cicc.exe'
    if ($cicc) {
        # .../nvvm/bin/cicc.exe -> копируем весь каталог nvvm (cicc, libdevice и т.д.)
        $nvvmDir = $cicc.Directory.Parent
        Copy-Item (Join-Path $nvvmDir.FullName '*') (Join-Path $kit 'nvvm') -Recurse -Force
    } else {
        throw "nvvm (cicc.exe) не найден в $cudaSrc"
    }
    # include: объединяем все каталоги include из пакетов
    $incs = Get-ChildItem $cudaSrc -Recurse -Directory -Filter 'include' -ErrorAction SilentlyContinue
    foreach ($inc in $incs) {
        Copy-Item (Join-Path $inc.FullName '*') $kitInc -Recurse -Force -ErrorAction SilentlyContinue
    }
    # lib/*.lib
    Get-ChildItem $cudaSrc -Recurse -File -Filter '*.lib' -ErrorAction SilentlyContinue | ForEach-Object {
        Copy-Item $_.FullName $kitLib -Force
    }
    # runtime DLL рядом с nvcc (для тестов CMake) и nvvm64 рядом с cicc
    Get-ChildItem $cudaSrc -Recurse -File -Filter 'cudart64_*.dll' -ErrorAction SilentlyContinue | ForEach-Object {
        Copy-Item $_.FullName $kitBin -Force
    }
    $nvvmDll = Find-First $cudaSrc 'nvvm64_*.dll'
    if ($nvvmDll) {
        Copy-Item $nvvmDll.FullName $kitBin -Force
        Copy-Item $nvvmDll.FullName (Join-Path $kit 'nvvm\bin') -Force
    }
    # cublas.lib / cublasLt.lib: если в pip-пакете нет .lib, генерируем из DLL через dumpbin+lib
    $vs = & 'C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe' -latest -products * -property installationPath 2>$null
    $vsDirs = @()
    if ($vs) { $vsDirs += $vs }
    $vsDirs += @('F:\BuildTools\VS2022', 'C:\Program Files\Microsoft Visual Studio\2022\BuildTools')
    $dumpbin = $null; $libexe = $null
    foreach ($vd in $vsDirs) {
        if (-not $vd -or -not (Test-Path $vd)) { continue }
        if (-not $dumpbin) { $dumpbin = Get-ChildItem $vd -Recurse -File -Filter 'dumpbin.exe' -ErrorAction SilentlyContinue | Where-Object { $_.FullName -match 'Hostx64\\x64' } | Select-Object -First 1 }
        if (-not $libexe) { $libexe = Get-ChildItem $vd -Recurse -File -Filter 'lib.exe' -ErrorAction SilentlyContinue | Where-Object { $_.FullName -match 'Hostx64\\x64' } | Select-Object -First 1 }
    }
    function New-ImportLib($dllName, $libName) {
        $dll = Find-First $cudaSrc $dllName
        if (-not $dll) { Write-Host "  [warn] $dllName не найден" -ForegroundColor Yellow; return }
        $outLib = Join-Path $kitLib $libName
        if (Test-Path $outLib) { return }
        if (-not $dumpbin -or -not $libexe) { throw "Не найдены dumpbin.exe/lib.exe для генерации $libName" }
        Write-Host "  генерация $libName из $($dll.Name)..."
        $text = & $dumpbin.FullName /nologo /exports $dll.FullName
        $names = New-Object System.Collections.Generic.List[string]
        foreach ($line in $text) {
            if ($line -match '^\s+\d+\s+[0-9A-Fa-f]+\s+[0-9A-Fa-f]{8}\s+(\S+)') {
                $names.Add($Matches[1])
            }
        }
        $def = New-Object System.Collections.Generic.List[string]
        $def.Add("LIBRARY $($dll.Name)")
        $def.Add("EXPORTS")
        foreach ($n in $names) { $def.Add("    $n") }
        $defPath = [System.IO.Path]::ChangeExtension($outLib, '.def')
        Set-Content -Path $defPath -Value $def -Encoding ASCII
        & $libexe.FullName /nologo /machine:x64 /def:$defPath /out:$outLib | Out-Null
        if (-not (Test-Path $outLib)) { throw "Не удалось сгенерировать $outLib" }
        Remove-Item $defPath -Force -ErrorAction SilentlyContinue
    }
    New-ImportLib 'cublas64_*.dll' 'cublas.lib'
    New-ImportLib 'cublasLt64_*.dll' 'cublasLt.lib'
    Write-Host "CUDA kit готов: $kit" -ForegroundColor Green
}

# Окружение MSVC (cl.exe, INCLUDE, LIB) для CMake/Ninja/nvcc
$vcvars = @(
    'F:\BuildTools\VS2022\VC\Auxiliary\Build\vcvars64.bat',
    'C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat',
    'C:\Program Files\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($vcvars) {
    $envLines = & cmd.exe /c "`"$vcvars`" >nul && set"
    foreach ($line in $envLines) {
        if ($line -match '^([^=]+)=(.*)$') {
            Set-Item -Path ("Env:" + $Matches[1]) -Value $Matches[2]
        }
    }
}

# Ninja (CMake Visual Studio generator не видит CUDA без NVIDIA BuildCustomization)
$ninja = Get-Command ninja.exe -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $ninja) {
    $ninjaExe = Get-ChildItem (Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages') -Recurse -File -Filter 'ninja.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
} else {
    $ninjaExe = Get-Item $ninja.Source
}
if (-not $ninjaExe) { throw "ninja.exe не найден. Установите Ninja (winget install Ninja-build.Ninja)." }
$env:CMAKE_GENERATOR = 'Ninja'

$env:CUDA_PATH = $kit
$env:CUDACXX = (Join-Path $kit 'bin\nvcc.exe')
$env:CUDAToolkit_ROOT = $kit
$env:CUDAARCHS = '120a-real'
$libclangDir = Join-Path $root 'tools\libclang\clang\native'
if (Test-Path $libclangDir) { $env:LIBCLANG_PATH = $libclangDir }
$env:PATH = (Join-Path $kit 'bin') + ';' + $ninjaExe.DirectoryName + ';' + $env:PATH

Write-Host "Сборка v2t (release, CUDA)..." -ForegroundColor Cyan
cargo build --release
if ($LASTEXITCODE -ne 0) { throw "cargo build завершился с ошибкой $LASTEXITCODE" }

if (-not $NoCopy) {
    $exe = Join-Path $root 'target\release\v2t.exe'
    if (-not (Test-Path $exe)) { throw "Не найден $exe" }
    Copy-Item $exe (Join-Path $root 'v2t.exe') -Force
    # Runtime DLL для CUDA
    foreach ($pat in @('cudart64_*.dll', 'cublas64_*.dll', 'cublasLt64_*.dll')) {
        $dll = Find-First $cudaSrc $pat
        if ($dll) { Copy-Item $dll.FullName (Join-Path $root $dll.Name) -Force }
    }
    # DirectML.dll (нужен статически собранному ONNX Runtime)
    $runtimeDlls = Get-ChildItem (Join-Path $root 'target\release') -File -Filter '*.dll' -ErrorAction SilentlyContinue
    foreach ($d in $runtimeDlls) { Copy-Item $d.FullName (Join-Path $root $d.Name) -Force }
    $outExe = Join-Path $root 'v2t.exe'
    Write-Host "Готово: $outExe" -ForegroundColor Green
}
