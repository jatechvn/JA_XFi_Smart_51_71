# Records what an installation touches and judges it after installing and uninstalling.
# PASS / FAIL are verdicts. CHECK means the kit could not decide, KNOWN is a documented bug.

$script:EapoLfx = "{EACD2258-FCAC-4FF4-B36D-419E924A6D79}"
$script:EapoGfx = "{EC1CC9CE-FAED-4822-828A-82A81A6F018F}"
$script:EapoDir = "C:\Program Files\EqualizerAPO"
$script:TrayExe = "C:\Program Files\JA_XFi_Smart_51_71\xfi_smart_tray.exe"
$script:ConfigPath = Join-Path $script:EapoDir "config\config.txt"

function Get-ProductFiles {
    $shortcut = "JA X-Fi Smart 5.1-7.1"
    return @(
        (Join-Path $script:EapoDir "VSTPlugins\xfi_smart_51_71.dll")
        (Join-Path $script:EapoDir "config\xfi_auto_51_71.txt")
        $script:TrayExe
        (Join-Path ([Environment]::GetFolderPath("CommonDesktopDirectory")) "$shortcut.lnk")
        (Join-Path ([Environment]::GetFolderPath("CommonPrograms")) "$shortcut\$shortcut.lnk")
    )
}

function Get-RegistryValueMap {
    # Name -> "Kind:content", or $null if the key does not exist
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    $key = Get-Item -LiteralPath $Path
    try {
        $map = [ordered]@{}
        foreach ($name in $key.GetValueNames() | Sort-Object) {
            $value = $key.GetValue($name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            $text = if ($value -is [byte[]]) { [Convert]::ToBase64String($value) } else { @($value) -join "|" }
            $map[$name] = "$($key.GetValueKind($name)):$text"
        }
        return $map
    } finally {
        $key.Dispose()
    }
}

function Get-TestState {
    param([Parameter(Mandatory = $true)][string]$EndpointGuid)
    $fxPath = "HKLM:\$($script:RenderRoot)\$EndpointGuid\FxProperties"
    $run = Get-Item -LiteralPath "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -ErrorAction SilentlyContinue
    $session = (Get-Process -Id $PID).SessionId
    return [PSCustomObject]@{
        Effects       = Get-RegistryValueMap -Path $fxPath
        Security      = (Get-Acl -LiteralPath $fxPath).Sddl
        ChildApos     = Get-RegistryValueMap -Path "HKLM:\SOFTWARE\EqualizerAPO\Child APOs\$EndpointGuid"
        Config        = if (Test-Path -LiteralPath $script:ConfigPath) { [Convert]::ToBase64String([System.IO.File]::ReadAllBytes($script:ConfigPath)) } else { $null }
        Files         = @(Get-ProductFiles | Where-Object { Test-Path -LiteralPath $_ })
        ActiveBackups = @(Get-ChildItem -Path (Join-Path $script:EapoDir "backup") -Filter "backup_*" -ErrorAction SilentlyContinue).Count
        Autostart     = if ($run) { "$($run.GetValue('JA_XFi_Smart_51_71'))" } else { "" }
        TrayRunning   = @(Get-Process -Name "xfi_smart_tray" -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $session -and $_.Path -eq $script:TrayExe }).Count -gt 0
        Audio         = "$((Get-Service -Name Audiosrv).Status)"
    }
}

function New-Check {
    param([string]$Name, [bool]$Ok, [string]$Detail, [string]$Otherwise = "FAIL")
    return [PSCustomObject]@{ Status = if ($Ok) { "PASS" } else { $Otherwise }; Name = $Name; Detail = if ($Ok) { "" } else { $Detail } }
}

function Get-MapDifference {
    param($Before, $Now)
    if ($null -eq $Before -and $null -eq $Now) { return @() }
    if ($null -eq $Before) { return @("the key was created") }
    if ($null -eq $Now) { return @("the key is gone") }
    foreach ($name in @($Before.Keys) + @($Now.Keys) | Select-Object -Unique) {
        $old = if ($Before.Contains($name)) { $Before[$name] } else { "(absent)" }
        $new = if ($Now.Contains($name)) { $Now[$name] } else { "(absent)" }
        if ($old -cne $new) { "$name was $old, is $new" }
    }
}

function Get-EffectClsid {
    param($State, [string]$Name)
    if ($null -eq $State.Effects -or -not $State.Effects.Contains($Name)) { return "" }
    return ($State.Effects[$Name] -split ":", 2)[1]
}

function Get-SlotEntries {
    param($State)
    $slots = [ordered]@{}
    foreach ($name in $script:LfxName, $script:GfxName) {
        if ($null -ne $State.Effects -and $State.Effects.Contains($name)) { $slots[$name] = $State.Effects[$name] }
    }
    return $slots
}

function Get-AccessSummary {
    # Owner and entries without the "inherited" mark and without their order
    param([string]$Sddl)
    $descriptor = New-Object System.Security.AccessControl.RawSecurityDescriptor($Sddl)
    $entries = foreach ($ace in $descriptor.DiscretionaryAcl) {
        $flags = [int]$ace.AceFlags -band -bnot [int][System.Security.AccessControl.AceFlags]::Inherited
        "$($ace.AceType) $($ace.AccessMask) $flags $($ace.SecurityIdentifier)"
    }
    return "$($descriptor.Owner); " + (($entries | Sort-Object) -join "; ")
}

function Test-Permissions {
    param($Before, $Now)
    $detail = "before: $($Before.Security)`n      now:    $($Now.Security)"
    if ($Before.Security -ceq $Now.Security) { return New-Check "Permissions of FxProperties" $true }
    $same = (Get-AccessSummary $Before.Security) -ceq (Get-AccessSummary $Now.Security)
    $otherwise = if ($same) { "CHECK" } else { "FAIL" }
    $note = if ($same) { "same access, but the inheritance marks changed; " } else { "" }
    return New-Check "Permissions of FxProperties" $false ($note + $detail) $otherwise
}

function Test-OtherEffectValues {
    # Windows may rewrite settings of its own effects at any time, so for values outside
    # the effect slots only a loss counts.
    param($Before, $Now, [string[]]$Ignore)
    $problems = @(foreach ($name in $Before.Effects.Keys | Where-Object { $_ -notin $Ignore }) {
        $isLost = $null -eq $Now.Effects -or -not $Now.Effects.Contains($name)
        if ($isLost) { "$name is gone" }
        elseif ($name.StartsWith($script:EffectSet) -and $Now.Effects[$name] -cne $Before.Effects[$name]) { "$name was $($Before.Effects[$name]), is $($Now.Effects[$name])" }
    })
    if ($null -ne $Now.Effects) {
        $problems += @($Now.Effects.Keys | Where-Object { $_.StartsWith($script:EffectSet) -and $_ -notin $Ignore -and -not $Before.Effects.Contains($_) } | ForEach-Object { "$_ is new" })
    }
    return New-Check "Other values of FxProperties" ($problems.Count -eq 0) ($problems -join "; ")
}

function ConvertFrom-ConfigText {
    # Latin-1 maps every byte to one character, so comparing text compares bytes.
    param([string]$Base64)
    return [System.Text.Encoding]::GetEncoding(28591).GetString([Convert]::FromBase64String($Base64))
}

function Get-StoredOriginalConfig {
    # Base64 of the default configuration that the installer keeps inside its block
    param($Installed)
    if ($Installed.Config -and (ConvertFrom-ConfigText $Installed.Config) -cmatch '(?m)^# JA_XFi_Original=(\S+)\r?$') { return $Matches[1] }
    return $null
}

function Test-InstalledState {
    param($Before, $Now, [string]$PackageDir)
    $lfx = Get-EffectClsid $Now $script:LfxName; $gfx = Get-EffectClsid $Now $script:GfxName
    New-Check "Equalizer APO is hooked in both slots" ($lfx -eq $script:EapoLfx -and $gfx -eq $script:EapoGfx) "LFX=$lfx GFX=$gfx"

    $driverLfx = "String:$(Get-EffectClsid $Before $script:LfxName)"; $driverGfx = "String:$(Get-EffectClsid $Before $script:GfxName)"
    $expected = @{ $script:LfxName = $driverLfx; $script:GfxName = $driverGfx; PreMixChild = $driverLfx; PostMixChild = $driverGfx }
    $wrong = @(foreach ($name in $expected.Keys) {
        $actual = if ($Now.ChildApos -and $Now.ChildApos.Contains($name)) { $Now.ChildApos[$name] } else { "(absent)" }
        if ($actual -ne $expected[$name]) { "$name is $actual, expected $($expected[$name])" }
    })
    New-Check "The driver's own effects stay active (Child APOs)" ($wrong.Count -eq 0) ($wrong -join "; ")
    Test-OtherEffectValues $Before $Now @($script:LfxName, $script:GfxName)
    Test-Permissions $Before $Now

    $missing = @(Get-ProductFiles | Where-Object { $_ -notin $Now.Files })
    New-Check "All files are installed" ($missing.Count -eq 0) "missing: $($missing -join ', ')"
    $dll = Join-Path $script:EapoDir "VSTPlugins\xfi_smart_51_71.dll"
    $packagedDll = Join-Path $PackageDir "payload\xfi_smart_51_71.dll"
    $isSameDll = (Test-Path -LiteralPath $dll) -and (Get-FileHash -LiteralPath $dll).Hash -eq (Get-FileHash -LiteralPath $packagedDll).Hash
    New-Check "The plugin is the one from the package" $isSameDll "the DLL is missing or has other content"

    $text = if ($Now.Config) { ConvertFrom-ConfigText $Now.Config } else { "" }
    $includes = [regex]::Matches($text, '(?m)^Include: xfi_auto_51_71\.txt\r?$').Count
    New-Check "config.txt loads the plugin rule once" ($includes -eq 1) "the Include line appears $includes times"
    $stored = Get-StoredOriginalConfig $Now
    if ($Before.Config) {
        $isKept = $text.StartsWith((ConvertFrom-ConfigText $Before.Config), [StringComparison]::Ordinal) -or $stored -ceq $Before.Config
        New-Check "The user's config.txt is kept" $isKept "the earlier text is neither in front of the installer's block nor stored in it"
    } else {
        New-Check "The default config.txt of Equalizer APO is stored" ($null -ne $stored) "this run installed Equalizer APO, and its default file is not in the block; compare config.txt by hand" "CHECK"
    }
    New-Check "Tray is running in this session" $Now.TrayRunning "no xfi_smart_tray.exe from $script:TrayExe"
    New-Check "Tray starts with this user's Windows session" ($Now.Autostart -eq "`"$script:TrayExe`"") "HKCU Run entry: '$($Now.Autostart)'"
    New-Check "Windows Audio is running" ($Now.Audio -eq "Running") "Audiosrv is $($Now.Audio)"
}

function Test-ProductIsGone {
    param($Now)
    New-Check "All files are removed" ($Now.Files.Count -eq 0) "left: $($Now.Files -join ', ')"
    New-Check "Tray is closed" (-not $Now.TrayRunning) "xfi_smart_tray.exe is still running"
    New-Check "Autostart is removed" ($Now.Autostart -eq "") "HKCU Run entry: '$($Now.Autostart)'"
    New-Check "No backup is left active" ($Now.ActiveBackups -eq 0) "$($Now.ActiveBackups) backup_* files would be reused by the next installation"
    New-Check "Windows Audio is running" ($Now.Audio -eq "Running") "Audiosrv is $($Now.Audio)"
}

function Test-ConfigIsRestored {
    param($Before, $Installed, $Now)
    # Equalizer APO itself is left installed. If this run installed it, its default file counts.
    $expected = if ($Before.Config) { $Before.Config } else { Get-StoredOriginalConfig $Installed }
    $actual = if ($Now.Config) { ConvertFrom-ConfigText $Now.Config } else { "(missing)" }
    $otherwise = if ($null -eq $expected) { "CHECK" } else { "FAIL" }
    New-Check "config.txt is byte for byte as before" ($null -ne $expected -and $Now.Config -ceq $expected) "now: $actual" $otherwise
}

function Test-RemovedState {
    param($Before, $Installed, $Now)
    $slots = @(Get-MapDifference (Get-SlotEntries $Before) (Get-SlotEntries $Now))
    New-Check "The driver's effects are back in both slots" ($slots.Count -eq 0) ($slots -join "; ")
    Test-OtherEffectValues $Before $Now @($script:LfxName, $script:GfxName)
    Test-Permissions $Before $Now
    $child = @(Get-MapDifference $Before.ChildApos $Now.ChildApos)
    New-Check "Child APOs are as before" ($child.Count -eq 0) ($child -join "; ")
    Test-ConfigIsRestored $Before $Installed $Now
    Test-ProductIsGone $Now
}

function Test-DriverUpdateState {
    # After an update and a new hook made by the user, either that hook or the new driver's
    # effects may be active. Effects of the old driver must not come back.
    param($Before, $Installed, $Now)
    $old = @($script:DriverEffects.Values)
    $found = @(foreach ($name in $script:LfxName, $script:GfxName) {
        $clsid = Get-EffectClsid $Now $name
        if ($clsid -in $old) { "$name is $clsid again" }
    })
    if ($Now.ChildApos) {
        $found += @($Now.ChildApos.Keys | Where-Object { ($Now.ChildApos[$_] -split ":", 2)[1] -in $old } | ForEach-Object { "Child APOs $_ still names the old driver" })
    }
    New-Check "Effects of the old driver do not come back" ($found.Count -eq 0) ($found -join "; ") "KNOWN"
    Test-Permissions $Before $Now
    Test-ConfigIsRestored $Before $Installed $Now
    Test-ProductIsGone $Now
}
