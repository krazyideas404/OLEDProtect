<#
.SYNOPSIS
    Shows StillGuard installation status, Windows boot auto-start state, taskbar auto-hide state,
    running daemon status, and executes StillGuard.exe --dry-run live diagnostics.
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest

$RootDir = Split-Path -Parent $PSScriptRoot
$InstallDir = Join-Path ([Environment]::GetFolderPath("LocalApplicationData")) "Programs\StillGuard"
$InstalledExe = Join-Path $InstallDir "StillGuard.exe"
$LocalExe = Join-Path $RootDir "StillGuard.exe"
$BuildScript = Join-Path $PSScriptRoot "build.ps1"
$TaskbarScript = Join-Path $PSScriptRoot "set_taskbar_autohide.ps1"

Write-Host "=== StillGuard Status ===" -ForegroundColor Cyan

$isInstalled = Test-Path -LiteralPath $InstalledExe
Write-Host ("Installation      : {0}" -f $(if ($isInstalled) { "Installed ($InstallDir)" } else { "Portable / Not installed (run Install.bat)" })) -ForegroundColor $(if ($isInstalled) { "Green" } else { "Yellow" })

$uninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\StillGuard"
$hasAppsEntry = Test-Path -LiteralPath $uninstallKey
Write-Host ("Installed Apps UI : {0}" -f $(if ($hasAppsEntry) { "Registered (Settings -> Apps -> Installed Apps)" } else { "Not registered" })) -ForegroundColor $(if ($hasAppsEntry) { "Green" } else { "Gray" })

if (Test-Path -LiteralPath $TaskbarScript) {
    $autoHide = [bool](& $TaskbarScript -Status)
    Write-Host ("Taskbar Auto-Hide : {0}" -f $(if ($autoHide) { "Enabled (ON)" } else { "Disabled (OFF)" })) -ForegroundColor $(if ($autoHide) { "Green" } else { "Yellow" })
}

$task = $null
try { $task = Get-ScheduledTask -TaskName "StillGuard_AutoStart" -ErrorAction SilentlyContinue } catch { }
if ($null -ne $task) {
    Write-Host ("Start at Logon    : Enabled (StillGuard_AutoStart, State: {0})" -f $task.State) -ForegroundColor Green
}
else {
    $legacy = $null
    try { $legacy = Get-ScheduledTask -TaskName "OLED_Protection_AutoMinimize" -ErrorAction SilentlyContinue } catch { }
    if ($null -ne $legacy) {
        Write-Host "Start at Logon    : Legacy task found (OLED_Protection_AutoMinimize) — run Install.bat to upgrade" -ForegroundColor Yellow
    }
    else {
        Write-Host "Start at Logon    : Disabled (enable in Settings -> System & Startup, or run Install.bat)" -ForegroundColor Yellow
    }
}

$procs = @(Get-Process -Name "StillGuard" -ErrorAction SilentlyContinue)
if ($procs.Count -gt 0) {
    $pids = ($procs | ForEach-Object { $_.Id }) -join ", "
    Write-Host ("Background App    : Running (PID: {0})" -f $pids) -ForegroundColor Green
}
else {
    Write-Host "Background App    : Not running" -ForegroundColor Yellow
}

$exeToRun = if ($isInstalled) { $InstalledExe } else { $LocalExe }
if (-not (Test-Path -LiteralPath $exeToRun)) {
    Write-Host ""
    Write-Host "StillGuard.exe has not been built yet. Building from Rust sources..." -ForegroundColor Yellow
    & $BuildScript
    $exeToRun = $LocalExe
}

Write-Host ""
& $exeToRun --dry-run | Out-Host
