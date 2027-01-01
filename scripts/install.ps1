<#
.SYNOPSIS
    Installs, updates, or uninstalls Veysh on Windows without elevation.
    Defaults to %LOCALAPPDATA%\Programs\veysh\bin and updates User PATH safely.

.EXAMPLE
    .\scripts\install.ps1 -ReleaseDir .\dist
    .\scripts\install.ps1 -Archive .\veysh-v0.4.0-beta.1-x86_64-pc-windows-msvc.zip -Sha256File .\veysh.zip.sha256
    .\scripts\install.ps1 -Binary .\target\release\veysh.exe
    .\scripts\install.ps1 -Uninstall
#>

[CmdletBinding()]
param(
    [switch]$PrintTarget,
    [string]$Archive = "",
    [string]$Url = "",
    [string]$Sha256 = "",
    [string]$Sha256File = "",
    [string]$Sha256Url = "",
    [string]$ReleaseDir = "",
    [string]$Binary = "",
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\veysh\bin"),
    [switch]$NoModifyPath,
    [switch]$Uninstall
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

function Get-VeyshTarget {
    $rawArch = ""
    try {
        $rawArch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
    } catch {
        $rawArch = $env:PROCESSOR_ARCHITECTURE
    }
    switch -Regex ($rawArch) {
        "^(Arm64|ARM64)$" { return "aarch64-pc-windows-msvc" }
        "^(X64|AMD64)$" { return "x86_64-pc-windows-msvc" }
        default { throw "Unsupported Windows architecture: $rawArch" }
    }
}

function Test-Sha256File {
    param(
        [string]$FilePath,
        [string]$ExpectedHex
    )
    $expected = $ExpectedHex.Trim().ToLowerInvariant()
    if ($expected -notmatch '^[0-9a-f]{64}$') {
        throw "Expected SHA-256 digest must be 64 hex characters."
    }
    $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $FilePath).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "SHA-256 mismatch (expected $expected, got $actual). Aborting install."
    }
}

function Get-NormalizedDir {
    param([string]$DirPath)
    return $DirPath.Trim().TrimEnd('\', '/')
}

function Update-UserPath {
    [CmdletBinding(SupportsShouldProcess)]
    param(
        [string]$DirToManage,
        [ValidateSet("Add", "Remove")]
        [string]$Mode
    )
    $needle = Get-NormalizedDir $DirToManage
    $regKey = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
    if ($null -eq $regKey) {
        throw "Unable to open HKCU\Environment for safe User PATH update."
    }
    try {
        $rawValue = $regKey.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        if ($null -eq $rawValue) {
            $rawValue = ""
        }
        $existingKind = [Microsoft.Win32.RegistryValueKind]::ExpandString
        try {
            if ($null -ne $regKey.GetValue("Path")) {
                $existingKind = $regKey.GetValueKind("Path")
            }
        } catch {
            $existingKind = [Microsoft.Win32.RegistryValueKind]::ExpandString
        }

        $entries = @()
        foreach ($part in ($rawValue.ToString() -split ';')) {
            if (-not [string]::IsNullOrWhiteSpace($part)) {
                $entries += $part.Trim()
            }
        }

        $present = $false
        $filtered = @()
        foreach ($entry in $entries) {
            $norm = Get-NormalizedDir $entry
            if ([string]::Equals($norm, $needle, [System.StringComparison]::OrdinalIgnoreCase)) {
                $present = $true
                if ($Mode -eq "Add") {
                    $filtered += $entry
                }
            } else {
                $filtered += $entry
            }
        }

        if ($Mode -eq "Add") {
            if ($present) {
                Write-Output "User PATH already contains $DirToManage"
            } else {
                $filtered += $DirToManage
                $newValue = ($filtered -join ';')
                if ($PSCmdlet.ShouldProcess("HKCU\Environment\Path", "Add $DirToManage")) {
                    if ($rawValue.ToString().Contains('%') -or $existingKind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) {
                        $regKey.SetValue("Path", $newValue, [Microsoft.Win32.RegistryValueKind]::ExpandString)
                    } else {
                        [Environment]::SetEnvironmentVariable("Path", $newValue, "User")
                    }
                    Write-Output "Added $DirToManage to User PATH (restart open terminals to pick it up)"
                }
            }
            $sessionParts = @()
            if (-not [string]::IsNullOrWhiteSpace($env:PATH)) {
                $sessionParts = $env:PATH -split ';'
            }
            $inSession = $false
            foreach ($sp in $sessionParts) {
                if ([string]::Equals((Get-NormalizedDir $sp), $needle, [System.StringComparison]::OrdinalIgnoreCase)) {
                    $inSession = $true
                }
            }
            if (-not $inSession) {
                if ([string]::IsNullOrWhiteSpace($env:PATH)) {
                    $env:PATH = $DirToManage
                } else {
                    $env:PATH = "$DirToManage;$env:PATH"
                }
            }
        } else {
            if (-not $present) {
                Write-Output "User PATH does not contain $DirToManage"
            } else {
                $newValue = ($filtered -join ';')
                if ($PSCmdlet.ShouldProcess("HKCU\Environment\Path", "Remove $DirToManage")) {
                    if ($rawValue.ToString().Contains('%') -or $existingKind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) {
                        $regKey.SetValue("Path", $newValue, [Microsoft.Win32.RegistryValueKind]::ExpandString)
                    } else {
                        [Environment]::SetEnvironmentVariable("Path", $newValue, "User")
                    }
                    Write-Output "Removed $DirToManage from User PATH"
                }
            }
            if (-not [string]::IsNullOrWhiteSpace($env:PATH)) {
                $keptSession = @()
                foreach ($sp in ($env:PATH -split ';')) {
                    if (-not [string]::IsNullOrWhiteSpace($sp) -and -not [string]::Equals((Get-NormalizedDir $sp), $needle, [System.StringComparison]::OrdinalIgnoreCase)) {
                        $keptSession += $sp
                    }
                }
                $env:PATH = ($keptSession -join ';')
            }
        }
    } finally {
        $regKey.Dispose()
    }
}

$targetTriple = Get-VeyshTarget
$targetExe = Join-Path $InstallDir "veysh.exe"

if ($PrintTarget) {
    Write-Output "os=windows target=$targetTriple install_dir=$InstallDir"
    exit 0
}

if ($Uninstall) {
    if (Test-Path -LiteralPath $targetExe) {
        Remove-Item -LiteralPath $targetExe -Force
        Write-Output "Removed $targetExe"
    } else {
        Write-Output "Veysh is not installed at $targetExe"
    }
    if (Test-Path -LiteralPath $InstallDir -PathType Container) {
        $remaining = Get-ChildItem -LiteralPath $InstallDir -Force -ErrorAction SilentlyContinue
        if ($null -eq $remaining -or @($remaining).Count -eq 0) {
            Remove-Item -LiteralPath $InstallDir -Force
            $parentDir = Split-Path -Path $InstallDir -Parent
            if (-not [string]::IsNullOrWhiteSpace($parentDir) -and (Split-Path -Path $parentDir -Leaf) -eq "veysh") {
                $parentRemaining = Get-ChildItem -LiteralPath $parentDir -Force -ErrorAction SilentlyContinue
                if ($null -eq $parentRemaining -or @($parentRemaining).Count -eq 0) {
                    Remove-Item -LiteralPath $parentDir -Force
                }
            }
        }
    }
    if (-not $NoModifyPath) {
        Update-UserPath -DirToManage $InstallDir -Mode "Remove"
    }
    exit 0
}

$modeCount = 0
if (-not [string]::IsNullOrWhiteSpace($Archive)) { $modeCount++ }
if (-not [string]::IsNullOrWhiteSpace($Url)) { $modeCount++ }
if (-not [string]::IsNullOrWhiteSpace($ReleaseDir)) { $modeCount++ }
if (-not [string]::IsNullOrWhiteSpace($Binary)) { $modeCount++ }

if ($modeCount -ne 1) {
    throw "Specify exactly one of -Archive, -Url, -ReleaseDir, or -Binary."
}

$tmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("veysh-install-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $tmpDir | Out-Null

try {
    $binSource = ""

    if (-not [string]::IsNullOrWhiteSpace($ReleaseDir)) {
        if (-not (Test-Path -LiteralPath $ReleaseDir -PathType Container)) {
            throw "Release directory not found: $ReleaseDir"
        }
        $match = Get-ChildItem -LiteralPath $ReleaseDir -Filter "veysh-*-$targetTriple.zip" -File | Select-Object -First 1
        if ($null -eq $match) {
            throw "No release archive matching *-$targetTriple.zip found in $ReleaseDir"
        }
        $Archive = $match.FullName
        if ([string]::IsNullOrWhiteSpace($Sha256) -and [string]::IsNullOrWhiteSpace($Sha256File) -and [string]::IsNullOrWhiteSpace($Sha256Url)) {
            $sidecar = "$Archive.sha256"
            $sumsFile = Join-Path $ReleaseDir "SHA256SUMS.txt"
            if (Test-Path -LiteralPath $sidecar -PathType Leaf) {
                $Sha256File = $sidecar
            } elseif (Test-Path -LiteralPath $sumsFile -PathType Leaf) {
                $archiveName = Split-Path -Path $Archive -Leaf
                foreach ($line in (Get-Content -LiteralPath $sumsFile)) {
                    $parts = $line.Trim() -split '\s+'
                    if ($parts.Length -ge 2 -and ($parts[1] -eq $archiveName -or $parts[1] -eq "*$archiveName")) {
                        $Sha256 = $parts[0]
                        break
                    }
                }
                if ([string]::IsNullOrWhiteSpace($Sha256)) {
                    throw "No checksum entry for $archiveName in $sumsFile"
                }
            } else {
                throw "No checksum file ($sidecar or $sumsFile) found in $ReleaseDir"
            }
        }
    }

    if (-not [string]::IsNullOrWhiteSpace($Binary)) {
        if (-not (Test-Path -LiteralPath $Binary -PathType Leaf)) {
            throw "Binary not found: $Binary"
        }
        if (-not [string]::IsNullOrWhiteSpace($Sha256File)) {
            $expected = ((Get-Content -LiteralPath $Sha256File -TotalCount 1).Trim() -split '\s+')[0]
            Test-Sha256File -FilePath $Binary -ExpectedHex $expected
        } elseif (-not [string]::IsNullOrWhiteSpace($Sha256)) {
            Test-Sha256File -FilePath $Binary -ExpectedHex $Sha256
        }
        $binSource = $Binary
    } else {
        if ([string]::IsNullOrWhiteSpace($Sha256) -and [string]::IsNullOrWhiteSpace($Sha256File) -and [string]::IsNullOrWhiteSpace($Sha256Url)) {
            throw "Checksum verification is mandatory (-Sha256, -Sha256File, or -Sha256Url)."
        }

        $archivePath = $Archive
        if (-not [string]::IsNullOrWhiteSpace($Url)) {
            if (-not $Url.StartsWith("https://", [System.StringComparison]::OrdinalIgnoreCase)) {
                throw "Only https:// URLs are permitted."
            }
            $archivePath = Join-Path $tmpDir "veysh.zip"
            Invoke-WebRequest -Uri $Url -OutFile $archivePath -UseBasicParsing
        }

        if (-not (Test-Path -LiteralPath $archivePath -PathType Leaf)) {
            throw "Archive not found: $archivePath"
        }

        $expected = ""
        if (-not [string]::IsNullOrWhiteSpace($Sha256Url)) {
            if (-not $Sha256Url.StartsWith("https://", [System.StringComparison]::OrdinalIgnoreCase)) {
                throw "Only https:// URLs are permitted for checksums."
            }
            $sumPath = Join-Path $tmpDir "veysh.sha256"
            Invoke-WebRequest -Uri $Sha256Url -OutFile $sumPath -UseBasicParsing
            $expected = ((Get-Content -LiteralPath $sumPath -TotalCount 1).Trim() -split '\s+')[0]
        } elseif (-not [string]::IsNullOrWhiteSpace($Sha256File)) {
            $expected = ((Get-Content -LiteralPath $Sha256File -TotalCount 1).Trim() -split '\s+')[0]
        } else {
            $expected = $Sha256
        }

        Test-Sha256File -FilePath $archivePath -ExpectedHex $expected

        # Validate zip entries against path traversal before extracting.
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $zip = [System.IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $archivePath).Path)
        try {
            foreach ($entry in $zip.Entries) {
                $name = $entry.FullName
                if ($name.StartsWith("/") -or $name.StartsWith("\") -or $name -match '^[A-Za-z]:' -or $name -match '(^|[\\/])\.\.([\\/]|$)') {
                    throw "Unsafe path inside archive: $name"
                }
            }
        } finally {
            $zip.Dispose()
        }

        $extractDir = Join-Path $tmpDir "extract"
        Expand-Archive -LiteralPath $archivePath -DestinationPath $extractDir -Force

        $bin = Get-ChildItem -Path $extractDir -Filter "veysh.exe" -Recurse -File | Select-Object -First 1
        if ($null -eq $bin) {
            throw "veysh.exe not found inside archive."
        }
        $binSource = $bin.FullName
    }

    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null

    $oldVer = ""
    if (Test-Path -LiteralPath $targetExe -PathType Leaf) {
        try {
            $oldOut = (& $targetExe --version 2>$null | Select-Object -First 1)
            if ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace($oldOut)) {
                $oldParts = $oldOut.ToString().Trim() -split '\s+'
                if ($oldParts.Length -ge 2) {
                    $oldVer = $oldParts[1]
                }
            }
        } catch {
            $oldVer = ""
        }
    }

    # Stage with .exe extension on the same volume so PowerShell can smoke-test it before swapping.
    $stagedExe = Join-Path $InstallDir "veysh.staging.exe"
    $backupExe = "$targetExe.old"
    Copy-Item -LiteralPath $binSource -Destination $stagedExe -Force

    # Verify staged binary executes before replacing existing install.
    $newVerOut = (& $stagedExe --version 2>$null | Select-Object -First 1)
    if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($newVerOut)) {
        Remove-Item -LiteralPath $stagedExe -Force -ErrorAction SilentlyContinue
        throw "Staged binary failed to execute on Windows ($targetTriple)."
    }
    $newVer = $newVerOut.ToString().Trim()

    if (Test-Path -LiteralPath $backupExe -PathType Leaf) {
        Remove-Item -LiteralPath $backupExe -Force -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $targetExe -PathType Leaf) {
        Move-Item -LiteralPath $targetExe -Destination $backupExe -Force
    }
    Move-Item -LiteralPath $stagedExe -Destination $targetExe -Force
    if (Test-Path -LiteralPath $backupExe -PathType Leaf) {
        Remove-Item -LiteralPath $backupExe -Force -ErrorAction SilentlyContinue
    }

    if (-not [string]::IsNullOrWhiteSpace($oldVer)) {
        Write-Output "Updated Veysh from $oldVer to $newVer at $targetExe"
    } else {
        Write-Output "Installed $newVer to $targetExe ($targetTriple)"
    }

    if (-not $NoModifyPath) {
        Update-UserPath -DirToManage $InstallDir -Mode "Add"
    }

    Write-Output "Ready! Open any terminal and run 'veysh' to launch."
    Write-Output "To uninstall: .\scripts\install.ps1 -Uninstall -InstallDir `"$InstallDir`""
} finally {
    if (Test-Path -LiteralPath $tmpDir) {
        Remove-Item -LiteralPath $tmpDir -Recurse -Force
    }
}