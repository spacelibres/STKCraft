#!/usr/bin/env pwsh
<#
.SYNOPSIS
  Build the unsigned Windows portable zip for STKCraft.
.DESCRIPTION
  Builds stkcraft and stkcraft-cli, stages LICENSE-APACHE, LICENSE-MIT, NOTICE,
  README.md and BUILD-INFO.txt, then writes a portable zip under dist/release.
  No code signing, no upload, no git mutation and no CI secrets. Exits non-zero
  on any missing input or failed command.
.PARAMETER DryRun
  Validate inputs and print the planned package without building or writing files.
.PARAMETER OutputDir
  Output directory, relative to the repository root (default: dist/release).
.PARAMETER Target
  Optional Rust target triple; binaries are read from target/<triple>/release.
.PARAMETER NoBuild
  Reuse already-built release binaries instead of running cargo build.
.EXAMPLE
  pwsh -File packaging/package-windows.ps1 -DryRun
.EXAMPLE
  pwsh -File packaging/package-windows.ps1
#>
[CmdletBinding()]
param(
    [switch]$DryRun,
    [string]$OutputDir = "dist/release",
    [string]$Target = "",
    [string]$FontsDir = "",
    [switch]$NoBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Fail([string]$Message) {
    Write-Host "packaging-windows: $Message" -ForegroundColor Red
    exit 1
}

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$CargoToml = Join-Path $RepoRoot "Cargo.toml"
if (-not (Test-Path -LiteralPath $CargoToml -PathType Leaf)) {
    Fail "Cargo.toml not found under $RepoRoot"
}

$Version = $null
$InPackage = $false
foreach ($Line in Get-Content -LiteralPath $CargoToml) {
    $Trimmed = $Line.Trim()
    if ($Trimmed -eq "[workspace.package]") {
        $InPackage = $true
        continue
    }
    if ($InPackage -and $Trimmed.StartsWith("[")) {
        break
    }
    if ($InPackage -and $Trimmed -match '^version\s*=\s*"(?<value>[^"]+)"') {
        $Version = $Matches['value']
        break
    }
}
if ([string]::IsNullOrWhiteSpace($Version)) {
    Fail "workspace version not found in Cargo.toml"
}

$FontsDir = if (-not [string]::IsNullOrWhiteSpace($FontsDir)) {
    $FontsDir
} elseif (-not [string]::IsNullOrWhiteSpace($env:CRAFT_FONTS_DIR)) {
    $env:CRAFT_FONTS_DIR
} else {
    ""
}
if (-not [string]::IsNullOrWhiteSpace($FontsDir)) {
    $FontCandidate = if ([System.IO.Path]::IsPathRooted($FontsDir)) { $FontsDir } else { Join-Path $RepoRoot $FontsDir }
    if (-not (Test-Path -LiteralPath $FontCandidate -PathType Container)) {
        Fail "CRAFT_FONTS_DIR is not a directory: $FontsDir"
    }
    $FontsDir = (Resolve-Path -LiteralPath $FontCandidate).Path
}

$Architecture = switch ($env:PROCESSOR_ARCHITECTURE) {
    "ARM64" { "arm64" }
    default { "x64" }
}
$PackageName = "stkcraft-$Version-windows-$Architecture"
$OutputRoot = if ([System.IO.Path]::IsPathRooted($OutputDir)) { $OutputDir } else { Join-Path $RepoRoot $OutputDir }
$TargetRoot = Join-Path $RepoRoot "target"
$ReleaseDir = if ([string]::IsNullOrWhiteSpace($Target)) {
    Join-Path $TargetRoot "release"
} else {
    Join-Path $TargetRoot (Join-Path $Target "release")
}
$StageDir = Join-Path $OutputRoot $PackageName
$ZipPath = Join-Path $OutputRoot "$PackageName.zip"
$HashPath = "$ZipPath.sha256"

$RequiredFiles = @("LICENSE-APACHE", "LICENSE-MIT", "NOTICE", "README.md")
foreach ($Name in $RequiredFiles) {
    if (-not (Test-Path -LiteralPath (Join-Path $RepoRoot $Name) -PathType Leaf)) {
        Fail "missing repository file: $Name"
    }
}

$BuildSha = $env:STKCRAFT_BUILD_SHA
if ([string]::IsNullOrWhiteSpace($BuildSha)) {
    $Git = Get-Command git -ErrorAction SilentlyContinue
    if ($null -ne $Git) {
        $BuildSha = (& git -C $RepoRoot rev-parse --short=12 HEAD 2>$null)
        if ($LASTEXITCODE -ne 0) { $BuildSha = $null }
    }
}
if ([string]::IsNullOrWhiteSpace($BuildSha)) {
    $BuildSha = "unknown"
} else {
    $BuildSha = $BuildSha.Trim()
}
$BuildDate = $env:STKCRAFT_BUILD_DATE
if ([string]::IsNullOrWhiteSpace($BuildDate)) {
    $BuildDate = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
}

$ExePath = Join-Path $ReleaseDir "stkcraft.exe"
$CliPath = Join-Path $ReleaseDir "stkcraft-cli.exe"

Write-Host "stkcraft package: $PackageName"
Write-Host "  repo:    $RepoRoot"
Write-Host "  output:  $OutputRoot"
Write-Host "  version: $Version"
Write-Host "  commit:  $BuildSha"
Write-Host "  date:    $BuildDate"
if (-not [string]::IsNullOrWhiteSpace($FontsDir)) { Write-Host "  fonts:   $FontsDir" } else { Write-Host "  fonts:   system fallback (CRAFT_FONTS_DIR not set)" }
Write-Host "  dry-run: $DryRun"

if ($DryRun) {
    $PlannedBuild = "cargo build --release -p stkcraft -p stkcraft-cli"
    if (-not [string]::IsNullOrWhiteSpace($Target)) { $PlannedBuild += " --target $Target" }
    if (-not [string]::IsNullOrWhiteSpace($FontsDir)) { Write-Host "would set:    CRAFT_FONTS_DIR=$FontsDir" }
    Write-Host "would build: $PlannedBuild"
    Write-Host "would read:  $ExePath"
    Write-Host "would read:  $CliPath"
    Write-Host "would stage: $StageDir"
    Write-Host "would write: $ZipPath"
    Write-Host "would write: $HashPath"
    Write-Host "dry run: no files were built or written"
    exit 0
}

try {
    if (-not $NoBuild) {
        $Cargo = Get-Command cargo -ErrorAction SilentlyContinue
        if ($null -eq $Cargo) {
            Fail "cargo was not found on PATH; install the Rust toolchain or pass -NoBuild"
        }
        Write-Host "building release binaries..."
        $env:STKCRAFT_BUILD_SHA = $BuildSha
        $env:STKCRAFT_BUILD_DATE = $BuildDate
        if (-not [string]::IsNullOrWhiteSpace($FontsDir)) { $env:CRAFT_FONTS_DIR = $FontsDir }
        Push-Location $RepoRoot
        try {
            $CargoArgs = @("build", "--release", "-p", "stkcraft", "-p", "stkcraft-cli")
            if (-not [string]::IsNullOrWhiteSpace($Target)) { $CargoArgs += @("--target", $Target) }
            & cargo @CargoArgs
            if ($LASTEXITCODE -ne 0) {
                Fail "cargo build failed with exit code $LASTEXITCODE"
            }
        } finally {
            Pop-Location
        }
    } elseif ($env:STKCRAFT_BUILD_SHA -ne $BuildSha) {
        Write-Host "warning: -NoBuild reuses binaries that may not embed the recorded commit" -ForegroundColor Yellow
    }

    if (-not (Test-Path -LiteralPath $ExePath -PathType Leaf)) { Fail "missing binary: $ExePath" }
    if (-not (Test-Path -LiteralPath $CliPath -PathType Leaf)) { Fail "missing binary: $CliPath" }

    if (-not (Test-Path -LiteralPath $OutputRoot -PathType Container)) {
        New-Item -ItemType Directory -Path $OutputRoot -Force | Out-Null
    }
    if (Test-Path -LiteralPath $StageDir) { Remove-Item -LiteralPath $StageDir -Recurse -Force }
    if (Test-Path -LiteralPath $ZipPath) { Remove-Item -LiteralPath $ZipPath -Force }
    if (Test-Path -LiteralPath $HashPath) { Remove-Item -LiteralPath $HashPath -Force }
    New-Item -ItemType Directory -Path $StageDir -Force | Out-Null

    Copy-Item -LiteralPath $ExePath -Destination $StageDir
    Copy-Item -LiteralPath $CliPath -Destination $StageDir
    foreach ($Name in $RequiredFiles) {
        Copy-Item -LiteralPath (Join-Path $RepoRoot $Name) -Destination $StageDir
    }

    $BuildInfo = @(
        "STKCraft $Version",
        "platform: windows-$Architecture",
        "commit: $BuildSha",
        "build date: $BuildDate",
        "fonts: $(if ([string]::IsNullOrWhiteSpace($FontsDir)) { 'system fallback' } else { $FontsDir })",
        "signing: unsigned"
    ) -join [Environment]::NewLine
    Set-Content -LiteralPath (Join-Path $StageDir "BUILD-INFO.txt") -Value ($BuildInfo + [Environment]::NewLine) -NoNewline -Encoding utf8

    Write-Host "smoke test: stkcraft-cli --version"
    $VersionOutput = (& $CliPath --version 2>&1 | Out-String).Trim()
    if ($LASTEXITCODE -ne 0) { Fail "stkcraft-cli --version failed: $VersionOutput" }
    Write-Host "  $VersionOutput"

    # Build the archive with explicit forward-slash entry names so the zip is portable to Linux/macOS.
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $ZipArchive = [System.IO.Compression.ZipFile]::Open($ZipPath, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        Get-ChildItem -LiteralPath $StageDir -File -Recurse | ForEach-Object {
            $Relative = $_.FullName.Substring($StageDir.Length + 1).Replace("\", "/")
            [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($ZipArchive, $_.FullName, "$PackageName/$Relative", [System.IO.Compression.CompressionLevel]::Optimal)
        }
    } finally {
        $ZipArchive.Dispose()
    }

    # Verify that the archive contains the executable, notices and build metadata before publishing a hash.
    try {
        $Archive = [System.IO.Compression.ZipFile]::OpenRead($ZipPath)
    } catch {
        Fail "cannot read the generated zip: $($_.Exception.Message)"
    }
    try {
        $Entries = @($Archive.Entries | ForEach-Object { $_.FullName })
        $ExpectedNames = @($ExePath, $CliPath) | ForEach-Object { Split-Path -Leaf $_ }
        $ExpectedNames += $RequiredFiles + @("BUILD-INFO.txt")
        foreach ($Name in $ExpectedNames) {
            $Found = $Entries | Where-Object { (Split-Path -Leaf ($_ -replace "\\", "/")) -eq $Name }
            if (-not $Found) {
                Fail "generated zip is missing $Name"
            }
        }
    } finally {
        $Archive.Dispose()
    }

    $Hash = (Get-FileHash -LiteralPath $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $HashLine = "$Hash  $PackageName.zip"
    Set-Content -LiteralPath $HashPath -Value $HashLine -Encoding ascii
    Write-Host "wrote $ZipPath"
    Write-Host "wrote $HashPath"
    Write-Host "sha256 $Hash"
} catch {
    Fail $_.Exception.Message
}
