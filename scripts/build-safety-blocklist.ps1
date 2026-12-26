<#
.SYNOPSIS
    Builds HMDM's compact, sorted FNV-1a 64-bit binary safety blocklist (safety_hashes.bin).

.DESCRIPTION
    Converts plaintext domain lists for Adult (+18), Gambling, and Malware/Phishing categories into HMDM's
    versioned HMSB v2 binary format (20-byte header + sorted little-endian u64 FNV-1a hashes)
    and prints the resulting SHA-256 digest for integrity verification.

    Supported input line formats (compatible with HaGeZi & OISD feeds):
      - Plain domain per line:        example.com
      - Hosts format:                 0.0.0.0 example.com  (or 127.0.0.1 example.com)
      - AdBlock / ABP format:         ||example.com^
      - Comments & blank lines:       # ..., ! ..., // ...

    Example workflow with HaGeZi / OISD feeds:
      1. Download HaGeZi NSFW, Gambling & Threat Intelligence domain lists to a local folder:
           - HaGeZi NSFW:     https://raw.githubusercontent.com/hagezi/dns-blocklists/main/domains/nsfw.txt
           - HaGeZi Gambling: https://raw.githubusercontent.com/hagezi/dns-blocklists/main/domains/gambling.txt
           - HaGeZi TIF:      https://raw.githubusercontent.com/hagezi/dns-blocklists/main/domains/tif.txt
           - OISD NSFW:       https://nsfw.oisd.nl/domainswild2
      2. Rebuild or merge into crates\core-engine\data\safety_hashes.bin:
           powershell -ExecutionPolicy Bypass -File scripts\build-safety-blocklist.ps1 `
               -AdultListPath path\to\nsfw.txt `
               -GamblingListPath path\to\gambling.txt `
               -MalwareListPath path\to\tif.txt `
               -MergeExisting

.PARAMETER AdultListPath
    One or more plaintext domain list file paths for SafetyCategory::Adult.

.PARAMETER GamblingListPath
    One or more plaintext domain list file paths for SafetyCategory::Gambling.

.PARAMETER MalwareListPath
    One or more plaintext domain list file paths for SafetyCategory::MalwarePhishing.

.PARAMETER OutputPath
    Destination path for the HMSB v2 binary file. Defaults to crates\core-engine\data\safety_hashes.bin.

.PARAMETER MergeExisting
    When specified and OutputPath already exists, merges existing HMSB v1 or v2 hashes with the new inputs.

.PARAMETER EmitJsHashesJsonPath
    Optional path to write sorted 16-char lowercase hex hashes JSON ({ adult: [...], gambling: [...], malware: [...] })
    for mirroring a compact subset into extensions\browser-mv3\safety_rules.js.
#>
[CmdletBinding()]
param(
    [string[]]$AdultListPath = @(),
    [string[]]$GamblingListPath = @(),
    [string[]]$MalwareListPath = @(),
    [string]$OutputPath = '',
    [switch]$MergeExisting,
    [string]$EmitJsHashesJsonPath = ''
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutputPath)) {
    $OutputPath = Join-Path $repoRoot 'crates\core-engine\data\safety_hashes.bin'
}

if (-not ('HmdmSafetyHasherV2' -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.IO;
using System.Text;

public static class HmdmSafetyHasherV2
{
    public const ulong FnvOffsetBasis = 0xcbf29ce484222325UL;
    public const ulong FnvPrime = 0x100000001b3UL;

    public static ulong HashHost(string normalizedHost)
    {
        if (normalizedHost == null) normalizedHost = string.Empty;
        byte[] bytes = Encoding.UTF8.GetBytes(normalizedHost);
        ulong hash = FnvOffsetBasis;
        unchecked
        {
            for (int i = 0; i < bytes.Length; i++)
            {
                hash ^= (ulong)bytes[i];
                hash *= FnvPrime;
            }
        }
        return hash;
    }

    public static string NormalizeDomainLine(string rawLine)
    {
        if (string.IsNullOrWhiteSpace(rawLine)) return null;
        string line = rawLine.Trim();
        if (line.Length == 0 || line.StartsWith("#") || line.StartsWith("!") || line.StartsWith("//"))
        {
            return null;
        }

        // Strip inline comments
        int hashIdx = line.IndexOf('#');
        if (hashIdx >= 0) line = line.Substring(0, hashIdx).Trim();
        if (line.Length == 0) return null;

        // Hosts-file format: "0.0.0.0 example.com" or "127.0.0.1 example.com"
        string[] parts = line.Split((char[])null, StringSplitOptions.RemoveEmptyEntries);
        if (parts.Length >= 2 && (parts[0] == "0.0.0.0" || parts[0] == "127.0.0.1" || parts[0] == "::" || parts[0] == "::1"))
        {
            line = parts[1];
        }
        else if (parts.Length == 1)
        {
            line = parts[0];
        }
        else
        {
            return null;
        }

        // AdBlock / ABP format: ||example.com^ or *.example.com
        if (line.StartsWith("||")) line = line.Substring(2);
        if (line.StartsWith("*.")) line = line.Substring(2);
        int caretIdx = line.IndexOf('^');
        if (caretIdx >= 0) line = line.Substring(0, caretIdx);
        int slashIdx = line.IndexOf('/');
        if (slashIdx >= 0) line = line.Substring(0, slashIdx);

        line = line.Trim().Trim('.').ToLowerInvariant();
        if (line.Length < 3 || line.IndexOf('.') < 0) return null;
        if (line == "localhost" || line == "localhost.localdomain") return null;

        for (int i = 0; i < line.Length; i++)
        {
            char c = line[i];
            bool ok = (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-' || c == '.' || c == '_';
            if (!ok) return null;
        }
        return line;
    }

    public static void ReadHmsb(string path, HashSet<ulong> adult, HashSet<ulong> gambling, HashSet<ulong> malware)
    {
        byte[] data = File.ReadAllBytes(path);
        if (data.Length < 16 || data[0] != (byte)'H' || data[1] != (byte)'M' || data[2] != (byte)'S' || data[3] != (byte)'B')
        {
            throw new InvalidDataException("Existing file does not have HMSB magic header.");
        }
        ushort version = BitConverter.ToUInt16(data, 4);
        if (version != 1 && version != 2)
        {
            throw new InvalidDataException("Unsupported HMSB version: " + version);
        }
        int headerLen = version == 2 ? 20 : 16;
        if (data.Length < headerLen)
        {
            throw new InvalidDataException("Existing HMSB header truncated.");
        }
        uint adultCount = BitConverter.ToUInt32(data, 8);
        uint gamblingCount = BitConverter.ToUInt32(data, 12);
        uint malwareCount = version == 2 ? BitConverter.ToUInt32(data, 16) : 0;
        long expectedLen = (long)headerLen + ((long)adultCount + (long)gamblingCount + (long)malwareCount) * 8L;
        if (data.Length != expectedLen)
        {
            throw new InvalidDataException("Existing HMSB file size mismatch.");
        }
        int offset = headerLen;
        for (uint i = 0; i < adultCount; i++)
        {
            adult.Add(BitConverter.ToUInt64(data, offset));
            offset += 8;
        }
        for (uint i = 0; i < gamblingCount; i++)
        {
            gambling.Add(BitConverter.ToUInt64(data, offset));
            offset += 8;
        }
        for (uint i = 0; i < malwareCount; i++)
        {
            malware.Add(BitConverter.ToUInt64(data, offset));
            offset += 8;
        }
    }

    public static void WriteHmsbV2(string path, ulong[] adultSorted, ulong[] gamblingSorted, ulong[] malwareSorted)
    {
        string dir = Path.GetDirectoryName(path);
        if (!string.IsNullOrEmpty(dir))
        {
            Directory.CreateDirectory(dir);
        }
        using (var fs = new FileStream(path, FileMode.Create, FileAccess.Write, FileShare.None))
        using (var bw = new BinaryWriter(fs))
        {
            bw.Write((byte)'H');
            bw.Write((byte)'M');
            bw.Write((byte)'S');
            bw.Write((byte)'B');
            bw.Write((ushort)2);
            bw.Write((ushort)0);
            bw.Write((uint)adultSorted.Length);
            bw.Write((uint)gamblingSorted.Length);
            bw.Write((uint)malwareSorted.Length);
            for (int i = 0; i < adultSorted.Length; i++)
            {
                bw.Write(adultSorted[i]);
            }
            for (int i = 0; i < gamblingSorted.Length; i++)
            {
                bw.Write(gamblingSorted[i]);
            }
            for (int i = 0; i < malwareSorted.Length; i++)
            {
                bw.Write(malwareSorted[i]);
            }
        }
    }
}
"@
}

$adultSet = New-Object 'System.Collections.Generic.HashSet[UInt64]'
$gamblingSet = New-Object 'System.Collections.Generic.HashSet[UInt64]'
$malwareSet = New-Object 'System.Collections.Generic.HashSet[UInt64]'

if ($MergeExisting -and (Test-Path -LiteralPath $OutputPath)) {
    [HmdmSafetyHasherV2]::ReadHmsb($OutputPath, $adultSet, $gamblingSet, $malwareSet)
}

function Add-DomainListFile {
    param(
        [string]$Path,
        [System.Collections.Generic.HashSet[UInt64]]$TargetSet
    )
    if (-not (Test-Path -LiteralPath $Path)) {
        throw "Input domain list file not found: $Path"
    }
    foreach ($line in [System.IO.File]::ReadLines($Path)) {
        $norm = [HmdmSafetyHasherV2]::NormalizeDomainLine($line)
        if ($null -ne $norm) {
            [void]$TargetSet.Add([HmdmSafetyHasherV2]::HashHost($norm))
        }
    }
}

foreach ($p in $AdultListPath) {
    if (-not [string]::IsNullOrWhiteSpace($p)) {
        Add-DomainListFile -Path $p -TargetSet $adultSet
    }
}
foreach ($p in $GamblingListPath) {
    if (-not [string]::IsNullOrWhiteSpace($p)) {
        Add-DomainListFile -Path $p -TargetSet $gamblingSet
    }
}
foreach ($p in $MalwareListPath) {
    if (-not [string]::IsNullOrWhiteSpace($p)) {
        Add-DomainListFile -Path $p -TargetSet $malwareSet
    }
}

if ($adultSet.Count -eq 0 -and $gamblingSet.Count -eq 0 -and $malwareSet.Count -eq 0) {
    throw "No domains or existing hashes provided. Supply -AdultListPath / -GamblingListPath / -MalwareListPath (or -MergeExisting with an existing HMSB file)."
}

# Remove overlaps cleanly (Adult > Gambling > MalwarePhishing)
$gamblingSet.ExceptWith($adultSet)
$malwareSet.ExceptWith($adultSet)
$malwareSet.ExceptWith($gamblingSet)

[UInt64[]]$adultArr = New-Object 'UInt64[]' $adultSet.Count
$adultSet.CopyTo($adultArr)
[Array]::Sort($adultArr)

[UInt64[]]$gamblingArr = New-Object 'UInt64[]' $gamblingSet.Count
$gamblingSet.CopyTo($gamblingArr)
[Array]::Sort($gamblingArr)

[UInt64[]]$malwareArr = New-Object 'UInt64[]' $malwareSet.Count
$malwareSet.CopyTo($malwareArr)
[Array]::Sort($malwareArr)

[HmdmSafetyHasherV2]::WriteHmsbV2($OutputPath, $adultArr, $gamblingArr, $malwareArr)

if (-not [string]::IsNullOrWhiteSpace($EmitJsHashesJsonPath)) {
    $adultHex = @($adultArr | ForEach-Object { $_.ToString('x16') })
    $gamblingHex = @($gamblingArr | ForEach-Object { $_.ToString('x16') })
    $malwareHex = @($malwareArr | ForEach-Object { $_.ToString('x16') })
    $jsonObj = [ordered]@{
        format   = 'HMSB-v2-fnv1a64'
        adult    = $adultHex
        gambling = $gamblingHex
        malware  = $malwareHex
    }
    $jsonOut = $jsonObj | ConvertTo-Json -Depth 3
    $outDir = Split-Path -Parent $EmitJsHashesJsonPath
    if (-not [string]::IsNullOrWhiteSpace($outDir)) {
        New-Item -ItemType Directory -Force -Path $outDir | Out-Null
    }
    [System.IO.File]::WriteAllText($EmitJsHashesJsonPath, $jsonOut, [System.Text.UTF8Encoding]::new($false))
}

$sha256 = (Get-FileHash -LiteralPath $OutputPath -Algorithm SHA256).Hash.ToLowerInvariant()
$sizeBytes = (Get-Item -LiteralPath $OutputPath).Length

Write-Host "[OK] Built safety blocklist (HMSB v2): $OutputPath"
Write-Host "     Adult hashes    : $($adultArr.Length)"
Write-Host "     Gambling hashes : $($gamblingArr.Length)"
Write-Host "     Malware hashes  : $($malwareArr.Length)"
Write-Host "     Total size      : $sizeBytes bytes"
Write-Host "     SHA-256         : $sha256"
