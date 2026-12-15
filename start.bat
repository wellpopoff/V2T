@echo off
setlocal
cd /d "%~dp0"

if not exist "v2t.exe" (
    echo v2t.exe not found. Run build.bat first.
    pause
    exit /b 1
)

if not exist "bin\ffmpeg.exe" (
    powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0bootstrap.ps1"
    if errorlevel 1 (
        echo.
        echo Setup failed.
        pause
        exit /b 1
    )
)

start "" "%~dp0v2t.exe"
exit /b 0
