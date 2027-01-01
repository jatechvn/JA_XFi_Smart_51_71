# Gives the VM's only audio output the name and the effect slots of an X-Fi.
# Reads and writes HKLM directly instead of using lib_install.ps1 wherever possible:
# the kit must not prepare its evidence with the code it is testing.

$script:RenderRoot = "SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render"
$script:AdapterName = "{b3f8fa53-0004-438e-9003-51a46e139bfc},6"
$script:EffectSet = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d}"
$script:LfxName = "$($script:EffectSet),1"
$script:GfxName = "$($script:EffectSet),2"
# Effects that come with Windows, so the audio engine can really load them
$script:DriverEffects = @{ Lfx = "{62DC1A93-AE24-464C-A43E-452F824C4250}"; Gfx = "{637C490D-EEE3-4C0A-973F-371958802DA2}" }
$script:UpdatedDriverEffects = @{ Lfx = "{C9453E73-8C5C-4463-9984-AF8BAB2F5447}"; Gfx = "{13AB3EBD-137E-4903-9D89-60BE8277FD17}" }

function Get-ActiveEndpointGuid {
    # With a second output the test tone could play on the wrong one.
    $active = @(Get-ChildItem -LiteralPath "HKLM:\$($script:RenderRoot)" | Where-Object { $_.GetValue("DeviceState") -eq 1 })
    if ($active.Count -ne 1) {
        throw "Expected exactly one active audio output, found $($active.Count). Give the VM one sound card and disable other outputs in mmsys.cpl."
    }
    return $active[0].PSChildName
}

function Test-IsFakeXFi {
    param([Parameter(Mandatory = $true)][string]$EndpointGuid)
    $properties = Get-Item -LiteralPath "HKLM:\$($script:RenderRoot)\$EndpointGuid\Properties"
    return "$($properties.GetValue($script:AdapterName))" -eq "Creative SB X-Fi"
}

function Write-EndpointValues {
    # A $null value deletes the entry. Asks only for the right to set values.
    param([string]$SubKey, [hashtable]$Values)
    $rights = [System.Security.AccessControl.RegistryRights]"QueryValues, SetValue"
    $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($SubKey, [Microsoft.Win32.RegistryKeyPermissionCheck]::ReadWriteSubTree, $rights)
    if (-not $key) { throw "Registry key not found: HKLM\$SubKey" }
    try {
        foreach ($name in $Values.Keys) {
            if ($null -eq $Values[$name]) { $key.DeleteValue($name, $false) } else { $key.SetValue($name, $Values[$name]) }
        }
    } finally {
        $key.Dispose()
    }
}

function Set-EndpointValues {
    # Where administrators may set values, the permissions stay untouched before the test.
    param([string]$SubKey, [hashtable]$Values)
    try {
        Write-EndpointValues -SubKey $SubKey -Values $Values
    } catch [System.Security.SecurityException], [System.UnauthorizedAccessException] {
        $before = (Get-Acl -LiteralPath "HKLM:\$SubKey").Sddl
        $owner, $dacl = [JaXfiNative.RegOwnershipHelper]::GetSecuritySnapshot($SubKey)
        [JaXfiNative.RegOwnershipHelper]::GrantAdminsFullControl($SubKey)
        try {
            Write-EndpointValues -SubKey $SubKey -Values $Values
        } finally {
            [JaXfiNative.RegOwnershipHelper]::RestoreSecurity($SubKey, $owner, $dacl)
        }
        $after = (Get-Acl -LiteralPath "HKLM:\$SubKey").Sddl
        # Not a setup problem but a finding: the installer restores permissions this way.
        if ($after -cne $before) { throw "FINDING: RestoreSecurity did not bring back the permissions of HKLM\$SubKey.`nBefore: $before`nAfter:  $after" }
    }
}

function Set-FakeXFi {
    # An X-Fi driver only fills slots 1 and 2. Windows ignores those as long as the newer
    # slots (5 and up, used by the HD Audio driver of a VM) exist, so these have to go.
    param([Parameter(Mandatory = $true)][string]$EndpointGuid)
    $fxSubKey = "$($script:RenderRoot)\$EndpointGuid\FxProperties"
    if (-not (Test-Path -LiteralPath "HKLM:\$fxSubKey")) { throw "This audio output has no FxProperties key, so it cannot stand in for an X-Fi." }
    $values = @{ $script:LfxName = $script:DriverEffects.Lfx; $script:GfxName = $script:DriverEffects.Gfx }
    foreach ($name in (Get-Item -LiteralPath "HKLM:\$fxSubKey").GetValueNames()) {
        # Entries above 100 are not slots: the real X-Fi driver has some of them too.
        if ($name -match "^$([regex]::Escape($script:EffectSet)),(\d+)$" -and [int]$Matches[1] -in 5..99) { $values[$name] = $null }
    }
    Set-EndpointValues -SubKey $fxSubKey -Values $values
    Set-EndpointValues -SubKey "$($script:RenderRoot)\$EndpointGuid\Properties" -Values @{ $script:AdapterName = "Creative SB X-Fi" }
}

function Set-UpdatedDriverEffects {
    # What a driver update does to a hooked endpoint
    param([Parameter(Mandatory = $true)][string]$EndpointGuid)
    Set-EndpointValues -SubKey "$($script:RenderRoot)\$EndpointGuid\FxProperties" -Values @{
        $script:LfxName = $script:UpdatedDriverEffects.Lfx; $script:GfxName = $script:UpdatedDriverEffects.Gfx
    }
}
