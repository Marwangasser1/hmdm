param(
    [ValidatePattern('^[a-p]{32}$')]
    [string]$ExtensionId = 'npooggihicekechajagjpdaednkngmdb',

    [switch]$SkipBuild,
    [switch]$SkipTools,
    [switch]$NoAutostart,
    [switch]$NoLaunch
)

[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:USERPROFILE\.bun\bin;$env:PATH"
$vcvars = 'C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
if (-not (Get-Command link.exe -ErrorAction SilentlyContinue) -and (Test-Path -LiteralPath $vcvars)) {
    cmd /c "`"$vcvars`" >nul 2>&1 && set" | ForEach-Object {
        if ($_ -match '^(PATH|LIB|LIBPATH|INCLUDE|VSINSTALLDIR|VCINSTALLDIR|WindowsSdkDir|WindowsSDKVersion)=(.*)$') {
            [System.Environment]::SetEnvironmentVariable($matches[1], $matches[2], 'Process')
        }
    }
}

$installDir = Join-Path $env:LOCALAPPDATA 'Programs\HMDM'
$installedExe = Join-Path $installDir 'hmdm.exe'
$installedNmh = Join-Path $installDir 'hmdm-nmh.exe'
$runningNmh = Join-Path $installDir 'hmdm-nmh.running.exe'

Push-Location -LiteralPath $repoRoot
try {
    if (-not $SkipBuild) {
        Write-Host "[1/5] Building Svelte 5 frontend dist..." -ForegroundColor Cyan
        Push-Location -LiteralPath (Join-Path $repoRoot 'apps\desktop')
        try {
            bun run build
            if ($LASTEXITCODE -ne 0) { throw "bun run build failed with exit code $LASTEXITCODE" }
        } finally {
            Pop-Location
        }

        Write-Host "[2/5] Building standalone Release binaries (hmdm + hmdm-nmh)..." -ForegroundColor Cyan
        cargo build --release -p hmdm --features custom-protocol
        if ($LASTEXITCODE -ne 0) { throw "cargo build --release -p hmdm failed with exit code $LASTEXITCODE" }
        cargo build --release -p nmh-bridge
        if ($LASTEXITCODE -ne 0) { throw "cargo build --release -p nmh-bridge failed with exit code $LASTEXITCODE" }
    }

    Write-Host "[3/5] Installing binaries into $installDir..." -ForegroundColor Cyan
    [System.IO.Directory]::CreateDirectory($installDir) | Out-Null

    Get-CimInstance Win32_Process -Filter "Name='hmdm.exe'" -ErrorAction SilentlyContinue |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Milliseconds 300

    if (Test-Path -LiteralPath $runningNmh) {
        Get-CimInstance Win32_Process -Filter "Name='hmdm-nmh.running.exe'" -ErrorAction SilentlyContinue |
            ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
        Start-Sleep -Milliseconds 200
        Remove-Item -LiteralPath $runningNmh -Force -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $installedNmh) {
        try {
            Rename-Item -LiteralPath $installedNmh -NewName 'hmdm-nmh.running.exe' -ErrorAction Stop
        } catch {
            Get-CimInstance Win32_Process -Filter "Name='hmdm-nmh.exe'" -ErrorAction SilentlyContinue |
                ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
            Start-Sleep -Milliseconds 200
        }
    }

    # Stop any debug hmdm-nmh.exe currently held open by browser Native Messaging so browser switches cleanly to installed binary.
    Get-CimInstance Win32_Process -Filter "Name='hmdm-nmh.exe'" -ErrorAction SilentlyContinue |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }

    $relApp = Join-Path $repoRoot 'target\release\hmdm.exe'
    $relNmh = Join-Path $repoRoot 'target\release\hmdm-nmh.exe'
    if (-not (Test-Path -LiteralPath $relApp) -or -not (Test-Path -LiteralPath $relNmh)) {
        throw "Release binaries missing at target\release\; omit -SkipBuild."
    }
    Copy-Item -LiteralPath $relApp -Destination $installedExe -Force
    Copy-Item -LiteralPath $relNmh -Destination $installedNmh -Force

    # Mirror unpacked MV3 extension files for Chrome/Brave/Vivaldi zero-cost unpacked installs
    $extSource = Join-Path $repoRoot 'extensions\browser-mv3'
    $extTarget = Join-Path $installDir 'extension'
    if (Test-Path -LiteralPath $extSource) {
        if (Test-Path -LiteralPath $extTarget) {
            Remove-Item -LiteralPath $extTarget -Recurse -Force
        }
        [System.IO.Directory]::CreateDirectory($extTarget) | Out-Null
        Get-ChildItem -LiteralPath $extSource -Force | ForEach-Object {
            Copy-Item -LiteralPath $_.FullName -Destination $extTarget -Recurse -Force
        }
        Write-Host "[PASS] Bundled unpacked extension mirrored: $extTarget" -ForegroundColor Green
    } else {
        Write-Warning "Extension source not found at: $extSource"
    }

    if (Test-Path -LiteralPath $runningNmh) {
        Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -eq $runningNmh } |
            ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
        Start-Sleep -Milliseconds 200
        Remove-Item -LiteralPath $runningNmh -Force -ErrorAction SilentlyContinue
    }

    Write-Host "[4/5] Registering HKCU Native Messaging Host + Start Menu + Autostart..." -ForegroundColor Cyan
    function Get-ChromiumUnpackedExtensionId([string]$FolderPath) {
        $clean = (Resolve-Path -LiteralPath $FolderPath).Path.TrimEnd('\', '/')
        $bytes = [System.Text.Encoding]::Unicode.GetBytes($clean)
        $sha = [System.Security.Cryptography.SHA256]::Create()
        try {
            $hash = $sha.ComputeHash($bytes)
        } finally {
            $sha.Dispose()
        }
        $sb = New-Object System.Text.StringBuilder
        for ($i = 0; $i -lt 16; $i++) {
            $b = $hash[$i]
            [void]$sb.Append([char]([int][char]'a' + (($b -shr 4) -band 0x0F)))
            [void]$sb.Append([char]([int][char]'a' + ($b -band 0x0F)))
        }
        return $sb.ToString()
    }
    $allExtensionIds = @('pcbbdckhbnfgaafjppoladnldnlbfebd')
    if ($ExtensionId -and ($allExtensionIds -notcontains $ExtensionId)) {
        $allExtensionIds += $ExtensionId
    }
    foreach ($candidateExtDir in @((Join-Path $installDir 'extension'), $extSource)) {
        if ($candidateExtDir -and (Test-Path -LiteralPath $candidateExtDir)) {
            $unpackedId = Get-ChromiumUnpackedExtensionId -FolderPath $candidateExtDir
            if ($allExtensionIds -notcontains $unpackedId) {
                $allExtensionIds += $unpackedId
            }
        }
    }
    & (Join-Path $repoRoot 'scripts\register-nmh-dev.ps1') -ExtensionId $allExtensionIds -TargetExe $installedNmh

    $startMenuDir = [Environment]::GetFolderPath('Programs')
    $shortcutPath = Join-Path $startMenuDir 'HMDM.lnk'
    $desktopDir = [Environment]::GetFolderPath('Desktop')
    $desktopShortcutPath = Join-Path $desktopDir 'HMDM.lnk'
    $shell = New-Object -ComObject WScript.Shell
    foreach ($lnk in @($shortcutPath, $desktopShortcutPath)) {
        $sc = $shell.CreateShortcut($lnk)
        $sc.TargetPath = $installedExe
        $sc.WorkingDirectory = $installDir
        $sc.IconLocation = "$installedExe,0"
        $sc.Description = 'HMDM — Hany Mansi Download Manager'
        $sc.Save()
        [System.Runtime.Interopservices.Marshal]::ReleaseComObject($sc) | Out-Null
    }
    [System.Runtime.Interopservices.Marshal]::ReleaseComObject($shell) | Out-Null
    Write-Host "[PASS] Start Menu shortcut created: $shortcutPath" -ForegroundColor Green
    Write-Host "[PASS] Desktop shortcut created: $desktopShortcutPath" -ForegroundColor Green

    if (-not $NoAutostart) {
        $runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
        Set-ItemProperty -LiteralPath $runKey -Name 'HMDM' -Value "`"$installedExe`" --minimized"
        Write-Host "[PASS] HKCU Autostart registered (--minimized)" -ForegroundColor Green
    }

    if (-not $SkipTools) {
        Write-Host "[5/5] Downloading & SHA-256 verifying managed tools (yt-dlp, deno, N_m3u8DL-RE, ffmpeg)..." -ForegroundColor Cyan
        $toolsReport = Join-Path $env:LOCALAPPDATA 'HMDM\last-install-tools.json'
        if (Test-Path -LiteralPath $toolsReport) { Remove-Item -LiteralPath $toolsReport -Force }
        $toolsProc = Start-Process -FilePath $installedExe -ArgumentList '--install-tools' -WorkingDirectory $installDir -Wait -PassThru
        if (Test-Path -LiteralPath $toolsReport) {
            Get-Content -LiteralPath $toolsReport -Raw | Write-Host
        }
        if ($toolsProc.ExitCode -ne 0) {
            throw "hmdm.exe --install-tools exited with code $($toolsProc.ExitCode)"
        }
    }

    if (-not $NoLaunch) {
        Start-Process -FilePath $installedExe -WorkingDirectory $installDir
        Start-Sleep -Milliseconds 800
        Write-Host "[PASS] Launched installed HMDM: $installedExe" -ForegroundColor Green
    }
} finally {
    Pop-Location
}
