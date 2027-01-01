[CmdletBinding(DefaultParameterSetName = "Install")]
param(
    [Parameter(ParameterSetName = "Uninstall", Mandatory = $true)][switch]$Uninstall,
    [Parameter(ParameterSetName = "Uninstall")][switch]$AlsoUninstallEqualizerAPO,
    [Parameter(ParameterSetName = "Uninstall")][switch]$RemoveConfig
)

$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "lib_install.ps1")
if (-not (Test-IsDesktopUserSession)) {
    throw "Open the All-in-One launcher from your normal user session so it can update the correct HKCU."
}

$runId = [Guid]::NewGuid()
$logPath = Get-MachineLogPath -RunId $runId

# Pass one completed Windows command line to the elevated child.
$powershellPath = Join-Path $PSHOME "powershell.exe"
$step = if ($Uninstall) { "uninstall" } else { "install" }
$arguments = '-NoProfile -ExecutionPolicy Bypass -File "{0}" -Step {1} -RunId {2}' -f
    (Join-Path $PSScriptRoot "run_machine_step.ps1"), $step, $runId
if (-not $Uninstall) {
    $payload = Join-Path (Split-Path -Parent $PSScriptRoot) "payload"
    $arguments += ' -PayloadDir "{0}"' -f $payload
}
if ($AlsoUninstallEqualizerAPO) { $arguments += " -AlsoUninstallEqualizerAPO" }
if ($RemoveConfig) { $arguments += " -RemoveConfig" }
$machine = Start-Process -FilePath $powershellPath -ArgumentList $arguments -Verb RunAs -Wait -PassThru

# The elevated window is already closed, so repeat what the user has to know here.
$logLines = if (Test-Path -LiteralPath $logPath) { @(Get-Content -LiteralPath $logPath -Encoding UTF8) } else { @() }
foreach ($line in $logLines) {
    if ($line -like "WARNING: *") { Write-Warning $line.Substring("WARNING: ".Length) }
}
if ($machine.ExitCode -ne 0) {
    $cause = $logLines | Where-Object { $_ -like "ERROR: *" } | Select-Object -Last 1
    $details = if ($cause) { "$($cause.Substring("ERROR: ".Length)) Full log: $logPath" } else { "It stopped without reporting an error. Expected log: $logPath" }
    throw "Machine $step failed (exit code $($machine.ExitCode)): $details"
}

$userScript = Join-Path $PSScriptRoot "install_user.ps1"
if ($Uninstall) {
    & $userScript -RemoveAutostart
} else {
    & $userScript -EnableAutostart
}
