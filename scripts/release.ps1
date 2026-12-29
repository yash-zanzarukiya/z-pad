param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$Bump,
    [switch]$DryRun,
    [switch]$NoPush,
    [switch]$AllowBranch
)

$ErrorActionPreference = "Stop"

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Push-Location $repoRoot
try {
    $branch = (git rev-parse --abbrev-ref HEAD).Trim()
    if (-not $AllowBranch -and $branch -ne "main") {
        throw "Releases must run from 'main' (current branch: '$branch'). Pass -AllowBranch to override."
    }

    $status = git status --porcelain
    if (-not $DryRun -and $status) {
        throw "Working tree is dirty. Commit or stash changes before releasing."
    }

    $cargoPath = Join-Path $repoRoot "Cargo.toml"
    $cargoRaw = [System.IO.File]::ReadAllText($cargoPath)

    $pattern = '(?ms)(\[workspace\.package\][^\[]*?^version\s*=\s*")(\d+)\.(\d+)\.(\d+)(")'
    $m = [regex]::Match($cargoRaw, $pattern)
    if (-not $m.Success) {
        throw 'Could not find [workspace.package] version = "X.Y.Z" in Cargo.toml'
    }

    $major = [int]$m.Groups[2].Value
    $minor = [int]$m.Groups[3].Value
    $patch = [int]$m.Groups[4].Value
    $current = "$major.$minor.$patch"

    switch ($Bump.ToLowerInvariant()) {
        "patch" { $next = "$major.$minor.$($patch + 1)" }
        "minor" { $next = "$major.$($minor + 1).0" }
        "major" { $next = "$($major + 1).0.0" }
        default {
            $clean = $Bump.TrimStart('v', 'V')
            if ($clean -notmatch '^\d+\.\d+\.\d+$') {
                throw "Invalid bump '$Bump'. Use patch, minor, major, or X.Y.Z."
            }
            $next = $clean
        }
    }

    $tag = "v$next"
    $existingTag = git tag --list $tag
    if ($existingTag) {
        throw "Tag '$tag' already exists."
    }

    Write-Output "Release bump: $current -> $next ($tag)"
    if ($DryRun) {
        Write-Output "Dry run complete; no files or git state changed."
        return
    }

    $updated = [regex]::Replace(
        $cargoRaw,
        $pattern,
        "`${1}$next`${5}",
        1
    )
    $utf8NoBom = [System.Text.UTF8Encoding]::new($false)
    [System.IO.File]::WriteAllText($cargoPath, $updated, $utf8NoBom)

    cargo update -w
    if ($LASTEXITCODE -ne 0) {
        throw "cargo update -w failed with exit code $LASTEXITCODE"
    }

    git add Cargo.toml Cargo.lock
    if ($LASTEXITCODE -ne 0) {
        throw "git add failed with exit code $LASTEXITCODE"
    }

    git commit -m "Bump version to $tag"
    if ($LASTEXITCODE -ne 0) {
        throw "git commit failed with exit code $LASTEXITCODE"
    }

    git tag -a $tag -m "Release $tag"
    if ($LASTEXITCODE -ne 0) {
        throw "git tag failed with exit code $LASTEXITCODE"
    }

    if ($NoPush) {
        Write-Output "Created commit and tag '$tag' locally (-NoPush set)."
    } else {
        git push --follow-tags
        if ($LASTEXITCODE -ne 0) {
            throw "git push --follow-tags failed with exit code $LASTEXITCODE"
        }
        Write-Output "Pushed commit and tag '$tag'. GitHub Actions will build and publish the release."
    }
} finally {
    Pop-Location
}
