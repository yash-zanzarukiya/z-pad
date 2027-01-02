param(
    [switch]$Release,
    [switch]$Driver,
    [switch]$NoBuild,
    [string]$File = "",
    [string]$DriverPipe = "C:\tmp\zpad-driver.sock",
    [string]$DriverSize = ""
)

$ErrorActionPreference = "Stop"

$repoRoot = $PSScriptRoot
Push-Location $repoRoot
try {
    $fileArgs = @()
    if ($File) {
        $resolved = (Resolve-Path $File).Path
        $fileArgs = @($resolved)
    }

    if ($Driver) {
        if ($Release) {
            throw "Cannot combine -Driver with -Release (driver is debug-only)."
        }
        $env:GPUI_KIT_DRIVER = "socket:$DriverPipe"
        if ($DriverSize) {
            $env:GPUI_KIT_DRIVER_SIZE = $DriverSize
        }
    }

    if ($NoBuild) {
        $profileDir = if ($Release) { "release" } else { "debug" }
        $exe = Join-Path $repoRoot "target\$profileDir\z-pad.exe"
        if (-not (Test-Path $exe)) {
            throw "Binary not found: $exe (run without -NoBuild first)."
        }
        & $exe @fileArgs
        exit $LASTEXITCODE
    }

    $cargoArgs = @("run", "-p", "zpad-app")
    if ($Release) {
        $cargoArgs += "--release"
    }
    if ($Driver) {
        $cargoArgs += @("--features", "driver")
    }
    if ($fileArgs.Count -gt 0) {
        $cargoArgs += "--"
        $cargoArgs += $fileArgs
    }

    & cargo @cargoArgs
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
