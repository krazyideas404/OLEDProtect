@echo off
setlocal
set "INSTALLED_EXE=%LOCALAPPDATA%\Programs\StillGuard\StillGuard.exe"
if exist "%INSTALLED_EXE%" (
    start "" "%INSTALLED_EXE%" --settings
    exit /b 0
)
if not exist "%~dp0StillGuard.exe" (
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\build.ps1"
    if errorlevel 1 (
        echo.
        echo Build failed. Please review the error message above.
        pause
        exit /b 1
    )
)
if not exist "%~dp0StillGuard.exe" (
    echo StillGuard executable was not found at "%~dp0StillGuard.exe".
    pause
    exit /b 1
)
start "" "%~dp0StillGuard.exe" --settings
