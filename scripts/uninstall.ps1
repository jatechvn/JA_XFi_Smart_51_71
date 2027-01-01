#Requires -RunAsAdministrator
param(
    [switch]$AlsoUninstallEqualizerAPO,
    [switch]$RemoveConfig
)

$ErrorActionPreference = "Stop"

$EapoDir = "C:\Program Files\EqualizerAPO"
$EapoDllDest = Join-Path $EapoDir "VSTPlugins\xfi_smart_51_71.dll"
$EapoRuleTxt = Join-Path $EapoDir "config\xfi_auto_51_71.txt"
$EapoConfigTxt = Join-Path $EapoDir "config\config.txt"
$TrayInstallDir = "C:\Program Files\JA_XFi_Smart_51_71"
$ProgramDataDir = "C:\ProgramData\JA_XFi_Smart_51_71"
$RunKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"

Write-Host "=== JA_XFi_Smart_51_71 Uninstaller ===" -ForegroundColor Cyan

Get-Process -Name "xfi_smart_tray" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

Remove-ItemProperty -Path $RunKey -Name "JA_XFi_Smart_51_71" -ErrorAction SilentlyContinue

if (Test-Path $EapoConfigTxt) {
    $lines = Get-Content -Path $EapoConfigTxt | Where-Object { $_ -notmatch "xfi_auto_51_71\.txt" }
    Set-Content -Path $EapoConfigTxt -Value $lines -Encoding ASCII
}
if (Test-Path $EapoRuleTxt) {
    Remove-Item -Path $EapoRuleTxt -Force
}

if (Test-Path $EapoDllDest) {
    try {
        Remove-Item -Path $EapoDllDest -Force -ErrorAction Stop
    } catch {
        Stop-Service -Name "Audiosrv" -Force
        Start-Sleep -Milliseconds 300
        Remove-Item -Path $EapoDllDest -Force
        Start-Service -Name "Audiosrv"
    }
}

$DesktopShortcut = Join-Path ([Environment]::GetFolderPath('CommonDesktopDirectory')) "JA X-Fi Smart 5.1-7.1.lnk"
$StartMenuDir = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) "JA X-Fi Smart 5.1-7.1"
if (Test-Path $DesktopShortcut) {
    Remove-Item -Path $DesktopShortcut -Force
}
if (Test-Path $StartMenuDir) {
    Remove-Item -Path $StartMenuDir -Recurse -Force
}

if (Test-Path $TrayInstallDir) {
    Remove-Item -Path $TrayInstallDir -Recurse -Force
}

if ($RemoveConfig -and (Test-Path $ProgramDataDir)) {
    Remove-Item -Path $ProgramDataDir -Recurse -Force
}

Restart-Service -Name "Audiosrv" -Force

if ($AlsoUninstallEqualizerAPO) {
    $uninst = Join-Path $EapoDir "Uninstall.exe"
    if (Test-Path $uninst) {
        Start-Process -FilePath $uninst -Wait
    }
}

Write-Host "Uninstall complete." -ForegroundColor Green
