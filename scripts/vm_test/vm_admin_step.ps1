# The elevated half of the kit: everything that writes to HKLM or Program Files before
# and between the real installer runs. Started by Invoke-AdminStep in vm_scenarios.ps1.
param(
    [Parameter(Mandatory = $true)][ValidateSet("Prepare", "PrepareCustomConfig", "Interrupt", "DriverUpdate")][string]$Step,
    [Parameter(Mandatory = $true)][ValidatePattern('^\{[0-9a-fA-F-]{36}\}$')][string]$EndpointGuid,
    [Parameter(Mandatory = $true)][string]$PackageDir,
    [Parameter(Mandatory = $true)][string]$RunDir
)

$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "vm_guard.ps1")
Assert-IsTestVm

function Install-EqualizerApo {
    param([string]$PackageDir)
    if (Test-Path -LiteralPath "C:\Program Files\EqualizerAPO\EqualizerAPO.dll") { return }
    $installer = Join-Path $PackageDir "payload\EqualizerAPO-x64-1.4.2.exe"
    $process = Start-Process -FilePath $installer -ArgumentList "/S" -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "The Equalizer APO installer exited with code $($process.ExitCode)." }
    # It opens its device window even in silent mode; install.ps1 closes it the same way.
    Start-Sleep -Milliseconds 500
    Get-Process -Name "DeviceSelector", "Configurator" -ErrorAction SilentlyContinue | Stop-Process -Force
}

function Set-CustomConfig {
    # The user's own filters. The file ends inside another device's section and without a
    # line break, the two cases where a simply appended Include line would not work.
    $lines = "# My own filters", "Preamp: -3 dB", "Filter: ON PK Fc 100 Hz Gain 2 dB Q 1", "Device: Headphones", "Preamp: -10 dB"
    [System.IO.File]::WriteAllText("C:\Program Files\EqualizerAPO\config\config.txt", ($lines -join "`r`n"))
}

$exitCode = 0
$message = "OK"
try {
    . (Join-Path $PackageDir "scripts\lib_install.ps1")
    . (Join-Path $PSScriptRoot "vm_endpoint.ps1")
    . (Join-Path $PSScriptRoot "vm_interrupt.ps1")
    Initialize-InstallNativeHelpers
    switch ($Step) {
        "Prepare" { Set-FakeXFi -EndpointGuid $EndpointGuid }
        "PrepareCustomConfig" {
            Set-FakeXFi -EndpointGuid $EndpointGuid
            Install-EqualizerApo -PackageDir $PackageDir
            Set-CustomConfig
        }
        "Interrupt" { Invoke-InterruptedInstall -PackageDir $PackageDir -WorkDir $RunDir -EndpointGuid $EndpointGuid }
        "DriverUpdate" { Set-UpdatedDriverEffects -EndpointGuid $EndpointGuid }
    }
} catch {
    $message = "$($_.Exception.Message)`r`n$($_.InvocationInfo.PositionMessage)"
    $exitCode = 1
}
# This window closes at once, so the unelevated half reads the result from a file.
Set-Content -LiteralPath (Join-Path $RunDir "admin_$Step.txt") -Value $message -Encoding UTF8
exit $exitCode
