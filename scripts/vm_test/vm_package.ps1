# Finds, verifies and unpacks the All-in-One package under test.

function Find-TestPackage {
    param([Parameter(Mandatory = $true)][string]$Folder)
    $found = @(Get-ChildItem -LiteralPath $Folder -Filter "JA_XFi_Smart_51_71_AllInOne_v*.zip" -File)
    if ($found.Count -ne 1) { throw "Expected exactly one JA_XFi_Smart_51_71_AllInOne_v*.zip in $Folder, found $($found.Count). Use -PackageZip to name one." }
    return $found[0].FullName
}

function Assert-PackageHash {
    # A half-copied ZIP must not end up as a finding about the installer.
    param([Parameter(Mandatory = $true)][string]$ZipPath)
    $sumsPath = Join-Path (Split-Path -Parent $ZipPath) "SHA256SUMS.txt"
    if (-not (Test-Path -LiteralPath $sumsPath)) { throw "SHA256SUMS.txt is missing next to $ZipPath." }
    $hash = (Get-FileHash -LiteralPath $ZipPath -Algorithm SHA256).Hash
    $expectedLine = "$hash  $(Split-Path -Leaf $ZipPath)"
    if (@(Get-Content -LiteralPath $sumsPath | Where-Object { $_.Trim() -eq $expectedLine }).Count -ne 1) {
        throw "$ZipPath does not match SHA256SUMS.txt (its SHA-256 is $hash). Copy the package again."
    }
    return $hash
}

function Expand-TestPackage {
    param([string]$ZipPath, [string]$Destination)
    Expand-Archive -LiteralPath $ZipPath -DestinationPath $Destination
    $package = Join-Path $Destination ([System.IO.Path]::GetFileNameWithoutExtension($ZipPath))
    foreach ($file in "Install_AllInOne.cmd", "Uninstall_AllInOne.cmd", "scripts\lib_install.ps1") {
        if (-not (Test-Path -LiteralPath (Join-Path $package $file))) { throw "The package has no $file." }
    }
    return $package
}
