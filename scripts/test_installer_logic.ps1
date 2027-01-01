# Offline regression tests for Group A installer/uninstaller logic (no live Registry/Audiosrv/dist touched)
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ScriptsDir = Join-Path $RepoRoot "scripts"

Write-Host "=== [1/15] PowerShell AST syntax parse check ===" -ForegroundColor Cyan
foreach ($f in (Get-ChildItem $ScriptsDir -Filter "*.ps1")) {
    $tokens = $null; $errors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($f.FullName, [ref]$tokens, [ref]$errors)
    if ($errors -and $errors.Count -gt 0) {
        throw "Syntax errors in $($f.Name): $($errors | Out-String)"
    }
    Write-Host "  OK: $($f.Name)" -ForegroundColor Green
}

. (Join-Path $ScriptsDir "lib_install.ps1")
Initialize-InstallNativeHelpers

Write-Host "=== [2/15] TOKEN_PRIVILEGES native x64 ABI check (A1) ===" -ForegroundColor Cyan
$tpSize = [JaXfiNative.RegOwnershipHelper]::TokenPrivilegesSize()
$luidOff = [JaXfiNative.RegOwnershipHelper]::TokenPrivilegesLuidOffset()
$attrOff = [JaXfiNative.RegOwnershipHelper]::TokenPrivilegesAttrOffset()
if ($tpSize -ne 16 -or $luidOff -ne 4 -or $attrOff -ne 12) {
    throw "TOKEN_PRIVILEGES ABI mismatch: size=$tpSize, luid=$luidOff, attr=$attrOff (expected 16/4/12)"
}
Write-Host "  OK: Size=$tpSize, LuidOffset=$luidOff, AttrOffset=$attrOff" -ForegroundColor Green

Write-Host "=== [3/15] config.txt custom Filter / commented Include / encoding / newline / uninstall (A3) ===" -ForegroundColor Cyan
$tmp = Join-Path $env:TEMP ("ja_xfi_inst_test_" + $PID)
New-Item -ItemType Directory -Force -Path $tmp | Out-Null
try {
    # Case 3a: Stock default with custom Filter MUST preserve Filter!
    $cfg1 = Join-Path $tmp "cfg_custom.txt"
    $origCustom = "Preamp: -6 dB`nInclude: example.txt`nFilter: ON PK Fc 1000 Hz Gain 3 dB Q 1.0`n"
    [System.IO.File]::WriteAllText($cfg1, $origCustom, (New-Object System.Text.UTF8Encoding($false)))
    $r1 = Update-EapoConfigFile -ConfigPath $cfg1
    $t1 = [System.IO.File]::ReadAllText($cfg1)
    if ($r1 -ne "appended" -or $t1 -notmatch "Filter: ON PK Fc 1000" -or $t1.Contains("`r`n")) {
        throw "Case 3a failed: status=$r1 text='$t1'"
    }
    # Re-run MUST be idempotent (no duplicate Include)
    $r1b = Update-EapoConfigFile -ConfigPath $cfg1
    if ($r1b -ne "already_present") { throw "Case 3a idempotency failed: $r1b" }
    # Add post-install user edit, then uninstall -> user edit MUST remain!
    [System.IO.File]::AppendAllText($cfg1, "Preamp: -2 dB`n", (New-Object System.Text.UTF8Encoding($false)))
    $rm1 = Remove-EapoConfigInclude -ConfigPath $cfg1
    $t1after = [System.IO.File]::ReadAllText($cfg1)
    if ($rm1 -ne "removed" -or $t1after -match "xfi_auto_51_71" -or $t1after -notmatch "Preamp: -2 dB" -or $t1after -notmatch "Filter: ON PK Fc 1000") {
        throw "Case 3a uninstall failed: '$t1after'"
    }
    Write-Host "  OK: custom Filter preserved, LF kept, idempotent, post-install edit preserved" -ForegroundColor Green

    # Case 3b: Commented Include must still trigger install & UTF-8 BOM preserved
    $cfg2 = Join-Path $tmp "cfg_bom.txt"
    $bomEnc = New-Object System.Text.UTF8Encoding($true)
    [System.IO.File]::WriteAllText($cfg2, "# Include: xfi_auto_51_71.txt`r`nPreamp: -6 dB`r`nInclude: example.txt`r`n", $bomEnc)
    $r2 = Update-EapoConfigFile -ConfigPath $cfg2
    $b2 = [System.IO.File]::ReadAllBytes($cfg2)
    $hasBom = ($b2.Length -ge 3 -and $b2[0] -eq 0xEF -and $b2[1] -eq 0xBB -and $b2[2] -eq 0xBF)
    if ($r2 -ne "appended" -or -not $hasBom -or
        -not [IO.File]::ReadAllText($cfg2).Contains("# Include: xfi_auto_51_71.txt")) {
        throw "Case 3b failed: status=$r2 hasBom=$hasBom"
    }
    $stock = "Preamp: -6 dB`r`nInclude: example.txt`r`n"
    foreach ($encoding in @((New-Object Text.UTF8Encoding($false)), [Text.Encoding]::Unicode, [Text.Encoding]::BigEndianUnicode)) {
        $cfgStock = Join-Path $tmp "cfg_stock_$($encoding.CodePage).txt"
        [IO.File]::WriteAllText($cfgStock, $stock, $encoding)
        $before = [Convert]::ToBase64String([IO.File]::ReadAllBytes($cfgStock))
        if ((Update-EapoConfigFile -ConfigPath $cfgStock) -ne "replaced_default" -or
            (Remove-EapoConfigInclude -ConfigPath $cfgStock) -ne "restored_default" -or
            [Convert]::ToBase64String([IO.File]::ReadAllBytes($cfgStock)) -ne $before) {
            throw "Stock configuration did not round-trip byte for byte ($($encoding.CodePage))."
        }
    }
    $graphic = Join-Path $tmp "cfg_graphic.txt"
    [IO.File]::WriteAllText($graphic, $stock + "GraphicEQ: 20 2; 1000 -9")
    $before = [Convert]::ToBase64String([IO.File]::ReadAllBytes($graphic))
    if ((Update-EapoConfigFile -ConfigPath $graphic) -ne "appended" -or
        -not [IO.File]::ReadAllText($graphic).Contains("GraphicEQ: 20 2; 1000 -9") -or
        (Remove-EapoConfigInclude -ConfigPath $graphic) -ne "removed" -or
        [Convert]::ToBase64String([IO.File]::ReadAllBytes($graphic)) -ne $before) {
        throw "Custom GraphicEQ file without a trailing newline did not round-trip."
    }
    Write-Host "  OK: stock restored byte for byte in UTF-8/UTF-16; custom GraphicEQ and commented Include kept" -ForegroundColor Green

    # Case 3c: ANSI bytes are not valid UTF-8 but must neither block install nor uninstall
    $ansiBytes = [byte[]](@(0x23, 0x20, 0x47, 0x65, 0x72, 0xE4, 0x74, 0x0D, 0x0A) + [Text.Encoding]::ASCII.GetBytes("Preamp: -3 dB`r`n"))
    $cfgAnsi = Join-Path $tmp "cfg_ansi.txt"
    [IO.File]::WriteAllBytes($cfgAnsi, $ansiBytes)
    Assert-EapoConfigSupported -ConfigPath $cfgAnsi
    $ansiInstall = Update-EapoConfigFile -ConfigPath $cfgAnsi
    $ansiHasInclude = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($cfgAnsi)).Contains("Include: xfi_auto_51_71.txt")
    $ansiRemove = Remove-EapoConfigInclude -ConfigPath $cfgAnsi
    if ($ansiInstall -ne "appended" -or -not $ansiHasInclude -or $ansiRemove -ne "removed" -or
        [Convert]::ToBase64String([IO.File]::ReadAllBytes($cfgAnsi)) -ne [Convert]::ToBase64String($ansiBytes)) {
        throw "ANSI config did not round-trip: install=$ansiInstall include=$ansiHasInclude uninstall=$ansiRemove"
    }
    # The user saves the file as ANSI only after the install
    $cfgAnsiLater = Join-Path $tmp "cfg_ansi_later.txt"
    [IO.File]::WriteAllText($cfgAnsiLater, "Preamp: -3 dB`r`n")
    Update-EapoConfigFile -ConfigPath $cfgAnsiLater | Out-Null
    [IO.File]::WriteAllBytes($cfgAnsiLater, [byte[]]([IO.File]::ReadAllBytes($cfgAnsiLater) + $ansiBytes))
    $expected = [Convert]::ToBase64String([byte[]]([Text.Encoding]::ASCII.GetBytes("Preamp: -3 dB`r`n") + $ansiBytes))
    if ((Remove-EapoConfigInclude -ConfigPath $cfgAnsiLater) -ne "removed" -or
        [Convert]::ToBase64String([IO.File]::ReadAllBytes($cfgAnsiLater)) -ne $expected) {
        throw "Uninstall did not preserve ANSI text added after the install."
    }
    # Files we cannot edit: install refuses up front, uninstall warns and leaves them alone
    $badFiles = @{
        "utf16_no_bom" = [Text.Encoding]::Unicode.GetBytes("Preamp: -3 dB`r`n")
        "utf16_odd"    = [byte[]](@(0xFF, 0xFE) + [Text.Encoding]::Unicode.GetBytes("Preamp") + @(0x41))
    }
    foreach ($bad in $badFiles.GetEnumerator()) {
        $cfgBad = Join-Path $tmp "cfg_$($bad.Key).txt"
        [IO.File]::WriteAllBytes($cfgBad, $bad.Value)
        $refused = $false
        try { Assert-EapoConfigSupported -ConfigPath $cfgBad } catch {
            if ($_.Exception.Message -notlike "Unsupported configuration encoding:*") { throw }
            $refused = $true
        }
        $status = Remove-EapoConfigInclude -ConfigPath $cfgBad -WarningVariable badWarnings 3>$null
        if (-not $refused -or $status -ne "unsupported_encoding" -or $badWarnings.Count -ne 1 -or
            [Convert]::ToBase64String([IO.File]::ReadAllBytes($cfgBad)) -ne [Convert]::ToBase64String($bad.Value)) {
            throw "Unsupported file $($bad.Key): refused=$refused uninstall=$status warnings=$($badWarnings.Count)"
        }
    }
    # The installer has to check the file before it reaches the Registry hook
    $installText = [IO.File]::ReadAllText((Join-Path $ScriptsDir "install.ps1"))
    $checkAt = $installText.IndexOf("Assert-EapoConfigSupported -ConfigPath")
    if ($checkAt -lt 0 -or $checkAt -gt $installText.IndexOf("Invoke-SafeFxHook")) {
        throw "install.ps1 must validate config.txt before hooking the endpoint."
    }
    Write-Host "  OK: ANSI round-trips byte for byte; unsupported encodings stop install early and never block uninstall" -ForegroundColor Green

    Write-Host "=== [4/15] config.txt: user edits, older releases, Device and Stage scope ===" -ForegroundColor Cyan
    $rule = "Include: xfi_auto_51_71.txt"
    $filter = "Filter: ON PK Fc 1000 Hz Gain 3 dB Q 1.0"
    $xfiText = "Creative SB X-Fi Speakers {11111111-2222-3333-4444-555555555555}"
    # Install, optionally edit the text like a user would, then uninstall
    function Test-ConfigCase {
        param([string]$Name, [string]$Before, [string]$Orig, [scriptblock]$Edit, [string]$After, [string]$Status, [int]$InstallNotes, [int]$UninstallNotes)
        $path = Join-Path $tmp "cfg_case.txt"
        Remove-Item "$path*" -Force
        [IO.File]::WriteAllText($path, $Before)
        if ($Orig) { [IO.File]::WriteAllText("$path.orig", $Orig) }
        Update-EapoConfigFile -ConfigPath $path -DeviceText $xfiText -WarningVariable installWarnings 3>$null | Out-Null
        $installed = [IO.File]::ReadAllText($path)
        if ($Edit) { [IO.File]::WriteAllText($path, (& $Edit $installed)) }
        $actualStatus = Remove-EapoConfigInclude -ConfigPath $path -WarningVariable uninstallWarnings 3>$null
        $actual = [IO.File]::ReadAllText($path)
        if ($actual -cne $After -or $actualStatus -ne $Status -or $installWarnings.Count -ne $InstallNotes -or $uninstallWarnings.Count -ne $UninstallNotes) {
            throw ("Config case '$Name': status=$actualStatus (want $Status), notes=$($installWarnings.Count)/$($uninstallWarnings.Count) (want $InstallNotes/$UninstallNotes)`n" +
                "--- want`n$After`n--- got`n$actual`n--- installed`n$installed")
        }
        return $installed
    }
    $legacy = "$rule`r`n`r`n"
    $customStock = $stock + "$filter`r`n"
    $configCases = @(
        # The stock lines were replaced; they come back where they were, next to the edits
        @{ Name = "stock, filter added below"; Before = $stock; Edit = { $args[0] + "$filter`r`n" }; After = "$stock$filter`r`n"; Status = "restored_with_edits" }
        @{ Name = "stock, filter added above"; Before = $stock; Edit = { "$filter`r`n" + $args[0] }; After = "$filter`r`n$stock"; Status = "restored_with_edits" }
        @{ Name = "stock, filter typed inside our block"; Before = $stock; Edit = { $args[0].Replace($rule, "$rule`r`n$filter") }; After = "$filter`r`n$stock"; Status = "restored_with_edits" }
        @{ Name = "stock, END marker deleted"; Before = $stock; Edit = { $args[0].Replace($script:ManagedEnd, $filter) }; After = "$stock$filter`r`n"; Status = "restored_with_edits" }
        @{ Name = "stock lines already put back by hand"; Before = $stock; Edit = { $args[0] + $stock }; After = $stock; Status = "removed" }
        @{ Name = "stored original damaged"; Before = $stock; Edit = { ($args[0] -replace 'Original=.', 'Original=') + "$filter`r`n" }; After = "$filter`r`n"; Status = "removed"; UninstallNotes = 1 }
        # Releases up to 1.2.1
        @{ Name = "old release replaced the user's filters"; Before = $legacy; Orig = $customStock; After = $customStock; Status = "restored_backup"; InstallNotes = 1 }
        @{ Name = "same, but the user started a new config"; Before = $legacy; Orig = $customStock; Edit = { $args[0] + "$filter`r`n" }; After = "`r`n$filter`r`n"; Status = "removed"; InstallNotes = 1 }
        @{ Name = "old release on the stock config"; Before = $legacy; Orig = $stock; After = $stock; Status = "restored_default" }
        @{ Name = "old release without a backup"; Before = "$rule`r`n"; After = ""; Status = "removed" }
        @{ Name = "old release appended its line"; Before = "$filter`r`n`r`n$legacy"; After = "$filter`r`n`r`n`r`n"; Status = "removed" }
        @{ Name = "empty config left by an old uninstall"; Before = ""; Orig = $customStock; After = ""; Status = "removed"; UninstallNotes = 1 }
        # A line the user wrote is not ours to delete
        @{ Name = "user's own Include before the install"; Before = "$rule`r`n$filter`r`n"; After = "$rule`r`n$filter`r`n"; Status = "unchanged"; UninstallNotes = 1 }
        @{ Name = "user's own Include for the X-Fi"; Before = "Device: Speakers`r`n  $rule`r`nDevice: all`r`n"; After = "Device: Speakers`r`n  $rule`r`nDevice: all`r`n"; Status = "unchanged"; UninstallNotes = 1 }
        @{ Name = "user's own Include for another device"; Before = "Device: Headphones`r`n$rule`r`n$filter`r`n"; After = "Device: Headphones`r`n$rule`r`n$filter`r`n"; Status = "unchanged"; InstallNotes = 1; UninstallNotes = 1 }
        @{ Name = "user's own Include besides our block"; Before = "$filter`r`n"; Edit = { $args[0] + "Device: Headphones`r`n $rule`r`n" }; After = "$filter`r`nDevice: Headphones`r`n $rule`r`n"; Status = "removed"; UninstallNotes = 1 }
        # Commands after a Device or Stage line that does not select the X-Fi are ignored
        @{ Name = "config ends in another device's scope"; Before = "Device: Headphones`r`n$filter`r`n"; After = "Device: Headphones`r`n$filter`r`n"; Status = "removed"; Block = "Device: all|$rule|Device: Headphones" }
        @{ Name = "same, without a final line break"; Before = "Device: Headphones`r`n$filter"; After = "Device: Headphones`r`n$filter"; Status = "removed"; Block = "$($script:ManagedJoin)|Device: all|$rule|Device: Headphones" }
        @{ Name = "same, edited below our block"; Before = "Device: Headphones`r`n"; Edit = { $args[0] + "$filter`r`n" }; After = "Device: Headphones`r`n$filter`r`n"; Status = "removed"; Block = "Device: all|$rule|Device: Headphones" }
        @{ Name = "config ends in the pre-mix stage"; Before = "Stage: pre-mix`r`n$filter`r`n"; After = "Stage: pre-mix`r`n$filter`r`n"; Status = "removed"; Block = "Stage: post-mix|$rule|Stage: pre-mix" }
        @{ Name = "both scopes"; Before = "Stage: pre-mix`nDevice: USB; Headphones`n"; After = "Stage: pre-mix`nDevice: USB; Headphones`n"; Status = "removed"; Block = "Device: all|Stage: post-mix|$rule|Stage: pre-mix|Device: USB; Headphones" }
        @{ Name = "scope already selects the X-Fi"; Before = "Device: USB`r`nDevice: Headphones; X-Fi Speakers`r`nStage: pre-mix post-mix`r`n"; After = "Device: USB`r`nDevice: Headphones; X-Fi Speakers`r`nStage: pre-mix post-mix`r`n"; Status = "removed"; Block = $rule }
        @{ Name = "scope lines that are only comments"; Before = "Device: all`r`n# Device: Headphones`r`n"; After = "Device: all`r`n# Device: Headphones`r`n"; Status = "removed"; Block = $rule }
    )
    foreach ($case in $configCases) {
        $block = $case.Block
        $case.Remove("Block")
        $installed = Test-ConfigCase @case
        if ($block) {
            $newline = if ($installed.Contains("`r`n")) { "`r`n" } else { "`n" }
            $want = (@($script:ManagedBegin) + $block.Split('|') + $script:ManagedEnd) -join $newline
            if (-not $installed.EndsWith($want + $newline)) { throw "Config case '$($case.Name)': expected the block`n$want`nin`n$installed" }
        }
    }
    Write-Host "  OK: $($configCases.Count) cases; user text and replaced filters survive, the rule is always reachable" -ForegroundColor Green

    Write-Host "=== [5/15] FxProperties partial failure (LFX ok, GFX fail) + retry preservation (A2) ===" -ForegroundColor Cyan
    $mockFx = @{
        "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},1" = "{CREATIVE-ORIG-LFX}"
        "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},2" = "{CREATIVE-ORIG-GFX}"
    }
    $mockChild = @{}
    $failGfxOnce = $true
    $readFn = {
        [PSCustomObject]@{
            HasLfx = $mockFx.ContainsKey($script:PkeyLfx); Lfx = $mockFx[$script:PkeyLfx]
            HasGfx = $mockFx.ContainsKey($script:PkeyGfx); Gfx = $mockFx[$script:PkeyGfx]
            HasSfx = $false; Sfx = ""; HasMfx = $false; Mfx = ""; HasEfx = $false; Efx = ""
        }
    }
    $writeFn = {
        param($k, $v)
        if ($k -eq $script:PkeyGfx -and $script:failGfxOnce) {
            $script:failGfxOnce = $false
            throw "Simulated GFX write failure"
        }
        $mockFx[$k] = $v
    }
    $script:aclState = "original"
    $params = @{
        EndpointGuid = "{TEST-GUID}"
        BackupDir = $tmp
        ReadFx = $readFn
        WriteFx = $writeFn
        ReadFxValues = { [PSCustomObject]@{ KeyPresent = $true; Values = $mockFx.Clone() } }
        ReadChildApo = { param($names) [PSCustomObject]@{ KeyPresent = $false; Values = $mockChild.Clone() } }
        WriteChildApo = { param($m) $script:mockChild = $m }
        RestoreFx = { param($snap) $script:mockFx = $snap.Values }
        RestoreChildApo = { param($snap) $script:mockChild = $snap.Values }
        ExportRegBackup = { param($dest) [IO.File]::WriteAllText($dest, "REGEDIT4") }
        GetSecurity = { @($script:aclState, "D:(A;;KA;;;SY)") }
        GrantAccess = { $script:aclState = "temporary" }
        RestoreSecurity = { param($owner, $dacl) $script:aclState = $owner }
    }
    $threw = $false
    try {
        Invoke-SafeFxHook @params | Out-Null
    } catch {
        if ($_.Exception.Message -notmatch "Simulated GFX write failure") { throw }
        $threw = $true
    }
    if (-not $threw -or $mockFx[$script:PkeyLfx] -ne "{CREATIVE-ORIG-LFX}" -or
        $mockFx[$script:PkeyGfx] -ne "{CREATIVE-ORIG-GFX}" -or
        $mockChild.Count -ne 0 -or $script:aclState -ne "original") {
        throw "Partial hook was not rolled back before retry!"
    }
    $params.ExportRegBackup = { throw "Should NOT overwrite existing backup on retry!" }
    $resRetry = Invoke-SafeFxHook @params
    if ($resRetry.Status -ne "hooked" -or
        $mockChild["PreMixChild"] -ne "{CREATIVE-ORIG-LFX}" -or
        $mockChild["PostMixChild"] -ne "{CREATIVE-ORIG-GFX}" -or $script:aclState -ne "original") {
        throw "Retry corrupted Child APOs or security state: $($mockChild | Out-String)"
    }
    Write-Host "  OK: rollback restores Fx, Child APOs and ACL before retry; retry uses original backup" -ForegroundColor Green

    Write-Host "=== [6/15] Temporary FxProperties grant detection ===" -ForegroundColor Cyan
    # In-memory descriptors changed the same way as GrantAdminsFullControl changes the key
    $baselineAcl = @("S-1-5-18", "D:PAI(A;CI;KA;;;SY)(A;CI;KR;;;BA)(A;CI;KR;;;BU)")
    $security = New-Object System.Security.AccessControl.RegistrySecurity
    $security.SetSecurityDescriptorSddlForm("O:SYG:SY" + $baselineAcl[1])
    $admins = New-Object System.Security.Principal.SecurityIdentifier("S-1-5-32-544")
    $security.SetOwner($admins)
    $ownerOnly = @($admins.Value, $security.GetSecurityDescriptorSddlForm('Access'))
    $security.AddAccessRule((New-Object System.Security.AccessControl.RegistryAccessRule($admins, 'FullControl', 'ContainerInherit, ObjectInherit', 'None', 'Allow')))
    $granted = @($admins.Value, $security.GetSecurityDescriptorSddlForm('Access'))
    $adminOwned = @($admins.Value, $baselineAcl[1])
    $grantCases = @(
        @("original ACL", $baselineAcl, $baselineAcl, $false),
        @("same ACL in another SDDL form", @($baselineAcl[0], $baselineAcl[1].Replace("D:PAI", "D:P")), $baselineAcl, $false),
        @("killed after the owner change", $ownerOnly, $baselineAcl, $true),
        @("killed after the DACL change", $granted, $baselineAcl, $true),
        @("DACL widened, owner was already Administrators", $granted, $adminOwned, $true),
        @("Administrators had full control before", $granted, $granted, $false)
    )
    foreach ($case in $grantCases) {
        $actual = Test-HasTemporaryFxGrant -Current $case[1] -Baseline $case[2]
        if ($actual -ne $case[3]) { throw "Grant detection failed for '$($case[0])': expected $($case[3]), got $actual" }
    }
    Write-Host "  OK: $($grantCases.Count) owner/DACL states classified" -ForegroundColor Green

    # Mock endpoint whose snapshots have the same shape as Read-RegistrySnapshot
    function New-MockSnapshot($Store, $Names) {
        [PSCustomObject]@{ KeyPresent = ($Store.Count -gt 0); Values = @(foreach ($n in $Names) {
            if ($Store.ContainsKey($n)) { [PSCustomObject]@{ Name = $n; Present = $true; Kind = "String"; Value = $Store[$n] } }
            else { [PSCustomObject]@{ Name = $n; Present = $false } }
        }) }
    }
    function Restore-MockSnapshot($Store, $Snapshot, $Expected) {
        foreach ($e in $Snapshot.Values) {
            if ($Expected -and $Store[$e.Name] -ne $Expected[$e.Name]) { continue }
            if ($e.Present) { $Store[$e.Name] = $e.Value } else { $Store.Remove($e.Name) }
        }
    }
    function Reset-MockEndpoint {
        $script:fx = @{ $script:PkeyLfx = "{OLD-LFX}"; $script:PkeyGfx = "{OLD-GFX}" }
        $script:child = @{}
        $script:acl = $baselineAcl
        $script:fault = ""
        Get-ChildItem $hookDir | Remove-Item -Force
    }
    function Invoke-MockHook([string]$Fault = "", [switch]$Killed) {
        $script:fault = $Fault
        $hook = @{
            EndpointGuid = "{MOCK-GUID}"; BackupDir = $hookDir
            ReadFx = {
                $r = [PSCustomObject]@{ HasLfx = $false; Lfx = ""; HasGfx = $false; Gfx = ""; HasSfx = $false; Sfx = ""; HasMfx = $false; Mfx = ""; HasEfx = $false; Efx = "" }
                foreach ($slot in @(@("Lfx", $script:PkeyLfx), @("Gfx", $script:PkeyGfx))) {
                    if ($script:fx.ContainsKey($slot[1])) { $r."Has$($slot[0])" = $true; $r.($slot[0]) = $script:fx[$slot[1]] }
                }
                $r
            }
            WriteFx = { param($n, $v) if ($script:fault -eq "gfx" -and $n -eq $script:PkeyGfx) { throw "simulated gfx failure" }; $script:fx[$n] = $v }
            ReadFxValues = { New-MockSnapshot $script:fx @($script:PkeyLfx, $script:PkeyGfx) }
            ReadChildApo = { param($names) New-MockSnapshot $script:child $names }
            WriteChildApo = { param($m) if ($script:fault -eq "child") { throw "simulated child failure" }; foreach ($e in $m.GetEnumerator()) { $script:child[$e.Key] = $e.Value } }
            RestoreFx = { param($snap) Restore-MockSnapshot $script:fx $snap $null }
            RestoreChildApo = { param($snap, $expected) Restore-MockSnapshot $script:child $snap $expected }
            ExportRegBackup = { param($dest) [IO.File]::WriteAllText($dest, "REG $($script:fx[$script:PkeyLfx])") }
            GetSecurity = { $script:acl }
            GrantAccess = { $script:acl = $granted }
            RestoreSecurity = { param($owner, $dacl) if ($script:fault -eq "acl") { throw "simulated acl failure" }; $script:acl = @($owner, $dacl) }
        }
        # A killed process runs neither its rollback nor its ACL restore
        if ($Killed) { $hook.RestoreFx = {}; $hook.RestoreChildApo = {}; $hook.RestoreSecurity = {} }
        try { Invoke-SafeFxHook @hook } catch { [PSCustomObject]@{ Status = "threw"; Message = $_.Exception.Message } }
    }
    function Assert-MockState([string]$Case, [string]$Lfx, [string]$Gfx, [string]$PreMix) {
        $state = "LFX=$($script:fx[$script:PkeyLfx]) GFX=$($script:fx[$script:PkeyGfx]) PreMix=$($script:child['PreMixChild']) ACL=$($script:acl -join ' ')"
        $want = "LFX=$Lfx GFX=$Gfx PreMix=$PreMix ACL=$($baselineAcl -join ' ')"
        if ($state -ne $want) { throw "${Case}:`n  expected $want`n  actual   $state" }
    }
    $hookDir = Join-Path $tmp "hook"
    New-Item -ItemType Directory -Path $hookDir | Out-Null

    Write-Host "=== [7/15] Interrupted hook: ACL and Fx go back to the journal baseline ===" -ForegroundColor Cyan
    Reset-MockEndpoint
    Invoke-MockHook -Killed | Out-Null
    if ($script:acl[0] -ne "S-1-5-32-544") { throw "Test setup failed: the killed run should leave the ACL widened." }
    $rerun = Invoke-MockHook
    if ($rerun.Status -ne "already_hooked" -or -not $rerun.AclRepaired) { throw "already_hooked did not repair the ACL: $rerun" }
    Assert-MockState "Killed after both writes, run again" $script:EapoLfxClsid $script:EapoGfxClsid "{OLD-LFX}"
    if ((Invoke-MockHook).AclRepaired) { throw "An intact ACL must not be rewritten." }

    Reset-MockEndpoint
    Invoke-MockHook -Killed | Out-Null
    $failedRepair = Invoke-MockHook -Fault acl
    if ($failedRepair.Message -notlike "JA_XFI_ROLLBACK_FAILED:*") { throw "A failed ACL repair must abort the install: $failedRepair" }

    Reset-MockEndpoint
    Invoke-MockHook -Fault gfx -Killed | Out-Null
    if ((Invoke-MockHook).Status -ne "hooked") { throw "Re-run after a killed hook failed." }
    Assert-MockState "Killed between LFX and GFX, run again" $script:EapoLfxClsid $script:EapoGfxClsid "{OLD-LFX}"

    foreach ($retryFault in "child", "gfx") {
        Reset-MockEndpoint
        Invoke-MockHook -Fault gfx -Killed | Out-Null
        if ((Invoke-MockHook -Fault $retryFault).Status -ne "threw") { throw "Expected the retry to fail ($retryFault)." }
        Assert-MockState "Retry fails at $retryFault after a killed run" "{OLD-LFX}" "{OLD-GFX}" ""
    }
    Write-Host "  OK: no widened ACL and no half-written hook survives a re-run, failed or not" -ForegroundColor Green

    Write-Host "=== [8/15] Stale journal is archived, never reused for another driver ===" -ForegroundColor Cyan
    $journalPath = Join-Path $hookDir "backup_Creative_SB_X-Fi_{MOCK-GUID}.json"
    Reset-MockEndpoint
    Invoke-MockHook | Out-Null
    Move-EndpointBackupToArchive -MetaBackup $journalPath
    if (@(Get-ChildItem $hookDir -Filter "backup_Creative_SB_X-Fi_*").Count -ne 0 -or @(Get-ChildItem $hookDir -Filter "archived_*").Count -ne 2) {
        throw "Archiving must keep both backups under names the uninstaller ignores."
    }

    # Driver update replaced both slots while the journal was still there
    Reset-MockEndpoint
    Invoke-MockHook | Out-Null
    $script:fx[$script:PkeyLfx] = "{NEW-LFX}"; $script:fx[$script:PkeyGfx] = "{NEW-GFX}"
    Invoke-MockHook | Out-Null
    Assert-MockState "Install after a driver update" $script:EapoLfxClsid $script:EapoGfxClsid "{NEW-LFX}"
    $journal = Get-Content -LiteralPath $journalPath -Raw | ConvertFrom-Json
    if ($journal.Lfx -ne "{NEW-LFX}" -or ($journal.FxSnapshot.Values | Where-Object Name -eq $script:PkeyGfx).Value -ne "{NEW-GFX}" -or
        @($journal.ChildSnapshot.Values | Where-Object Present).Count -ne 0) {
        throw "New baseline is wrong: $($journal | ConvertTo-Json -Depth 8)"
    }
    if (@(Get-ChildItem $hookDir -Filter "archived_*").Count -ne 2) { throw "The stale backup was not archived." }

    # Only GFX was replaced and a killed run left the ACL widened: LFX original comes from the old journal
    Reset-MockEndpoint
    Invoke-MockHook -Killed | Out-Null
    $script:fx[$script:PkeyGfx] = "{NEW-GFX}"
    if ((Invoke-MockHook -Fault gfx).Status -ne "threw") { throw "Expected the simulated failure." }
    Assert-MockState "Rollback to a merged baseline" "{OLD-LFX}" "{NEW-GFX}" ""
    Reset-MockEndpoint
    Invoke-MockHook -Killed | Out-Null
    $script:fx[$script:PkeyGfx] = "{NEW-GFX}"
    Invoke-MockHook | Out-Null
    Assert-MockState "Install on a merged baseline" $script:EapoLfxClsid $script:EapoGfxClsid "{OLD-LFX}"
    if ($script:child["PostMixChild"] -ne "{NEW-GFX}") { throw "PostMixChild must use the new driver value: $($script:child['PostMixChild'])" }
    Write-Host "  OK: new driver values become the baseline; old journal kept as an archive" -ForegroundColor Green

    # DeviceSelector hooked pre-mix only; the original LFX exists nowhere but in its Child APOs
    Reset-MockEndpoint
    $script:fx[$script:PkeyLfx] = $script:EapoLfxClsid
    $selectorChild = @{ $script:PkeyLfx = "{OLD-LFX}"; $script:PkeyGfx = "!VALUE"; "PreMixChild" = "{OLD-LFX}"; "Version" = "2" }
    $script:child = $selectorChild.Clone()
    if ((Invoke-MockHook).Status -ne "hooked") { throw "Install on top of a DeviceSelector hook failed." }
    Assert-MockState "Install on top of a DeviceSelector hook" $script:EapoLfxClsid $script:EapoGfxClsid "{OLD-LFX}"
    if ($script:child[$script:PkeyLfx] -ne "{OLD-LFX}" -or $script:child[$script:PkeyGfx] -ne "{OLD-GFX}" -or $script:child["PostMixChild"] -ne "{OLD-GFX}") {
        throw "Recorded originals were lost: $($script:child | Out-String)"
    }
    $journal = Get-Content -LiteralPath $journalPath -Raw | ConvertFrom-Json
    Restore-MockSnapshot $script:child $journal.ChildSnapshot (Get-ManagedChildApoValues $journal)
    Restore-MockSnapshot $script:fx $journal.FxSnapshot $null
    if ($script:fx[$script:PkeyLfx] -ne $script:EapoLfxClsid -or $script:fx[$script:PkeyGfx] -ne "{OLD-GFX}" -or $script:child.Count -ne $selectorChild.Count) {
        throw "Uninstall must return to the DeviceSelector hook."
    }
    foreach ($name in $selectorChild.Keys) {
        if ($script:child[$name] -ne $selectorChild[$name]) { throw "Uninstall changed DeviceSelector's $name to '$($script:child[$name])'." }
    }
    foreach ($unusable in "!VALUE", "!KEY", $script:EapoLfxClsid) {
        $recorded = Get-RecordedOriginalApo -SlotName "slot" -ChildSnapshot (New-MockSnapshot @{ slot = $unusable } @("slot"))
        if ($recorded -ne "") { throw "'$unusable' is not an original APO." }
    }
    Write-Host "  OK: a slot hooked by DeviceSelector keeps its recorded original" -ForegroundColor Green

    Write-Host "=== [9/15] Uninstall restore on a private Registry hive ===" -ForegroundColor Cyan
    # Separate process: it remaps HKLM for itself and replaces the native ACL helper
    $hiveDir = Join-Path $tmp "hive"
    New-Item -ItemType Directory -Path $hiveDir | Out-Null
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $ScriptsDir "test_uninstall_restore.ps1") -WorkDir $hiveDir
    if ($LASTEXITCODE -ne 0) { throw "Uninstall restore test failed with exit code $LASTEXITCODE" }

    Write-Host "=== [10/15] Endpoint is hooked last; leftovers are reported ===" -ForegroundColor Cyan
    $order = @(
        'Assert-EapoConfigSupported -ConfigPath', 'Copy-Item -LiteralPath $DllSrc', 'Update-EapoConfigFile -ConfigPath',
        'Copy-Item -LiteralPath $IniDefaultSrc', 'Copy-Item -LiteralPath $TraySrc', '$sc.Save()', 'Invoke-SafeFxHook `', 'Complete-AudioServiceRun'
    )
    $position = -1
    foreach ($marker in $order) {
        $next = $installText.IndexOf($marker)
        if ($next -le $position) { throw "install.ps1 runs '$marker' in the wrong order (or not at all)." }
        $position = $next
    }
    $uninstallText = [IO.File]::ReadAllText((Join-Path $ScriptsDir "uninstall.ps1"))
    if ($uninstallText.IndexOf("Get-HookedXFiEndpoint") -lt $uninstallText.IndexOf("Restore-InstalledEndpointHooks")) {
        throw "uninstall.ps1 must report endpoints that are still hooked after the restore."
    }
    Write-Host "  OK: a failure before the hook step leaves the endpoint untouched" -ForegroundColor Green

    Write-Host "=== [11/15] Audiosrv always returns to its initial state ===" -ForegroundColor Cyan
    # Functions win over cmdlets, so nothing below reaches the real service
    function Get-Service { param($Name, $ErrorAction) [PSCustomObject]@{ Status = $script:svc.Status } }
    function Start-Service { param($Name, $ErrorAction)
        $script:svc.Starts++
        if ($script:svc.FailedStarts -gt 0) { $script:svc.FailedStarts--; throw "simulated start failure" }
        $script:svc.Status = 'Running' }
    function Restart-Service { param($Name, [switch]$Force, $ErrorAction)
        $script:svc.Restarts++
        if ($script:svc.RestartFails) { $script:svc.Status = 'Stopped'; throw "simulated restart failure" } }
    function Start-Sleep { param($Milliseconds, $Seconds) if ($script:svc.Status -eq 'StopPending') { $script:svc.Status = 'Stopped' } }
    foreach ($name in "Get-Service", "Start-Service", "Restart-Service", "Start-Sleep") {
        if ((Get-Command $name).CommandType -ne "Function") { throw "$name is not stubbed; refusing to touch the real service." }
    }
    $serviceCases = @(
        @{ Name = "normal restart"; Status = 'Running'; Initial = 'Running'; Ends = 'Running'; Warnings = 0; Restarts = 1 }
        @{ Name = "stop timed out, still stopping"; Status = 'StopPending'; Initial = 'Running'; Skip = $true; Ends = 'Running'; Warnings = 0; Restarts = 0 }
        @{ Name = "restart stops the service, then fails"; Status = 'Running'; Initial = 'Running'; RestartFails = $true; FailedStarts = 2; Ends = 'Running'; Warnings = 1; Restarts = 1 }
        @{ Name = "service never starts again"; Status = 'Stopped'; Initial = 'Running'; Skip = $true; FailedStarts = 999; Ends = 'Stopped'; Warnings = 1; Restarts = 0; Throws = $true }
        @{ Name = "already stopped before the run"; Status = 'Stopped'; Initial = 'Stopped'; Ends = 'Stopped'; Warnings = 1; Restarts = 0 }
        @{ Name = "no audio service"; Status = 'Stopped'; Initial = $null; Ends = 'Stopped'; Warnings = 0; Restarts = 0 }
    )
    foreach ($case in $serviceCases) {
        $script:svc = @{ Status = $case.Status; FailedStarts = [int]$case.FailedStarts; RestartFails = [bool]$case.RestartFails; Starts = 0; Restarts = 0 }
        $threw = $false
        $streams = @(try { Complete-AudioServiceRun -InitialStatus $case.Initial -SkipRestart:([bool]$case.Skip) 3>&1 6>$null } catch {
            if ($_.Exception.Message -notmatch "did not return to the Running state") { throw }
            $threw = $true
        })
        $warnings = @($streams | Where-Object { $_ -is [System.Management.Automation.WarningRecord] }).Count
        # A terminating error discards the captured stream, so warnings are only counted without one
        if ($threw -ne [bool]$case.Throws -or $script:svc.Status -ne $case.Ends -or $script:svc.Restarts -ne $case.Restarts -or
            (-not $threw -and $warnings -ne $case.Warnings)) {
            throw "Audio case '$($case.Name)': threw=$threw status=$($script:svc.Status) restarts=$($script:svc.Restarts) warnings=$warnings"
        }
    }
    Remove-Item function:Get-Service, function:Start-Service, function:Restart-Service, function:Start-Sleep
    foreach ($file in "install.ps1", "uninstall.ps1") {
        $text = [IO.File]::ReadAllText((Join-Path $ScriptsDir $file))
        $flagAt = $text.IndexOf('$audioStoppedByUs = $true')
        if ($flagAt -lt 0 -or $flagAt -gt $text.IndexOf('Stop-Service -Name "Audiosrv"')) { throw "$file must set its flag before it stops Audiosrv." }
    }
    Write-Host "  OK: $($serviceCases.Count) service outcomes, none of them silent" -ForegroundColor Green

    Write-Host "=== [12/15] Launcher shows what the elevated step reported ===" -ForegroundColor Cyan
    # Real launcher and runner; only elevation, the log root and the machine/user scripts are replaced
    $package = Join-Path $tmp "launcher package [1]"
    New-Item -ItemType Directory -Path (Join-Path $package "scripts") | Out-Null
    $patches = @{
        "package_launcher.ps1" = @(@(" -Verb RunAs", ""), @('if (-not (Test-IsDesktopUserSession))', 'if ($false)'))
        "run_machine_step.ps1" = @(, @("#Requires -RunAsAdministrator", ""))
        "lib_install.ps1"      = @(, @("[Environment]::GetFolderPath('Windows')", "'$($tmp.Replace("'", "''"))'"))
    }
    foreach ($file in $patches.Keys) {
        $text = [IO.File]::ReadAllText((Join-Path $ScriptsDir $file))
        foreach ($patch in $patches[$file]) {
            if (-not $text.Contains($patch[0])) { throw "Test setup failed: '$($patch[0])' not found in $file." }
            $text = $text.Replace($patch[0], $patch[1])
        }
        [IO.File]::WriteAllText((Join-Path $package "scripts\$file"), $text)
    }
    # The folder name has wildcard characters: the real payload checks must accept it
    $installHead = $installText.Substring($installText.IndexOf("param("), $installText.IndexOf("function Find-XFiEndpoint") - $installText.IndexOf("param("))
    New-Item -ItemType Directory -Path (Join-Path $package "payload") | Out-Null
    foreach ($file in "xfi_smart_51_71.dll", "xfi_smart_tray.exe") { [IO.File]::WriteAllText((Join-Path $package "payload\$file"), "payload") }
    $machineStub = 'Write-Host "step output also=$AlsoUninstallEqualizerAPO config=$RemoveConfig skipUser=$SkipUserStep"; Write-Warning "note from`r`n  elevated step"; if ($env:JA_XFI_TEST_FAIL) { throw "disk`r`nfull" }'
    [IO.File]::WriteAllText((Join-Path $package "scripts\install.ps1"), $installHead + $machineStub)
    [IO.File]::WriteAllText((Join-Path $package "scripts\uninstall.ps1"), 'param([switch]$AlsoUninstallEqualizerAPO, [switch]$RemoveConfig, [switch]$SkipUserStep) ' + $machineStub)
    [IO.File]::WriteAllText((Join-Path $package "scripts\install_user.ps1"), 'param([switch]$EnableAutostart, [switch]$RemoveAutostart) "user step enable=$EnableAutostart remove=$RemoveAutostart"')
    $launcherCases = @(
        @{ Uninstall = $false; Fail = ""; Exit = 0; Expect = "WARNING: note from elevated step", "user step enable=True remove=False" }
        @{ Uninstall = $true; Fail = ""; Exit = 0; Expect = "WARNING: note from elevated step", "user step enable=False remove=True"; Log = "also=False config=False skipUser=True" }
        @{ Uninstall = $true; Options = "-AlsoUninstallEqualizerAPO", "-RemoveConfig"; Fail = ""; Exit = 0; Expect = "user step enable=False remove=True"; Log = "also=True config=True skipUser=True" }
        @{ Uninstall = $false; Fail = "1"; Exit = 1; Expect = "Machine install failed (exit code 1): disk full Full log: " }
        @{ Uninstall = $true; Fail = "1"; Exit = 1; Expect = "Machine uninstall failed (exit code 1): disk full Full log: " }
    )
    foreach ($case in $launcherCases) {
        $launcherArgs = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Join-Path $package "scripts\package_launcher.ps1"))
        if ($case.Uninstall) { $launcherArgs += @("-Uninstall") + @($case.Options | Where-Object { $_ }) }
        $env:JA_XFI_TEST_FAIL = $case.Fail
        # The launcher writes its error to stderr, which must not stop this test
        $ErrorActionPreference = "Continue"
        try { $raw = & powershell.exe @launcherArgs 2>&1 | Out-String -Width 4096; $launcherExit = $LASTEXITCODE } finally {
            $ErrorActionPreference = "Stop"
            Remove-Item Env:JA_XFI_TEST_FAIL -ErrorAction SilentlyContinue
        }
        # The console host wraps long lines at its own width
        $flat = $raw -replace '\s+', ''
        foreach ($text in $case.Expect) {
            if ($launcherExit -ne $case.Exit -or -not $flat.Contains(($text -replace '\s+', ''))) {
                throw "Launcher (uninstall=$($case.Uninstall), fail='$($case.Fail)') exit=$launcherExit, expected '$text' in:`n$raw"
            }
        }
        $newestLog = Get-ChildItem (Join-Path $tmp "Logs\JA_XFi_Smart_51_71") -Filter *.log | Sort-Object LastWriteTimeUtc | Select-Object -Last 1
        if ($case.Log -and -not [IO.File]::ReadAllText($newestLog.FullName).Contains($case.Log)) { throw "Expected '$($case.Log)' in:`n$([IO.File]::ReadAllText($newestLog.FullName))" }
        if ($case.Fail -and $flat.Contains("userstep")) { throw "The user step must not run after a failed machine step." }
    }
    $logs = @(Get-ChildItem (Join-Path $tmp "Logs\JA_XFi_Smart_51_71") -Filter *.log)
    if ($logs.Count -ne $launcherCases.Count -or -not [IO.File]::ReadAllText($logs[0].FullName).Contains("step output")) { throw "Every elevated run needs its own log." }
    $packager = [IO.File]::ReadAllText((Join-Path $ScriptsDir "package_allinone.ps1"))
    foreach ($file in $patches.Keys) {
        if (-not $packager.Contains("(Join-Path `$StageDir `"scripts\$file`")")) { throw "package_allinone.ps1 does not ship $file." }
    }
    if (-not $packager.Contains('scripts\package_launcher.ps1" -Uninstall %*')) { throw "Uninstall_AllInOne.cmd must pass its options on." }
    Write-Host "  OK: cause, warnings, log path and uninstall options cross the elevation; [ ] in the path works" -ForegroundColor Green

    Write-Host "=== [13/15] Sessions, versions and the direct uninstall ===" -ForegroundColor Cyan
    # Only the facts about the session are simulated, the decisions are the real ones
    $sessionCases = @(
        @{ Name = "normal session"; Elevated = $false; Always = $false; Desktop = $true; Allowed = $true; Tray = "S-1-16-8192" }
        @{ Name = "elevated half of a split token"; Elevated = $true; Always = $false; Desktop = $true; Allowed = $false; Tray = "S-1-16-8192" }
        @{ Name = "UAC off"; Elevated = $true; Always = $true; Desktop = $true; Allowed = $true; Tray = "S-1-16-12288" }
        @{ Name = "built-in Administrator on someone else's desktop"; Elevated = $true; Always = $true; Desktop = $false; Allowed = $false; Tray = "S-1-16-12288" }
    )
    foreach ($case in $sessionCases) {
        $decision = & {
            function Test-IsElevated { $case.Elevated }
            function Test-IsAlwaysElevatedSession { $case.Always }
            function Test-OwnsDesktop { $case.Desktop }
            "$(Test-IsDesktopUserSession) $(Get-ExpectedTrayIntegritySid)"
        }
        if ($decision -ne "$($case.Allowed) $($case.Tray)") { throw "Session case '$($case.Name)': $decision" }
    }
    $elevationType = [JaXfiNative.ProcessIntegrityHelper]::GetElevationType()
    if ($elevationType -notin 1, 2, 3 -or ($elevationType -eq 2) -ne ((Test-IsElevated) -and -not (Test-IsAlwaysElevatedSession))) {
        throw "Unexpected elevation type: $elevationType"
    }
    $versioned = Join-Path $env:windir "System32\notepad.exe"
    $fileVersion = [Diagnostics.FileVersionInfo]::GetVersionInfo($versioned).FileVersion
    $unversioned = Join-Path $tmp "unversioned.dll"
    [IO.File]::WriteAllText($unversioned, "x")
    foreach ($case in @(@($versioned, "$fileVersion"), @($versioned, "10.0"), @($unversioned, "1.2.1"))) {
        $rejected = $false
        try { Assert-BinaryVersion -FilePath $case[0] -Version $case[1] } catch {
            if ($_.Exception.Message -notlike "Version mismatch:*") { throw }
            $rejected = $true
        }
        if (-not $rejected) { throw "Version '$($case[1])' must not match $($case[0])." }
    }
    $versionRule = (Get-Command (Join-Path $ScriptsDir "package_allinone.ps1")).Parameters["Version"].Attributes | Where-Object { $_ -is [ValidatePattern] }
    foreach ($bad in "1.2", "1.2.1.0", "1.2.x", "") { if ($bad -match $versionRule.RegexPattern) { throw "-Version '$bad' must be refused." } }
    if ("1.2.1" -notmatch $versionRule.RegexPattern) { throw "-Version 1.2.1 must be accepted." }
    if ($uninstallText -notmatch '(?s)if \(-not \$SkipUserStep\).{0,400}install_user\.ps1 -RemoveAutostart') { throw "A direct uninstall must say how to remove the autostart entry." }
    # The release number is repeated in many files. One that is forgotten ships a wrong label.
    $releaseVersion = [regex]::Match([IO.File]::ReadAllText((Join-Path $RepoRoot "crates\vst-dll\Cargo.toml")), '(?m)^version = "([\d.]+)"').Groups[1].Value
    $versionLabels = @(
        @{ File = "crates\shared-ipc\Cargo.toml"; Label = "version = ""$releaseVersion""" }
        @{ File = "crates\tray-app\Cargo.toml"; Label = "version = ""$releaseVersion""" }
        @{ File = "crates\tray-app\resources\app.rc"; Label = "FILEVERSION $($releaseVersion.Replace('.', ',')),0" }
        @{ File = "crates\tray-app\resources\app.rc"; Label = """FileVersion"", ""$releaseVersion.0""" }
        @{ File = "scripts\install.ps1"; Label = "=== JA_XFi_Smart_51_71 v$releaseVersion All-in-One Installer" }
        @{ File = "scripts\install.ps1"; Label = "# Managed by JA_XFi_Smart_51_71 v$releaseVersion All-in-One" }
        @{ File = "scripts\package_allinone.ps1"; Label = "`$Version = ""$releaseVersion""" }
        @{ File = "USERGUIDE.md"; Label = "JA_XFi_Smart_51_71_AllInOne_v$releaseVersion.zip" }
        @{ File = "README.md"; Label = "badge/version-$releaseVersion-" }
        @{ File = "README.md"; Label = "JA_XFi_Smart_51_71_AllInOne_v$releaseVersion.zip" }
        @{ File = "ABOUT.txt"; Label = "Version : $releaseVersion" }
        @{ File = "CHANGELOG.md"; Label = "## [v$releaseVersion]" }
        @{ File = "RELEASE_NOTES.md"; Label = "TAG=v$releaseVersion" }
    )
    foreach ($place in $versionLabels) {
        if (-not [IO.File]::ReadAllText((Join-Path $RepoRoot $place.File)).Contains($place.Label)) { throw "$($place.File) does not contain '$($place.Label)'." }
    }
    Write-Host "  OK: $($sessionCases.Count) session kinds (this one: type $elevationType); partial or missing versions refused; every file says $releaseVersion" -ForegroundColor Green

    Write-Host "=== [14/15] DeviceFormatInfo sample rate / channels / mask parser (A6) ===" -ForegroundColor Cyan
    $blob = New-Object byte[] 48
    [BitConverter]::GetBytes([uint16]0xFFFE).CopyTo($blob, 8)
    [BitConverter]::GetBytes([uint16]8).CopyTo($blob, 10)
    [BitConverter]::GetBytes([uint32]48000).CopyTo($blob, 12)
    [BitConverter]::GetBytes([uint32]0x63F).CopyTo($blob, 28)
    $fmt = Get-DeviceFormatInfo -Blob $blob
    if ($fmt.Channels -ne 8 -or $fmt.SampleRate -ne 48000 -or $fmt.Mask -ne 0x63F) {
        throw "Get-DeviceFormatInfo mismatch: $fmt"
    }
    Write-Host "  OK: 48000 Hz, 8ch, mask=0x63F parsed correctly" -ForegroundColor Green

    Write-Host "=== [15/15] Static CRT PE imports and version resource (A6) ===" -ForegroundColor Cyan
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $RepoRoot "target" }
    $dllPath = Join-Path $target "release\xfi_smart_51_71.dll"
    $exePath = Join-Path $target "release\xfi_smart_tray.exe"
    foreach ($bin in @($dllPath, $exePath)) {
        if (Test-Path $bin) {
            $imps = Get-PeImportedDlls -FilePath $bin
            $bad = $imps | Where-Object { $_ -match '^(VCRUNTIME140|MSVCP140|api-ms-win-crt-)' }
            if ($bad) {
                throw ("PE import check FAILED for {0}: dynamic CRT found ({1})" -f (Split-Path -Leaf $bin), ($bad -join ", "))
            }
            Assert-BinaryVersion -FilePath $bin -Version $releaseVersion
            Write-Host ("  OK: {0} imports = {1}" -f (Split-Path -Leaf $bin), ($imps -join ", ")) -ForegroundColor Green
        } else {
            Write-Warning "Release binary not built yet: $bin"
        }
    }
    Write-Host "`nALL INSTALLER LOGIC TESTS PASSED!" -ForegroundColor Green
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
