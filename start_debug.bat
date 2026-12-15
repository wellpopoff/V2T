@echo off
setlocal
cd /d "%~dp0"
title V2T - debug console

if exist "target\release\v2t.exe" (
    "%~dp0target\release\v2t.exe" --verbose %*
) else if exist "target\debug\v2t.exe" (
    "%~dp0target\debug\v2t.exe" --verbose %*
) else if exist "v2t.exe" (
    "%~dp0v2t.exe" --verbose %*
) else (
    echo v2t.exe not found. Run build.bat first.
    pause
    exit /b 1
)
echo.
echo App closed. Log file: logs\app.log
pause
