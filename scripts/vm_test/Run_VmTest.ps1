# Installs and uninstalls the All-in-One package in a virtual machine whose audio output
# was renamed to an X-Fi, and compares the system before and after. See HUONG_DAN.md.
param(
    [ValidateSet("Auto", "Clean", "CustomConfig", "Interrupted", "DriverUpdate")][string]$Scenario = "Auto",
    [string]$PackageZip = "",
    [string]$WorkRoot = "C:\JA_XFi_VmTest"
)

$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "vm_guard.ps1")
Assert-IsTestVm
foreach ($part in "vm_endpoint", "vm_state", "vm_plugin", "vm_package", "vm_scenarios") { . (Join-Path $PSScriptRoot "$part.ps1") }

if (-not $PackageZip) { $PackageZip = Find-TestPackage -Folder (Split-Path -Parent $PSScriptRoot) }
$PackageZip = (Resolve-Path -LiteralPath $PackageZip).ProviderPath
$packageHash = Assert-PackageHash -ZipPath $PackageZip
$runRoot = Join-Path $WorkRoot (Get-Date -Format "yyyyMMdd_HHmmss")
New-Item -ItemType Directory -Path $runRoot -Force | Out-Null
$packageDir = Expand-TestPackage -ZipPath $PackageZip -Destination $runRoot

. (Join-Path $packageDir "scripts\lib_install.ps1")
Initialize-InstallNativeHelpers
if (-not (Test-IsDesktopUserSession)) { throw "Start the kit by double-clicking Run_VmTest.cmd, not with 'Run as administrator'." }
$endpointGuid = Get-ActiveEndpointGuid

$windows = Get-CimInstance -ClassName Win32_OperatingSystem
$report = New-Object System.Collections.Generic.List[string]
$report.Add("Package:  $(Split-Path -Leaf $PackageZip) ($packageHash)")
$report.Add("Windows:  $($windows.Caption), version $($windows.Version)")
$report.Add("UAC:      $(if (Test-IsElevated) { 'off or built-in Administrator, every process is elevated' } else { 'on, started without administrator rights' })")
$report.Add("Equalizer APO before the test: $(if (Test-Path -LiteralPath (Join-Path $script:EapoDir 'EqualizerAPO.dll')) { 'installed' } else { 'not installed' })")
$report.Add("")

$hasFailed = $false
foreach ($name in $script:PlannedScenarios[$Scenario]) {
    $context = [PSCustomObject]@{ EndpointGuid = $endpointGuid; PackageDir = $packageDir; RunDir = (Join-Path $runRoot $name) }
    New-Item -ItemType Directory -Path $context.RunDir | Out-Null
    $checks = New-Object System.Collections.Generic.List[object]
    try {
        # Collected one by one, so checks made before a failing step still get reported.
        Invoke-TestScenario -Name $name -Context $context | ForEach-Object { $checks.Add($_) }
    } catch {
        $checks.Add([PSCustomObject]@{ Status = "FAIL"; Name = "$name did not finish"; Detail = $_.Exception.Message })
    }
    foreach ($check in $checks) {
        $line = "{0,-5} {1}" -f $check.Status, $check.Name
        if ($check.Detail) { $line += "`r`n      $($check.Detail)" }
        $report.Add($line)
        $color = switch ($check.Status) { "PASS" { "Green" } "FAIL" { "Red" } default { "Yellow" } }
        Write-Host $line -ForegroundColor $color
    }
    if (@($checks | Where-Object { $_.Status -eq "FAIL" }).Count -gt 0) {
        # The next scenario would start from a state this one has damaged.
        $report.Add("Stopped after $name. Copy $runRoot out of the VM first, then go back to the VM snapshot before the next run.")
        $hasFailed = $true
        break
    }
}

# The installer's own logs, in case its window was closed too early to read
$installerLogs = Split-Path -Parent (Get-MachineLogPath -RunId ([Guid]::NewGuid()))
if (Test-Path -LiteralPath $installerLogs) { Copy-Item -LiteralPath $installerLogs -Destination (Join-Path $runRoot "installer_logs") -Recurse }

$reportPath = Join-Path $runRoot "report.txt"
$report.Add("")
$report.Add("Result: $(if ($hasFailed) { 'FAIL' } else { 'no FAIL; read the CHECK and KNOWN lines, they are not passes' })")
Set-Content -LiteralPath $reportPath -Value $report -Encoding UTF8
Write-Host "`n$($report[$report.Count - 1])`nReport: $reportPath"
exit $(if ($hasFailed) { 1 } else { 0 })
