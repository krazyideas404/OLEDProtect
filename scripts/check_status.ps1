<#
.SYNOPSIS
    Shows current StillGuard status, taskbar auto-hide state, scheduled task state,
    and runs OledProtect.exe --dry-run diagnostics.
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest

$RootDir = Split-Path -Parent $PSScriptRoot
$TaskName = "OLED_Protection_AutoMinimize"
$ExePath = Join-Path $RootDir "OledProtect.exe"
$BuildScript = Join-Path $PSScriptRoot "build.ps1"
$TaskbarScript = Join-Path $PSScriptRoot "set_taskbar_autohide.ps1"

Write-Host "=== StillGuard Status ===" -ForegroundColor Cyan

if (Test-Path -LiteralPath $TaskbarScript) {
    $autoHide = [bool](& $TaskbarScript -Status)
    Write-Host ("Taskbar Auto-Hide : {0}" -f $(if ($autoHide) { "Enabled (ON)" } else { "Disabled (OFF)" })) -ForegroundColor $(if ($autoHide) { "Green" } else { "Yellow" })
}

$task = $null
try { $task = Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue } catch { }
if ($null -ne $task) {
    Write-Host ("Scheduled Task    : Installed (State: {0})" -f $task.State) -ForegroundColor Green
    $taskExe = $null
    try { $taskExe = $task.Actions[0].Execute } catch { }
    if (-not [string]::IsNullOrWhiteSpace($taskExe) -and ($taskExe -ine $ExePath)) {
        Write-Host ("  Note            : Task points to '{0}'. Re-run Install.bat if you moved this folder." -f $taskExe) -ForegroundColor Yellow
    }
}
else {
    Write-Host "Scheduled Task    : Not installed (run Install.bat to enable at logon)" -ForegroundColor Yellow
}

$procs = @(Get-Process -Name "OledProtect" -ErrorAction SilentlyContinue)
if ($procs.Count -gt 0) {
    $pids = ($procs | ForEach-Object { $_.Id }) -join ", "
    Write-Host ("Background App    : Running (PID: {0})" -f $pids) -ForegroundColor Green
}
else {
    Write-Host "Background App    : Not running" -ForegroundColor Yellow
}

if (-not (Test-Path -LiteralPath $ExePath)) {
    Write-Host ""
    Write-Host "OledProtect.exe has not been built yet. Building from src\OledProtect.cs..." -ForegroundColor Yellow
    & $BuildScript
}

Write-Host ""
& $ExePath --dry-run | Out-Host
