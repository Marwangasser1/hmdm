[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Version,

    [Parameter(Mandatory = $true)]
    [string]$InstallerUrl,

    [Parameter(Mandatory = $true)]
    [string]$InstallerSha256,

    [Parameter(Mandatory = $false)]
    [string]$ReleaseDate = (Get-Date -Format 'yyyy-MM-dd'),

    [Parameter(Mandatory = $false)]
    [string]$OutputRoot = (Join-Path (Split-Path -Parent $PSScriptRoot) 'packaging\winget\manifests')
)

[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$ErrorActionPreference = 'Stop'

# Validate inputs
$trimmedVersion = $Version.Trim()
if ($trimmedVersion -notmatch '^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$') {
    throw "Invalid -Version '$Version'. Expected SemVer without leading 'v' (e.g. '0.3.0')."
}

$trimmedUrl = $InstallerUrl.Trim()
[System.Uri]$parsedUri = $null
if (-not [System.Uri]::TryCreate($trimmedUrl, [System.UriKind]::Absolute, [ref]$parsedUri) -or
    $parsedUri.Scheme -ne 'https') {
    throw "Invalid -InstallerUrl '$InstallerUrl'. Expected an absolute https:// URL."
}

$normalizedSha256 = $InstallerSha256.Trim().ToUpperInvariant()
if ($normalizedSha256 -notmatch '^[0-9A-F]{64}$') {
    throw "Invalid -InstallerSha256 '$InstallerSha256'. Expected a 64-character hexadecimal SHA-256 digest."
}

$trimmedDate = $ReleaseDate.Trim()
[datetime]$parsedDate = [datetime]::MinValue
if (-not [datetime]::TryParseExact(
        $trimmedDate,
        'yyyy-MM-dd',
        [System.Globalization.CultureInfo]::InvariantCulture,
        [System.Globalization.DateTimeStyles]::None,
        [ref]$parsedDate)) {
    throw "Invalid -ReleaseDate '$ReleaseDate'. Expected YYYY-MM-DD format (e.g. '2026-12-23')."
}

if ([string]::IsNullOrWhiteSpace($OutputRoot)) {
    throw 'OutputRoot cannot be empty.'
}

$packageId = 'Marwangasser1.HMDM'
$schemaVersion = '1.6.0'
$manifestDir = Join-Path $OutputRoot (Join-Path 'm\Marwangasser1\HMDM' $trimmedVersion)
[System.IO.Directory]::CreateDirectory($manifestDir) | Out-Null

$utf8NoBom = [System.Text.UTF8Encoding]::new($false)

function Write-Utf8NoBomLf {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Path,
        [Parameter(Mandatory = $true)]
        [string]$Content
    )
    $normalized = $Content.Replace("`r`n", "`n")
    if (-not $normalized.EndsWith("`n")) {
        $normalized += "`n"
    }
    [System.IO.File]::WriteAllText($Path, $normalized, $utf8NoBom)
}

$versionManifest = @"
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.version.$schemaVersion.schema.json

PackageIdentifier: $packageId
PackageVersion: $trimmedVersion
DefaultLocale: en-US
ManifestType: version
ManifestVersion: $schemaVersion
"@

$installerManifest = @"
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.installer.$schemaVersion.schema.json

PackageIdentifier: $packageId
PackageVersion: $trimmedVersion
InstallerLocale: en-US
InstallerType: nullsoft
Scope: user
UpgradeBehavior: install
InstallerSwitches:
  Silent: /S
  SilentWithProgress: /S
ReleaseDate: $trimmedDate
Installers:
  - Architecture: x64
    InstallerUrl: $trimmedUrl
    InstallerSha256: $normalizedSha256
ManifestType: installer
ManifestVersion: $schemaVersion
"@

$localeManifest = @"
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.defaultLocale.$schemaVersion.schema.json

PackageIdentifier: $packageId
PackageVersion: $trimmedVersion
PackageLocale: en-US
Publisher: Marwan Gasser
PublisherUrl: https://github.com/Marwangasser1
PublisherSupportUrl: https://github.com/Marwangasser1/hmdm/issues
PrivacyUrl: https://github.com/Marwangasser1/hmdm/blob/main/PRIVACY.md
Author: Marwan Gasser
PackageName: HMDM
PackageUrl: https://github.com/Marwangasser1/hmdm
License: MIT
LicenseUrl: https://github.com/Marwangasser1/hmdm/blob/main/LICENSE
Copyright: Copyright (c) 2026 Marwan Gasser and HMDM Contributors
CopyrightUrl: https://github.com/Marwangasser1/hmdm/blob/main/LICENSE
ShortDescription: Open-source Windows download manager with multi-segment HTTP, HLS/DASH, BitTorrent, and local-only browser integration.
Description: |-
  HMDM (Hany Mansi Download Manager) is a free, open-source Windows download manager built with Rust, Tauri, Svelte 5, and SQLite.
  It combines an IDM Classic UI (Warm Daylight, Graphite Dark, and Auto themes with English LTR and Arabic RTL support) with a multi-segment HTTP engine, HLS/DASH stream capture, pure-Rust BitTorrent/Magnet support, and 100% local browser integration over Windows Native Messaging and per-user Named Pipes with zero telemetry.
Moniker: hmdm
Tags:
  - download-manager
  - downloader
  - bittorrent
  - hls
  - rust
  - tauri
  - open-source
  - windows
ReleaseNotesUrl: https://github.com/Marwangasser1/hmdm/releases/tag/v$trimmedVersion
ManifestType: defaultLocale
ManifestVersion: $schemaVersion
"@

$versionPath = Join-Path $manifestDir "$packageId.yaml"
$installerPath = Join-Path $manifestDir "$packageId.installer.yaml"
$localePath = Join-Path $manifestDir "$packageId.locale.en-US.yaml"

Write-Utf8NoBomLf -Path $versionPath -Content $versionManifest
Write-Utf8NoBomLf -Path $installerPath -Content $installerManifest
Write-Utf8NoBomLf -Path $localePath -Content $localeManifest

Write-Host "[PASS] Generated WinGet manifests in $manifestDir" -ForegroundColor Green

$wingetCmd = Get-Command winget -ErrorAction SilentlyContinue
if ($wingetCmd) {
    Write-Host "[INFO] Validating manifests with winget..." -ForegroundColor Cyan
    & $wingetCmd.Source validate --manifest $manifestDir
    if ($LASTEXITCODE -ne 0) {
        throw "winget validate failed for '$manifestDir' with exit code $LASTEXITCODE."
    }
    Write-Host "[PASS] winget validate succeeded." -ForegroundColor Green
} else {
    Write-Warning "winget CLI not found on PATH; skipped 'winget validate'."
}
