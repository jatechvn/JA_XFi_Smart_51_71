#Requires -RunAsAdministrator
param(
    [string]$PayloadDir = "",
    [switch]$SkipAudioRestart,
    [switch]$NoStartTray,
    [switch]$EnableAutostart,
    [switch]$SkipUserStep
)

$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = Split-Path -Parent $ScriptDir
. (Join-Path $ScriptDir "lib_install.ps1")
Initialize-InstallNativeHelpers

$ExpectedEapoSha256 = "7403BE7427BBE1936A40DDED082829B6E217FC4F5990FEE5CBA501F0AE055AFA"
$EapoDir = "C:\Program Files\EqualizerAPO"
$EapoVstDir = Join-Path $EapoDir "VSTPlugins"
$EapoConfigDir = Join-Path $EapoDir "config"
$EapoConfigTxt = Join-Path $EapoConfigDir "config.txt"
$EapoRuleTxt = Join-Path $EapoConfigDir "xfi_auto_51_71.txt"
$EapoDllDest = Join-Path $EapoVstDir "xfi_smart_51_71.dll"

$TrayInstallDir = "C:\Program Files\JA_XFi_Smart_51_71"
$TrayExeDest = Join-Path $TrayInstallDir "xfi_smart_tray.exe"
$ProgramDataDir = "C:\ProgramData\JA_XFi_Smart_51_71"
$ConfigIniPath = Join-Path $ProgramDataDir "config.ini"

if ([string]::IsNullOrWhiteSpace($PayloadDir)) {
    $candidate = Join-Path $RepoRoot "payload"
    if (Test-Path -LiteralPath (Join-Path $candidate "xfi_smart_51_71.dll")) {
        $PayloadDir = $candidate
    } else {
        $PayloadDir = $null
    }
}

if ($PayloadDir) {
    $EapoInstaller = Join-Path $PayloadDir "EqualizerAPO-x64-1.4.2.exe"
    $DllSrc = Join-Path $PayloadDir "xfi_smart_51_71.dll"
    $TraySrc = Join-Path $PayloadDir "xfi_smart_tray.exe"
    $RuleSrc = Join-Path $PayloadDir "xfi_auto_51_71.txt"
    $IniDefaultSrc = Join-Path $PayloadDir "config.ini.default"
} else {
    $EapoInstaller = Join-Path $RepoRoot "vendor\EqualizerAPO-x64-1.4.2.exe"
    $DllSrc = Join-Path $RepoRoot "target\release\xfi_smart_51_71.dll"
    $TraySrc = Join-Path $RepoRoot "target\release\xfi_smart_tray.exe"
    $RuleSrc = $null
    $IniDefaultSrc = $null
}

Write-Host "=== JA_XFi_Smart_51_71 v1.3.0 All-in-One Installer (Machine Scope) ===" -ForegroundColor Cyan

# The package can be unpacked anywhere. -Path would read [ ] in a folder name as a wildcard.
if (-not (Test-Path -LiteralPath $DllSrc)) { throw "Missing DLL payload: $DllSrc" }
if (-not (Test-Path -LiteralPath $TraySrc)) { throw "Missing Tray EXE payload: $TraySrc" }

function Find-XFiEndpoint {
    $renderRoot = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render"
    $candidates = @()
    foreach ($ep in (Get-ChildItem $renderRoot -ErrorAction SilentlyContinue)) {
        $devState = (Get-ItemProperty $ep.PSPath -ErrorAction SilentlyContinue).DeviceState
        if ($devState -ne 1) { continue }
        $props = Get-ItemProperty (Join-Path $ep.PSPath "Properties") -ErrorAction SilentlyContinue
        if (-not $props) { continue }
        $friendly = "$($props.'{b3f8fa53-0004-438e-9003-51a46e139bfc},6')"
        $name = "$($props.'{a45c254e-df1c-4efd-8020-67d146a850e0},2')"

        if (Test-IsXFiEndpoint -Props $props) {
            $score = 0
            if ($name -match "Speakers") { $score += 10 }
            if ($friendly -match "Creative SB X-Fi") { $score += 5 }
            $candidates += [PSCustomObject]@{
                Guid     = $ep.PSChildName
                Friendly = $friendly
                Name     = $name
                Score    = $score
                Props    = $props
                FxPath   = Join-Path $ep.PSPath "FxProperties"
                FxSubKey = "SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\$($ep.PSChildName)\FxProperties"
            }
        }
    }
    return $candidates | Sort-Object Score -Descending | Select-Object -First 1
}

function Read-EndpointFxSnapshot {
    param([string]$FxPath)
    $item = Get-ItemProperty -Path $FxPath -ErrorAction SilentlyContinue
    $has = {
        param($n)
        return ($null -ne $item) -and ($null -ne $item.PSObject.Properties[$n])
    }
    return [PSCustomObject]@{
        HasLfx = (& $has $script:PkeyLfx)
        Lfx    = if (& $has $script:PkeyLfx) { "$($item.$($script:PkeyLfx))" } else { "" }
        HasGfx = (& $has $script:PkeyGfx)
        Gfx    = if (& $has $script:PkeyGfx) { "$($item.$($script:PkeyGfx))" } else { "" }
        HasSfx = (& $has $script:PkeySfx)
        Sfx    = if (& $has $script:PkeySfx) { "$($item.$($script:PkeySfx))" } else { "" }
        HasMfx = (& $has $script:PkeyMfx)
        Mfx    = if (& $has $script:PkeyMfx) { "$($item.$($script:PkeyMfx))" } else { "" }
        HasEfx = (& $has $script:PkeyEfx)
        Efx    = if (& $has $script:PkeyEfx) { "$($item.$($script:PkeyEfx))" } else { "" }
    }
}

$audioSvc = Get-Service -Name "Audiosrv" -ErrorAction SilentlyContinue
$audioInitialStatus = if ($audioSvc) { $audioSvc.Status } else { $null }
$audioStoppedByUs = $false

try {
    # 1. Install Equalizer APO 1.4.2 if missing
    Write-Host "`n[1/8] Checking Equalizer APO..." -ForegroundColor Yellow
    if (-not (Test-Path (Join-Path $EapoDir "EqualizerAPO.dll"))) {
        if (-not (Test-Path -LiteralPath $EapoInstaller)) {
            throw "Equalizer APO is not installed and installer not found at: $EapoInstaller"
        }
        $actualHash = (Get-FileHash -LiteralPath $EapoInstaller -Algorithm SHA256).Hash
        if ($actualHash -ne $ExpectedEapoSha256) {
            throw "Equalizer APO installer SHA-256 mismatch!`nActual:   $actualHash`nExpected: $ExpectedEapoSha256"
        }
        Write-Host "  Installing Equalizer APO 1.4.2 silently (/S)..."
        $proc = Start-Process -FilePath $EapoInstaller -ArgumentList "/S" -Wait -PassThru
        if ($proc.ExitCode -ne 0) {
            throw "Equalizer APO silent install failed with exit code $($proc.ExitCode)"
        }
        Start-Sleep -Milliseconds 500
        Get-Process -Name "DeviceSelector","Configurator" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        if (-not (Test-Path (Join-Path $EapoDir "EqualizerAPO.dll"))) {
            throw "EqualizerAPO.dll still missing after install."
        }
        Write-Host "  Equalizer APO 1.4.2 installed successfully." -ForegroundColor Green
    } else {
        Write-Host "  Equalizer APO already installed at $EapoDir." -ForegroundColor Green
    }

    # Fail before any Registry change: a config.txt we cannot edit would stop the
    # install after the endpoint is already hooked.
    Assert-EapoConfigSupported -ConfigPath $EapoConfigTxt

    # 2. Detect Creative SB X-Fi. Nothing is hooked yet, see step 7.
    Write-Host "`n[2/8] Detecting Creative SB X-Fi..." -ForegroundColor Yellow
    $xfi = Find-XFiEndpoint
    if (-not $xfi) {
        Write-Warning "Active Creative SB X-Fi (PCI\VEN_1102&DEV_000B) not found. Launching DeviceSelector.exe for manual selection."
        $ds = Join-Path $EapoDir "DeviceSelector.exe"
        if (Test-Path $ds) {
            $dsProc = Start-Process -FilePath $ds -Wait -PassThru
            if ($dsProc.ExitCode -ne 0) {
                throw "DeviceSelector.exe exited with code $($dsProc.ExitCode)."
            }
        }
        $xfi = Find-XFiEndpoint
        if (-not $xfi) { throw "No active Creative SB X-Fi endpoint found." }
    }
    Write-Host "  Found: $($xfi.Friendly) - $($xfi.Name) ($($xfi.Guid))" -ForegroundColor Green
    $fmtBlob = $xfi.Props.'{f19f064d-082c-4e27-bc73-6882a1bb8e4c},0'
    $fmt = Get-DeviceFormatInfo -Blob $fmtBlob
    if ($fmt) {
        $ok = ($fmt.Channels -eq 8) -and ($fmt.Mask -eq 0x63F) -and ($fmt.SampleRate -eq 48000)
        if (-not $ok) {
            Write-Warning ("Speaker format is {0} Hz, {1}ch (mask=0x{2:X}). Recommended: 48000 Hz, 8ch, 7.1 Surround (0x63F) in 'mmsys.cpl'!" -f $fmt.SampleRate, $fmt.Channels, $fmt.Mask)
        } else {
            Write-Host ("  Speaker format OK: {0} Hz, {1}ch (mask=0x{2:X})" -f $fmt.SampleRate, $fmt.Channels, $fmt.Mask) -ForegroundColor Green
        }
    }

    # 3. Stop running Tray App & deploy VST DLL (with backup, stop Audiosrv only on file lock)
    Write-Host "`n[3/8] Deploying xfi_smart_51_71.dll..." -ForegroundColor Yellow
    Get-Process -Name "xfi_smart_tray" -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $TrayExeDest } | Stop-Process -Force -ErrorAction Stop
    Start-Sleep -Milliseconds 300

    New-Item -ItemType Directory -Force -Path $EapoVstDir | Out-Null
    if (Test-Path $EapoDllDest) {
        $vstBackupDir = Join-Path $EapoVstDir "backup"
        New-Item -ItemType Directory -Force -Path $vstBackupDir | Out-Null
        $stamp = Get-Date -Format "yyyyMMdd_HHmmss"
        $bakFile = Join-Path $vstBackupDir "xfi_smart_51_71_$stamp.dll"
        Copy-Item -Path $EapoDllDest -Destination $bakFile -Force
        if (-not (Test-Path $bakFile) -or (Get-Item $bakFile).Length -le 0) {
            throw "DLL backup verification failed: $bakFile"
        }
        Write-Host "  Backed up previous DLL -> $bakFile"
    }

    try {
        Copy-Item -LiteralPath $DllSrc -Destination $EapoDllDest -Force -ErrorAction Stop
        Write-Host "  Copied DLL -> $EapoDllDest" -ForegroundColor Green
    } catch {
        if (-not (Test-IsFileLockError $_)) {
            throw
        }
        Write-Host "  DLL is locked by audiodg.exe; stopping Audiosrv to swap cleanly..."
        if ($audioInitialStatus -eq 'Running') {
            # Set first: Stop-Service can throw after the service has already stopped.
            $audioStoppedByUs = $true
            Stop-Service -Name "Audiosrv" -Force
            Start-Sleep -Milliseconds 400
        }
        Copy-Item -LiteralPath $DllSrc -Destination $EapoDllDest -Force -ErrorAction Stop
        Write-Host "  Copied DLL -> $EapoDllDest" -ForegroundColor Green
    }

    # 4. Write Equalizer APO config files safely (preserving custom filters, encoding, and newlines)
    Write-Host "`n[4/8] Configuring Equalizer APO rules..." -ForegroundColor Yellow
    New-Item -ItemType Directory -Force -Path $EapoConfigDir | Out-Null
    if ($RuleSrc -and (Test-Path -LiteralPath $RuleSrc)) {
        Copy-Item -LiteralPath $RuleSrc -Destination $EapoRuleTxt -Force
    } else {
        $ruleContent = @"
# Auto-detect 5.1 Legacy (RL/RR -> SL/SR) vs 7.1 Native (all 8ch independent)
# Managed by JA_XFi_Smart_51_71 v1.3.0 All-in-One
Stage: post-mix
Device: Creative SB X-Fi
Channel: L R C LFE RL RR SL SR
VSTPlugin: Library "C:\Program Files\EqualizerAPO\VSTPlugins\xfi_smart_51_71.dll"
"@
        Set-Content -Path $EapoRuleTxt -Value $ruleContent -Encoding ASCII
    }

    $cfgStatus = Update-EapoConfigFile -ConfigPath $EapoConfigTxt -BackupOrigPath (Join-Path $EapoConfigDir "config.txt.orig") `
        -DeviceText "$($xfi.Friendly) $($xfi.Name) $($xfi.Guid)"
    Write-Host "  config.txt status: $cfgStatus" -ForegroundColor Green

    # 5. Create ProgramData config directory with Authenticated Users Modify ACL
    Write-Host "`n[5/8] Setting up ProgramData config store..." -ForegroundColor Yellow
    New-Item -ItemType Directory -Force -Path $ProgramDataDir | Out-Null
    & icacls.exe $ProgramDataDir /grant "*S-1-5-11:(OI)(CI)M" /T /C | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "icacls.exe failed on $ProgramDataDir with exit code $LASTEXITCODE"
    }
    if (-not (Test-Path $ConfigIniPath)) {
        if ($IniDefaultSrc -and (Test-Path -LiteralPath $IniDefaultSrc)) {
            Copy-Item -LiteralPath $IniDefaultSrc -Destination $ConfigIniPath -Force
        } else {
            $defaultIni = "# JA_XFi_Smart_51_71 configuration`r`nmode=auto`r`nunlatch_silence_ms=2500`r`nthreshold_db_x10=-720`r`n"
            Set-Content -Path $ConfigIniPath -Value $defaultIni -Encoding ASCII
        }
        Write-Host "  Created default $ConfigIniPath" -ForegroundColor Green
    } else {
        Write-Host "  Preserved existing $ConfigIniPath" -ForegroundColor Green
    }
    & icacls.exe $ConfigIniPath /grant "*S-1-5-11:M" /C | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "icacls.exe failed on $ConfigIniPath with exit code $LASTEXITCODE"
    }

    # 6. Install Tray App & machine-wide shortcuts
    Write-Host "`n[6/8] Installing xfi_smart_tray.exe & shortcuts..." -ForegroundColor Yellow
    New-Item -ItemType Directory -Force -Path $TrayInstallDir | Out-Null
    Copy-Item -LiteralPath $TraySrc -Destination $TrayExeDest -Force
    Write-Host "  Installed Tray App -> $TrayExeDest" -ForegroundColor Green

    $ShortcutName = "JA X-Fi Smart 5.1-7.1.lnk"
    $DesktopShortcut = Join-Path ([Environment]::GetFolderPath('CommonDesktopDirectory')) $ShortcutName
    $StartMenuDir = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) "JA X-Fi Smart 5.1-7.1"
    $StartMenuShortcut = Join-Path $StartMenuDir $ShortcutName

    New-Item -ItemType Directory -Force -Path $StartMenuDir | Out-Null
    $wsh = New-Object -ComObject WScript.Shell
    try {
        foreach ($lnkPath in @($DesktopShortcut, $StartMenuShortcut)) {
            $sc = $wsh.CreateShortcut($lnkPath)
            $sc.TargetPath = $TrayExeDest
            $sc.WorkingDirectory = $TrayInstallDir
            $sc.IconLocation = "$TrayExeDest,0"
            $sc.Description = "JA X-Fi Smart 5.1/7.1 Audio Router & Monitor"
            $sc.Save()
        }
    } finally {
        [System.Runtime.InteropServices.Marshal]::ReleaseComObject($wsh) | Out-Null
    }
    Write-Host "  Created Desktop shortcut    -> $DesktopShortcut" -ForegroundColor Green
    Write-Host "  Created Start Menu shortcut -> $StartMenuShortcut" -ForegroundColor Green

    try {
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class JaXfiShellRefresh {
    [DllImport("shell32.dll")]
    public static extern void SHChangeNotify(int wEventId, int uFlags, IntPtr dwItem1, IntPtr dwItem2);
}
"@ -ErrorAction SilentlyContinue
        [JaXfiShellRefresh]::SHChangeNotify(0x08000000, 0x0000, [IntPtr]::Zero, [IntPtr]::Zero)
    } catch {}

    # 7. Hook last: if an earlier step fails, the endpoint must not be left running
    # Equalizer APO with its stock configuration (-6 dB preamp and sample filters).
    Write-Host "`n[7/8] Hooking Equalizer APO onto Creative SB X-Fi..." -ForegroundColor Yellow
    $backupDir = Join-Path $EapoDir "backup"
    New-Item -ItemType Directory -Force -Path $backupDir | Out-Null
    $childRoot = "HKLM:\SOFTWARE\EqualizerAPO\Child APOs"
    $childKey = Join-Path $childRoot $xfi.Guid

    $hookResult = $null
    try {
        $hookResult = Invoke-SafeFxHook `
            -EndpointGuid $xfi.Guid `
            -BackupDir $backupDir `
            -ReadFx { Read-EndpointFxSnapshot -FxPath $xfi.FxPath } `
            -WriteFx { param($name, $val) Set-ItemProperty -Path $xfi.FxPath -Name $name -Value $val -Force } `
            -WriteChildApo {
                param($map)
                if (-not (Test-Path $childRoot)) { New-Item -Path $childRoot -Force | Out-Null }
                if (-not (Test-Path $childKey)) { New-Item -Path $childKey -Force | Out-Null }
                foreach ($entry in $map.GetEnumerator()) {
                    New-ItemProperty -Path $childKey -Name $entry.Key -Value $entry.Value -PropertyType String -Force | Out-Null
                }
            } `
            -ExportRegBackup {
                param($dest)
                $regExportKey = "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\$($xfi.Guid)\FxProperties"
                & reg.exe export $regExportKey $dest /y | Out-Null
                if ($LASTEXITCODE -ne 0) {
                    throw "reg.exe export failed with exit code $LASTEXITCODE"
                }
            } `
            -GetSecurity { [JaXfiNative.RegOwnershipHelper]::GetSecuritySnapshot($xfi.FxSubKey) } `
            -ReadFxValues { Read-RegistrySnapshot -Path $xfi.FxPath -Names @($script:PkeyLfx, $script:PkeyGfx) } `
            -ReadChildApo { param($names) Read-RegistrySnapshot -Path $childKey -Names $names } `
            -RestoreFx { param($snap) Restore-RegistrySnapshot -Path $xfi.FxPath -Snapshot $snap } `
            -RestoreChildApo { param($snap, $expected) Restore-RegistrySnapshot -Path $childKey -Snapshot $snap -Expected $expected } `
            -GrantAccess { [JaXfiNative.RegOwnershipHelper]::GrantAdminsFullControl($xfi.FxSubKey) } `
            -RestoreSecurity {
                param($owner, $dacl)
                [JaXfiNative.RegOwnershipHelper]::RestoreSecurity($xfi.FxSubKey, $owner, $dacl)
            }

        if ($hookResult.Status -eq "already_hooked" -and $hookResult.AclRepaired) {
            Write-Host "  Equalizer APO LFX/GFX hook is already active; restored FxProperties permissions left open by an interrupted run." -ForegroundColor Green
        } elseif ($hookResult.Status -eq "already_hooked") {
            Write-Host "  Equalizer APO LFX/GFX hook is already active (verified, no changes)." -ForegroundColor Green
        } else {
            Write-Host "  Hooked & verified Equalizer APO LFX/GFX (backup: $($hookResult.RegBackup))." -ForegroundColor Green
        }
    } catch {
        if ($_.Exception.Message -like 'JA_XFI_ROLLBACK_FAILED:*' -or
            $_.Exception.Message -like 'JA_XFI_UNSAFE_BACKUP:*') { throw }
        Write-Warning "Automatic FxProperties hook failed: $($_.Exception.Message)"
        $ds = Join-Path $EapoDir "DeviceSelector.exe"
        if (Test-Path $ds) {
            Write-Warning "Opening DeviceSelector.exe — please select Creative SB X-Fi Speakers and close."
            $dsProc = Start-Process -FilePath $ds -Wait -PassThru
            if ($dsProc.ExitCode -ne 0) {
                throw "DeviceSelector.exe exited with code $($dsProc.ExitCode)."
            }
        }
        # Verify hook after DeviceSelector fallback as well
        $fxAfter = Read-EndpointFxSnapshot -FxPath $xfi.FxPath
        if ($fxAfter.Lfx -ne $script:EapoLfxClsid -or $fxAfter.Gfx -ne $script:EapoGfxClsid) {
            throw "Equalizer APO hook verification FAILED after fallback (LFX='$($fxAfter.Lfx)', GFX='$($fxAfter.Gfx)')."
        }
        Write-Host "  Verified Equalizer APO hook after DeviceSelector." -ForegroundColor Green
    }
} finally {
    # Always restore Audiosrv back to its initial running state if we stopped it
    if ($audioStoppedByUs) {
        Write-Host "  Restoring Audiosrv to Running state..." -ForegroundColor Yellow
        Restore-RunningAudioService | Out-Null
    }
}

# 8. Reload Audiosrv (if originally running & not skipped) & optionally run per-user step
Write-Host "`n[8/8] Finalizing services..." -ForegroundColor Yellow
Complete-AudioServiceRun -InitialStatus $audioInitialStatus -SkipRestart:$SkipAudioRestart

if (-not $SkipUserStep) {
    Write-Host "Run scripts/install_user.ps1 from the desktop user's normal session to set up HKCU and start Tray."
}

Write-Host "`n=== Machine Installation Complete! ===" -ForegroundColor Cyan
Write-Host "DLL:        $EapoDllDest"
Write-Host "Tray App:   $TrayExeDest"
Write-Host "Desktop:    $DesktopShortcut"
Write-Host "Start Menu: $StartMenuShortcut"
Write-Host "Config:     $ConfigIniPath"
