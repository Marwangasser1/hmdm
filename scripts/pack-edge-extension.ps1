[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$extDir = Join-Path $repoRoot 'extensions\browser-mv3'
$distDir = Join-Path $repoRoot 'dist'
$manifestPath = Join-Path $extDir 'manifest.json'
$m = Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
$extVersion = if ($m.version) { $m.version } else { '0.2.0' }
$zipPath = Join-Path $distDir "hmdm-edge-extension-v$extVersion.zip"
$logo300Path = Join-Path $distDir 'edge-store-logo-300x300.png'
$icon128Path = Join-Path $extDir 'icons\128x128.png'

Push-Location -LiteralPath $repoRoot
try {
    # 1. Policy check (ADR-004): zero mentions of YouTube inside extensions/browser-mv3
    $ytHits = Get-ChildItem -LiteralPath $extDir -Recurse -File | Select-String -Pattern 'youtube' -CaseSensitive:$false
    if ($ytHits) {
        $ytHits | Format-Table Path, LineNumber, Line
        throw "ADR-004 violation: restricted platform term found inside extensions/browser-mv3"
    }
    Write-Host "[PASS] ADR-004 check: zero YouTube references in extensions/browser-mv3" -ForegroundColor Green

    # 2. Validate manifest.json & JS syntax + Node tests
    if ($m.manifest_version -ne 3 -or -not $m.name -or -not $m.version) {
        throw "Invalid MV3 manifest.json"
    }
    $node = Get-Command node -ErrorAction Stop
    Get-ChildItem -LiteralPath $extDir -Filter '*.js' -File | ForEach-Object {
        & $node.Source --check $_.FullName
        if ($LASTEXITCODE -ne 0) { throw "JS syntax check failed: $($_.Name)" }
    }
    if (Test-Path -LiteralPath 'tests\extension_rules.test.js') {
        & $node.Source --test 'tests\extension_rules.test.js'
        if ($LASTEXITCODE -ne 0) { throw "extension_rules.test.js failed" }
    }

    # 3. Build ZIP with manifest.json directly at archive root
    [System.IO.Directory]::CreateDirectory($distDir) | Out-Null
    if (Test-Path -LiteralPath $zipPath) {
        Remove-Item -LiteralPath $zipPath -Force
    }
    Compress-Archive -Path (Join-Path $extDir '*') -DestinationPath $zipPath -CompressionLevel Optimal -Force
    Write-Host "[PASS] Edge extension ZIP created: $zipPath" -ForegroundColor Green

    # 4. Generate required 300x300 PNG store logo from icons/128x128.png
    if (Test-Path -LiteralPath $icon128Path) {
        Add-Type -AssemblyName System.Drawing
        $src = [System.Drawing.Image]::FromFile($icon128Path)
        $bmp = New-Object System.Drawing.Bitmap 300, 300
        $graphics = [System.Drawing.Graphics]::FromImage($bmp)
        $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
        $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $graphics.DrawImage($src, 0, 0, 300, 300)
        $bmp.Save($logo300Path, [System.Drawing.Imaging.ImageFormat]::Png)
        $graphics.Dispose()
        $bmp.Dispose()
        $src.Dispose()
        Write-Host "[PASS] Edge Store 300x300 logo generated: $logo300Path" -ForegroundColor Green
    }
} finally {
    Pop-Location
}
