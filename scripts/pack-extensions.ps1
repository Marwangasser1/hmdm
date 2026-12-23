[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$extensionsRoot = Join-Path $repoRoot 'extensions'
$mv3Dir = Join-Path $extensionsRoot 'browser-mv3'
$firefoxDir = Join-Path $extensionsRoot 'browser-firefox'
$distDir = Join-Path $repoRoot 'dist'

$mv3ManifestPath = Join-Path $mv3Dir 'manifest.json'
$firefoxManifestPath = Join-Path $firefoxDir 'manifest.json'

if (-not (Test-Path -LiteralPath $mv3ManifestPath)) {
    throw "Missing MV3 manifest: $mv3ManifestPath"
}
if (-not (Test-Path -LiteralPath $firefoxManifestPath)) {
    throw "Missing Firefox manifest: $firefoxManifestPath"
}

$mv3Manifest = Get-Content -LiteralPath $mv3ManifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
$firefoxManifest = Get-Content -LiteralPath $firefoxManifestPath -Raw -Encoding UTF8 | ConvertFrom-Json

$extVersion = if ($mv3Manifest.version) { [string]$mv3Manifest.version } else { '0.3.0' }
$edgeZipPath = Join-Path $distDir "hmdm-edge-extension-v$extVersion.zip"
$operaZipPath = Join-Path $distDir "hmdm-opera-extension-v$extVersion.zip"
$firefoxZipPath = Join-Path $distDir "hmdm-firefox-extension-v$extVersion.zip"
$logo300Path = Join-Path $distDir 'edge-store-logo-300x300.png'
$highResLogoPath = Join-Path $repoRoot 'apps\desktop\src-tauri\icons\icon.png'
$icon128Path = Join-Path $mv3Dir 'icons\128x128.png'
$logoSourcePath = if (Test-Path -LiteralPath $highResLogoPath) { $highResLogoPath } else { $icon128Path }

Push-Location -LiteralPath $repoRoot
$firefoxStageDir = $null
try {
    # 1. Policy check (ADR-004): zero mentions of restricted platform term anywhere under extensions/
    $ytHits = Get-ChildItem -LiteralPath $extensionsRoot -Recurse -File | Select-String -Pattern 'youtube' -CaseSensitive:$false
    if ($ytHits) {
        $ytHits | Format-Table Path, LineNumber, Line
        throw "ADR-004 violation: restricted platform term found inside extensions/"
    }
    Write-Host "[PASS] ADR-004 check: zero restricted platform references in extensions/" -ForegroundColor Green

    # 2. Validate manifests for browser-mv3 and browser-firefox
    if ($mv3Manifest.manifest_version -ne 3 -or -not $mv3Manifest.name -or -not $mv3Manifest.version) {
        throw "Invalid browser-mv3 manifest.json"
    }
    if ($firefoxManifest.manifest_version -ne 3 -or -not $firefoxManifest.name -or -not $firefoxManifest.version) {
        throw "Invalid browser-firefox manifest.json"
    }
    if ($firefoxManifest.version -ne $mv3Manifest.version) {
        throw "Manifest version mismatch: browser-mv3=$($mv3Manifest.version), browser-firefox=$($firefoxManifest.version)"
    }
    if (-not $firefoxManifest.browser_specific_settings -or -not $firefoxManifest.browser_specific_settings.gecko -or -not $firefoxManifest.browser_specific_settings.gecko.id) {
        throw "Invalid browser-firefox manifest.json: missing browser_specific_settings.gecko.id"
    }
    if (-not $firefoxManifest.background -or -not $firefoxManifest.background.scripts -or $firefoxManifest.background.scripts.Count -lt 2) {
        throw "Invalid browser-firefox manifest.json: expected background.scripts array"
    }
    Write-Host "[PASS] Manifests validated (v$extVersion): browser-mv3 + browser-firefox" -ForegroundColor Green

    # 3. Run JS syntax check and Node unit tests
    $node = Get-Command node -ErrorAction Stop
    Get-ChildItem -LiteralPath $mv3Dir -Filter '*.js' -File | ForEach-Object {
        & $node.Source --check $_.FullName
        if ($LASTEXITCODE -ne 0) { throw "JS syntax check failed: $($_.Name)" }
    }
    Write-Host "[PASS] JS syntax checks passed for browser-mv3" -ForegroundColor Green

    if (Test-Path -LiteralPath 'tests\extension_rules.test.js') {
        & $node.Source --test 'tests\extension_rules.test.js'
        if ($LASTEXITCODE -ne 0) { throw "extension_rules.test.js failed" }
    }

    # 4. Prepare dist/ and build Edge + Opera + Firefox ZIPs using forward slashes (AMO-safe)
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    function New-PosixZipFromDir([string]$SourceDir, [string]$DestZip) {
        $resolvedSrc = (Resolve-Path -LiteralPath $SourceDir).Path.TrimEnd('\', '/')
        $zipStream = [System.IO.File]::Open($DestZip, [System.IO.FileMode]::Create)
        try {
            $archive = New-Object System.IO.Compression.ZipArchive($zipStream, [System.IO.Compression.ZipArchiveMode]::Create, $false)
            try {
                Get-ChildItem -LiteralPath $resolvedSrc -Recurse -File | Sort-Object FullName | ForEach-Object {
                    $rel = $_.FullName.Substring($resolvedSrc.Length + 1).Replace('\', '/')
                    [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $_.FullName, $rel, [System.IO.Compression.CompressionLevel]::Optimal) | Out-Null
                }
            } finally {
                $archive.Dispose()
            }
        } finally {
            $zipStream.Dispose()
        }
    }

    [System.IO.Directory]::CreateDirectory($distDir) | Out-Null
    foreach ($zip in @($edgeZipPath, $operaZipPath, $firefoxZipPath)) {
        if (Test-Path -LiteralPath $zip) {
            Remove-Item -LiteralPath $zip -Force
        }
    }

    New-PosixZipFromDir -SourceDir $mv3Dir -DestZip $edgeZipPath
    Write-Host "[PASS] Edge extension ZIP created: $edgeZipPath" -ForegroundColor Green

    Copy-Item -LiteralPath $edgeZipPath -Destination $operaZipPath -Force
    Write-Host "[PASS] Opera extension ZIP created: $operaZipPath" -ForegroundColor Green

    # 5. Stage Firefox package cleanly in temp dir (shared MV3 files + Firefox manifest.json)
    $firefoxStageDir = Join-Path ([System.IO.Path]::GetTempPath()) ("hmdm-firefox-ext-" + [System.Guid]::NewGuid().ToString('N'))
    [System.IO.Directory]::CreateDirectory($firefoxStageDir) | Out-Null
    Get-ChildItem -LiteralPath $mv3Dir -Force | Where-Object { $_.Name -ne 'manifest.json' } | ForEach-Object {
        Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $firefoxStageDir $_.Name) -Recurse -Force
    }
    Copy-Item -LiteralPath $firefoxManifestPath -Destination (Join-Path $firefoxStageDir 'manifest.json') -Force

    New-PosixZipFromDir -SourceDir $firefoxStageDir -DestZip $firefoxZipPath
    Write-Host "[PASS] Firefox extension ZIP created: $firefoxZipPath" -ForegroundColor Green

    # 6. Generate required 300x300 PNG store logo from high-res desktop icon (fallback to icons/128x128.png)
    if (Test-Path -LiteralPath $logoSourcePath) {
        Add-Type -AssemblyName System.Drawing
        $src = [System.Drawing.Image]::FromFile($logoSourcePath)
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
    if ($firefoxStageDir -and (Test-Path -LiteralPath $firefoxStageDir)) {
        Remove-Item -LiteralPath $firefoxStageDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    Pop-Location
}
