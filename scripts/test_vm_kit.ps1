# Offline tests for scripts\vm_test. Nothing here installs, plays sound or writes to the
# Registry of this PC, so it may run anywhere.
$ErrorActionPreference = "Stop"
$kitDir = Join-Path $PSScriptRoot "vm_test"
$kitFiles = @(Get-ChildItem -LiteralPath $kitDir -Filter "*.ps1")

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
function Get-ScriptAst([string]$Path) {
    $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseFile($Path, [ref]$null, [ref]$errors)
    if ($errors) { throw "Syntax errors in ${Path}: $($errors | Out-String)" }
    return $ast
}
function Get-SharedNames($Ast) {
    # Functions and $script: variables
    $Ast.FindAll({ param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true) | ForEach-Object { $_.Name }
    $Ast.FindAll({ param($node) $node -is [System.Management.Automation.Language.AssignmentStatementAst] }, $true) |
        ForEach-Object { $_.Left.Extent.Text } | Where-Object { $_ -like '$script:*' }
}

Write-Host "=== [1/7] Scripts ===" -ForegroundColor Cyan
$installerNames = Get-SharedNames (Get-ScriptAst (Join-Path $PSScriptRoot "lib_install.ps1"))
foreach ($file in $kitFiles) {
    $clashes = @(Get-SharedNames (Get-ScriptAst $file.FullName) | Where-Object { $_ -in $installerNames })
    # Both are loaded into one session, so an equal name would replace the installer's.
    if ($clashes) { throw "$($file.Name) redefines names of lib_install.ps1: $($clashes -join ', ')" }
    if ([System.IO.File]::ReadAllText($file.FullName) -cmatch '[^\x00-\x7F]') { throw "$($file.Name) needs a BOM for its non-ASCII text, or none of it" }
}
Write-Ok "$($kitFiles.Count) files parse and do not replace anything of the installer"

Write-Host "=== [2/7] Only virtual machines are accepted ===" -ForegroundColor Cyan
. (Join-Path $kitDir "vm_guard.ps1")
$machines = @(
    @{ Maker = "innotek GmbH"; Model = "VirtualBox"; Card = $false; Runs = $true }
    @{ Maker = "VMware, Inc."; Model = "VMware20,1"; Card = $false; Runs = $true }
    @{ Maker = "Microsoft Corporation"; Model = "Virtual Machine"; Card = $false; Runs = $true }
    @{ Maker = "QEMU"; Model = "Standard PC (Q35 + ICH9, 2009)"; Card = $false; Runs = $true }
    @{ Maker = "innotek GmbH"; Model = "VirtualBox"; Card = $true; Runs = $false }
    @{ Maker = "Microsoft Corporation"; Model = "Surface Pro 7"; Card = $false; Runs = $false }
    @{ Maker = "Gigabyte Technology Co., Ltd."; Model = "B660M DS3H DDR4"; Card = $false; Runs = $false }
    @{ Maker = "Gigabyte Technology Co., Ltd."; Model = "VirtualBox"; Card = $false; Runs = $false }
    @{ Maker = ""; Model = ""; Card = $false; Runs = $false }
)
foreach ($machine in $machines) {
    $facts = [PSCustomObject]@{ Manufacturer = $machine.Maker; Model = $machine.Model; HasRealXFi = $machine.Card }
    Assert-Equal ($null -eq (Get-VmRefusal -Facts $facts)) $machine.Runs "'$($machine.Maker) $($machine.Model)', X-Fi=$($machine.Card)"
}
$entryScripts = "Run_VmTest.ps1", "vm_admin_step.ps1"
foreach ($name in $entryScripts) {
    $commands = @((Get-ScriptAst (Join-Path $kitDir $name)).FindAll({ param($node) $node -is [System.Management.Automation.Language.CommandAst] }, $true) | Sort-Object { $_.Extent.StartOffset })
    $first = @($commands | Select-Object -First 3 | ForEach-Object { $_.Extent.Text })
    Assert-Equal ($first -join " | ") '. (Join-Path $PSScriptRoot "vm_guard.ps1") | Join-Path $PSScriptRoot "vm_guard.ps1" | Assert-IsTestVm' "$name must check the machine before anything else"
}
Write-Ok "known VMs run, real PCs and any machine with an X-Fi are refused, both entry scripts ask first"

$tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("ja_xfi_kit_" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory $tmp | Out-Null
try {
    if (Get-VmRefusal -Facts (Get-MachineFacts)) {
        # The folders do not exist, so even a broken guard could not get any further.
        $nowhere = Join-Path $tmp "nowhere"
        $calls = @{
            "Run_VmTest.ps1"    = @("-PackageZip", "$nowhere\package.zip", "-WorkRoot", $nowhere)
            "vm_admin_step.ps1" = @("-Step", "Prepare", "-EndpointGuid", "{11111111-2222-3333-4444-555555555555}", "-PackageDir", $nowhere, "-RunDir", $nowhere)
        }
        foreach ($name in $entryScripts) {
            $arguments = $calls[$name]
            $ErrorActionPreference = "Continue"
            $output = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $kitDir $name) @arguments 2>&1 | Out-String
            $ErrorActionPreference = "Stop"
            if ($LASTEXITCODE -eq 0 -or ($output -replace '\s+', ' ') -notlike "*only runs in a virtual machine*" -or (Test-Path -LiteralPath $nowhere)) {
                throw "$name did not refuse this PC: $output"
            }
        }
        Write-Ok "both entry scripts refuse this PC"
    }

    Write-Host "=== [3/7] Package check ===" -ForegroundColor Cyan
    . (Join-Path $kitDir "vm_package.ps1")
    $packageName = "JA_XFi_Smart_51_71_AllInOne_v9.9.9"
    $stage = Join-Path $tmp "stage\$packageName"
    New-Item -ItemType Directory (Join-Path $stage "scripts"), (Join-Path $tmp "out"), (Join-Path $tmp "zip") | Out-Null
    foreach ($file in "Install_AllInOne.cmd", "Uninstall_AllInOne.cmd", "scripts\lib_install.ps1") { Set-Content (Join-Path $stage $file) "x" }
    $zip = Join-Path $tmp "zip\$packageName.zip"
    Assert-Throws { Find-TestPackage -Folder (Join-Path $tmp "zip") } "found 0" "no package"
    Compress-Archive -Path $stage -DestinationPath $zip
    Assert-Equal (Find-TestPackage -Folder (Join-Path $tmp "zip")) $zip "package next to the kit"
    Assert-Throws { Assert-PackageHash -ZipPath $zip } "SHA256SUMS.txt is missing" "no checksums"
    $sums = Join-Path $tmp "zip\SHA256SUMS.txt"
    Set-Content $sums "$((Get-FileHash $zip).Hash)  $packageName.zip"
    Assert-PackageHash -ZipPath $zip | Out-Null
    Assert-Equal (Expand-TestPackage -ZipPath $zip -Destination (Join-Path $tmp "out")) (Join-Path $tmp "out\$packageName") "unpacked folder"
    Set-Content $sums "$('0' * 64)  $packageName.zip"
    Assert-Throws { Assert-PackageHash -ZipPath $zip } "does not match" "damaged package"
    Copy-Item $zip (Join-Path $tmp "zip\JA_XFi_Smart_51_71_AllInOne_v9.9.8.zip")
    Assert-Throws { Find-TestPackage -Folder (Join-Path $tmp "zip") } "found 2" "two packages"
    Write-Ok "missing, damaged and ambiguous packages are refused"

    Write-Host "=== [4/7] Interrupted installation ===" -ForegroundColor Cyan
    . (Join-Path $kitDir "vm_interrupt.ps1")
    $installText = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot "install.ps1"))
    $patched = Get-InterruptedInstallText -InstallText $installText
    $errors = $null
    $patchedAst = [System.Management.Automation.Language.Parser]::ParseInput($patched, [ref]$null, [ref]$errors)
    Assert-Equal @($errors).Count 0 "syntax of the patched installer"
    $block = $patchedAst.Find({ param($node) $node -is [System.Management.Automation.Language.ScriptBlockExpressionAst] -and $node.Extent.Text -like "*GrantAdminsFullControl*Stop-Process*" }, $true)
    Assert-Equal $block.Extent.Text '{ [JaXfiNative.RegOwnershipHelper]::GrantAdminsFullControl($xfi.FxSubKey) ; Stop-Process -Id $PID -Force }' "the installer stops itself right after opening the key"
    Assert-Equal $patched.Replace(' ; Stop-Process -Id $PID -Force }', ' }') $installText "nothing else is changed"
    Assert-Throws { Get-InterruptedInstallText -InstallText "nothing" } "was not found exactly once" "changed installer"
    Write-Ok "install.ps1 is stopped at the intended place"

    Write-Host "=== [5/7] Verdicts ===" -ForegroundColor Cyan
    . (Join-Path $kitDir "vm_endpoint.ps1")
    . (Join-Path $kitDir "vm_state.ps1")
    $package = Join-Path $tmp "package"; $script:EapoDir = Join-Path $tmp "eapo"
    New-Item -ItemType Directory (Join-Path $package "payload"), (Join-Path $script:EapoDir "VSTPlugins") | Out-Null
    $installedDll = Join-Path $script:EapoDir "VSTPlugins\xfi_smart_51_71.dll"
    foreach ($file in (Join-Path $package "payload\xfi_smart_51_71.dll"), $installedDll) { [System.IO.File]::WriteAllText($file, "DLL") }
    $other = "$($script:EffectSet),3"; $foreign = "{11111111-0000-0000-0000-000000000000},7"
    $userText = "Preamp: -3 dB`r`nDevice: Headphones"
    $ruleBlock = "`r`n# [JA_XFi_Smart_51_71:BEGIN]`r`nInclude: xfi_auto_51_71.txt`r`n# [JA_XFi_Smart_51_71:END]`r`n"
    function ConvertTo-TestBase64([string]$Text) { return [Convert]::ToBase64String([System.Text.Encoding]::ASCII.GetBytes($Text)) }
    $stockConfig = ConvertTo-TestBase64 "Preamp: -6 dB`r`nInclude: example.txt`r`n"
    $inherited = "O:SYG:SYD:AI(A;CIID;KA;;;SY)(A;CIID;KR;;;BU)"

    function New-State([switch]$Installed) {
        # Fresh objects every time: each case below damages its own copy.
        $state = [PSCustomObject]@{
            Effects = [ordered]@{ $script:LfxName = "String:$($script:DriverEffects.Lfx)"; $script:GfxName = "String:$($script:DriverEffects.Gfx)"; $other = "String:UI"; $foreign = "Binary:AA==" }
            Security = $inherited; ChildApos = $null; Config = ConvertTo-TestBase64 $userText; Files = @(); ActiveBackups = 0; Autostart = ""; TrayRunning = $false; Audio = "Running"
        }
        if ($Installed) {
            $state.Effects[$script:LfxName] = "String:$($script:EapoLfx)"; $state.Effects[$script:GfxName] = "String:$($script:EapoGfx)"
            $state.ChildApos = [ordered]@{ $script:LfxName = "String:$($script:DriverEffects.Lfx)"; $script:GfxName = "String:$($script:DriverEffects.Gfx)"; PreMixChild = "String:$($script:DriverEffects.Lfx)"; PostMixChild = "String:$($script:DriverEffects.Gfx)"; Version = "String:2" }
            $state.Config = ConvertTo-TestBase64 ($userText + $ruleBlock); $state.Files = @(Get-ProductFiles); $state.ActiveBackups = 2
            $state.Autostart = "`"$script:TrayExe`""; $state.TrayRunning = $true
        }
        return $state
    }
    function Get-Findings($Checks) { return (@($Checks | Where-Object { $_.Status -ne "PASS" } | ForEach-Object { "$($_.Status) $($_.Name)" }) -join "; ") }

    $installedCases = @(
        @{ Want = ""; Break = { } }
        @{ Want = ""; Break = { $now.Effects[$foreign] = "Binary:AQ==" } }
        @{ Want = "FAIL Equalizer APO is hooked in both slots"; Break = { $now.Effects[$script:GfxName] = "String:$($script:DriverEffects.Gfx)" } }
        @{ Want = "FAIL The driver's own effects stay active (Child APOs)"; Break = { $now.ChildApos.Remove("PostMixChild") } }
        @{ Want = "FAIL The driver's own effects stay active (Child APOs)"; Break = { $now.ChildApos = $null } }
        @{ Want = "FAIL Other values of FxProperties"; Break = { $now.Effects.Remove($foreign) } }
        @{ Want = "FAIL Other values of FxProperties"; Break = { $now.Effects[$other] = "String:X" } }
        @{ Want = "FAIL Other values of FxProperties"; Break = { $now.Effects["$($script:EffectSet),5"] = "String:X" } }
        @{ Want = "FAIL Permissions of FxProperties"; Break = { $now.Security = "O:BAG:SYD:AI(A;CIID;KA;;;SY)(A;CIID;KR;;;BU)" } }
        @{ Want = "FAIL Permissions of FxProperties"; Break = { $now.Security = "O:SYG:SYD:AI(A;CI;KA;;;BA)(A;CIID;KA;;;SY)(A;CIID;KR;;;BU)" } }
        @{ Want = "FAIL Permissions of FxProperties"; Break = { $now.Security = "O:SYG:SYD:AI(A;CIIOID;KA;;;SY)(A;CIID;KR;;;BU)" } }
        @{ Want = "CHECK Permissions of FxProperties"; Break = { $now.Security = "O:SYG:SYD:PAI(A;CI;KA;;;SY)(A;CI;KR;;;BU)" } }
        @{ Want = "FAIL All files are installed"; Break = { $now.Files = @($now.Files | Select-Object -Skip 1) } }
        @{ Want = "FAIL config.txt loads the plugin rule once"; Break = { $now.Config = ConvertTo-TestBase64 $userText } }
        @{ Want = "FAIL config.txt loads the plugin rule once"; Break = { $now.Config = ConvertTo-TestBase64 ($userText + $ruleBlock + $ruleBlock) } }
        @{ Want = "FAIL The user's config.txt is kept"; Break = { $now.Config = ConvertTo-TestBase64 $ruleBlock } }
        @{ Want = "FAIL Tray is running in this session"; Break = { $now.TrayRunning = $false } }
        @{ Want = "FAIL Tray starts with this user's Windows session"; Break = { $now.Autostart = "" } }
        @{ Want = "FAIL Windows Audio is running"; Break = { $now.Audio = "Stopped" } }
        @{ Want = "CHECK The default config.txt of Equalizer APO is stored"; Break = { $before.Config = $null } }
        @{ Want = ""; Break = { $before.Config = $null; $now.Config = ConvertTo-TestBase64 ($ruleBlock + "# JA_XFi_Original=$stockConfig`r`n") } }
    )
    foreach ($case in $installedCases) {
        $before = New-State; $now = New-State -Installed
        . $case.Break
        Assert-Equal (Get-Findings (Test-InstalledState -Before $before -Now $now -PackageDir $package)) $case.Want "installed state after {$($case.Break)}"
    }
    [System.IO.File]::WriteAllText($installedDll, "OLD")
    Assert-Equal (Get-Findings (Test-InstalledState -Before (New-State) -Now (New-State -Installed) -PackageDir $package)) "FAIL The plugin is the one from the package" "another DLL"

    $removedCases = @(
        @{ Want = ""; Break = { } }
        @{ Want = "FAIL The driver's effects are back in both slots"; Break = { $now.Effects[$script:LfxName] = "String:$($script:EapoLfx)" } }
        @{ Want = "FAIL The driver's effects are back in both slots"; Break = { $now.Effects.Remove($script:GfxName) } }
        @{ Want = "FAIL The driver's effects are back in both slots"; Break = { $now.Effects[$script:GfxName] = "ExpandString:$($script:DriverEffects.Gfx)" } }
        @{ Want = "FAIL Other values of FxProperties"; Break = { $now.Effects.Remove($other) } }
        @{ Want = "FAIL Permissions of FxProperties"; Break = { $now.Security = "O:BAG:SYD:AI(A;CIID;KA;;;SY)(A;CIID;KR;;;BU)" } }
        @{ Want = "FAIL Child APOs are as before"; Break = { $now.ChildApos = [ordered]@{ Version = "String:2" } } }
        @{ Want = "FAIL Child APOs are as before"; Break = { $before.ChildApos = [ordered]@{ Version = "String:2" } } }
        @{ Want = "FAIL config.txt is byte for byte as before"; Break = { $now.Config = ConvertTo-TestBase64 "$userText`r`n" } }
        @{ Want = "FAIL config.txt is byte for byte as before"; Break = { $now.Config = $null } }
        @{ Want = "CHECK config.txt is byte for byte as before"; Break = { $before.Config = $null } }
        @{ Want = ""; Break = { $before.Config = $null; $installed.Config = ConvertTo-TestBase64 ($ruleBlock + "# JA_XFi_Original=$stockConfig`r`n"); $now.Config = $stockConfig } }
        @{ Want = "FAIL All files are removed"; Break = { $now.Files = @($script:TrayExe) } }
        @{ Want = "FAIL Tray is closed"; Break = { $now.TrayRunning = $true } }
        @{ Want = "FAIL Autostart is removed"; Break = { $now.Autostart = "x" } }
        @{ Want = "FAIL No backup is left active"; Break = { $now.ActiveBackups = 1 } }
        @{ Want = "FAIL Windows Audio is running"; Break = { $now.Audio = "Stopped" } }
    )
    foreach ($case in $removedCases) {
        $before = New-State; $installed = New-State -Installed; $now = New-State
        . $case.Break
        Assert-Equal (Get-Findings (Test-RemovedState -Before $before -Installed $installed -Now $now)) $case.Want "removed state after {$($case.Break)}"
    }

    $knownBug = "KNOWN Effects of the old driver do not come back"
    $updateCases = @(
        @{ Want = ""; Break = { } }
        @{ Want = $knownBug; Break = { $now.Effects[$script:LfxName] = "String:$($script:DriverEffects.Lfx)" } }
        @{ Want = $knownBug; Break = { $now.ChildApos = [ordered]@{ PreMixChild = "String:$($script:DriverEffects.Lfx)" } } }
        @{ Want = "FAIL Permissions of FxProperties"; Break = { $now.Security = "O:BAG:SYD:AI(A;CIID;KA;;;SY)(A;CIID;KR;;;BU)" } }
    )
    foreach ($case in $updateCases) {
        $now = New-State
        $now.Effects[$script:LfxName] = "String:$($script:UpdatedDriverEffects.Lfx)"; $now.Effects[$script:GfxName] = "String:$($script:UpdatedDriverEffects.Gfx)"
        . $case.Break
        Assert-Equal (Get-Findings (Test-DriverUpdateState -Before (New-State) -Installed (New-State -Installed) -Now $now)) $case.Want "driver update after {$($case.Break)}"
    }
    Write-Ok "$($installedCases.Count + $removedCases.Count + $updateCases.Count + 1) states get the right verdict"

    Write-Host "=== [6/7] Scenarios and live plugin check ===" -ForegroundColor Cyan
    . (Join-Path $kitDir "vm_plugin.ps1")
    . (Join-Path $kitDir "vm_scenarios.ps1")
    [System.IO.File]::WriteAllText($installedDll, "DLL")
    # Stand-ins for everything that would touch the system; $steps records their order.
    function Invoke-AdminStep { param($Step, $Context) $steps.Add($Step) }
    function Invoke-PackageCommand { param($Command, $Context) $steps.Add($Command); if ($Command -eq $failingCommand) { throw "simulated failure" } }
    function Update-DriverByHand { param($Context) $steps.Add("DeviceSelector") }
    function Test-IsFakeXFi { return $true }
    function Get-TestState { if ($steps -contains "Install" -and $steps -notcontains "Uninstall") { New-State -Installed } else { New-State } }
    function Get-EndpointChannelCount { return $channelCount }
    function Measure-PluginActivity { return $pluginProblem }
    function Invoke-TestRun([string]$Name) {
        $runDir = Join-Path $tmp ("run_" + [Guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory $runDir | Out-Null
        return @(Invoke-TestScenario -Name $Name -Context ([PSCustomObject]@{ EndpointGuid = "{0}"; PackageDir = $package; RunDir = $runDir }) 6> $null)
    }
    $expectedSteps = @{
        Clean = "Prepare Install Uninstall"; CustomConfig = "PrepareCustomConfig Install Uninstall"
        Interrupted = "Prepare Interrupt Install Uninstall"; DriverUpdate = "Prepare Install DeviceSelector Uninstall"
    }
    $failingCommand = ""; $channelCount = 8; $pluginProblem = ""
    foreach ($name in $expectedSteps.Keys) {
        $steps = New-Object System.Collections.Generic.List[string]
        $checks = Invoke-TestRun $name
        Assert-Equal ($steps -join " ") $expectedSteps[$name] "steps of $name"
        # Without its manual step, DriverUpdate ends with the old driver's effects.
        Assert-Equal (Get-Findings $checks) $(if ($name -eq "DriverUpdate") { "KNOWN DriverUpdate, uninstalled: Effects of the old driver do not come back" } else { "" }) "result of $name"
    }
    $pluginProblem = "silent"
    foreach ($expected in @{ Channels = 8; Status = "FAIL" }, @{ Channels = 2; Status = "CHECK" }) {
        $steps = New-Object System.Collections.Generic.List[string]; $channelCount = $expected.Channels
        Assert-Equal (Get-Findings (Invoke-TestRun "Clean")) "$($expected.Status) Clean, installed: audiodg.exe runs the plugin while sound is playing" "silent plugin with $channelCount channels"
    }
    Assert-CleanStart -State (New-State)
    $leftovers = { $state.Effects[$script:GfxName] = "String:$($script:EapoGfx)" }, { $state.Files = @("x") }, { $state.ActiveBackups = 1 }, { $state.Autostart = "x" }
    foreach ($leftover in $leftovers) {
        $state = New-State
        . $leftover
        Assert-Throws { Assert-CleanStart -State $state } "Go back to the VM snapshot" "start after {$leftover}"
    }
    $steps = New-Object System.Collections.Generic.List[string]; $failingCommand = "Install"
    Assert-Throws { Invoke-TestRun "Clean" } "simulated failure" "failing installer"
    $planned = @($script:PlannedScenarios.Values | ForEach-Object { $_ } | Sort-Object -Unique)
    Assert-Equal ($planned -join " ") (@($expectedSteps.Keys | Sort-Object) -join " ") "every scenario can be started"

    . (Join-Path $kitDir "vm_plugin.ps1")
    $mappingName = "Local\ja_xfi_kit_test_" + [Guid]::NewGuid().ToString("N")
    Assert-Equal ($null -eq (Read-PluginTelemetry -MappingName $mappingName)) $true "no plugin loaded"
    $mapping = [System.IO.MemoryMappedFiles.MemoryMappedFile]::CreateNew($mappingName, 320)
    try {
        $view = $mapping.CreateViewAccessor()
        $view.Write(4, [uint32]2); $view.Write(24, [uint64]([uint64]4321 * 4294967296 + 99)); $view.Write(128, [uint64]777)
        $view.Dispose()
        $telemetry = Read-PluginTelemetry -MappingName $mappingName
        Assert-Equal "$($telemetry.Version) $($telemetry.HostPid) $($telemetry.Heartbeat)" "2 4321 777" "shared memory fields"
    } finally {
        $mapping.Dispose()
    }
    $tone = Join-Path $tmp "tone.wav"
    New-ToneFile -Path $tone
    Assert-Equal (Get-Item $tone).Length 192044 "size of the test tone"
    $player = New-Object System.Media.SoundPlayer($tone)
    $player.Load(); $player.Dispose()
    Write-Ok "steps run in order, a failing step stops the scenario, shared memory is read correctly"

    Write-Host "=== [7/7] Fake endpoint on a private Registry hive ===" -ForegroundColor Cyan
    $hiveDir = Join-Path $tmp "hive"
    New-Item -ItemType Directory $hiveDir | Out-Null
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "test_vm_kit_registry.ps1") -WorkDir $hiveDir
    if ($LASTEXITCODE -ne 0) { throw "Registry test of the kit failed with exit code $LASTEXITCODE" }
} finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force
}
Write-Host "`nAll VM kit tests passed." -ForegroundColor Green
