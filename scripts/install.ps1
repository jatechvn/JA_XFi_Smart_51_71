#Requires -RunAsAdministrator
param(
    [string]$PayloadDir = "",
    [switch]$SkipAudioRestart,
    [switch]$NoStartTray,
    [switch]$EnableAutostart
)

$ErrorActionPreference = "Stop"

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

# Equalizer APO LFX/GFX CLSIDs (classic mode, verified on Creative SB X-Fi driver 6.0.240.26)
$EapoLfxClsid = "{EACD2258-FCAC-4FF4-B36D-419E924A6D79}"
$EapoGfxClsid = "{EC1CC9CE-FAED-4822-828A-82A81A6F018F}"
$PkeyLfx = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},1"
$PkeyGfx = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},2"
$PkeySfx = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},5"
$PkeyMfx = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},6"
$PkeyEfx = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},7"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = Split-Path -Parent $ScriptDir

if ([string]::IsNullOrWhiteSpace($PayloadDir)) {
    $candidate = Join-Path $RepoRoot "payload"
    if (Test-Path (Join-Path $candidate "xfi_smart_51_71.dll")) {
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

Write-Host "=== JA_XFi_Smart_51_71 v1.2.1 All-in-One Installer ===" -ForegroundColor Cyan

if (-not (Test-Path $DllSrc)) { throw "Missing DLL payload: $DllSrc" }
if (-not (Test-Path $TraySrc)) { throw "Missing Tray EXE payload: $TraySrc" }

# --- Inline C# helper to grant Administrators Full Control on TrustedInstaller-owned FxProperties ---
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Security.AccessControl;
using System.Security.Principal;
using Microsoft.Win32;

public static class RegOwnershipHelper {
    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool OpenProcessToken(IntPtr ProcessHandle, uint DesiredAccess, out IntPtr TokenHandle);
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool LookupPrivilegeValue(string lpSystemName, string lpName, out long lpLuid);
    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool AdjustTokenPrivileges(IntPtr TokenHandle, bool DisableAllPrivileges, ref TOKEN_PRIVILEGES NewState, uint BufferLength, IntPtr PreviousState, IntPtr ReturnLength);
    [DllImport("kernel32.dll")]
    static extern IntPtr GetCurrentProcess();
    [DllImport("kernel32.dll")]
    static extern bool CloseHandle(IntPtr hObject);

    [StructLayout(LayoutKind.Sequential)]
    struct TOKEN_PRIVILEGES {
        public uint PrivilegeCount;
        public long Luid;
        public uint Attributes;
    }

    const uint TOKEN_ADJUST_PRIVILEGES = 0x20;
    const uint TOKEN_QUERY = 0x08;
    const uint SE_PRIVILEGE_ENABLED = 0x02;

    static void EnablePrivilege(string name) {
        IntPtr token;
        if (!OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, out token)) return;
        try {
            TOKEN_PRIVILEGES tp = new TOKEN_PRIVILEGES();
            tp.PrivilegeCount = 1;
            tp.Attributes = SE_PRIVILEGE_ENABLED;
            if (LookupPrivilegeValue(null, name, out tp.Luid)) {
                AdjustTokenPrivileges(token, false, ref tp, 0, IntPtr.Zero, IntPtr.Zero);
            }
        } finally {
            CloseHandle(token);
        }
    }

    public static void GrantAdminsFullControl(string hklmSubKey) {
        EnablePrivilege("SeTakeOwnershipPrivilege");
        EnablePrivilege("SeRestorePrivilege");
        var admins = new SecurityIdentifier(WellKnownSidType.BuiltinAdministratorsSid, null);

        using (var key = Registry.LocalMachine.OpenSubKey(hklmSubKey, RegistryKeyPermissionCheck.ReadWriteSubTree, RegistryRights.TakeOwnership)) {
            if (key == null) throw new Exception("Registry key not found: HKLM\\" + hklmSubKey);
            var sec = key.GetAccessControl(AccessControlSections.Owner);
            sec.SetOwner(admins);
            key.SetAccessControl(sec);
        }
        using (var key = Registry.LocalMachine.OpenSubKey(hklmSubKey, RegistryKeyPermissionCheck.ReadWriteSubTree, RegistryRights.ChangePermissions)) {
            var sec = key.GetAccessControl();
            var rule = new RegistryAccessRule(
                admins,
                RegistryRights.FullControl,
                InheritanceFlags.ContainerInherit | InheritanceFlags.ObjectInherit,
                PropagationFlags.None,
                AccessControlType.Allow
            );
            sec.AddAccessRule(rule);
            key.SetAccessControl(sec);
        }
    }
}
"@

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
        $hwId = "$($props.'{83da6326-97a6-4088-9453-a1923f573b29},3')"
        $devPath = "$($props.'{b3f8fa53-0004-438e-9003-51a46e139bfc},2')"

        $isXFi = ($friendly -match "Creative SB X-Fi") -or ($hwId -match "VEN_1102&DEV_000B") -or ($devPath -match "VEN_1102&DEV_000B")
        if ($isXFi) {
            $score = 0
            if ($name -match "Speakers") { $score += 10 }
            if ($friendly -match "Creative SB X-Fi") { $score += 5 }
            $candidates += [PSCustomObject]@{
                Guid = $ep.PSChildName
                Friendly = $friendly
                Name = $name
                Score = $score
                Props = $props
                FxPath = Join-Path $ep.PSPath "FxProperties"
                FxSubKey = "SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\$($ep.PSChildName)\FxProperties"
            }
        }
    }
    return $candidates | Sort-Object Score -Descending | Select-Object -First 1
}

function Get-ChannelMaskFromDeviceFormat($props) {
    # PKEY_AudioEngine_DeviceFormat = {f19f064d-082c-4e27-bc73-6882a1bb8e4c},0
    $blob = $props.'{f19f064d-082c-4e27-bc73-6882a1bb8e4c},0'
    if ($blob -is [byte[]] -and $blob.Length -ge 32) {
        # PROPVARIANT BLOB header is 8 bytes; WAVEFORMATEXTENSIBLE dwChannelMask is at offset 8 + 20 = 28
        $wFormatTag = [BitConverter]::ToUInt16($blob, 8)
        $channels = [BitConverter]::ToUInt16($blob, 10)
        if ($wFormatTag -eq 0xFFFE -and $blob.Length -ge 32) {
            $mask = [BitConverter]::ToUInt32($blob, 28)
            return @{ Channels = $channels; Mask = $mask }
        }
        return @{ Channels = $channels; Mask = 0 }
    }
    return $null
}

# 1. Install Equalizer APO 1.4.2 if missing
Write-Host "`n[1/7] Checking Equalizer APO..." -ForegroundColor Yellow
if (-not (Test-Path (Join-Path $EapoDir "EqualizerAPO.dll"))) {
    if (-not (Test-Path $EapoInstaller)) {
        throw "Equalizer APO is not installed and installer not found at: $EapoInstaller"
    }
    $actualHash = (Get-FileHash -Path $EapoInstaller -Algorithm SHA256).Hash
    if ($actualHash -ne $ExpectedEapoSha256) {
        throw "Equalizer APO installer SHA-256 mismatch!`nActual:   $actualHash`nExpected: $ExpectedEapoSha256"
    }
    Write-Host "  Installing Equalizer APO 1.4.2 silently (/S)..."
    $proc = Start-Process -FilePath $EapoInstaller -ArgumentList "/S" -Wait -PassThru
    if ($proc.ExitCode -ne 0) {
        throw "Equalizer APO silent install failed with exit code $($proc.ExitCode)"
    }
    # Close DeviceSelector if NSIS spawns it at the end
    Start-Sleep -Milliseconds 500
    Get-Process -Name "DeviceSelector","Configurator" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    if (-not (Test-Path (Join-Path $EapoDir "EqualizerAPO.dll"))) {
        throw "EqualizerAPO.dll still missing after install."
    }
    Write-Host "  Equalizer APO 1.4.2 installed successfully." -ForegroundColor Green
} else {
    Write-Host "  Equalizer APO already installed at $EapoDir." -ForegroundColor Green
}

# 2. Detect Creative SB X-Fi and ensure Equalizer APO hook is installed
Write-Host "`n[2/7] Detecting Creative SB X-Fi & APO hook..." -ForegroundColor Yellow
$xfi = Find-XFiEndpoint
if (-not $xfi) {
    Write-Warning "Active Creative SB X-Fi (PCI\VEN_1102&DEV_000B) not found. Launching DeviceSelector.exe for manual selection."
    $ds = Join-Path $EapoDir "DeviceSelector.exe"
    if (Test-Path $ds) { Start-Process -FilePath $ds -Wait }
} else {
    Write-Host "  Found: $($xfi.Friendly) - $($xfi.Name) ($($xfi.Guid))" -ForegroundColor Green
    $fx = Get-ItemProperty $xfi.FxPath -ErrorAction SilentlyContinue
    $curLfx = if ($fx) { "$($fx.$PkeyLfx)" } else { "" }
    $curGfx = if ($fx) { "$($fx.$PkeyGfx)" } else { "" }

    if ($curLfx -eq $EapoLfxClsid -and $curGfx -eq $EapoGfxClsid) {
        Write-Host "  Equalizer APO LFX/GFX hook is already active (idempotent, no changes)." -ForegroundColor Green
    } else {
        Write-Host "  Hooking Equalizer APO LFX/GFX onto Creative SB X-Fi..."
        $backupReg = Join-Path $EapoDir "backup_Creative SB X-Fi_Speakers.reg"
        if (-not (Test-Path $backupReg)) {
            $regKeyExport = "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\$($xfi.Guid)\FxProperties"
            & reg.exe export $regKeyExport $backupReg /y | Out-Null
            Write-Host "  Backed up original FxProperties -> $backupReg"
        }

        try {
            $childRoot = "HKLM:\SOFTWARE\EqualizerAPO\Child APOs"
            $childKey = Join-Path $childRoot $xfi.Guid
            if (-not (Test-Path $childRoot)) { New-Item -Path $childRoot -Force | Out-Null }
            if (-not (Test-Path $childKey)) { New-Item -Path $childKey -Force | Out-Null }

            $origLfx = if ($curLfx) { $curLfx } else { "!VALUE" }
            $origGfx = if ($curGfx) { $curGfx } else { "!VALUE" }
            New-ItemProperty -Path $childKey -Name $PkeyLfx -Value $origLfx -PropertyType String -Force | Out-Null
            New-ItemProperty -Path $childKey -Name $PkeyGfx -Value $origGfx -PropertyType String -Force | Out-Null
            New-ItemProperty -Path $childKey -Name $PkeySfx -Value "!VALUE" -PropertyType String -Force | Out-Null
            New-ItemProperty -Path $childKey -Name $PkeyMfx -Value "!VALUE" -PropertyType String -Force | Out-Null
            New-ItemProperty -Path $childKey -Name $PkeyEfx -Value "!VALUE" -PropertyType String -Force | Out-Null
            if ($curLfx) { New-ItemProperty -Path $childKey -Name "PreMixChild" -Value $curLfx -PropertyType String -Force | Out-Null }
            if ($curGfx) { New-ItemProperty -Path $childKey -Name "PostMixChild" -Value $curGfx -PropertyType String -Force | Out-Null }
            New-ItemProperty -Path $childKey -Name "AllowSilentBufferModification" -Value "false" -PropertyType String -Force | Out-Null
            New-ItemProperty -Path $childKey -Name "Version" -Value "2" -PropertyType String -Force | Out-Null

            [RegOwnershipHelper]::GrantAdminsFullControl($xfi.FxSubKey)
            Set-ItemProperty -Path $xfi.FxPath -Name $PkeyLfx -Value $EapoLfxClsid -Force
            Set-ItemProperty -Path $xfi.FxPath -Name $PkeyGfx -Value $EapoGfxClsid -Force
            Write-Host "  Successfully hooked Equalizer APO LFX/GFX (preserving Creative Child APOs)." -ForegroundColor Green
        } catch {
            Write-Warning "Automatic FxProperties hook failed: $($_.Exception.Message)"
            Write-Warning "Opening DeviceSelector.exe — please check Creative SB X-Fi Speakers and close."
            $ds = Join-Path $EapoDir "DeviceSelector.exe"
            if (Test-Path $ds) { Start-Process -FilePath $ds -Wait }
        }
    }

    $fmt = Get-ChannelMaskFromDeviceFormat $xfi.Props
    if ($fmt -and ($fmt.Channels -ne 8 -or ($fmt.Mask -ne 0 -and $fmt.Mask -ne 0x63F))) {
        Write-Warning ("Windows speaker configuration is currently {0}ch (mask=0x{1:X}). Please open 'mmsys.cpl' -> Speakers -> Configure -> 7.1 Surround (48 kHz)!" -f $fmt.Channels, $fmt.Mask)
    } elseif ($fmt) {
        Write-Host ("  Speaker config OK: {0}ch (mask=0x{1:X})" -f $fmt.Channels, $fmt.Mask) -ForegroundColor Green
    }
}

# 3. Stop running Tray App & deploy VST DLL (with backup)
Write-Host "`n[3/7] Deploying xfi_smart_51_71.dll..." -ForegroundColor Yellow
Get-Process -Name "xfi_smart_tray" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

New-Item -ItemType Directory -Force -Path $EapoVstDir | Out-Null
if (Test-Path $EapoDllDest) {
    $backupDir = Join-Path $EapoVstDir "backup"
    New-Item -ItemType Directory -Force -Path $backupDir | Out-Null
    $stamp = Get-Date -Format "yyyyMMdd_HHmmss"
    $bakFile = Join-Path $backupDir "xfi_smart_51_71_$stamp.dll"
    Copy-Item -Path $EapoDllDest -Destination $bakFile -Force
    Write-Host "  Backed up previous DLL -> $bakFile"
}

$audioWasStopped = $false
try {
    Copy-Item -Path $DllSrc -Destination $EapoDllDest -Force -ErrorAction Stop
    Write-Host "  Copied DLL -> $EapoDllDest" -ForegroundColor Green
} catch {
    Write-Host "  DLL is locked by audiodg.exe; restarting Audiosrv to swap cleanly..."
    Stop-Service -Name "Audiosrv" -Force
    $audioWasStopped = $true
    Start-Sleep -Milliseconds 400
    Copy-Item -Path $DllSrc -Destination $EapoDllDest -Force
    Write-Host "  Copied DLL -> $EapoDllDest" -ForegroundColor Green
}

# 4. Write Equalizer APO config files cleanly
Write-Host "`n[4/7] Configuring Equalizer APO rules..." -ForegroundColor Yellow
New-Item -ItemType Directory -Force -Path $EapoConfigDir | Out-Null
if ($RuleSrc -and (Test-Path $RuleSrc)) {
    Copy-Item -Path $RuleSrc -Destination $EapoRuleTxt -Force
} else {
    $ruleContent = @"
# Auto-detect 5.1 Legacy (RL/RR -> SL/SR) vs 7.1 Native (all 8ch independent)
# Managed by JA_XFi_Smart_51_71 v1.2.1 All-in-One
Stage: post-mix
Device: Creative SB X-Fi
Channel: L R C LFE RL RR SL SR
VSTPlugin: Library "C:\Program Files\EqualizerAPO\VSTPlugins\xfi_smart_51_71.dll"
"@
    Set-Content -Path $EapoRuleTxt -Value $ruleContent -Encoding ASCII
}

if (Test-Path $EapoConfigTxt) {
    $cfgText = Get-Content -Path $EapoConfigTxt -Raw
    $isFreshDefault = ($cfgText -match "Preamp:\s*-6\s*dB") -and ($cfgText -match "example\.txt")
    if ($isFreshDefault) {
        $origBak = Join-Path $EapoConfigDir "config.txt.orig"
        if (-not (Test-Path $origBak)) { Copy-Item -Path $EapoConfigTxt -Destination $origBak -Force }
        Set-Content -Path $EapoConfigTxt -Value "Include: xfi_auto_51_71.txt`r`n" -Encoding ASCII
        Write-Host "  Replaced fresh Equalizer APO default (-6 dB Preamp removed; original saved as config.txt.orig)." -ForegroundColor Green
    } elseif ($cfgText -notmatch "xfi_auto_51_71\.txt") {
        Add-Content -Path $EapoConfigTxt -Value "`r`nInclude: xfi_auto_51_71.txt`r`n" -Encoding ASCII
        Write-Host "  Appended 'Include: xfi_auto_51_71.txt' to existing config.txt." -ForegroundColor Green
    } else {
        Write-Host "  config.txt already includes xfi_auto_51_71.txt." -ForegroundColor Green
    }
} else {
    Set-Content -Path $EapoConfigTxt -Value "Include: xfi_auto_51_71.txt`r`n" -Encoding ASCII
    Write-Host "  Created config.txt with 'Include: xfi_auto_51_71.txt'." -ForegroundColor Green
}

# 5. Create ProgramData config directory with Authenticated Users Modify ACL
Write-Host "`n[5/7] Setting up ProgramData config store..." -ForegroundColor Yellow
New-Item -ItemType Directory -Force -Path $ProgramDataDir | Out-Null
# *S-1-5-11 = Authenticated Users (locale-independent SID)
& icacls.exe $ProgramDataDir /grant "*S-1-5-11:(OI)(CI)M" /T /C | Out-Null
if (-not (Test-Path $ConfigIniPath)) {
    if ($IniDefaultSrc -and (Test-Path $IniDefaultSrc)) {
        Copy-Item -Path $IniDefaultSrc -Destination $ConfigIniPath -Force
    } else {
        $defaultIni = "# JA_XFi_Smart_51_71 configuration`r`nmode=auto`r`nunlatch_silence_ms=2500`r`nthreshold_db_x10=-720`r`n"
        Set-Content -Path $ConfigIniPath -Value $defaultIni -Encoding ASCII
    }
    Write-Host "  Created default $ConfigIniPath" -ForegroundColor Green
} else {
    Write-Host "  Preserved existing $ConfigIniPath" -ForegroundColor Green
}
& icacls.exe $ConfigIniPath /grant "*S-1-5-11:M" /C | Out-Null

# 6. Install Tray App, create shortcuts & adjust MPC-HC64
Write-Host "`n[6/7] Installing xfi_smart_tray.exe & shortcuts..." -ForegroundColor Yellow
New-Item -ItemType Directory -Force -Path $TrayInstallDir | Out-Null
Copy-Item -Path $TraySrc -Destination $TrayExeDest -Force
Write-Host "  Installed Tray App -> $TrayExeDest" -ForegroundColor Green

$ShortcutName = "JA X-Fi Smart 5.1-7.1.lnk"
$DesktopShortcut = Join-Path ([Environment]::GetFolderPath('CommonDesktopDirectory')) $ShortcutName
$StartMenuDir = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) "JA X-Fi Smart 5.1-7.1"
$StartMenuShortcut = Join-Path $StartMenuDir $ShortcutName

New-Item -ItemType Directory -Force -Path $StartMenuDir | Out-Null
$wsh = New-Object -ComObject WScript.Shell
foreach ($lnkPath in @($DesktopShortcut, $StartMenuShortcut)) {
    $sc = $wsh.CreateShortcut($lnkPath)
    $sc.TargetPath = $TrayExeDest
    $sc.WorkingDirectory = $TrayInstallDir
    $sc.IconLocation = "$TrayExeDest,0"
    $sc.Description = "JA X-Fi Smart 5.1/7.1 Audio Router & Monitor"
    $sc.Save()
}
[System.Runtime.InteropServices.Marshal]::ReleaseComObject($wsh) | Out-Null
Write-Host "  Created Desktop shortcut    -> $DesktopShortcut" -ForegroundColor Green
Write-Host "  Created Start Menu shortcut -> $StartMenuShortcut" -ForegroundColor Green

# Notify Explorer/Shell to refresh cached shortcut icons immediately
try {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class ShellRefresh {
    [DllImport("shell32.dll")]
    public static extern void SHChangeNotify(int wEventId, int uFlags, IntPtr dwItem1, IntPtr dwItem2);
}
"@ -ErrorAction SilentlyContinue
    [ShellRefresh]::SHChangeNotify(0x08000000, 0x0000, [IntPtr]::Zero, [IntPtr]::Zero)
} catch {}

$mpcKey = "HKCU:\Software\MPC-HC\MPC-HC\Settings"
if (Test-Path $mpcKey) {
    Set-ItemProperty -Path $mpcKey -Name "CustomChannelMapping" -Value 0 -Type DWord -Force
    Write-Host "  MPC-HC64 detected: ensured CustomChannelMapping = 0." -ForegroundColor Green
}

if ($EnableAutostart) {
    $runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
    New-ItemProperty -Path $runKey -Name "JA_XFi_Smart_51_71" -Value "`"$TrayExeDest`"" -PropertyType String -Force | Out-Null
    Write-Host "  Enabled HKCU autostart for JA_XFi_Smart_51_71." -ForegroundColor Green
}

# 7. Restart Audiosrv & launch Tray App de-elevated (Medium IL)
Write-Host "`n[7/7] Finalizing services & launching Tray App..." -ForegroundColor Yellow
if ($audioWasStopped -or (-not $SkipAudioRestart)) {
    Restart-Service -Name "Audiosrv" -Force
    Start-Sleep -Seconds 1
    Write-Host "  Audiosrv restarted — audiodg.exe will load the new DLL." -ForegroundColor Green
}

if (-not $NoStartTray) {
    # Launching through explorer.exe drops elevation so Tray runs at standard Medium IL.
    Start-Process -FilePath "explorer.exe" -ArgumentList "`"$TrayExeDest`""
    Start-Sleep -Milliseconds 800
    Write-Host "  Launched xfi_smart_tray.exe (standard user Medium IL)." -ForegroundColor Green
}

Write-Host "`n=== Installation Complete! ===" -ForegroundColor Cyan
Write-Host "DLL:        $EapoDllDest"
Write-Host "Tray App:   $TrayExeDest"
Write-Host "Desktop:    $DesktopShortcut"
Write-Host "Start Menu: $StartMenuShortcut"
Write-Host "Config:     $ConfigIniPath"
