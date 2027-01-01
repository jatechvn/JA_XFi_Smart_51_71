#Requires -RunAsAdministrator
param(
    [switch]$AlsoUninstallEqualizerAPO,
    [switch]$RemoveConfig,
    [switch]$SkipUserStep
)

$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
. (Join-Path $ScriptDir "lib_install.ps1")

$EapoDir = "C:\Program Files\EqualizerAPO"
$EapoDllDest = Join-Path $EapoDir "VSTPlugins\xfi_smart_51_71.dll"
$EapoRuleTxt = Join-Path $EapoDir "config\xfi_auto_51_71.txt"
$EapoConfigTxt = Join-Path $EapoDir "config\config.txt"
$TrayInstallDir = "C:\Program Files\JA_XFi_Smart_51_71"
$ProgramDataDir = "C:\ProgramData\JA_XFi_Smart_51_71"

Write-Host "=== JA_XFi_Smart_51_71 Uninstaller ===" -ForegroundColor Cyan

$audioSvc = Get-Service -Name "Audiosrv" -ErrorAction SilentlyContinue
$audioInitialStatus = if ($audioSvc) { $audioSvc.Status } else { $null }
$audioStoppedByUs = $false

try {
    Initialize-InstallNativeHelpers
    Restore-InstalledEndpointHooks -BackupDir (Join-Path $EapoDir "backup")

    $trayExe = Join-Path $TrayInstallDir "xfi_smart_tray.exe"
    Get-Process -Name "xfi_smart_tray" -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $trayExe } | Stop-Process -Force -ErrorAction Stop
    Start-Sleep -Milliseconds 300

    if (Test-Path $EapoConfigTxt) {
        $rmStatus = Remove-EapoConfigInclude -ConfigPath $EapoConfigTxt
        Write-Host "  config.txt update: $rmStatus" -ForegroundColor Green
    }
    if (Test-Path $EapoRuleTxt) {
        Remove-Item -Path $EapoRuleTxt -Force
    }

    if (Test-Path $EapoDllDest) {
        try {
            Remove-Item -Path $EapoDllDest -Force -ErrorAction Stop
        } catch {
            if (-not (Test-IsFileLockError $_)) {
                throw
            }
            if ($audioInitialStatus -eq 'Running') {
                # Set first: Stop-Service can throw after the service has already stopped.
                $audioStoppedByUs = $true
                Stop-Service -Name "Audiosrv" -Force
                Start-Sleep -Milliseconds 300
            }
            Remove-Item -Path $EapoDllDest -Force -ErrorAction Stop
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
} finally {
    if ($audioStoppedByUs) {
        Restore-RunningAudioService | Out-Null
    }
}

Complete-AudioServiceRun -InitialStatus $audioInitialStatus

if ($AlsoUninstallEqualizerAPO) {
    $uninst = Join-Path $EapoDir "Uninstall.exe"
    if (Test-Path $uninst) {
        $p = Start-Process -FilePath $uninst -Wait -PassThru
        if ($p.ExitCode -ne 0) {
            Write-Warning "Equalizer APO uninstaller exited with code $($p.ExitCode)"
        }
    }
}

if (-not $SkipUserStep) {
    # This elevated process may belong to another account, so it cannot know whose HKCU to clean.
    Write-Host "Tray autostart is a per-user setting and was not changed. Run scripts\install_user.ps1 -RemoveAutostart from the desktop user's normal session to remove it."
}

# Hooks made by older releases have no journal and look the same as hooks the user
# made with DeviceSelector, so report them instead of removing them. With
# -AlsoUninstallEqualizerAPO the hooks are left to Equalizer APO's own uninstaller.
$stillHooked = @(if (-not $AlsoUninstallEqualizerAPO) { Get-HookedXFiEndpoint })
foreach ($endpoint in $stillHooked) {
    Write-Warning ("Equalizer APO is still active on Creative SB X-Fi $endpoint. This uninstaller has no backup showing that it added this hook, so it was left in place. " +
        "If you do not use Equalizer APO yourself, open '$(Join-Path $EapoDir "DeviceSelector.exe")', clear the device and restart Windows.")
}
if ($stillHooked.Count -gt 0) {
    Write-Host "Uninstall complete, except for the Equalizer APO hook described above." -ForegroundColor Yellow
} else {
    Write-Host "Uninstall complete." -ForegroundColor Green
}
