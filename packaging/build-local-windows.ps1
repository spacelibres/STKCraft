#!/usr/bin/env pwsh
# Build a versioned local executable with external resources; this is not a release.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Manifest = Get-Content -LiteralPath (Join-Path $RepoRoot 'Cargo.toml') -Raw
if ($Manifest -notmatch '(?ms)^\[workspace\.package\]\s*.*?^version\s*=\s*"(?<version>\d+\.\d+\.\d+(?:-rc\.\d+)?)"') {
    throw 'Cannot determine the workspace version.'
}
$Version = $Matches.version
$OutputRoot = Join-Path $RepoRoot 'dist/local'
$Destination = Join-Path $OutputRoot "stkcraft-$Version"
$ResourceRoot = Join-Path $Destination 'assets'
$OutputExe = Join-Path $Destination "stkcraft-$Version.exe"
$TargetDir = Join-Path $RepoRoot 'target'
$CargoExe = Join-Path $TargetDir 'release/stkcraft.exe'

if ($env:CARGO_TARGET_DIR -and [IO.Path]::GetFullPath($env:CARGO_TARGET_DIR) -ne $TargetDir) {
    throw 'Unset CARGO_TARGET_DIR before using the local build script.'
}
foreach ($path in @((Join-Path $RepoRoot 'dist'), $OutputRoot, $Destination, $TargetDir, (Join-Path $TargetDir 'release'))) {
    if ((Test-Path -LiteralPath $path) -and ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Refusing linked build directory: $path"
    }
}
New-Item -ItemType Directory -Path $Destination -Force | Out-Null
foreach ($code in @('en', 'zh', 'de', 'es', 'fr', 'ja', 'ko', 'ru')) {
    if (-not (Test-Path -LiteralPath (Join-Path $RepoRoot "assets/i18n/$code.tsv") -PathType Leaf)) { throw "Missing language catalogue: $code" }
}
if (-not (Test-Path -LiteralPath (Join-Path $RepoRoot 'assets/shaders/universe.wgsl') -PathType Leaf)) { throw 'Missing universe shader resource.' }
foreach ($name in @('brand', 'icons', 'textures', 'user', 'i18n', 'shaders', 'naif')) {
    New-Item -ItemType Directory -Path (Join-Path $ResourceRoot $name) -Force | Out-Null
}
Copy-Item -LiteralPath (Join-Path $RepoRoot 'assets/brand/albatross.png') -Destination (Join-Path $ResourceRoot 'brand') -Force
Get-ChildItem -LiteralPath (Join-Path $RepoRoot 'assets/icons') -File | Copy-Item -Destination (Join-Path $ResourceRoot 'icons') -Force
Get-ChildItem -LiteralPath (Join-Path $RepoRoot 'crates/render/assets/textures') -File | Where-Object { $_.Extension -in @('.jpg', '.png') } | Copy-Item -Destination (Join-Path $ResourceRoot 'textures') -Force
Get-ChildItem -LiteralPath (Join-Path $RepoRoot 'assets/i18n') -File -Filter '*.tsv' | Copy-Item -Destination (Join-Path $ResourceRoot 'i18n') -Force
Copy-Item -LiteralPath (Join-Path $RepoRoot 'assets/shaders/universe.wgsl') -Destination (Join-Path $ResourceRoot 'shaders') -Force
Copy-Item -LiteralPath (Join-Path $RepoRoot 'assets/naif/kernels.tsv') -Destination (Join-Path $ResourceRoot 'naif') -Force
$SourceFonts = Join-Path $RepoRoot 'assets/user/fonts'
$LocalFonts = Join-Path $ResourceRoot 'user/fonts'
if (Test-Path -LiteralPath $SourceFonts -PathType Container) {
    New-Item -ItemType Directory -Path $LocalFonts -Force | Out-Null
    foreach ($name in @('Inter-Regular.ttf', 'Inter-OFL.txt', 'NanumGothic-Regular.ttf', 'Nanum-OFL.txt')) {
        $source = Join-Path $SourceFonts $name
        $target = Join-Path $LocalFonts $name
        if (Test-Path -LiteralPath $source -PathType Leaf) {
            if ((Test-Path -LiteralPath $target -PathType Leaf) -and (Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $target).Hash) {
                throw "The existing local font resource differs: $name"
            }
            Copy-Item -LiteralPath $source -Destination $target -Force
        }
    }
}
$CraftFonts = Join-Path $RepoRoot 'assets/user/fonts/library'
$LocalCraftFonts = Join-Path $ResourceRoot 'user/fonts/library'
if (Test-Path -LiteralPath $CraftFonts -PathType Container) {
    $sourceRoot = [IO.Path]::GetFullPath($CraftFonts)
    $destinationRoot = [IO.Path]::GetFullPath($LocalCraftFonts)
    foreach ($font in Get-ChildItem -LiteralPath $sourceRoot -File -Recurse) {
        if ($font.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Refusing linked font resource.' }
        $relative = [IO.Path]::GetRelativePath($sourceRoot, $font.FullName)
        $target = [IO.Path]::GetFullPath((Join-Path $destinationRoot $relative))
        if (-not $target.StartsWith($destinationRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
            throw 'Font resource escaped its directory.'
        }
        if ((Test-Path -LiteralPath $target -PathType Leaf) -and (Get-FileHash -LiteralPath $font.FullName).Hash -ne (Get-FileHash -LiteralPath $target).Hash) {
            throw "The existing local font resource differs: $relative"
        }
        New-Item -ItemType Directory -Path ([IO.Path]::GetDirectoryName($target)) -Force | Out-Null
        Copy-Item -LiteralPath $font.FullName -Destination $target -Force
    }
}
$Galaxy = Join-Path $RepoRoot 'assets/user/milky_way.png'
$LocalGalaxy = Join-Path $ResourceRoot 'user/milky_way.png'
if (Test-Path -LiteralPath $Galaxy -PathType Leaf) {
    if ((Test-Path -LiteralPath $LocalGalaxy -PathType Leaf) -and (Get-FileHash -LiteralPath $Galaxy).Hash -ne (Get-FileHash -LiteralPath $LocalGalaxy).Hash) {
        throw 'The existing local galaxy image differs; preserve it before rebuilding.'
    }
    Copy-Item -LiteralPath $Galaxy -Destination $LocalGalaxy -Force
}
Copy-Item -LiteralPath (Join-Path $RepoRoot 'ATTRIBUTION.md') -Destination $Destination -Force

Push-Location $RepoRoot
try {
    & cargo build --release -p stkcraft
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed.' }
    $ActualVersion = (& $CargoExe --version | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $ActualVersion -ne "stkcraft $Version") { throw "Unexpected binary version: $ActualVersion" }
    Copy-Item -LiteralPath $CargoExe -Destination $OutputExe -Force
    $ActualVersion = (& $OutputExe --version | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $ActualVersion -ne "stkcraft $Version") { throw 'The copied executable did not pass its version check.' }

    # Only remove versioned executables managed by this script; retain user resources.
    $Running = @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath } | ForEach-Object { $_.ExecutablePath })
    foreach ($Folder in (Get-ChildItem -LiteralPath $OutputRoot -Directory)) {
        if ($Folder.Name -notmatch '^stkcraft-(\d+\.\d+\.\d+(?:-rc\.\d+)?)$' -or $Folder.Name -eq "stkcraft-$Version") { continue }
        if ($Folder.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Refusing linked output directory: $($Folder.FullName)" }
        $OldExe = Join-Path $Folder.FullName "$($Folder.Name).exe"
        if (Test-Path -LiteralPath $OldExe -PathType Leaf) {
            if ($Running -contains $OldExe) {
                # Windows locks running executables. Never stop a user's session;
                # the next build retries removal after that process exits.
                Write-Warning "Older executable is still running and was retained: $OldExe"
                continue
            }
            Remove-Item -LiteralPath $OldExe -Force
        }
    }
    $ReleaseRoot = Join-Path $TargetDir 'release'
    if ($Running | Where-Object { $_.StartsWith($ReleaseRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase) }) {
        throw 'A program from the release build directory is running; stop it before cleaning the release cache.'
    }
    & cargo clean --release
    if ($LASTEXITCODE -ne 0) { throw 'Cargo release cache cleanup failed.' }
    Write-Host "Local executable: $OutputExe"
} finally {
    Pop-Location
}
