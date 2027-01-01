#Requires -RunAsAdministrator
# Elevated half of package_launcher.ps1. Its window closes as soon as it ends, so
# the output also goes to a log that the launcher reads from the original session.
param(
    [Parameter(Mandatory = $true)][ValidateSet("install", "uninstall")][string]$Step,
    [Parameter(Mandatory = $true)][Guid]$RunId,
    [string]$PayloadDir = "",
    [switch]$AlsoUninstallEqualizerAPO,
    [switch]$RemoveConfig
)

$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "lib_install.ps1")

$logPath = Get-MachineLogPath -RunId $RunId
[System.IO.Directory]::CreateDirectory((Split-Path -Parent $logPath)) | Out-Null
$logStream = [System.IO.File]::Open($logPath, 'CreateNew', 'Write', 'Read')
$log = New-Object System.IO.StreamWriter($logStream, (New-Object System.Text.UTF8Encoding($false)))
$log.AutoFlush = $true

# The launcher runs the user step itself, in the original session.
$stepParams = @{ SkipUserStep = $true }
if ($Step -eq "install") {
    $stepParams.PayloadDir = $PayloadDir
} else {
    $stepParams.AlsoUninstallEqualizerAPO = $AlsoUninstallEqualizerAPO
    $stepParams.RemoveConfig = $RemoveConfig
}

$exitCode = 0
try {
    # The error stream stays separate: merging it would turn any stderr line of a
    # native tool into a terminating error. Both scripts report failure by throwing.
    & (Join-Path $PSScriptRoot "$Step.ps1") @stepParams 3>&1 6>&1 | ForEach-Object {
        $line = ConvertTo-MachineLogLine -Record $_
        $log.WriteLine($line)
        Write-Host $line
    }
} catch {
    $line = ConvertTo-MachineLogLine -Record $_
    $log.WriteLine($line)
    $log.WriteLine($_.InvocationInfo.PositionMessage)
    Write-Host $line -ForegroundColor Red
    $exitCode = 1
} finally {
    $log.Dispose()
}
exit $exitCode
