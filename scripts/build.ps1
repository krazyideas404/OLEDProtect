<#
.SYNOPSIS
    Compiles src\OledProtect.cs into OledProtect.exe using Windows' built-in .NET Framework 4.x C# compiler.
    Zero external SDKs, Visual Studio, or NuGet packages required.
#>
[CmdletBinding()]
param(
    [switch]$RestartIfRunning
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
$SourcePath = Join-Path $RootDir "src\OledProtect.cs"
$OutputPath = Join-Path $RootDir "OledProtect.exe"

if (-not (Test-Path -LiteralPath $SourcePath)) {
    throw "Source file not found: $SourcePath"
}

# Dynamically locate Windows' built-in .NET Framework 4.x C# compiler (no hardcoded drive letters)
$winDir = [Environment]::GetFolderPath("Windows")
if ([string]::IsNullOrWhiteSpace($winDir)) { $winDir = $env:WINDIR }

$cscCandidates = @(
    (Join-Path $winDir "Microsoft.NET\Framework64\v4.0.30319\csc.exe"),
    (Join-Path $winDir "Microsoft.NET\Framework\v4.0.30319\csc.exe")
)
$csc = $cscCandidates | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (-not $csc) {
    throw "Could not find Windows' built-in C# compiler (csc.exe under Microsoft.NET\Framework*\v4.0.30319). Ensure .NET Framework 4.x is enabled."
}

# Stop any running StillGuard (OledProtect.exe) instance before rebuilding in place
$running = @(Get-Process -Name "OledProtect" -ErrorAction SilentlyContinue)
$wasRunning = ($running.Count -gt 0)
if ($wasRunning) {
    Write-Host "Stopping running StillGuard (OledProtect.exe) before rebuild..." -ForegroundColor Yellow
    $running | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 350
}

Write-Host "Building StillGuard (OledProtect.exe) from src\OledProtect.cs..." -ForegroundColor Cyan

$argsList = @(
    "/nologo",
    "/target:winexe",
    "/optimize+",
    "/platform:anycpu",
    "/out:$OutputPath",
    "/reference:System.dll",
    "/reference:System.Core.dll",
    "/reference:System.Drawing.dll",
    "/reference:System.Windows.Forms.dll",
    "/reference:System.Web.Extensions.dll",
    $SourcePath
)

& $csc @argsList
if ($LASTEXITCODE -ne 0) {
    throw "Compilation failed with exit code $LASTEXITCODE."
}

$fi = Get-Item -LiteralPath $OutputPath
Write-Host ("Build succeeded: {0} ({1:N1} KB)" -f $OutputPath, ($fi.Length / 1KB)) -ForegroundColor Green

if ($RestartIfRunning -and $wasRunning) {
    Start-Process -FilePath $OutputPath -WorkingDirectory $RootDir
    Write-Host "Restarted StillGuard in the background." -ForegroundColor Cyan
}
elseif ($wasRunning) {
    Write-Host "Note: StillGuard was stopped for the rebuild. Run Install.bat or double-click OledProtect.exe to restart it." -ForegroundColor Gray
}
