param(
    [switch]$EnableAutostart,
    [switch]$NoStartTray,
    [switch]$RemoveAutostart
)

$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
. (Join-Path $ScriptDir "lib_install.ps1")

$TrayInstallDir = "C:\Program Files\JA_XFi_Smart_51_71"
$TrayExeDest = Join-Path $TrayInstallDir "xfi_smart_tray.exe"
$RunKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$RunName = "JA_XFi_Smart_51_71"

if ($RemoveAutostart) {
    $entry = Get-ItemProperty -LiteralPath $RunKey -Name $RunName -ErrorAction SilentlyContinue
    if ($entry) { Remove-ItemProperty -LiteralPath $RunKey -Name $RunName }
    return
}

Write-Host "=== JA_XFi_Smart_51_71 User Session Setup ===" -ForegroundColor Cyan

if (-not (Test-Path $TrayExeDest)) {
    throw "Tray executable not found: $TrayExeDest"
}

# 1. Disable MPC-HC64 CustomChannelMapping for this user profile if installed
$mpcKey = "HKCU:\Software\MPC-HC\MPC-HC\Settings"
if (Test-Path $mpcKey) {
    Set-ItemProperty -Path $mpcKey -Name "CustomChannelMapping" -Value 0 -Type DWord -Force
    Write-Host "  MPC-HC64 detected: set CustomChannelMapping = 0." -ForegroundColor Green
}

# 2. Configure HKCU autostart with properly quoted EXE path
if ($EnableAutostart) {
    if (-not (Test-Path -LiteralPath $RunKey)) { New-Item -Path $RunKey | Out-Null }
    $quoted = "`"$TrayExeDest`""
    New-ItemProperty -Path $RunKey -Name $RunName -Value $quoted -PropertyType String -Force | Out-Null
    $verifyVal = (Get-ItemProperty -Path $RunKey -Name $RunName -ErrorAction Stop).$RunName
    if ($verifyVal -ne $quoted) {
        throw "Failed to verify HKCU Run entry (got '$verifyVal', expected '$quoted')."
    }
    Write-Host "  Enabled HKCU autostart: $quoted" -ForegroundColor Green
}

# 3. Launch Tray in the caller's actual session and verify real PID + token integrity level
if (-not $NoStartTray) {
    Initialize-InstallNativeHelpers
    $sessionId = (Get-Process -Id $PID).SessionId
    $proc = Get-Process -Name "xfi_smart_tray" -ErrorAction SilentlyContinue |
        Where-Object { $_.SessionId -eq $sessionId -and $_.Path -eq $TrayExeDest } |
        Select-Object -First 1
    if (-not $proc) {
        $proc = Start-Process -FilePath $TrayExeDest -WorkingDirectory $TrayInstallDir -PassThru
        Start-Sleep -Milliseconds 900
    }
    if ($proc.HasExited) { throw "Tray exited before launch could be verified." }
    $ilSid = [JaXfiNative.ProcessIntegrityHelper]::GetIntegrityLevelSid($proc.Id)
    if ($ilSid -ne (Get-ExpectedTrayIntegritySid)) {
        throw "Tray PID $($proc.Id) has unexpected integrity level $ilSid."
    }
    Write-Host "  Tray running: PID=$($proc.Id), SessionId=$($proc.SessionId), integrity level $ilSid." -ForegroundColor Green
}
