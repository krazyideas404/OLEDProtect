<#
.SYNOPSIS
    Builds StillGuard.exe if needed, then invokes native per-user Windows installation
    (%LOCALAPPDATA%\Programs\StillGuard, Start Menu, Windows Installed Apps, boot logon task,
    and backed-up taskbar auto-hide) with zero Administrator rights required.
#>
[CmdletBinding()]
param(
    [switch]$NoStart,
    [switch]$SkipTaskbarAutoHide,
    [switch]$ForceRebuild,
    [switch]$Quiet
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
$ExePath = Join-Path $RootDir "StillGuard.exe"
$BuildScript = Join-Path $PSScriptRoot "build.ps1"

if ($ForceRebuild -or -not (Test-Path -LiteralPath $ExePath)) {
    & $BuildScript
}

if (-not (Test-Path -LiteralPath $ExePath)) {
    throw "StillGuard.exe was not found at: $ExePath"
}

$installArgs = @("--install")
if ($SkipTaskbarAutoHide) { $installArgs += "--skip-taskbar" }
if ($NoStart)             { $installArgs += "--no-start" }
if ($Quiet)               { $installArgs += "--quiet" }

Write-Host "Running native StillGuard per-user Windows installer..." -ForegroundColor Cyan
$proc = Start-Process -FilePath $ExePath -ArgumentList $installArgs -WorkingDirectory $RootDir -Wait -PassThru -NoNewWindow
if ($proc.ExitCode -ne 0) {
    throw "StillGuard installation failed with exit code $($proc.ExitCode)."
}

Write-Host "StillGuard installation finished cleanly." -ForegroundColor Green
Write-Host "  Install Dir    : $env:LOCALAPPDATA\Programs\StillGuard"
Write-Host "  Auto-Start     : Windows Task Scheduler logon task (StillGuard_AutoStart)"
Write-Host "  Uninstall via  : Windows Settings -> Apps -> Installed Apps, Start Menu, or Uninstall.bat"
