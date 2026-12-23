param(
    [ValidatePattern('^[a-p]{32}$')]
    [string[]]$ExtensionId = @(
        'pcbbdckhbnfgaafjppoladnldnlbfebd',
        'npooggihicekechajagjpdaednkngmdb'
    ),

    [string]$TargetExe,

    [ValidatePattern('^(\{[0-9a-fA-F-]{36}\}|[A-Za-z0-9._-]+@[A-Za-z0-9._-]+)$')]
    [string]$FirefoxExtensionId = 'hmdm@hanymansi.dev'
)

[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
if (-not $TargetExe) {
    $TargetExe = Join-Path $repoRoot 'target\debug\hmdm-nmh.exe'
}

if (-not (Test-Path -LiteralPath $TargetExe)) {
    Write-Error "hmdm-nmh.exe not found at: $TargetExe. Build it first with: cargo build -p nmh-bridge"
    exit 1
}

$resolvedExe = (Resolve-Path -LiteralPath $TargetExe).Path
$appDataDir = Join-Path $env:LOCALAPPDATA 'HMDM'
[System.IO.Directory]::CreateDirectory($appDataDir) | Out-Null

$utf8NoBom = [System.Text.UTF8Encoding]::new($false)

# 1. Chromium-family Native Messaging Host manifest (Chrome, Edge, Brave, Vivaldi, Opera)
$uniqueExtensionIds = @()
foreach ($extId in $ExtensionId) {
    $cleanId = $extId.Trim().ToLowerInvariant()
    if ($cleanId -and ($uniqueExtensionIds -notcontains $cleanId)) {
        $uniqueExtensionIds += $cleanId
    }
}
$chromiumManifestPath = Join-Path $appDataDir 'com.hmdm.host.json'
$chromiumManifest = [ordered]@{
    name = 'com.hmdm.host'
    description = 'HMDM Native Messaging Bridge'
    path = $resolvedExe
    type = 'stdio'
    allowed_origins = @(
        $uniqueExtensionIds | ForEach-Object { "chrome-extension://$_/" }
    )
}
$chromiumJson = $chromiumManifest | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText($chromiumManifestPath, $chromiumJson, $utf8NoBom)

$chromiumRegPaths = @(
    'HKCU:\Software\Google\Chrome\NativeMessagingHosts\com.hmdm.host',
    'HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\com.hmdm.host',
    'HKCU:\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.hmdm.host',
    'HKCU:\Software\Vivaldi\NativeMessagingHosts\com.hmdm.host',
    'HKCU:\Software\Opera Software\Opera Stable\NativeMessagingHosts\com.hmdm.host'
)

foreach ($rp in $chromiumRegPaths) {
    if (-not (Test-Path -LiteralPath $rp)) {
        New-Item -Path $rp -Force | Out-Null
    }
    Set-ItemProperty -LiteralPath $rp -Name '(Default)' -Value $chromiumManifestPath
    Write-Output "Registered: $rp -> $chromiumManifestPath"
}

# 2. Firefox Native Messaging Host manifest (uses allowed_extensions, never allowed_origins)
$firefoxManifestPath = Join-Path $appDataDir 'com.hmdm.host.firefox.json'
$firefoxManifest = [ordered]@{
    name = 'com.hmdm.host'
    description = 'HMDM Native Messaging Bridge'
    path = $resolvedExe
    type = 'stdio'
    allowed_extensions = @(
        $FirefoxExtensionId
    )
}
$firefoxJson = $firefoxManifest | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText($firefoxManifestPath, $firefoxJson, $utf8NoBom)

$firefoxRegPath = 'HKCU:\Software\Mozilla\NativeMessagingHosts\com.hmdm.host'
if (-not (Test-Path -LiteralPath $firefoxRegPath)) {
    New-Item -Path $firefoxRegPath -Force | Out-Null
}
Set-ItemProperty -LiteralPath $firefoxRegPath -Name '(Default)' -Value $firefoxManifestPath
Write-Output "Registered: $firefoxRegPath -> $firefoxManifestPath"

Write-Output ("Native Messaging registered for Chromium IDs: " + ($uniqueExtensionIds -join ', ') + " | Firefox ID: $FirefoxExtensionId")
