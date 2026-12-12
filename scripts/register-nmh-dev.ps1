param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^[a-p]{32}$')]
    [string[]]$ExtensionId,

    [string]$TargetExe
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

$manifestPath = Join-Path $appDataDir 'com.hmdm.host.json'
$manifest = [ordered]@{
    name = 'com.hmdm.host'
    description = 'HMDM Native Messaging Bridge'
    path = $resolvedExe
    type = 'stdio'
    allowed_origins = @(
        $ExtensionId | ForEach-Object { "chrome-extension://$_/" }
    )
}
$json = $manifest | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText($manifestPath, $json, [System.Text.UTF8Encoding]::new($false))

$regPaths = @(
    'HKCU:\Software\Google\Chrome\NativeMessagingHosts\com.hmdm.host',
    'HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\com.hmdm.host'
)

foreach ($rp in $regPaths) {
    if (-not (Test-Path -LiteralPath $rp)) {
        New-Item -Path $rp -Force | Out-Null
    }
    Set-ItemProperty -LiteralPath $rp -Name '(Default)' -Value $manifestPath
    Write-Output "Registered: $rp -> $manifestPath"
}

Write-Output ("Dev Native Messaging registered cleanly for Extension IDs: " + ($ExtensionId -join ', '))
