# The test scenarios. Runs without administrator rights, like the user who starts the
# installer. Every scenario leaves the files behind its verdict in its own folder.

$script:PlannedScenarios = @{
    Auto         = @("Clean", "CustomConfig", "Interrupted")
    Clean        = @("Clean")
    CustomConfig = @("CustomConfig")
    Interrupted  = @("Interrupted")
    DriverUpdate = @("DriverUpdate")
}

function Invoke-AdminStep {
    param([string]$Step, $Context)
    Write-Host "  Administrator step: $Step (answer Yes to the UAC prompt)"
    $arguments = '-NoProfile -ExecutionPolicy Bypass -File "{0}" -Step {1} -EndpointGuid {2} -PackageDir "{3}" -RunDir "{4}"' -f
        (Join-Path $PSScriptRoot "vm_admin_step.ps1"), $Step, $Context.EndpointGuid, $Context.PackageDir, $Context.RunDir
    $process = Start-Process -FilePath (Join-Path $PSHOME "powershell.exe") -ArgumentList $arguments -Verb RunAs -Wait -PassThru
    if ($process.ExitCode -ne 0) {
        $result = Join-Path $Context.RunDir "admin_$Step.txt"
        $reason = if (Test-Path -LiteralPath $result) { Get-Content -LiteralPath $result -Raw -Encoding UTF8 } else { "it wrote no result" }
        throw "Administrator step '$Step' failed: $reason"
    }
}

function Invoke-PackageCommand {
    # Runs the file the user double-clicks. Without input, its final "pause" returns.
    param([ValidateSet("Install", "Uninstall")][string]$Command, $Context)
    Write-Host "  Running $($Command)_AllInOne.cmd (answer Yes to the UAC prompt)"
    $start = New-Object System.Diagnostics.ProcessStartInfo
    $start.FileName = Join-Path $env:windir "System32\cmd.exe"
    $start.Arguments = '/d /c ""{0}" < NUL"' -f (Join-Path $Context.PackageDir "$($Command)_AllInOne.cmd")
    $start.UseShellExecute = $false
    $process = [System.Diagnostics.Process]::Start($start)
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { throw "$($Command)_AllInOne.cmd failed with exit code $($process.ExitCode); its message is in the window above." }
}

function Save-TestState {
    param([string]$Moment, $Context)
    $state = Get-TestState -EndpointGuid $Context.EndpointGuid
    $state | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $Context.RunDir "state_$Moment.json") -Encoding UTF8
    return $state
}

function Assert-CleanStart {
    param($State)
    $isHooked = @($script:LfxName, $script:GfxName | Where-Object { (Get-EffectClsid $State $_) -in $script:EapoLfx, $script:EapoGfx }).Count -gt 0
    if ($isHooked -or $State.Files.Count -gt 0 -or $State.ActiveBackups -gt 0 -or $State.Autostart) {
        throw "An earlier installation is still present, so there is no clean state to compare with. Go back to the VM snapshot and start again."
    }
}

function Get-EndpointChannelCount {
    # nChannels of the WAVEFORMATEX that follows the 8-byte header of the stored format
    param([string]$EndpointGuid)
    $format = (Get-Item -LiteralPath "HKLM:\$($script:RenderRoot)\$EndpointGuid\Properties").GetValue("{f19f064d-082c-4e27-bc73-6882a1bb8e4c},0")
    if ($format -isnot [byte[]] -or $format.Length -lt 12) { return 0 }
    return [BitConverter]::ToUInt16($format, 10)
}

function Test-PluginIsActive {
    param($Context)
    $channels = Get-EndpointChannelCount -EndpointGuid $Context.EndpointGuid
    $tone = Join-Path $Context.RunDir "tone.wav"
    New-ToneFile -Path $tone
    try { $problem = Measure-PluginActivity -TonePath $tone } catch { $problem = "reading the plugin's shared memory failed: $($_.Exception.Message)" }
    # The rule selects eight channels. Without them a silent plugin proves nothing.
    $otherwise = if ($channels -ge 8) { "FAIL" } else { "CHECK" }
    New-Check "audiodg.exe runs the plugin while sound is playing" ($problem -eq "") "$problem; the output has $channels channels" $otherwise
}

function Update-DriverByHand {
    # Equalizer APO has no command line for this, and what its window writes is the point.
    param($Context)
    Invoke-AdminStep -Step "DriverUpdate" -Context $Context
    Write-Host "  The simulated driver update removed the hook. In the window that opens now:" -ForegroundColor Yellow
    Write-Host "  tick the 'Creative SB X-Fi' device, press OK, do NOT restart Windows." -ForegroundColor Yellow
    Start-Process -FilePath (Join-Path $script:EapoDir "DeviceSelector.exe") -Verb RunAs -Wait
    $state = Save-TestState -Moment "3_rehooked" -Context $Context
    $clsids = @($state.Effects.Values | ForEach-Object { ($_ -split ":", 2)[1] -split "\|" })
    if (@($clsids | Where-Object { $_ -in $script:EapoLfx, $script:EapoGfx }).Count -eq 0) {
        throw "DeviceSelector did not hook the output again, so this scenario cannot continue. Go back to the VM snapshot."
    }
}

function Invoke-TestScenario {
    # Returns the checks. Throws if a step fails, because later checks would mean nothing.
    param([Parameter(Mandatory = $true)][string]$Name, [Parameter(Mandatory = $true)]$Context)
    Write-Host "`n=== Scenario $Name ===" -ForegroundColor Cyan
    Invoke-AdminStep -Step $(if ($Name -eq "CustomConfig") { "PrepareCustomConfig" } else { "Prepare" }) -Context $Context
    if (-not (Test-IsFakeXFi -EndpointGuid $Context.EndpointGuid)) { throw "Windows did not keep the X-Fi name on the audio output." }
    $before = Save-TestState -Moment "1_before" -Context $Context
    Assert-CleanStart -State $before

    if ($Name -eq "Interrupted") { Invoke-AdminStep -Step "Interrupt" -Context $Context }
    Invoke-PackageCommand -Command Install -Context $Context
    $installed = Save-TestState -Moment "2_installed" -Context $Context
    $afterInstall = @(Test-InstalledState -Before $before -Now $installed -PackageDir $Context.PackageDir) + @(Test-PluginIsActive -Context $Context)
    $afterInstall | Select-Object Status, @{ n = "Name"; e = { "$Name, installed: $($_.Name)" } }, Detail

    if ($Name -eq "DriverUpdate") { Update-DriverByHand -Context $Context }
    Invoke-PackageCommand -Command Uninstall -Context $Context
    $removed = Save-TestState -Moment "4_removed" -Context $Context
    $afterRemoval = if ($Name -eq "DriverUpdate") {
        @(Test-DriverUpdateState -Before $before -Installed $installed -Now $removed)
    } else {
        @(Test-RemovedState -Before $before -Installed $installed -Now $removed)
    }
    $afterRemoval | Select-Object Status, @{ n = "Name"; e = { "$Name, uninstalled: $($_.Name)" } }, Detail
}
