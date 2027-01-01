# Registry part of test_vm_kit.ps1: the fake endpoint, the recorded state and one install
# and uninstall with the real hook code, all on a private hive.
param([Parameter(Mandatory = $true)][string]$WorkDir)
$ErrorActionPreference = "Stop"

# Windows refuses permissions of their own for keys in a private hive, so they are only
# recorded here. Real permissions are what the kit checks in the virtual machine.
Add-Type -TypeDefinition @"
using System.Collections.Generic;
namespace JaXfiNative {
    public static class RegOwnershipHelper {
        public const string Open = "D:P(A;CI;KA;;;WD)", Locked = "D:P(A;CI;KR;;;WD)";
        public static Dictionary<string, string> Dacls = new Dictionary<string, string>();
        public static int Grants;
        public static string RestoreInstead = "";
        public static string GetDacl(string key) { return Dacls.ContainsKey(key) ? Dacls[key] : Open; }
        public static string[] GetSecuritySnapshot(string key) { return new string[] { "S-1-5-18", GetDacl(key) }; }
        public static void GrantAdminsFullControl(string key) { Grants++; Dacls[key] = Open; }
        public static void RestoreSecurity(string key, string owner, string dacl) { Dacls[key] = RestoreInstead == "" ? dacl : RestoreInstead; }
    }
}
"@
. (Join-Path $PSScriptRoot "test_private_hive.ps1")
Mount-PrivateHklm -HiveFile (Join-Path $WorkDir "kit.hiv")
. (Join-Path $PSScriptRoot "lib_install.ps1")
foreach ($part in "vm_endpoint", "vm_state", "vm_scenarios") { . (Join-Path $PSScriptRoot "vm_test\$part.ps1") }
$helper = [JaXfiNative.RegOwnershipHelper]

function Get-Acl { param([string]$LiteralPath) [PSCustomObject]@{ Sddl = "O:SYG:SY" + $helper::GetDacl($LiteralPath.Substring("HKLM:\".Length)) } }
$writeValues = ${function:Write-EndpointValues}
function Write-EndpointValues {
    param([string]$SubKey, [hashtable]$Values)
    if ($helper::GetDacl($SubKey) -eq $helper::Locked) { throw (New-Object System.Security.SecurityException "simulated: key is locked") }
    & $writeValues -SubKey $SubKey -Values $Values
}

$endpoint = "{11111111-2222-3333-4444-555555555555}"
$endpointSubKey = "$($script:RenderRoot)\$endpoint"
$fxSubKey = "$endpointSubKey\FxProperties"
$fxPath = "HKLM:\$fxSubKey"
$effects = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d}"
$formatName = "{f19f064d-082c-4e27-bc73-6882a1bb8e4c},0"

function Assert-Equal($Actual, $Expected, [string]$Case) {
    if ("$Actual" -cne "$Expected") { throw "${Case}:`n  expected $Expected`n  actual   $Actual" }
}
function Assert-Throws([scriptblock]$Action, [string]$Message, [string]$Case) {
    try { & $Action | Out-Null } catch {
        if ($_.Exception.Message -notlike "*$Message*") { throw "${Case}: wrong error: $($_.Exception.Message)" }
        return
    }
    throw "${Case}: no error"
}
function Write-Ok([string]$Case) { Write-Host "  OK: $Case" -ForegroundColor Green }

function Initialize-VmEndpoint {
    # The slots that Windows gives the HD Audio device of a VM
    if (Test-Path HKLM:\SOFTWARE) { Remove-Item HKLM:\SOFTWARE -Recurse -Force }
    New-Item $fxPath -Force | Out-Null
    New-Item "HKLM:\$endpointSubKey\Properties" -Force | Out-Null
    Set-ItemProperty "HKLM:\$endpointSubKey" -Name DeviceState -Value 1 -Type DWord
    New-ItemProperty "HKLM:\$endpointSubKey\Properties" -Name $script:AdapterName -Value "High Definition Audio Device" | Out-Null
    $format = New-Object byte[] 48; $format[10] = 2
    New-ItemProperty "HKLM:\$endpointSubKey\Properties" -Name $formatName -Value $format -PropertyType Binary | Out-Null
    $values = @{ 0 = "{00000000-0000-0000-0000-000000000000}"; 3 = "{5860E1C5-F95C-4a7a-8EC8-8AEF24F379A1}"
        5 = "{62dc1a93-ae24-464c-a43e-452f824c4250}"; 6 = "{637c490d-eee3-4c0a-973f-371958802da2}"; 196611 = "{579065E3-8E95-45a4-975E-05E0B00B2F6E}" }
    foreach ($id in $values.Keys) { New-ItemProperty $fxPath -Name "$effects,$id" -Value $values[$id] | Out-Null }
    New-ItemProperty $fxPath -Name "$effects,13" -Value @("{DA2C9ECE-7418-4906-B4FA-0A00B3EB88AA}") -PropertyType MultiString | Out-Null
    $helper::Dacls.Clear(); $helper::Grants = 0; $helper::RestoreInstead = ""
}
function Get-SlotIds { return (@((Get-Item $fxPath).GetValueNames() | ForEach-Object { [int]($_ -split ",")[1] } | Sort-Object) -join ",") }

Initialize-VmEndpoint
Assert-Equal (Get-ActiveEndpointGuid) $endpoint "active output"
Assert-Equal (Get-EndpointChannelCount -EndpointGuid $endpoint) 2 "channel count"
Assert-Equal (Get-RegistryValueMap -Path $fxPath)["$effects,13"] "MultiString:{DA2C9ECE-7418-4906-B4FA-0A00B3EB88AA}" "recorded value and kind"
Set-FakeXFi -EndpointGuid $endpoint
Assert-Equal (Get-SlotIds) "0,1,2,3,196611" "the newer effect slots are removed, everything else stays"
Assert-Equal (Get-ItemProperty $fxPath)."$effects,1" "{62DC1A93-AE24-464C-A43E-452F824C4250}" "LFX"
Assert-Equal (Get-ItemProperty $fxPath)."$effects,2" "{637C490D-EEE3-4C0A-973F-371958802DA2}" "GFX"
Assert-Equal (Test-IsXFiEndpoint -Props (Get-ItemProperty "HKLM:\$endpointSubKey\Properties")) $true "the installer takes it for an X-Fi"
Assert-Equal (Test-IsFakeXFi -EndpointGuid $endpoint) $true "the kit recognises its own endpoint"
Assert-Equal $helper::Grants 0 "permissions are not touched when writing is allowed"
Write-Ok "fake X-Fi endpoint"

Initialize-VmEndpoint
foreach ($key in $fxSubKey, "$endpointSubKey\Properties") { $helper::Dacls[$key] = $helper::Locked }
Set-FakeXFi -EndpointGuid $endpoint
Assert-Equal $helper::Grants 2 "both locked keys were opened"
Assert-Equal (Get-SlotIds) "0,1,2,3,196611" "slots of a locked key"
Assert-Equal (@($helper::Dacls.Values) -join " ") "$($helper::Locked) $($helper::Locked)" "permissions afterwards"
$helper::RestoreInstead = $helper::Open
Assert-Throws { Set-UpdatedDriverEffects -EndpointGuid $endpoint } "FINDING:" "permissions that do not come back"
Write-Ok "locked keys are opened, written and locked again"

Initialize-VmEndpoint
Remove-Item $fxPath
Assert-Throws { Set-FakeXFi -EndpointGuid $endpoint } "no FxProperties" "output without effects"
$second = "HKLM:\$($script:RenderRoot)\{99999999-2222-3333-4444-555555555555}"
New-Item $second -Force | Out-Null
Set-ItemProperty $second -Name DeviceState -Value 1 -Type DWord
Assert-Throws { Get-ActiveEndpointGuid } "found 2" "two active outputs"
Write-Ok "unsuitable outputs are refused"

# One round with the installer's own code. The expected result of both halves is known, so
# this shows that the kit's verdicts fit the values the installer really writes.
Initialize-VmEndpoint
Set-FakeXFi -EndpointGuid $endpoint
$helper::Dacls[$fxSubKey] = $helper::Locked
$backupDir = Join-Path $WorkDir "backup"
New-Item -ItemType Directory $backupDir | Out-Null
$childPath = "HKLM:\SOFTWARE\EqualizerAPO\Child APOs\$endpoint"
$script:EapoDir = $WorkDir; $script:ConfigPath = Join-Path $WorkDir "config.txt"; $script:TrayExe = Join-Path $WorkDir "tray.exe"
# The shared desktop folder cannot be looked up while HKLM is remapped.
function Get-ProductFiles { return @($script:TrayExe) }
# Autostart is read from the real user, who may have the product installed.
$clean = Get-TestState -EndpointGuid $endpoint
$clean.Autostart = ""
Assert-CleanStart -State $clean

$installText = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot "install.ps1"))
$installAst = [System.Management.Automation.Language.Parser]::ParseInput($installText, [ref]$null, [ref]$null)
$reader = $installAst.Find({ param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq "Read-EndpointFxSnapshot" }, $true)
. ([scriptblock]::Create($reader.Extent.Text))
Invoke-SafeFxHook -EndpointGuid $endpoint -BackupDir $backupDir `
    -ReadFx { Read-EndpointFxSnapshot -FxPath $fxPath } `
    -WriteFx { param($name, $value) Set-ItemProperty -Path $fxPath -Name $name -Value $value -Force } `
    -WriteChildApo { param($map) New-Item $childPath -Force | Out-Null; foreach ($e in $map.GetEnumerator()) { New-ItemProperty $childPath -Name $e.Key -Value $e.Value -Force | Out-Null } } `
    -ExportRegBackup { param($file) [System.IO.File]::WriteAllText($file, "REG") } `
    -GetSecurity { $helper::GetSecuritySnapshot($fxSubKey) } `
    -GrantAccess { $helper::GrantAdminsFullControl($fxSubKey) } `
    -RestoreSecurity { param($owner, $dacl) $helper::RestoreSecurity($fxSubKey, $owner, $dacl) } `
    -ReadFxValues { Read-RegistrySnapshot -Path $fxPath -Names @($script:PkeyLfx, $script:PkeyGfx) } `
    -ReadChildApo { param($names) Read-RegistrySnapshot -Path $childPath -Names $names } `
    -RestoreFx { param($snapshot) Restore-RegistrySnapshot -Path $fxPath -Snapshot $snapshot } `
    -RestoreChildApo { param($snapshot, $expected) Restore-RegistrySnapshot -Path $childPath -Snapshot $snapshot -Expected $expected } | Out-Null
$installed = Get-TestState -EndpointGuid $endpoint
Assert-Equal $installed.ActiveBackups 2 "journal and .reg are seen"
Assert-Throws { Assert-CleanStart -State $installed } "Go back to the VM snapshot" "a hooked output as starting point"

$packageDir = Join-Path $WorkDir "package"
New-Item -ItemType Directory (Join-Path $packageDir "payload") | Out-Null
[System.IO.File]::WriteAllText((Join-Path $packageDir "payload\xfi_smart_51_71.dll"), "DLL")
$registryChecks = "Equalizer APO is hooked in both slots", "The driver's own effects stay active (Child APOs)", "Other values of FxProperties", "Permissions of FxProperties"
$verdicts = @(Test-InstalledState -Before $clean -Now $installed -PackageDir $packageDir | Where-Object { $_.Name -in $registryChecks })
Assert-Equal (@($verdicts.Status) -join ",") "PASS,PASS,PASS,PASS" "verdicts after the real hook: $($verdicts.Detail)"

Restore-InstalledEndpointHooks -BackupDir $backupDir
$removed = Get-TestState -EndpointGuid $endpoint
$registryChecks = "The driver's effects are back in both slots", "Other values of FxProperties", "Permissions of FxProperties", "Child APOs are as before", "No backup is left active"
$verdicts = @(Test-RemovedState -Before $clean -Installed $installed -Now $removed | Where-Object { $_.Name -in $registryChecks })
Assert-Equal (@($verdicts.Status) -join ",") "PASS,PASS,PASS,PASS,PASS" "verdicts after the real unhook: $($verdicts.Detail)"
Write-Ok "recorded states and verdicts fit the installer's real hook and unhook"
