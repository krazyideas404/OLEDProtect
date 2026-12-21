<#
.SYNOPSIS
    Builds StillGuard (OledProtect.exe) if needed, backs up and enables Windows taskbar auto-hide,
    registers a per-user logon Scheduled Task (no admin required), and starts StillGuard.
#>
[CmdletBinding()]
param(
    [switch]$NoStart,
    [switch]$SkipTaskbarAutoHide,
    [switch]$ForceRebuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
$ExePath = Join-Path $RootDir "OledProtect.exe"
$BuildScript = Join-Path $PSScriptRoot "build.ps1"
$TaskbarScript = Join-Path $PSScriptRoot "set_taskbar_autohide.ps1"
$BackupFile = Join-Path $RootDir "backup_state.json"
$TaskName = "OLED_Protection_AutoMinimize"

# 1. Build executable if missing or -ForceRebuild was specified
if ($ForceRebuild -or -not (Test-Path -LiteralPath $ExePath)) {
    & $BuildScript
}

# 2. Backup original taskbar auto-hide state (once) and enable auto-hide
if (-not $SkipTaskbarAutoHide -and (Test-Path -LiteralPath $TaskbarScript)) {
    $wasAutoHide = [bool](& $TaskbarScript -Status)

    if (-not (Test-Path -LiteralPath $BackupFile)) {
        $backup = [PSCustomObject]@{
            savedAtUtc                 = (Get-Date).ToUniversalTime().ToString("o")
            taskbarAutoHideBeforeSetup = $wasAutoHide
        }
        $backup | ConvertTo-Json | Set-Content -LiteralPath $BackupFile -Encoding UTF8
    }

    & $TaskbarScript -Enable | Out-Null
    Write-Host ("Taskbar auto-hide enabled (previous state: {0}; saved to backup_state.json)." -f $(if ($wasAutoHide) { "ON" } else { "OFF" })) -ForegroundColor Green
}

# 3. Register per-user Windows Scheduled Task dynamically for the current user and folder (no admin required)
$currentUser = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name

$action = New-ScheduledTaskAction `
    -Execute $ExePath `
    -WorkingDirectory $RootDir

$trigger = New-ScheduledTaskTrigger -AtLogOn -User $currentUser

$settings = New-ScheduledTaskSettingsSet `
    -AllowStartIfOnBatteries `
    -DontStopIfGoingOnBatteries `
    -ExecutionTimeLimit ([TimeSpan]::Zero) `
    -MultipleInstances IgnoreNew `
    -RestartCount 3 `
    -RestartInterval (New-TimeSpan -Minutes 1) `
    -StartWhenAvailable

$principal = New-ScheduledTaskPrincipal `
    -UserId $currentUser `
    -LogonType Interactive `
    -RunLevel Limited

if (Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue) {
    Unregister-ScheduledTask -TaskName $TaskName -Confirm:$false
}

Register-ScheduledTask `
    -TaskName $TaskName `
    -Description "StillGuard: Automatically minimizes idle applications for OLED panel protection with smart media, gaming, call, and recording exemptions." `
    -Action $action `
    -Trigger $trigger `
    -Settings $settings `
    -Principal $principal | Out-Null

Write-Host ("Installed StillGuard scheduled task '{0}' for the current Windows user." -f $TaskName) -ForegroundColor Green
Write-Host ("  Executable : {0}" -f $ExePath)
Write-Host "  Trigger    : At logon (interactive session, no admin needed)"

if (-not $NoStart) {
    # Stop any older running instance so the freshly installed path launches cleanly
    $existing = @(Get-Process -Name "OledProtect" -ErrorAction SilentlyContinue)
    if ($existing.Count -gt 0) {
        $existing | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 300
    }
    Start-ScheduledTask -TaskName $TaskName
    Start-Sleep -Seconds 1
    Write-Host "Started StillGuard in the background (check your system tray, or run Settings.bat to customize)." -ForegroundColor Cyan
}
