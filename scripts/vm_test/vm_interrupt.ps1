# Stops a real installation at its worst moment: FxProperties is open to administrators
# and the effect slots have not been written yet.

function Get-InterruptedInstallText {
    param([Parameter(Mandatory = $true)][string]$InstallText)
    $grant = '-GrantAccess { [JaXfiNative.RegOwnershipHelper]::GrantAdminsFullControl($xfi.FxSubKey) }'
    $position = $InstallText.IndexOf($grant)
    if ($position -lt 0 -or $InstallText.IndexOf($grant, $position + 1) -ge 0) {
        throw "install.ps1 has changed: the place where the test stops it was not found exactly once."
    }
    return $InstallText.Replace($grant, $grant.TrimEnd('}') + '; Stop-Process -Id $PID -Force }')
}

function Invoke-InterruptedInstall {
    param([string]$PackageDir, [string]$WorkDir, [string]$EndpointGuid)
    $copy = Join-Path $WorkDir "interrupted_package"
    Copy-Item -LiteralPath $PackageDir -Destination $copy -Recurse
    $installScript = Join-Path $copy "scripts\install.ps1"
    $patched = Get-InterruptedInstallText -InstallText ([System.IO.File]::ReadAllText($installScript))
    [System.IO.File]::WriteAllText($installScript, $patched, (New-Object System.Text.UTF8Encoding($true)))

    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $copy "scripts\run_machine_step.ps1") `
        -Step install -RunId ([Guid]::NewGuid()) -PayloadDir (Join-Path $copy "payload")
    if ($LASTEXITCODE -eq 0) { throw "The installation was supposed to be stopped but ran to the end." }
    $owner = (Get-Acl -LiteralPath "HKLM:\$($script:RenderRoot)\$EndpointGuid\FxProperties").GetOwner([System.Security.Principal.SecurityIdentifier]).Value
    if ($owner -ne "S-1-5-32-544") { throw "The installation stopped too early or too late: the owner of FxProperties is $owner." }
}
