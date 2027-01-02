param(
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$cargoToml = Get-Content (Join-Path $repoRoot "Cargo.toml") -Raw
if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
    $version = $Matches[1]
} else {
    throw "Could not read workspace version from Cargo.toml"
}

$isccCandidates = @(
    (Get-Command iscc -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -ErrorAction SilentlyContinue),
    (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe"),
    "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
    "C:\Program Files\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) }

$iscc = $isccCandidates | Select-Object -First 1
if (-not $iscc) {
    throw "Inno Setup 6 (ISCC.exe) not found. Install via: winget install --id JRSoftware.InnoSetup --exact"
}

if (-not $SkipBuild) {
    Push-Location $repoRoot
    try {
        cargo build --release -p zpad-app -p zp-cli
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release failed with exit code $LASTEXITCODE"
        }
    } finally {
        Pop-Location
    }
}

$releaseExe = Join-Path $repoRoot "target\release\z-pad.exe"
if (-not (Test-Path $releaseExe)) {
    throw "Release binary not found at $releaseExe"
}
$cliExe = Join-Path $repoRoot "target\release\zp.exe"
if (-not (Test-Path $cliExe)) {
    throw "CLI binary not found at $cliExe"
}

$issPath = Join-Path $PSScriptRoot "z-pad.iss"
& $iscc "/DAppVersion=$version" $issPath
if ($LASTEXITCODE -ne 0) {
    throw "ISCC.exe failed with exit code $LASTEXITCODE"
}

$setupExe = Join-Path $repoRoot "target\installer\ZPad-Setup-$version.exe"
$sizeMb = ((Get-Item $setupExe).Length / 1MB).ToString("F2")
$stream = [System.IO.File]::OpenRead($setupExe)
try {
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $hash = ([System.BitConverter]::ToString($sha.ComputeHash($stream))).Replace("-", "")
    } finally {
        $sha.Dispose()
    }
} finally {
    $stream.Dispose()
}
Write-Output "INSTALLER=$setupExe"
Write-Output "SIZE_MB=$sizeMb"
Write-Output "SHA256=$hash"
