[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if ((Test-Path -LiteralPath $cargoBin) -and ($env:PATH -notlike "*$cargoBin*")) {
    $env:PATH = "$cargoBin;$env:PATH"
}
$vcvars = 'C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
if (-not (Get-Command link.exe -ErrorAction SilentlyContinue) -and (Test-Path -LiteralPath $vcvars)) {
    cmd /c "`"$vcvars`" >nul 2>&1 && set" | ForEach-Object {
        if ($_ -match '^(PATH|LIB|LIBPATH|INCLUDE|VSINSTALLDIR|VCINSTALLDIR|WindowsSdkDir|WindowsSDKVersion)=(.*)$') {
            [System.Environment]::SetEnvironmentVariable($matches[1], $matches[2], 'Process')
        }
    }
}
Push-Location -LiteralPath $repoRoot
$failed = $false

function Pass([string]$msg) { Write-Host "[PASS] $msg" -ForegroundColor Green }
function Fail([string]$msg) { Write-Host "[FAIL] $msg" -ForegroundColor Red; $script:failed = $true }
function Info([string]$msg) { Write-Host "[INFO] $msg" -ForegroundColor Cyan }

try {
    Info "Running HMDM verification in $repoRoot"

    # 1. Governance files & line budgets
    $requiredFiles = @(
        'README.md',
        '.gitignore',
        'docs\TASKS.md',
        'docs\01-idm-complete-features.md',
        'docs\02-tech-stack-and-tools-research.md',
        'docs\03-master-plan-and-architecture.md'
    )
    foreach ($rf in $requiredFiles) {
        if (Test-Path -LiteralPath $rf) { Pass "Exists: $rf" } else { Fail "Missing required file: $rf" }
    }

    $adrFiles = Get-ChildItem -LiteralPath 'docs\adr' -Filter 'ADR-*.md' -ErrorAction SilentlyContinue
    if ($adrFiles -and $adrFiles.Count -ge 5) {
        Pass "ADR files present ($($adrFiles.Count))"
    } else {
        Fail "Expected at least 5 ADR files in docs\adr"
    }

    if (Test-Path -LiteralPath 'AGENTS.md') {
        $agentsLines = (Get-Content -LiteralPath 'AGENTS.md' -Encoding UTF8).Count
        if ($agentsLines -le 150) { Pass "AGENTS.md line budget OK ($agentsLines / 150)" } else { Fail "AGENTS.md too long ($agentsLines > 150)" }
    } else {
        Info "AGENTS.md not present (local-only, gitignored) - skipping"
    }

    if (Test-Path -LiteralPath '.agents\MEMORY.md') {
        $memoryLines = (Get-Content -LiteralPath '.agents\MEMORY.md' -Encoding UTF8).Count
        if ($memoryLines -le 100) { Pass ".agents\MEMORY.md line budget OK ($memoryLines / 100)" } else { Fail ".agents\MEMORY.md too long ($memoryLines > 100)" }
    } else {
        Info ".agents\MEMORY.md not present (local-only, gitignored) - skipping"
    }

    if (Test-Path -LiteralPath 'CLAUDE.md') {
        $claudeText = (Get-Content -LiteralPath 'CLAUDE.md' -Raw -Encoding UTF8).Trim()
        if ($claudeText -eq '@AGENTS.md') { Pass "CLAUDE.md points to @AGENTS.md" } else { Fail "CLAUDE.md must contain only '@AGENTS.md'" }
    } else {
        Info "CLAUDE.md not present (local-only, gitignored) - skipping"
    }

    # 2. Brand consistency check (ignore historical 04-opus-review.md and scripts\verify.ps1 itself)
    $driftHits = @()
    $scanTargets = @('README.md', 'AGENTS.md', 'CLAUDE.md', '.agents\MEMORY.md', 'docs\TASKS.md',
                     'docs\01-idm-complete-features.md', 'docs\02-tech-stack-and-tools-research.md',
                     'docs\03-master-plan-and-architecture.md', 'docs\architecture-diagram.html')
    foreach ($adr in $adrFiles) { $scanTargets += "docs\adr\$($adr.Name)" }
    foreach ($codeDir in @('apps', 'crates', 'extensions')) {
        if (Test-Path -LiteralPath $codeDir) {
            Get-ChildItem -LiteralPath $codeDir -Recurse -File -ErrorAction SilentlyContinue |
                Where-Object { $_.FullName -notmatch '\\(target|node_modules|dist|gen)\\' } |
                ForEach-Object { $scanTargets += $_.FullName }
        }
    }
    foreach ($t in $scanTargets) {
        if (Test-Path -LiteralPath $t) {
            $content = Get-Content -LiteralPath $t -Raw -Encoding UTF8
            if ($content -match '(?i)(hyper-?dm|\.hdm\.part)') {
                $driftHits += $t
            }
        }
    }
    if ($driftHits.Count -eq 0) {
        Pass "Zero legacy brand drift across active docs and source trees"
    } else {
        Fail ("Legacy brand identifier found in: " + ($driftHits -join ', '))
    }

    # 3. Desktop Frontend Checks & Dist Build (runs before Rust checks so Tauri embeds dist/)
    if (Test-Path -LiteralPath 'apps\desktop\package.json') {
        Push-Location -LiteralPath 'apps\desktop'
        try {
            $bun = Get-Command bun -ErrorAction SilentlyContinue
            if ($bun) {
                bun run check
                if ($LASTEXITCODE -eq 0) { Pass "Frontend bun run check" } else { Fail "Frontend check failed" }
                if (-not (Test-Path -LiteralPath 'dist\index.html')) {
                    bun run build
                    if ($LASTEXITCODE -eq 0) { Pass "Frontend bun run build (dist generated)" } else { Fail "Frontend build failed" }
                }
            } else {
                npm run check
                if ($LASTEXITCODE -eq 0) { Pass "Frontend npm run check" } else { Fail "Frontend check failed" }
                if (-not (Test-Path -LiteralPath 'dist\index.html')) {
                    npm run build
                    if ($LASTEXITCODE -eq 0) { Pass "Frontend npm run build (dist generated)" } else { Fail "Frontend build failed" }
                }
            }
        } finally {
            Pop-Location
        }
    } else {
        Info "apps\desktop\package.json not created yet (Phase 0) - skipping Frontend checks"
    }

    # 4. Rust Workspace Checks (active once Cargo.toml exists in Phase 0)
    if (Test-Path -LiteralPath 'Cargo.toml') {
        $cargo = Get-Command cargo -ErrorAction SilentlyContinue
        if (-not $cargo) {
            Fail "Cargo.toml exists but cargo is not installed on PATH"
        } else {
            cargo fmt --all -- --check
            if ($LASTEXITCODE -eq 0) { Pass "cargo fmt --check" } else { Fail "cargo fmt --check failed" }

            cargo clippy --workspace --all-targets -- -D warnings
            if ($LASTEXITCODE -eq 0) { Pass "cargo clippy" } else { Fail "cargo clippy failed" }

            cargo test --workspace
            if ($LASTEXITCODE -eq 0) { Pass "cargo test --workspace" } else { Fail "cargo test failed" }
        }
    } else {
        Info "Cargo.toml not created yet (Phase 0) - skipping Rust checks"
    }

    # 5. Browser Extension MV3 & tools.json Validation
    $extManifest = 'extensions\browser-mv3\manifest.json'
    if (Test-Path -LiteralPath $extManifest) {
        try {
            $m = Get-Content -LiteralPath $extManifest -Raw -Encoding UTF8 | ConvertFrom-Json
            if ($m.manifest_version -eq 3 -and $m.name -and $m.permissions) {
                Pass "MV3 manifest.json valid"
            } else {
                Fail "MV3 manifest.json missing required fields"
            }
        } catch {
            Fail "MV3 manifest.json invalid JSON: $($_.Exception.Message)"
        }
        $node = Get-Command node -ErrorAction SilentlyContinue
        if ($node) {
            Get-ChildItem -LiteralPath 'extensions\browser-mv3' -Filter '*.js' -File | ForEach-Object {
                node --check $_.FullName
                if ($LASTEXITCODE -eq 0) { Pass "MV3 JS syntax OK: $($_.Name)" } else { Fail "MV3 JS syntax error: $($_.Name)" }
            }
            if (Test-Path -LiteralPath 'tests\extension_rules.test.js') {
                node --test 'tests\extension_rules.test.js'
                if ($LASTEXITCODE -eq 0) { Pass "MV3 extension_rules unit tests" } else { Fail "MV3 extension_rules unit tests failed" }
            }
            if (Test-Path -LiteralPath 'extensions\browser-mv3\tests\safety_rules.test.mjs') {
                node --test 'extensions\browser-mv3\tests\safety_rules.test.mjs'
                if ($LASTEXITCODE -eq 0) { Pass "MV3 safety_rules unit tests" } else { Fail "MV3 safety_rules unit tests failed" }
            }
        }
    } else {
        Info "extensions\browser-mv3\manifest.json not created yet - skipping MV3 check"
    }

    $toolsJson = 'crates\core-engine\config\tools.json'
    if (Test-Path -LiteralPath $toolsJson) {
        try {
            $tj = Get-Content -LiteralPath $toolsJson -Raw -Encoding UTF8 | ConvertFrom-Json
            if ($tj.schema_version -eq 1 -and $tj.tools.'yt-dlp' -and $tj.tools.deno -and $tj.tools.n_m3u8dl_re -and $tj.tools.ffmpeg) {
                Pass "tools.json manifest valid (4 pinned tools)"
            } else {
                Fail "tools.json missing expected tools"
            }
        } catch {
            Fail "tools.json invalid JSON: $($_.Exception.Message)"
        }
    }

    # 6. Secret Scan (gitleaks if installed)
    $gitleaks = Get-Command gitleaks -ErrorAction SilentlyContinue
    if ($gitleaks) {
        gitleaks detect --no-git --source . --no-banner
        if ($LASTEXITCODE -eq 0) { Pass "gitleaks secret scan" } else { Fail "gitleaks detected potential secrets" }
    } else {
        Info "gitleaks not installed - skipping secret scan"
    }
}
finally {
    Pop-Location
}

if ($failed) {
    Write-Host "`nHMDM verify.ps1 FAILED" -ForegroundColor Red
    exit 1
} else {
    Write-Host "`nHMDM verify.ps1 PASSED" -ForegroundColor Green
    exit 0
}
