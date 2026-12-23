param(
    [switch]$Build
)

[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$cargoToml = Join-Path $repoRoot 'Cargo.toml'
$distDir = Join-Path $repoRoot 'dist'
$stageDir = Join-Path $distDir 'portable-stage'
$extSource = Join-Path $repoRoot 'extensions\browser-mv3'
$relApp = Join-Path $repoRoot 'target\release\hmdm.exe'
$relNmh = Join-Path $repoRoot 'target\release\hmdm-nmh.exe'
$utf8NoBom = [System.Text.UTF8Encoding]::new($false)

function Get-WorkspaceVersion([string]$Path) {
    $lines = Get-Content -LiteralPath $Path -Encoding UTF8
    $inWorkspacePkg = $false
    foreach ($line in $lines) {
        if ($line -match '^\s*\[workspace\.package\]\s*$') {
            $inWorkspacePkg = $true
            continue
        }
        if ($inWorkspacePkg -and $line -match '^\s*\[') {
            break
        }
        if ($inWorkspacePkg -and $line -match '^\s*version\s*=\s*"([^"]+)"') {
            return $Matches[1]
        }
    }
    throw "Could not read [workspace.package].version from $Path"
}

Push-Location -LiteralPath $repoRoot
try {
    $version = Get-WorkspaceVersion -Path $cargoToml
    Write-Host "[INFO] Packaging HMDM Portable v$version..." -ForegroundColor Cyan

    if ($Build) {
        $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:USERPROFILE\.bun\bin;$env:PATH"
        $vcvars = 'C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
        if (-not (Get-Command link.exe -ErrorAction SilentlyContinue) -and (Test-Path -LiteralPath $vcvars)) {
            cmd /c "`"$vcvars`" >nul 2>&1 && set" | ForEach-Object {
                if ($_ -match '^(PATH|LIB|LIBPATH|INCLUDE|VSINSTALLDIR|VCINSTALLDIR|WindowsSdkDir|WindowsSDKVersion)=(.*)$') {
                    [System.Environment]::SetEnvironmentVariable($Matches[1], $Matches[2], 'Process')
                }
            }
        }

        $frontendDist = Join-Path $repoRoot 'apps\desktop\dist\index.html'
        if (-not (Test-Path -LiteralPath $frontendDist)) {
            Write-Host "[INFO] Building Svelte 5 frontend dist..." -ForegroundColor Cyan
            Push-Location -LiteralPath (Join-Path $repoRoot 'apps\desktop')
            try {
                bun run build
                if ($LASTEXITCODE -ne 0) { throw "bun run build failed with exit code $LASTEXITCODE" }
            } finally {
                Pop-Location
            }
        }

        Write-Host "[INFO] Building release binaries (hmdm + hmdm-nmh)..." -ForegroundColor Cyan
        cargo build --release -p hmdm --features custom-protocol
        if ($LASTEXITCODE -ne 0) { throw "cargo build --release -p hmdm failed with exit code $LASTEXITCODE" }
        cargo build --release -p nmh-bridge
        if ($LASTEXITCODE -ne 0) { throw "cargo build --release -p nmh-bridge failed with exit code $LASTEXITCODE" }
    }

    if (-not (Test-Path -LiteralPath $relApp)) {
        throw "Missing release binary: $relApp (run with -Build or build hmdm first)"
    }
    if (-not (Test-Path -LiteralPath $relNmh)) {
        throw "Missing release binary: $relNmh (run with -Build or build nmh-bridge first)"
    }
    if (-not (Test-Path -LiteralPath $extSource)) {
        throw "Missing browser extension directory: $extSource"
    }

    [System.IO.Directory]::CreateDirectory($distDir) | Out-Null
    if (Test-Path -LiteralPath $stageDir) {
        Remove-Item -LiteralPath $stageDir -Recurse -Force
    }
    [System.IO.Directory]::CreateDirectory($stageDir) | Out-Null

    try {
        Copy-Item -LiteralPath $relApp -Destination (Join-Path $stageDir 'hmdm.exe') -Force
        Copy-Item -LiteralPath $relNmh -Destination (Join-Path $stageDir 'hmdm-nmh.exe') -Force

        $stageExt = Join-Path $stageDir 'extension'
        [System.IO.Directory]::CreateDirectory($stageExt) | Out-Null
        Get-ChildItem -LiteralPath $extSource -Force | ForEach-Object {
            Copy-Item -LiteralPath $_.FullName -Destination $stageExt -Recurse -Force
        }

        # Empty marker file switches HMDM to Portable Mode (<exe_dir>\data\)
        [System.IO.File]::WriteAllBytes((Join-Path $stageDir 'portable.flag'), [byte[]]@())

        $readmeContent = @"
====================================================================
HMDM Portable v$version (Hany Mansi Download Manager)
====================================================================

[English]
1. Extract this entire folder anywhere you like, including a USB flash drive.
2. Keep the empty file "portable.flag" next to "hmdm.exe".
   While "portable.flag" is present, HMDM stores its SQLite database,
   settings, logs, and downloaded helper tools inside ".\data\" next to
   "hmdm.exe" instead of %LOCALAPPDATA%\HMDM.
3. Run "hmdm.exe" directly — no Administrator rights or installer required.
4. Browser extension (Chrome / Brave / Vivaldi / Edge / Opera / Firefox):
   - Unpacked MV3 files are bundled inside the ".\extension\" folder.
   - Open your browser's Extensions page, enable Developer mode, and
     choose "Load unpacked" -> select the ".\extension\" folder.
   - Note: Native Messaging requires a per-user HKCU registry entry that
     points to "hmdm-nmh.exe" on a fixed path (recommended via the regular
     HMDM installer or scripts\register-nmh-dev.ps1 on your own PC).
5. Security note:
   - HMDM never bypasses DRM and operates 100% locally with zero telemetry.
   - Verify SHA-256 checksums against SHA256SUMS.txt from the GitHub Release.
6. Support HMDM:
   - International (USDT - BSC / BEP20 ONLY; do NOT send on opBNB):
     0x8ae68fa5c840e90503f6b8c1f81ad4a45db91cfc
   - Egypt (InstaPay):
     marwangassermohamed@instapay

--------------------------------------------------------------------

[العربية]
1. فك ضغط المجلد بالكامل في أي مكان تريده (بما في ذلك فلاشة USB).
2. احتفظ بالملف الفارغ "portable.flag" بجانب ملف "hmdm.exe".
   طالما هذا الملف موجود، سيحفظ HMDM قاعدة البيانات والإعدادات والسجلات
   والأدوات المساعدة داخل المجلد ".\data\" بجانب البرنامج مباشرة بدلًا
   من %LOCALAPPDATA%\HMDM.
3. شغّل "hmdm.exe" مباشرة بدون تثبيت أو صلاحيات مدير.
4. إضافة المتصفح (Chrome / Brave / Vivaldi / Edge / Opera / Firefox):
   - ملفات الإضافة المفكوكة موجودة داخل المجلد ".\extension\".
   - افتح صفحة الإضافات في المتصفح، فعّل "وضع المطور" (Developer mode)،
     ثم اضغط "تحميل إضافة مفكوكة" (Load unpacked) واختر المجلد ".\extension\".
   - ملاحظة: ربط Native Messaging يحتاج تسجيل مسار ثابت في HKCU يشير إلى
     "hmdm-nmh.exe" (يُفضّل التثبيت العادي أو تشغيل scripts\register-nmh-dev.ps1
     على جهازك الشخصي).
5. الأمان والخصوصية:
   - يعمل HMDM محليًا بالكامل بدون أي تتبع أو خوادم خارجية، ولا يتجاوز DRM.
   - تحقّق من بصمة الملفات عبر SHA256SUMS.txt من صفحة الإصدار على GitHub.
6. دعم المشروع:
   - دوليًا (USDT — شبكة BSC / BEP20 فقط؛ لا تُرسل عبر opBNB):
     0x8ae68fa5c840e90503f6b8c1f81ad4a45db91cfc
   - مصر (InstaPay):
     marwangassermohamed@instapay
"@
        [System.IO.File]::WriteAllText((Join-Path $stageDir 'README-PORTABLE.txt'), $readmeContent, $utf8NoBom)

        $zipPath = Join-Path $distDir "HMDM-v$version-windows-x64-portable.zip"
        if (Test-Path -LiteralPath $zipPath) {
            Remove-Item -LiteralPath $zipPath -Force
        }
        Compress-Archive -Path (Join-Path $stageDir '*') -DestinationPath $zipPath -CompressionLevel Optimal -Force
        Write-Host "[PASS] Portable ZIP created: $zipPath" -ForegroundColor Green
    } finally {
        if (Test-Path -LiteralPath $stageDir) {
            Remove-Item -LiteralPath $stageDir -Recurse -Force
        }
    }

    # Generate SHA256SUMS.txt covering all *.zip and *.exe files in dist/
    $artifacts = Get-ChildItem -LiteralPath $distDir -File |
        Where-Object { $_.Extension -in @('.zip', '.exe') } |
        Sort-Object Name

    $lines = foreach ($file in $artifacts) {
        $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $($file.Name)"
    }
    $sumsPath = Join-Path $distDir 'SHA256SUMS.txt'
    $sumsText = if ($lines) { ($lines -join "`n") + "`n" } else { '' }
    [System.IO.File]::WriteAllText($sumsPath, $sumsText, $utf8NoBom)
    Write-Host "[PASS] SHA256SUMS.txt generated ($($artifacts.Count) files): $sumsPath" -ForegroundColor Green
} finally {
    Pop-Location
}
