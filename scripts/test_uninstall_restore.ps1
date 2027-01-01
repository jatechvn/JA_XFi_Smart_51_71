# Offline regression test for Restore-InstalledEndpointHooks, run by test_installer_logic.ps1.
# HKLM is remapped for THIS PROCESS ONLY to a private hive file, and the ACL helper is a
# recording stand-in, so the machine's Registry is never opened for writing.
param([Parameter(Mandatory = $true)][string]$WorkDir)
$ErrorActionPreference = "Stop"

Add-Type -TypeDefinition @"
using System;
namespace JaXfiNative {
    public static class RegOwnershipHelper {
        public static string Owner, Dacl;
        public static bool FailRestore;
        public static string[] GetSecuritySnapshot(string key) { return new string[] { Owner, Dacl }; }
        public static void GrantAdminsFullControl(string key) { Owner = "S-1-5-32-544"; Dacl = "D:PAI(A;OICI;KA;;;BA)(A;CI;KA;;;SY)"; }
        public static void RestoreSecurity(string key, string owner, string dacl) {
            if (FailRestore) throw new Exception("simulated stop before the ACL restore");
            Owner = owner; Dacl = dacl;
        }
    }
}
"@
. (Join-Path $PSScriptRoot "test_private_hive.ps1")
Mount-PrivateHklm -HiveFile (Join-Path $WorkDir "test.hiv")

. (Join-Path $PSScriptRoot "lib_install.ps1")
$acl = [JaXfiNative.RegOwnershipHelper]
$endpoint = "{11111111-2222-3333-4444-555555555555}"
$renderRoot = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render"
$endpointPath = "$renderRoot\$endpoint"
$fxPath = "$endpointPath\FxProperties"
$childPath = "HKLM:\SOFTWARE\EqualizerAPO\Child APOs\$endpoint"
$backupDir = Join-Path $WorkDir "backup"
$originalDacl = "D:PAI(A;CI;KA;;;SY)(A;CI;KR;;;BA)"

function Set-FxValue([string]$Name, [string]$Value) {
    New-ItemProperty -LiteralPath $fxPath -Name $Name -Value $Value -PropertyType String -Force | Out-Null
}
# Writes what a completed install leaves behind: hook, Child APOs, .reg and journal.
function Initialize-InstalledEndpoint {
    if (Test-Path HKLM:\SOFTWARE) { Remove-Item HKLM:\SOFTWARE -Recurse -Force }
    if (Test-Path -LiteralPath $backupDir) { Remove-Item -LiteralPath $backupDir -Recurse -Force }
    New-Item -ItemType Directory -Path $backupDir | Out-Null
    New-Item $fxPath -Force | Out-Null
    New-Item "$endpointPath\Properties" -Force | Out-Null
    New-ItemProperty -LiteralPath "$endpointPath\Properties" -Name "{b3f8fa53-0004-438e-9003-51a46e139bfc},6" -Value "Creative SB X-Fi" | Out-Null
    Set-FxValue $script:PkeyLfx "{OLD-LFX}"
    Set-FxValue $script:PkeyGfx "{OLD-GFX}"
    $acl::Owner = "S-1-5-18"; $acl::Dacl = $originalDacl; $acl::FailRestore = $false

    $journal = [PSCustomObject]@{
        EndpointGuid = $endpoint; HasLfx = $true; Lfx = "{OLD-LFX}"; HasGfx = $true; Gfx = "{OLD-GFX}"
        HasSfx = $false; Sfx = ""; HasMfx = $false; Mfx = ""; HasEfx = $false; Efx = ""
        OriginalOwnerSid = $acl::Owner; OriginalDaclSddl = $acl::Dacl
        FxSnapshot = Read-RegistrySnapshot -Path $fxPath -Names @($script:PkeyLfx, $script:PkeyGfx)
        ChildSnapshot = $null
    }
    $childValues = Get-ManagedChildApoValues $journal
    $journal.ChildSnapshot = Read-RegistrySnapshot -Path $childPath -Names @($childValues.Keys)
    $name = "backup_Creative_SB_X-Fi_$endpoint"
    [IO.File]::WriteAllText((Join-Path $backupDir "$name.json"), ($journal | ConvertTo-Json -Depth 8))
    [IO.File]::WriteAllText((Join-Path $backupDir "$name.reg"), "REG")

    New-Item $childPath -Force | Out-Null
    foreach ($e in $childValues.GetEnumerator()) { New-ItemProperty -LiteralPath $childPath -Name $e.Key -Value $e.Value | Out-Null }
    Set-FxValue $script:PkeyLfx $script:EapoLfxClsid
    Set-FxValue $script:PkeyGfx $script:EapoGfxClsid
}
function Assert-Endpoint([string]$Case, [string]$Lfx, [string]$Gfx, [bool]$ChildPresent, [bool]$Archived = $true) {
    $fx = Get-ItemProperty -LiteralPath $fxPath
    $isArchived = @(Get-ChildItem $backupDir -Filter "backup_*").Count -eq 0 -and @(Get-ChildItem $backupDir -Filter "archived_*").Count -eq 2
    $state = "LFX=$($fx.($script:PkeyLfx)) GFX=$($fx.($script:PkeyGfx)) child=$(Test-Path -LiteralPath $childPath) archived=$isArchived ACL=$($acl::Owner) $($acl::Dacl)"
    $want = "LFX=$Lfx GFX=$Gfx child=$ChildPresent archived=$Archived ACL=S-1-5-18 $originalDacl"
    if ($state -ne $want) { throw "${Case}:`n  expected $want`n  actual   $state" }
    Write-Host "  OK: $Case" -ForegroundColor Green
}

Initialize-InstalledEndpoint
Restore-InstalledEndpointHooks -BackupDir $backupDir
Assert-Endpoint "normal uninstall restores the endpoint and archives its backup" "{OLD-LFX}" "{OLD-GFX}" $false

# Same endpoint, new driver: an uninstall without a journal must not write old values back
Set-FxValue $script:PkeyLfx "{NEW-LFX}"; Set-FxValue $script:PkeyGfx "{NEW-GFX}"
Restore-InstalledEndpointHooks -BackupDir $backupDir
Assert-Endpoint "archived backup is never applied to a newer driver" "{NEW-LFX}" "{NEW-GFX}" $false

# Set-ItemProperty keeps the value kind, so a hooked slot can be REG_EXPAND_SZ
Initialize-InstalledEndpoint
New-ItemProperty -LiteralPath $fxPath -Name $script:PkeyLfx -Value $script:EapoLfxClsid -PropertyType ExpandString -Force | Out-Null
Restore-InstalledEndpointHooks -BackupDir $backupDir
Assert-Endpoint "a hooked REG_EXPAND_SZ slot is restored before its backup is archived" "{OLD-LFX}" "{OLD-GFX}" $false

Initialize-InstalledEndpoint
$acl::GrantAdminsFullControl("")
Restore-InstalledEndpointHooks -BackupDir $backupDir
Assert-Endpoint "ACL left open by a killed install returns to the journaled ACL" "{OLD-LFX}" "{OLD-GFX}" $false

Initialize-InstalledEndpoint
$acl::FailRestore = $true
$stopped = $false
try { Restore-InstalledEndpointHooks -BackupDir $backupDir } catch {
    if ($_.Exception.Message -notmatch "simulated stop") { throw }
    $stopped = $true
}
if (-not $stopped) { throw "Test setup failed: the first uninstall should stop." }
$acl::FailRestore = $false
Restore-InstalledEndpointHooks -BackupDir $backupDir
Assert-Endpoint "uninstall stopped before the ACL restore finishes on the next run" "{OLD-LFX}" "{OLD-GFX}" $false

Initialize-InstalledEndpoint
Set-FxValue $script:PkeyLfx "{NEW-LFX}"; Set-FxValue $script:PkeyGfx "{NEW-GFX}"
Restore-InstalledEndpointHooks -BackupDir $backupDir
Assert-Endpoint "driver replaced the hook: its values stay, our Child APOs are removed" "{NEW-LFX}" "{NEW-GFX}" $false

# Child APOs are written before the hook, so a killed install can leave them alone
Initialize-InstalledEndpoint
Set-FxValue $script:PkeyLfx "{OLD-LFX}"; Set-FxValue $script:PkeyGfx "{OLD-GFX}"
Restore-InstalledEndpointHooks -BackupDir $backupDir
Assert-Endpoint "install killed before the hook: its Child APOs are removed" "{OLD-LFX}" "{OLD-GFX}" $false

Initialize-InstalledEndpoint
Remove-Item -LiteralPath $endpointPath -Recurse -Force
Restore-InstalledEndpointHooks -BackupDir $backupDir
if ((Test-Path -LiteralPath $childPath) -or (Test-Path -LiteralPath $endpointPath) -or @(Get-ChildItem $backupDir -Filter "backup_*").Count -ne 0) {
    throw "An endpoint removed with its driver must not leave Child APOs or an active backup."
}
Write-Host "  OK: endpoint removed with its driver: its Child APOs are removed" -ForegroundColor Green

Initialize-InstalledEndpoint
Set-FxValue $script:PkeyLfx "{NEW-LFX}"; Set-FxValue $script:PkeyGfx "{NEW-GFX}"; Set-FxValue $script:PkeySfx $script:EapoLfxClsid
Restore-InstalledEndpointHooks -BackupDir $backupDir
Assert-Endpoint "EAPO moved to another slot: its Child APOs are left alone" "{NEW-LFX}" "{NEW-GFX}" $true

# A hook without a journal (older release, or made by the user) must be reported
Initialize-InstalledEndpoint
Remove-Item -LiteralPath $backupDir -Recurse -Force
New-Item -ItemType Directory -Path $backupDir | Out-Null
$headphones = "$renderRoot\{99999999-2222-3333-4444-555555555555}"
New-Item "$headphones\FxProperties" -Force | Out-Null
New-Item "$headphones\Properties" -Force | Out-Null
New-ItemProperty -LiteralPath "$headphones\Properties" -Name "{b3f8fa53-0004-438e-9003-51a46e139bfc},6" -Value "USB Headphones" | Out-Null
New-ItemProperty -LiteralPath "$headphones\FxProperties" -Name $script:PkeyLfx -Value $script:EapoLfxClsid | Out-Null
Restore-InstalledEndpointHooks -BackupDir $backupDir
$reported = @(Get-HookedXFiEndpoint)
if ($reported.Count -ne 1 -or $reported[0] -ne $endpoint) { throw "Expected only the X-Fi endpoint to be reported, got: $($reported -join ', ')" }
Initialize-InstalledEndpoint
Restore-InstalledEndpointHooks -BackupDir $backupDir
if (@(Get-HookedXFiEndpoint).Count -ne 0) { throw "A restored endpoint must not be reported as hooked." }
Write-Host "  OK: an X-Fi hook without a journal is reported; other devices and restored endpoints are not" -ForegroundColor Green
