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

$RequiredFiles = @("LICENSE-APACHE", "LICENSE-MIT", "NOTICE", "README.md", "ATTRIBUTION.md")
$InterfaceRoot = Join-Path $RepoRoot "assets"
foreach ($Path in @("brand/albatross.png", "icons/LICENSE-lucide.txt")) { if (-not (Test-Path -LiteralPath (Join-Path $InterfaceRoot $Path) -PathType Leaf)) { Fail "missing interface resource: $Path" } }
$TextureRoot = Join-Path $RepoRoot "crates/render/assets/textures"
if (-not (Test-Path -LiteralPath $TextureRoot -PathType Container)) { Fail "missing external textures: $TextureRoot" }
$LanguageRoot = Join-Path $RepoRoot "assets/i18n"
if (-not (Test-Path -LiteralPath $LanguageRoot -PathType Container)) { Fail "missing external language catalogues: $LanguageRoot" }
$ShaderPath = Join-Path $RepoRoot "assets/shaders/universe.wgsl"
$FontsRoot = if (-not [string]::IsNullOrWhiteSpace($env:CRAFT_FONTS_DIR)) {
    $Candidate = if ([System.IO.Path]::IsPathRooted($env:CRAFT_FONTS_DIR)) { $env:CRAFT_FONTS_DIR } else { Join-Path $RepoRoot $env:CRAFT_FONTS_DIR }
    if (Test-Path -LiteralPath $Candidate -PathType Container) { (Resolve-Path -LiteralPath $Candidate).Path } else { "" }
} else { "" }
if (-not (Test-Path -LiteralPath $ShaderPath -PathType Leaf)) { Fail "missing universe shader resource" }
foreach ($Code in @('en', 'zh', 'de', 'es', 'fr', 'ja', 'ko', 'ru')) {
    if (-not (Test-Path -LiteralPath (Join-Path $LanguageRoot "$Code.tsv") -PathType Leaf)) { Fail "missing language catalogue: $Code" }
}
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
        if (-not [string]::IsNullOrWhiteSpace($BuildSha)) {
            & git -C $RepoRoot diff-index --quiet HEAD --
            if ($LASTEXITCODE -eq 1) { $BuildSha = "$BuildSha-dirty" }
            elseif ($LASTEXITCODE -ne 0) { Fail "could not determine whether the working tree is clean" }
        }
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
Write-Host "  fonts:   CRAFT_FONTS_DIR when supplied, else system fallback"
Write-Host "  dry-run: $DryRun"

if ($DryRun) {
    $PlannedBuild = "cargo build --release -p stkcraft -p stkcraft-cli"
    if (-not [string]::IsNullOrWhiteSpace($Target)) { $PlannedBuild += " --target $Target" }
    Write-Host "would build: $PlannedBuild"
    Write-Host "would read:  $ExePath"
    Write-Host "would read:  $CliPath"
    Write-Host "would stage external textures: $TextureRoot"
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
    $TextureDest = Join-Path $StageDir "assets/textures"
    New-Item -ItemType Directory -Path $TextureDest -Force | Out-Null
    Get-ChildItem -LiteralPath $TextureRoot -File | Where-Object { $_.Extension -in @('.jpg', '.png') } | ForEach-Object {
        Copy-Item -LiteralPath $_.FullName -Destination $TextureDest
    }

    foreach ($Name in @("brand", "icons")) {
        $Destination = Join-Path $StageDir "assets/$Name"
        New-Item -ItemType Directory -Path $Destination -Force | Out-Null
        Get-ChildItem -LiteralPath (Join-Path $InterfaceRoot $Name) -File | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination $Destination }
    }
    $LanguageDest = Join-Path $StageDir "assets/i18n"
    New-Item -ItemType Directory -Path $LanguageDest -Force | Out-Null
    Get-ChildItem -LiteralPath $LanguageRoot -File -Filter '*.tsv' | Copy-Item -Destination $LanguageDest
    $ShaderDest = Join-Path $StageDir "assets/shaders"
    New-Item -ItemType Directory -Path $ShaderDest -Force | Out-Null
    Copy-Item -LiteralPath $ShaderPath -Destination $ShaderDest

    $BundledFontCount = 0
    $FontMap = @(
        @("inter", "Inter-Regular.ttf"),
        @("noto-sans-cjk-sc", "NotoSansCJKsc-Regular.otf"),
        @("shippori-mincho", "ShipporiMincho-Regular.ttf"),
        @("nanum-gothic", "NanumGothic-Regular.ttf")
    )
    if (-not [string]::IsNullOrWhiteSpace($FontsRoot)) {
        foreach ($Entry in $FontMap) {
            $Family = $Entry[0]
            $File = $Entry[1]
            $Source = Join-Path $FontsRoot (Join-Path "fonts" (Join-Path $Family $File))
            if (Test-Path -LiteralPath $Source -PathType Leaf) {
                $Destination = Join-Path $StageDir "assets/user/fonts/library/$Family"
                New-Item -ItemType Directory -Path $Destination -Force | Out-Null
                Copy-Item -LiteralPath $Source -Destination $Destination
                $License = Join-Path (Split-Path -Parent $Source) "OFL.txt"
                if (Test-Path -LiteralPath $License -PathType Leaf) {
                    Copy-Item -LiteralPath $License -Destination $Destination
                }
                $BundledFontCount += 1
            }
        }
    }

    if ($BundledFontCount -gt 0) {
        $FontLicenseLines = @(
            "STKCraft bundled font licences",
            "",
            "Font files are external runtime resources from https://github.com/storytold/craft-fonts",
            "Each family is licensed under the SIL Open Font License 1.1; the licence text is shipped beside it.",
            ""
        )
        foreach ($Entry in $FontMap) {
            $Family = $Entry[0]
            $File = $Entry[1]
            $FileDest = Join-Path $StageDir "assets/user/fonts/library/$Family/$File"
            if (Test-Path -LiteralPath $FileDest -PathType Leaf) {
                $FontLicenseLines += "$Family/$File - OFL-1.1 - assets/user/fonts/library/$Family/OFL.txt"
            }
        }
        Set-Content -LiteralPath (Join-Path $StageDir "FONT-LICENSES.txt") -Value ($FontLicenseLines -join [Environment]::NewLine) -Encoding utf8
    }

    $BuildInfo = @(
        "STKCraft $Version",
        "platform: windows-$Architecture",
        "commit: $BuildSha",
        "build date: $BuildDate",
        "fonts: $(if ($BundledFontCount -gt 0) { "bundled craft-fonts ($BundledFontCount families) + system fallback" } else { "system and runtime configuration" })",
        "signing: unsigned"
    ) -join [Environment]::NewLine
    Set-Content -LiteralPath (Join-Path $StageDir "BUILD-INFO.txt") -Value ($BuildInfo + [Environment]::NewLine) -NoNewline -Encoding utf8

    $PortableReadme = @(
        "STKCraft $Version - Windows portable package",
        "",
        "1. Extract this whole folder to a writable location.",
        "2. Run stkcraft.exe for the desktop client, or stkcraft-cli.exe for scripts.",
        "3. Scenarios are .stkcraft files; use File > Open or File > Save As.",
        "",
        "Bundled fonts are external runtime resources under assets/user/fonts/library.",
        "See FONT-LICENSES.txt and each family's OFL.txt for their SIL Open Font License 1.1 terms.",
        "ATTRIBUTION.md lists third-party assets.",
        "",
        "Logs are written under logs/ next to the executable.",
        "",
        "This build is UNSIGNED. Windows SmartScreen may warn about an unknown publisher;",
        "verify the SHA-256 in the adjacent .sha256 file before running.",
        "",
        "The portable zip is not an installer and does not modify the system PATH or registry."
    ) -join [Environment]::NewLine
    Set-Content -LiteralPath (Join-Path $StageDir "README-PORTABLE.txt") -Value ($PortableReadme + [Environment]::NewLine) -NoNewline -Encoding utf8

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
        foreach ($Name in @("brand", "icons")) {
            foreach ($Resource in (Get-ChildItem -LiteralPath (Join-Path $InterfaceRoot $Name) -File)) {
                if ("$PackageName/assets/$Name/$($Resource.Name)" -notin $Entries) { Fail "generated zip is missing interface resource $($Resource.Name)" }
            }
        }
        foreach ($Texture in (Get-ChildItem -LiteralPath $TextureRoot -File | Where-Object { $_.Extension -in @('.jpg', '.png') })) {
            if ("$PackageName/assets/textures/$($Texture.Name)" -notin $Entries) {
                Fail "generated zip is missing texture $($Texture.Name)"
            }
        }
        foreach ($Catalog in (Get-ChildItem -LiteralPath $LanguageRoot -File -Filter '*.tsv')) {
            if ("$PackageName/assets/i18n/$($Catalog.Name)" -notin $Entries) { Fail "generated zip is missing language catalogue $($Catalog.Name)" }
        }
        if ("$PackageName/assets/shaders/universe.wgsl" -notin $Entries) { Fail "generated zip is missing universe shader" }
        if ("$PackageName/README-PORTABLE.txt" -notin $Entries) { Fail "generated zip is missing README-PORTABLE.txt" }
        if ($BundledFontCount -gt 0) {
            if ("$PackageName/FONT-LICENSES.txt" -notin $Entries) { Fail "generated zip is missing FONT-LICENSES.txt" }
            foreach ($Entry in $FontMap) {
                $Family = $Entry[0]
                $File = $Entry[1]
                if ("$PackageName/assets/user/fonts/library/$Family/$File" -notin $Entries) { Fail "generated zip is missing bundled font $Family/$File" }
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
