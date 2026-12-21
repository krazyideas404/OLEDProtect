<#
.SYNOPSIS
    Completely undoes StillGuard setup:
    stops OledProtect.exe, removes the Scheduled Task, restores the taskbar auto-hide setting,
    and removes runtime state files.
#>
[CmdletBinding()]
param(
    [switch]$ForceDisableTaskbarAutoHide,
    [switch]$KeepTaskbarAutoHide
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
$TaskName = "OLED_Protection_AutoMinimize"
$PidFile = Join-Path $RootDir "oled_protect.pid"
$BackupFile = Join-Path $RootDir "backup_state.json"
$TaskbarScript = Join-Path $PSScriptRoot "set_taskbar_autohide.ps1"
$stoppedAny = $false

# 1. Stop any running StillGuard (OledProtect.exe) process
foreach ($proc in @(Get-Process -Name "OledProtect" -ErrorAction SilentlyContinue)) {
    try {
        Stop-Process -Id $proc.Id -Force -ErrorAction Stop
        Write-Host ("Stopped running StillGuard (PID {0})." -f $proc.Id) -ForegroundColor Yellow
        $stoppedAny = $true
    }
    catch {
        Write-Warning ("Could not stop PID {0}: {1}" -f $proc.Id, $_.Exception.Message)
    }
}

if (Test-Path -LiteralPath $PidFile) {
    Remove-Item -LiteralPath $PidFile -Force -ErrorAction SilentlyContinue
}

if (-not $stoppedAny) {
    Write-Host "No running StillGuard process found." -ForegroundColor Gray
}

# 2. Unregister Windows Scheduled Task
if (Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue) {
    try { Stop-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue } catch { }
    Unregister-ScheduledTask -TaskName $TaskName -Confirm:$false
    Write-Host ("Removed scheduled task '{0}'." -f $TaskName) -ForegroundColor Green
}
else {
    Write-Host ("Scheduled task '{0}' was not installed." -f $TaskName) -ForegroundColor Gray
}

# 3. Restore taskbar auto-hide setting
if (-not $KeepTaskbarAutoHide -and (Test-Path -LiteralPath $TaskbarScript)) {
    if ($ForceDisableTaskbarAutoHide) {
        & $TaskbarScript -Disable | Out-Null
        Write-Host "Taskbar auto-hide forced OFF (always visible)." -ForegroundColor Green
    }
    elseif (Test-Path -LiteralPath $BackupFile) {
        try {
            $backup = Get-Content -LiteralPath $BackupFile -Raw -Encoding UTF8 | ConvertFrom-Json
            if ([bool]$backup.taskbarAutoHideBeforeSetup) {
                & $TaskbarScript -Enable | Out-Null
                Write-Host "Restored taskbar auto-hide to ON (your original pre-install setting)." -ForegroundColor Green
            }
            else {
                & $TaskbarScript -Disable | Out-Null
                Write-Host "Restored taskbar auto-hide to OFF (your original pre-install setting)." -ForegroundColor Green
            }
        }
        catch {
            Write-Warning ("Could not read backup_state.json; turning taskbar auto-hide OFF: {0}" -f $_.Exception.Message)
            & $TaskbarScript -Disable | Out-Null
        }
    }
    else {
        & $TaskbarScript -Disable | Out-Null
        Write-Host "Taskbar auto-hide set to OFF (always visible)." -ForegroundColor Green
    }
}

# 4. Clean up runtime state files (config.json is preserved unless you delete the folder)
Remove-Item -LiteralPath $BackupFile -Force -ErrorAction SilentlyContinue
Write-Host "StillGuard uninstall complete. You may now safely delete this folder if you no longer need it." -ForegroundColor Cyan
