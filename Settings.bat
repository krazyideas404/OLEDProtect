@echo off
setlocal
if not exist "%~dp0OledProtect.exe" (
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\build.ps1"
    if errorlevel 1 (
        echo.
        echo Build failed. Please review the error message above.
        pause
        exit /b 1
    )
)
if not exist "%~dp0OledProtect.exe" (
    echo StillGuard executable was not found at "%~dp0OledProtect.exe".
    pause
    exit /b 1
)
start "" "%~dp0OledProtect.exe" --settings
