#!/usr/bin/env pwsh
# Fetch selected NASA/NAIF data into the external kernel library, never the executable.
[CmdletBinding()]
param(
    [ValidateSet('naif0012.tls', 'de440s.bsp', 'sat441.bsp', 'jup365.bsp', 'mar099.bsp')]
    [string[]]$Kernel = @('naif0012.tls', 'de440s.bsp'),
    [string]$DestinationRoot = '',
    [ValidateRange(1, 7200)]
    [int]$TimeoutSeconds = 1800,
    [switch]$VerifyOnly
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if ([string]::IsNullOrWhiteSpace($DestinationRoot)) { $DestinationRoot = Join-Path $RepoRoot 'kernels/naif' }
$Manifest = @{
    'naif0012.tls' = @{ Url = 'https://naif.jpl.nasa.gov/pub/naif/generic_kernels/lsk/naif0012.tls'; Size = 5257; Sha256 = '678e32bdb5a744117a467cd9601cd6b373f0e9bc9bbde1371d5eee39600a039b' }
    'de440s.bsp' = @{ Url = 'https://naif.jpl.nasa.gov/pub/naif/generic_kernels/spk/planets/de440s.bsp'; Size = 32726016; Sha256 = 'c1c7feeab882263fc493a9d5a5b2ddd71b54826cdf65d8d17a76126b260a49f2' }
    'sat441.bsp' = @{ Url = 'https://naif.jpl.nasa.gov/pub/naif/generic_kernels/spk/satellites/sat441.bsp'; Size = 661592064; Sha256 = 'd7e444a9ba7a52b8f448ff0747030789524d2f0c1212e4e2bd7f5fc3c96444d5' }
    'jup365.bsp' = @{ Url = 'https://naif.jpl.nasa.gov/pub/naif/generic_kernels/spk/satellites/jup365.bsp'; Size = 1136581632; Sha256 = 'dbf016c01ba4d022154838000cf3f06962cf958ddc503a366f7fe8f81495c5cb' }
    'mar099.bsp' = @{ Url = 'https://naif.jpl.nasa.gov/pub/naif/generic_kernels/spk/satellites/mar099.bsp'; Size = 1227574272; Sha256 = '9991e57b196bae1a096acc6e2afc6718102ee420d684695de0f0333064c046bc' }
}
if (-not (Test-Path -LiteralPath $DestinationRoot -PathType Container)) {
    if ($VerifyOnly) { throw "Kernel directory not found: $DestinationRoot" }
    New-Item -ItemType Directory -Path $DestinationRoot -Force | Out-Null
}
$Root = (Resolve-Path -LiteralPath $DestinationRoot).Path
foreach ($Name in $Kernel) {
    $Path = Join-Path $Root $Name
    $Expected = $Manifest[$Name].Sha256
    if (Test-Path -LiteralPath $Path -PathType Leaf) {
        $Actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($Actual -ne $Expected) { throw "Checksum mismatch; existing file was preserved: $Path" }
        Write-Host "Verified NASA/NAIF kernel: $Path"
        continue
    }
    if ($VerifyOnly) { throw "Kernel not found: $Path" }
    $TempPath = Join-Path $Root (".$Name." + [guid]::NewGuid().ToString('N') + '.partial')
    try {
        $Handler = [System.Net.Http.HttpClientHandler]::new()
        $Handler.AllowAutoRedirect = $false
        $Client = [System.Net.Http.HttpClient]::new($Handler)
        $Client.Timeout = [TimeSpan]::FromSeconds($TimeoutSeconds)
        try {
            $Response = $Client.GetAsync($Manifest[$Name].Url, [System.Net.Http.HttpCompletionOption]::ResponseHeadersRead).GetAwaiter().GetResult()
            try {
                $Response.EnsureSuccessStatusCode() | Out-Null
                $Length = $Response.Content.Headers.ContentLength
                if ($null -ne $Length -and $Length -ne $Manifest[$Name].Size) { throw "Unexpected kernel content length: $Name" }
                $InputStream = $Response.Content.ReadAsStreamAsync().GetAwaiter().GetResult()
                $OutputStream = [IO.File]::Open($TempPath, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
                $Deadline = [Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds($TimeoutSeconds))
                try {
                    $Buffer = [byte[]]::new(1024 * 1024)
                    [long]$Total = 0
                    while (($Read = $InputStream.ReadAsync($Buffer, 0, $Buffer.Length, $Deadline.Token).GetAwaiter().GetResult()) -gt 0) {
                        $Total += $Read
                        if ($Total -gt $Manifest[$Name].Size) { throw "Kernel exceeds expected size: $Name" }
                        $OutputStream.Write($Buffer, 0, $Read)
                    }
                    if ($Total -ne $Manifest[$Name].Size) { throw "Incomplete kernel download: $Name" }
                } finally {
                    $Deadline.Dispose()
                    $OutputStream.Dispose()
                    $InputStream.Dispose()
                }
            } finally { $Response.Dispose() }
        } finally { $Client.Dispose(); $Handler.Dispose() }
        $Actual = (Get-FileHash -LiteralPath $TempPath -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($Actual -ne $Expected) { throw "Downloaded kernel checksum mismatch: $Name" }
        if (Test-Path -LiteralPath $Path) { throw "Destination appeared during download; existing file was preserved: $Path" }
        Move-Item -LiteralPath $TempPath -Destination $Path
        Write-Host "Downloaded and verified NASA/NAIF kernel: $Path"
    } finally {
        if (Test-Path -LiteralPath $TempPath -PathType Leaf) { Remove-Item -LiteralPath $TempPath -Force }
    }
}
