<#
.SYNOPSIS
    Builds the native Windows Rust + GPUI StillGuard.exe release binary via Cargo.
#>
[CmdletBinding()]
param(
    [switch]$RestartIfRunning
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
$ManifestPath = Join-Path $RootDir "Cargo.toml"
$OutputPath = Join-Path $RootDir "StillGuard.exe"

if (-not (Test-Path -LiteralPath $ManifestPath)) {
    throw "Cargo.toml not found at: $ManifestPath"
}

# Dynamically locate Cargo (either on PATH or under %USERPROFILE%\.cargo\bin)
$cargoCmd = Get-Command cargo -ErrorAction SilentlyContinue
$cargoExe = if ($null -ne $cargoCmd) { $cargoCmd.Source } else { $null }
if ([string]::IsNullOrWhiteSpace($cargoExe)) {
    $fallbackCargo = Join-Path ([Environment]::GetFolderPath("UserProfile")) ".cargo\bin\cargo.exe"
    if (Test-Path -LiteralPath $fallbackCargo) {
        $cargoExe = $fallbackCargo
    }
}
if ([string]::IsNullOrWhiteSpace($cargoExe)) {
    throw "Rust / Cargo was not found on PATH. Install the Rust MSVC toolchain from https://rustup.rs (with Visual Studio C++ Build Tools), then re-run Build.bat — or download a prebuilt StillGuard.exe from GitHub Releases."
}

# Stop any running StillGuard (or legacy OledProtect) instance that might lock the output binary
$runningStillGuard = @(Get-Process -Name "StillGuard" -ErrorAction SilentlyContinue)
$runningLegacy = @(Get-Process -Name "OledProtect" -ErrorAction SilentlyContinue)
$wasRunning = ($runningStillGuard.Count -gt 0)

if ($runningStillGuard.Count -gt 0 -or $runningLegacy.Count -gt 0) {
    Write-Host "Stopping running StillGuard processes before build..." -ForegroundColor Yellow
    $runningStillGuard | Stop-Process -Force -ErrorAction SilentlyContinue
    $runningLegacy | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 350
}

Write-Host "Building native Rust + GPUI StillGuard.exe (release profile)..." -ForegroundColor Cyan
Push-Location -LiteralPath $RootDir
try {
    & $cargoExe build --release
    if ($LASTEXITCODE -ne 0) {
        throw "Cargo build failed with exit code $LASTEXITCODE."
    }
}
finally {
    Pop-Location
}

$builtBinary = Join-Path $RootDir "target\release\StillGuard.exe"
if (-not (Test-Path -LiteralPath $builtBinary)) {
    throw "Expected compiled binary not found at: $builtBinary"
}

Copy-Item -LiteralPath $builtBinary -Destination $OutputPath -Force
$fi = Get-Item -LiteralPath $OutputPath
Write-Host ("Build succeeded: {0} ({1:N2} MB)" -f $OutputPath, ($fi.Length / 1MB)) -ForegroundColor Green

if ($RestartIfRunning -and $wasRunning) {
    Start-Process -FilePath $OutputPath -WorkingDirectory $RootDir
    Write-Host "Restarted StillGuard in the background." -ForegroundColor Cyan
}
elseif ($wasRunning) {
    Write-Host "Note: StillGuard was stopped for the build. Run Install.bat or launch StillGuard.exe to restart it." -ForegroundColor Gray
}
