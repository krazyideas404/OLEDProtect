<#
.SYNOPSIS
    Cleanly uninstalls StillGuard without leaving stray registry keys, scheduled tasks, or files.
    Restores Windows taskbar auto-hide to its original pre-install state.
#>
[CmdletBinding()]
param(
    [switch]$ForceDisableTaskbarAutoHide,
    [switch]$KeepTaskbarAutoHide,
    [switch]$Quiet
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
$InstallDir = Join-Path ([Environment]::GetFolderPath("LocalApplicationData")) "Programs\StillGuard"
$InstalledExe = Join-Path $InstallDir "StillGuard.exe"
$LocalExe = Join-Path $RootDir "StillGuard.exe"
$TaskbarScript = Join-Path $PSScriptRoot "set_taskbar_autohide.ps1"

$targetExe = if (Test-Path -LiteralPath $InstalledExe) {
    $InstalledExe
}
elseif (Test-Path -LiteralPath $LocalExe) {
    $LocalExe
}
else {
    $null
}

if ($null -ne $targetExe) {
    $uninstallArgs = @("--uninstall")
    if ($ForceDisableTaskbarAutoHide) { $uninstallArgs += "--force-disable-taskbar" }
    if ($KeepTaskbarAutoHide)         { $uninstallArgs += "--keep-taskbar" }
    if ($Quiet)                       { $uninstallArgs += "--quiet" }

    Write-Host "Running native StillGuard uninstaller..." -ForegroundColor Cyan
    $proc = Start-Process -FilePath $targetExe -ArgumentList $uninstallArgs -WorkingDirectory $RootDir -Wait -PassThru -NoNewWindow
    if ($proc.ExitCode -ne 0) {
        throw "StillGuard uninstallation failed with exit code $($proc.ExitCode)."
    }

    Write-Host "StillGuard has been cleanly uninstalled." -ForegroundColor Green
    return
}

# Fallback cleanup if StillGuard.exe is not present anywhere
Write-Host "StillGuard.exe not found; performing clean PowerShell fallback uninstall..." -ForegroundColor Yellow

foreach ($procName in @("StillGuard", "OledProtect")) {
    foreach ($p in @(Get-Process -Name $procName -ErrorAction SilentlyContinue)) {
        try {
            Stop-Process -Id $p.Id -Force -ErrorAction Stop
            Write-Host ("Stopped {0} (PID {1})." -f $procName, $p.Id) -ForegroundColor Yellow
        }
        catch {
            Write-Warning ("Could not stop PID {0}: {1}" -f $p.Id, $_.Exception.Message)
        }
    }
}

foreach ($taskName in @("StillGuard_AutoStart", "OLED_Protection_AutoMinimize")) {
    if (Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue) {
        try { Stop-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue } catch { }
        Unregister-ScheduledTask -TaskName $taskName -Confirm:$false
        Write-Host ("Removed scheduled task '{0}'." -f $taskName) -ForegroundColor Green
    }
}

$uninstallRegPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\StillGuard"
if (Test-Path -LiteralPath $uninstallRegPath) {
    Remove-Item -LiteralPath $uninstallRegPath -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "Removed per-user Installed Apps entry (HKCU\...\Uninstall\StillGuard)." -ForegroundColor Green
}

$startMenuDir = Join-Path ([Environment]::GetFolderPath("ApplicationData")) "Microsoft\Windows\Start Menu\Programs\StillGuard"
if (Test-Path -LiteralPath $startMenuDir) {
    Remove-Item -LiteralPath $startMenuDir -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "Removed Start Menu shortcuts." -ForegroundColor Green
}

$backupCandidates = @(
    (Join-Path $InstallDir "backup_state.json"),
    (Join-Path $RootDir "backup_state.json")
)
$backupFile = $backupCandidates | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1

if (-not $KeepTaskbarAutoHide -and (Test-Path -LiteralPath $TaskbarScript)) {
    if ($ForceDisableTaskbarAutoHide) {
        & $TaskbarScript -Disable | Out-Null
        Write-Host "Taskbar auto-hide forced OFF." -ForegroundColor Green
    }
    elseif ($null -ne $backupFile) {
        try {
            $backup = Get-Content -LiteralPath $backupFile -Raw -Encoding UTF8 | ConvertFrom-Json
            if ([bool]$backup.taskbarAutoHideBeforeSetup) {
                & $TaskbarScript -Enable | Out-Null
                Write-Host "Restored taskbar auto-hide to ON (original pre-install setting)." -ForegroundColor Green
            }
            else {
                & $TaskbarScript -Disable | Out-Null
                Write-Host "Restored taskbar auto-hide to OFF (original pre-install setting)." -ForegroundColor Green
            }
        }
        catch {
            & $TaskbarScript -Disable | Out-Null
        }
    }
    else {
        & $TaskbarScript -Disable | Out-Null
        Write-Host "Taskbar auto-hide set to OFF." -ForegroundColor Green
    }
}

foreach ($f in @((Join-Path $RootDir "backup_state.json"), (Join-Path $RootDir "oled_protect.pid"))) {
    Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue
}

if (Test-Path -LiteralPath $InstallDir) {
    Remove-Item -LiteralPath $InstallDir -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host ("Removed install directory '{0}'." -f $InstallDir) -ForegroundColor Green
}

Write-Host "StillGuard fallback uninstall complete." -ForegroundColor Cyan
