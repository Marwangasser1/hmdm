# HMDM `$0` WinGet Submission Guide

This guide covers submitting and updating **HMDM** (`Marwangasser1.HMDM`) on the official Windows Package Manager community repository (`microsoft/winget-pkgs`) at **$0 cost**.

- **Package Identifier:** `Marwangasser1.HMDM`
- **Installer Type:** `nullsoft` (Tauri NSIS per-user installer, `Scope: user`)
- **WinGet Manifest Schema:** `1.6.0`
- **Checked-in `v0.3.0` Manifests:** `packaging/winget/manifests/m/Marwangasser1/HMDM/0.3.0/`

---

## 1. Validate Locally First

Before opening a PR to `microsoft/winget-pkgs`, verify the manifests locally on Windows:

```powershell
winget validate --manifest packaging\winget\manifests\m\Marwangasser1\HMDM\0.3.0
```

Optional local install smoke test (requires enabling local manifests once):

```powershell
winget settings --enable LocalManifestFiles
winget install --manifest packaging\winget\manifests\m\Marwangasser1\HMDM\0.3.0
```

---

## 2. Submit to `microsoft/winget-pkgs` (`$0`)

### Option A — Manual Fork & Pull Request

1. Fork `https://github.com/microsoft/winget-pkgs` on GitHub and clone your fork.
2. Create a feature branch from the latest `master`:
   ```powershell
   git checkout -b marwangasser1-hmdm-0.3.0
   ```
3. Copy the manifest directory into your fork's `manifests/` tree:
   ```powershell
   $dest = 'manifests\m\Marwangasser1\HMDM\0.3.0'
   New-Item -ItemType Directory -Path $dest -Force | Out-Null
   Copy-Item -LiteralPath '<hmdm-repo>\packaging\winget\manifests\m\Marwangasser1\HMDM\0.3.0\*' -Destination $dest -Force
   ```
4. Re-run validation inside your `winget-pkgs` fork:
   ```powershell
   winget validate --manifest $dest
   ```
5. Commit, push to your fork, and open a Pull Request against `microsoft/winget-pkgs:master`. Complete the PR checklist and wait for the automated WinGet validation pipeline checks.

### Option B — Using `wingetcreate`

If you have `Microsoft.WingetCreate` installed (`winget install Microsoft.WingetCreate`):

- **Initial submission from local manifests:**
  ```powershell
  wingetcreate submit packaging\winget\manifests\m\Marwangasser1\HMDM\0.3.0
  ```
- **Subsequent version updates (once `Marwangasser1.HMDM` is live in `winget-pkgs`):**
  ```powershell
  wingetcreate update Marwangasser1.HMDM --version <version> --urls https://github.com/Marwangasser1/hmdm/releases/download/v<version>/HMDM_<version>_x64-setup.exe --submit
  ```

---

## 3. Regenerating Manifests on Future Releases

After publishing a new GitHub Release and downloading `HMDM_<version>_x64-setup.exe`, compute its SHA-256 hash and regenerate the 3 UTF-8 (no BOM) YAML manifests:

```powershell
$sha256 = (Get-FileHash -LiteralPath 'HMDM_0.3.1_x64-setup.exe' -Algorithm SHA256).Hash
powershell -ExecutionPolicy Bypass -File scripts\generate-winget-manifests.ps1 `
    -Version '0.3.1' `
    -InstallerUrl 'https://github.com/Marwangasser1/hmdm/releases/download/v0.3.1/HMDM_0.3.1_x64-setup.exe' `
    -InstallerSha256 $sha256 `
    -ReleaseDate '2027-01-15'
```

`generate-winget-manifests.ps1` validates the inputs, writes all 3 files under `packaging\winget\manifests\m\Marwangasser1\HMDM\<Version>\`, and runs `winget validate` automatically when `winget` is available.
