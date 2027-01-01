# Shared installer/uninstaller helpers for JA_XFi_Smart_51_71 (testable offline without touching live system state)

$script:EapoLfxClsid = "{EACD2258-FCAC-4FF4-B36D-419E924A6D79}"
$script:EapoGfxClsid = "{EC1CC9CE-FAED-4822-828A-82A81A6F018F}"
$script:PkeyLfx = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},1"
$script:PkeyGfx = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},2"
$script:PkeySfx = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},5"
$script:PkeyMfx = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},6"
$script:PkeyEfx = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},7"

$script:ManagedBegin = "# [JA_XFi_Smart_51_71:BEGIN]"
$script:ManagedEnd = "# [JA_XFi_Smart_51_71:END]"
$script:ManagedJoin = "# [JA_XFi_Smart_51_71:JOIN]"
$script:RuleIncludeLine = "Include: xfi_auto_51_71.txt"
# Releases up to 1.2.1 wrote a bare line: alone in the file, or followed by an empty line.
$script:LegacyWholeFile = '\AInclude: xfi_auto_51_71\.txt(?:\r?\n)*\z'
$script:LegacyAppendedLine = '(?m)^Include: xfi_auto_51_71\.txt\r\n(?=\r\n)'
$script:ActiveRuleInclude = '(?im)^[ \t]*Include:[ \t]*xfi_auto_51_71\.txt[ \t]*\r?$'
$script:AdminsSid = "S-1-5-32-544"
$script:RenderRootSubKey = 'SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render'

function Initialize-InstallNativeHelpers {
    if ("JaXfiNative.RegOwnershipHelper" -as [type]) {
        return
    }
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Security.AccessControl;
using System.Security.Principal;
using Microsoft.Win32;

namespace JaXfiNative {
    // Native Windows x64 LUID (8 bytes, 4-byte alignment)
    [StructLayout(LayoutKind.Sequential)]
    public struct LUID {
        public uint LowPart;
        public int HighPart;
    }

    // Native Windows x64 TOKEN_PRIVILEGES (16 bytes: PrivilegeCount@0, Luid@4, Attributes@12)
    [StructLayout(LayoutKind.Sequential)]
    public struct TOKEN_PRIVILEGES {
        public uint PrivilegeCount;
        public LUID Luid;
        public uint Attributes;
    }

    public static class RegOwnershipHelper {
        [DllImport("advapi32.dll", SetLastError = true)]
        static extern bool OpenProcessToken(IntPtr ProcessHandle, uint DesiredAccess, out IntPtr TokenHandle);
        [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        static extern bool LookupPrivilegeValue(string lpSystemName, string lpName, out LUID lpLuid);
        [DllImport("advapi32.dll", SetLastError = true)]
        static extern bool AdjustTokenPrivileges(
            IntPtr TokenHandle,
            bool DisableAllPrivileges,
            ref TOKEN_PRIVILEGES NewState,
            uint BufferLength,
            IntPtr PreviousState,
            IntPtr ReturnLength
        );
        [DllImport("kernel32.dll")]
        static extern IntPtr GetCurrentProcess();
        [DllImport("kernel32.dll")]
        static extern bool CloseHandle(IntPtr hObject);

        const uint TOKEN_ADJUST_PRIVILEGES = 0x20;
        const uint TOKEN_QUERY = 0x08;
        const uint SE_PRIVILEGE_ENABLED = 0x02;
        const int ERROR_NOT_ALL_ASSIGNED = 1300;

        public static int TokenPrivilegesSize() { return Marshal.SizeOf(typeof(TOKEN_PRIVILEGES)); }
        public static int TokenPrivilegesLuidOffset() { return (int)Marshal.OffsetOf(typeof(TOKEN_PRIVILEGES), "Luid"); }
        public static int TokenPrivilegesAttrOffset() { return (int)Marshal.OffsetOf(typeof(TOKEN_PRIVILEGES), "Attributes"); }

        static void EnablePrivilege(string name) {
            IntPtr token;
            if (!OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, out token)) {
                int err = Marshal.GetLastWin32Error();
                throw new InvalidOperationException("OpenProcessToken failed for " + name + " (Win32 error " + err + ")");
            }
            try {
                TOKEN_PRIVILEGES tp = new TOKEN_PRIVILEGES();
                tp.PrivilegeCount = 1;
                tp.Attributes = SE_PRIVILEGE_ENABLED;
                if (!LookupPrivilegeValue(null, name, out tp.Luid)) {
                    int err = Marshal.GetLastWin32Error();
                    throw new InvalidOperationException("LookupPrivilegeValue failed for " + name + " (Win32 error " + err + ")");
                }
                bool ok = AdjustTokenPrivileges(token, false, ref tp, 0, IntPtr.Zero, IntPtr.Zero);
                int lastErr = Marshal.GetLastWin32Error();
                if (!ok) {
                    throw new InvalidOperationException("AdjustTokenPrivileges failed for " + name + " (Win32 error " + lastErr + ")");
                }
                if (lastErr == ERROR_NOT_ALL_ASSIGNED) {
                    throw new InvalidOperationException("Privilege not assigned to process token: " + name + " (ERROR_NOT_ALL_ASSIGNED=1300)");
                }
            } finally {
                CloseHandle(token);
            }
        }

        public static string[] GetSecuritySnapshot(string hklmSubKey) {
            using (var key = Registry.LocalMachine.OpenSubKey(
                hklmSubKey,
                RegistryKeyPermissionCheck.ReadSubTree,
                RegistryRights.ReadPermissions)) {
                if (key == null) throw new Exception("Registry key not found: HKLM\\" + hklmSubKey);
                var sec = key.GetAccessControl(AccessControlSections.Owner | AccessControlSections.Access);
                string owner = sec.GetOwner(typeof(SecurityIdentifier)).Value;
                string daclSddl = sec.GetSecurityDescriptorSddlForm(AccessControlSections.Access);
                return new string[] { owner, daclSddl };
            }
        }

        public static void GrantAdminsFullControl(string hklmSubKey) {
            EnablePrivilege("SeTakeOwnershipPrivilege");
            EnablePrivilege("SeRestorePrivilege");
            var admins = new SecurityIdentifier(WellKnownSidType.BuiltinAdministratorsSid, null);

            using (var key = Registry.LocalMachine.OpenSubKey(
                hklmSubKey,
                RegistryKeyPermissionCheck.ReadWriteSubTree,
                RegistryRights.ReadPermissions | RegistryRights.TakeOwnership)) {
                if (key == null) throw new Exception("Registry key not found: HKLM\\" + hklmSubKey);
                var sec = key.GetAccessControl(AccessControlSections.Owner);
                sec.SetOwner(admins);
                key.SetAccessControl(sec);
            }
            using (var key = Registry.LocalMachine.OpenSubKey(
                hklmSubKey,
                RegistryKeyPermissionCheck.ReadWriteSubTree,
                RegistryRights.ReadPermissions | RegistryRights.ChangePermissions)) {
                if (key == null) throw new Exception("Registry key not found: HKLM\\" + hklmSubKey);
                var sec = key.GetAccessControl(AccessControlSections.Access);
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

        public static void RestoreSecurity(string hklmSubKey, string ownerSid, string daclSddl) {
            EnablePrivilege("SeTakeOwnershipPrivilege");
            EnablePrivilege("SeRestorePrivilege");
            using (var key = Registry.LocalMachine.OpenSubKey(
                hklmSubKey,
                RegistryKeyPermissionCheck.ReadWriteSubTree,
                RegistryRights.ReadPermissions | RegistryRights.TakeOwnership | RegistryRights.ChangePermissions)) {
                if (key == null) return;
                var sec = key.GetAccessControl(AccessControlSections.Owner | AccessControlSections.Access);
                if (!string.IsNullOrEmpty(daclSddl)) {
                    sec.SetSecurityDescriptorSddlForm(daclSddl, AccessControlSections.Access);
                }
                if (!string.IsNullOrEmpty(ownerSid)) {
                    sec.SetOwner(new SecurityIdentifier(ownerSid));
                }
                key.SetAccessControl(sec);
            }
        }
    }

    public static class AtomicFile {
        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode, ExactSpelling = true)]
        static extern bool ReplaceFileW(string destination, string replacement, string backup, uint flags, IntPtr exclude, IntPtr reserved);

        public static void Replace(string destination, string replacement) {
            if (!ReplaceFileW(destination, replacement, null, 0, IntPtr.Zero, IntPtr.Zero)) {
                throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
            }
        }
    }

    public static class ProcessIntegrityHelper {
        [DllImport("kernel32.dll", SetLastError = true)]
        static extern IntPtr OpenProcess(uint desiredAccess, bool inheritHandle, int processId);
        [DllImport("advapi32.dll", SetLastError = true)]
        static extern bool OpenProcessToken(IntPtr processHandle, uint desiredAccess, out IntPtr tokenHandle);
        [DllImport("advapi32.dll", SetLastError = true)]
        static extern bool GetTokenInformation(IntPtr tokenHandle, int tokenInformationClass, IntPtr tokenInformation, int tokenInformationLength, out int returnLength);
        [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        static extern bool ConvertSidToStringSidW(IntPtr sid, out IntPtr stringSid);
        [DllImport("kernel32.dll")]
        static extern IntPtr LocalFree(IntPtr hMem);
        [DllImport("kernel32.dll")]
        static extern bool CloseHandle(IntPtr hObject);

        [StructLayout(LayoutKind.Sequential)]
        struct SID_AND_ATTRIBUTES {
            public IntPtr Sid;
            public uint Attributes;
        }

        const uint PROCESS_QUERY_LIMITED_INFORMATION = 0x1000;
        const uint TOKEN_QUERY = 0x0008;
        const int TokenElevationType = 18;
        const int TokenIntegrityLevel = 25;

        // TOKEN_ELEVATION_TYPE: 1 = token is not split, 2 = elevated half, 3 = limited half
        public static int GetElevationType() {
            IntPtr token;
            IntPtr self = System.Diagnostics.Process.GetCurrentProcess().Handle;
            if (!OpenProcessToken(self, TOKEN_QUERY, out token)) {
                throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
            }
            IntPtr value = Marshal.AllocHGlobal(sizeof(int));
            try {
                int length;
                if (!GetTokenInformation(token, TokenElevationType, value, sizeof(int), out length)) {
                    throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
                }
                return Marshal.ReadInt32(value);
            } finally {
                Marshal.FreeHGlobal(value);
                CloseHandle(token);
            }
        }

        public static string GetIntegrityLevelSid(int pid) {
            IntPtr hProc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
            if (hProc == IntPtr.Zero) return "UNKNOWN(OpenProcess=" + Marshal.GetLastWin32Error() + ")";
            try {
                IntPtr hTok;
                if (!OpenProcessToken(hProc, TOKEN_QUERY, out hTok)) {
                    return "UNKNOWN(OpenProcessToken=" + Marshal.GetLastWin32Error() + ")";
                }
                try {
                    int len = 0;
                    GetTokenInformation(hTok, TokenIntegrityLevel, IntPtr.Zero, 0, out len);
                    if (len <= 0) return "UNKNOWN(GetTokenInformationLen)";
                    IntPtr buf = Marshal.AllocHGlobal(len);
                    try {
                        if (!GetTokenInformation(hTok, TokenIntegrityLevel, buf, len, out len)) {
                            return "UNKNOWN(GetTokenInformation=" + Marshal.GetLastWin32Error() + ")";
                        }
                        var tml = (SID_AND_ATTRIBUTES)Marshal.PtrToStructure(buf, typeof(SID_AND_ATTRIBUTES));
                        IntPtr pStr;
                        if (!ConvertSidToStringSidW(tml.Sid, out pStr)) {
                            return "UNKNOWN(ConvertSid)";
                        }
                        try {
                            return Marshal.PtrToStringUni(pStr) ?? "UNKNOWN";
                        } finally {
                            LocalFree(pStr);
                        }
                    } finally {
                        Marshal.FreeHGlobal(buf);
                    }
                } finally {
                    CloseHandle(hTok);
                }
            } finally {
                CloseHandle(hProc);
            }
        }
    }
}
"@
}

function Test-IsElevated {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    return ([Security.Principal.WindowsPrincipal]$identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Test-IsAlwaysElevatedSession {
    # With UAC turned off, or for the built-in Administrator, Windows does not split
    # the token. Such a user has no unelevated session to run anything from.
    if (-not (Test-IsElevated)) { return $false }
    Initialize-InstallNativeHelpers
    return [JaXfiNative.ProcessIntegrityHelper]::GetElevationType() -eq 1
}

function Test-OwnsDesktop {
    $session = (Get-Process -Id $PID).SessionId
    $user = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    foreach ($shell in Get-CimInstance -ClassName Win32_Process -Filter "Name = 'explorer.exe' AND SessionId = $session") {
        if ((Invoke-CimMethod -InputObject $shell -MethodName GetOwnerSid).Sid -eq $user) { return $true }
    }
    return $false
}

function Test-IsDesktopUserSession {
    # The launcher writes HKCU and starts the Tray, so it must run as the desktop user.
    # "Run as administrator" can switch to another account, hence the desktop check.
    if (-not (Test-IsElevated)) { return $true }
    return (Test-IsAlwaysElevatedSession) -and (Test-OwnsDesktop)
}

function Get-ExpectedTrayIntegritySid {
    if (Test-IsAlwaysElevatedSession) { return "S-1-16-12288" } # High: the only level this session has
    return "S-1-16-8192" # Medium
}

function Get-DeviceFormatInfo {
    param([byte[]]$Blob)
    if (-not ($Blob -is [byte[]]) -or $Blob.Length -lt 26) {
        return $null
    }
    # PROPVARIANT BLOB header is 8 bytes; WAVEFORMATEX begins at offset 8:
    # +0 wFormatTag (u16), +2 nChannels (u16), +4 nSamplesPerSec (u32), +20 dwChannelMask (u32 for WAVEFORMATEXTENSIBLE)
    $wFormatTag = [BitConverter]::ToUInt16($Blob, 8)
    $channels = [BitConverter]::ToUInt16($Blob, 10)
    $sampleRate = [BitConverter]::ToUInt32($Blob, 12)
    $mask = [uint32]0
    if ($wFormatTag -eq 0xFFFE -and $Blob.Length -ge 32) {
        $mask = [BitConverter]::ToUInt32($Blob, 28)
    }
    return [PSCustomObject]@{
        FormatTag  = $wFormatTag
        Channels   = $channels
        SampleRate = $sampleRate
        Mask       = $mask
    }
}

function Test-IsFileLockError {
    param([System.Management.Automation.ErrorRecord]$ErrorRecord)
    if (-not $ErrorRecord -or -not $ErrorRecord.Exception) {
        return $false
    }
    $ex = $ErrorRecord.Exception
    while ($null -ne $ex) {
        if ($ex -is [System.IO.IOException]) {
            $hr = $ex.HResult -band 0xFFFFFFFF
            if ($hr -eq 0x80070020 -or $hr -eq 0x80070021) {
                return $true
            }
        }
        $ex = $ex.InnerException
    }
    return $false
}

function ConvertFrom-ConfigBytes {
    param([byte[]]$Bytes)
    $offset = 0
    $enc = New-Object System.Text.UTF8Encoding($false, $true)
    if ($Bytes.Length -ge 3 -and $Bytes[0] -eq 0xEF -and $Bytes[1] -eq 0xBB -and $Bytes[2] -eq 0xBF) {
        $enc = New-Object System.Text.UTF8Encoding($true, $true)
        $offset = 3
    } elseif ($Bytes.Length -ge 2 -and $Bytes[0] -eq 0xFF -and $Bytes[1] -eq 0xFE) {
        $enc = New-Object System.Text.UnicodeEncoding($false, $true, $true)
        $offset = 2
    } elseif ($Bytes.Length -ge 2 -and $Bytes[0] -eq 0xFE -and $Bytes[1] -eq 0xFF) {
        $enc = New-Object System.Text.UnicodeEncoding($true, $true, $true)
        $offset = 2
    }
    $isSupported = $true
    try {
        $text = $enc.GetString($Bytes, $offset, $Bytes.Length - $offset)
    } catch [System.Text.DecoderFallbackException] {
        if ($enc -is [System.Text.UTF8Encoding]) {
            # ANSI files are common here. Latin-1 maps every byte to one char and
            # back, so our ASCII lines can be edited without changing user bytes.
            $enc = [System.Text.Encoding]::GetEncoding(28591)
            $text = $enc.GetString($Bytes)
        } else {
            $text = ""
            $isSupported = $false
        }
    }
    # A NUL means UTF-16 without a BOM or binary data: ASCII lines cannot be added.
    if ($text.Contains([char]0)) { $isSupported = $false }
    $newline = if ($text.Contains("`r`n")) { "`r`n" } elseif ($text.Contains("`n")) { "`n" } else { "`r`n" }
    return [PSCustomObject]@{
        Text = $text; Encoding = $enc; Newline = $newline; Bytes = $Bytes; IsSupported = $isSupported
    }
}

function Read-TextWithMeta {
    param([string]$Path)
    return ConvertFrom-ConfigBytes -Bytes ([System.IO.File]::ReadAllBytes($Path))
}

function Assert-EapoConfigSupported {
    param([Parameter(Mandatory = $true)][string]$ConfigPath)
    if (-not (Test-Path -LiteralPath $ConfigPath)) { return }
    if (-not (Read-TextWithMeta -Path $ConfigPath).IsSupported) {
        throw "Unsupported configuration encoding: $ConfigPath. Save it as UTF-8 and run the installer again."
    }
}

function Write-EapoConfigBytes {
    param([string]$Path, [byte[]]$Bytes)
    $tempPath = "$Path.$([Guid]::NewGuid().ToString('N')).tmp"
    try {
        [System.IO.File]::WriteAllBytes($tempPath, $Bytes)
        if ([System.IO.File]::Exists($Path)) {
            Initialize-InstallNativeHelpers
            [JaXfiNative.AtomicFile]::Replace($Path, $tempPath)
        } else {
            [System.IO.File]::Move($tempPath, $Path)
        }
    } finally {
        if ([System.IO.File]::Exists($tempPath)) {
            [System.IO.File]::Delete($tempPath)
        }
    }
}

function Test-IsUnmodifiedDefaultEapoConfig {
    param([string]$Text)
    $lines = @($Text -split "\r?\n" | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    return $lines.Count -eq 2 -and $lines[0] -match '^Preamp:\s*-6\s*dB$' -and
        $lines[1] -match '^Include:\s*example\.txt$'
}

function Get-EapoActiveScope {
    # After a Device line that does not match, Equalizer APO ignores every command up
    # to the next Device line. The rule also needs the post-mix stage to be selected.
    # Returns the last Device/Stage pattern if it hides text that follows it.
    # $DeviceText is what EAPO matches against: "device name connection name GUID".
    param([string]$Text, [string]$DeviceText)
    $last = @{}
    foreach ($command in "Device", "Stage") {
        $found = [regex]::Matches($Text, "(?m)^[ \t]*$command[ \t]*:([^\r\n]*)")
        if ($found.Count -gt 0) { $last[$command] = $found[$found.Count - 1].Groups[1].Value.Trim() }
    }
    $reachesDevice = @("$($last.Device)" -split ';' | Where-Object {
        $words = @($_.Trim() -split '\s+')
        $_.Trim() -eq "all" -or @($words | Where-Object { -not $DeviceText.Contains($_) }).Count -eq 0
    }).Count -gt 0
    $stages = @("$($last.Stage)" -split '\s+')
    return [PSCustomObject]@{
        Device = if ($last.ContainsKey("Device") -and -not $reachesDevice) { $last.Device } else { $null }
        Stage  = if ($last.ContainsKey("Stage") -and "post-mix" -notin $stages) { $last.Stage } else { $null }
    }
}

function New-EapoManagedBlock {
    param([string]$Newline, $Scope, [switch]$Join, [string]$OriginalBase64)
    $lines = @(
        $script:ManagedBegin
        if ($Join) { $script:ManagedJoin }
        if ($Scope.Device) { "Device: all" }
        if ($Scope.Stage) { "Stage: post-mix" }
        $script:RuleIncludeLine
        # Lines the user adds below later must keep the scope they would have had.
        if ($Scope.Stage) { "Stage: $($Scope.Stage)" }
        if ($Scope.Device) { "Device: $($Scope.Device)" }
        if ($OriginalBase64) { "# JA_XFi_Original=$OriginalBase64" }
        $script:ManagedEnd
    )
    return ($lines -join $Newline) + $Newline
}

function Write-ExistingIncludeNotes {
    # The Include line is already there, so nothing is written. Report what would
    # otherwise stay unnoticed: lost filters, or a rule that is never loaded.
    param([string]$ConfigPath, [string]$Text, [string]$DeviceText)
    $backupPath = "$ConfigPath.orig"
    if ($Text -cmatch $script:LegacyWholeFile -and (Test-Path -LiteralPath $backupPath)) {
        $backup = Read-TextWithMeta -Path $backupPath
        if ($backup.Text.Trim() -and -not (Test-IsUnmodifiedDefaultEapoConfig -Text $backup.Text)) {
            Write-Warning "An older version of this installer replaced your Equalizer APO filters. They are saved in $backupPath. Copy the lines you need into $ConfigPath, or uninstall to restore the whole file."
        }
    }
    $include = [regex]::Match($Text, $script:ActiveRuleInclude)
    $scope = Get-EapoActiveScope -Text $Text.Substring(0, $include.Index) -DeviceText $DeviceText
    $hiddenBy = if ($scope.Device) { "Device: $($scope.Device)" } elseif ($scope.Stage) { "Stage: $($scope.Stage)" }
    if ($hiddenBy) {
        Write-Warning "The line '$($script:RuleIncludeLine)' in $ConfigPath comes after '$hiddenBy', so Equalizer APO may not load the plugin for Creative SB X-Fi. Move it above that line."
    }
}

function Update-EapoConfigFile {
    param(
        [Parameter(Mandatory = $true)][string]$ConfigPath,
        [string]$BackupOrigPath = "$ConfigPath.orig",
        [string]$DeviceText = ""
    )
    if (-not (Test-Path -LiteralPath $ConfigPath)) {
        $text = New-EapoManagedBlock -Newline "`r`n"
        Write-EapoConfigBytes -Path $ConfigPath -Bytes ([Text.Encoding]::UTF8.GetBytes($text))
        return "created"
    }

    Assert-EapoConfigSupported -ConfigPath $ConfigPath
    $meta = Read-TextWithMeta -Path $ConfigPath
    if ($meta.Text -match $script:ActiveRuleInclude) {
        Write-ExistingIncludeNotes -ConfigPath $ConfigPath -Text $meta.Text -DeviceText $DeviceText
        return "already_present"
    }

    $nl = $meta.Newline
    if (Test-IsUnmodifiedDefaultEapoConfig -Text $meta.Text) {
        if (-not (Test-Path -LiteralPath $BackupOrigPath)) {
            [System.IO.File]::Copy($ConfigPath, $BackupOrigPath)
        }
        # Embed the exact snapshot for this install so an older .orig cannot
        # be restored accidentally on a later uninstall.
        $updated = New-EapoManagedBlock -Newline $nl -OriginalBase64 ([Convert]::ToBase64String($meta.Bytes))
        $status = "replaced_default"
    } else {
        $scope = Get-EapoActiveScope -Text $meta.Text -DeviceText $DeviceText
        if ($meta.Text -and -not $meta.Text.EndsWith("`n")) {
            $updated = $meta.Text + $nl + (New-EapoManagedBlock -Newline $nl -Scope $scope -Join)
        } else {
            $updated = $meta.Text + (New-EapoManagedBlock -Newline $nl -Scope $scope)
        }
        $status = "appended"
    }
    Write-EapoConfigBytes -Path $ConfigPath -Bytes ($meta.Encoding.GetPreamble() + $meta.Encoding.GetBytes($updated))
    return $status
}

function Remove-EapoManagedText {
    # Removes only what an installer wrote and puts $StockText where the stock lines
    # were. Every other line stays, even one the user typed inside our block.
    param([string]$Text, [string]$StockText)
    $begin = [regex]::Escape($script:ManagedBegin)
    $end = [regex]::Escape($script:ManagedEnd)
    $join = [regex]::Escape($script:ManagedJoin)
    $original = '# JA_XFi_Original=[A-Za-z0-9+/=]*'
    $eol = '(?:\r?\n|\z)'
    # The Include line plus the scope lines New-EapoManagedBlock puts around it
    $rule = "(?<device>Device: all\r?\n)?(?<stage>Stage: post-mix\r?\n)?[ \t]*(?i:Include:[ \t]*xfi_auto_51_71\.txt)[ \t]*$eol" +
        "(?(stage)(?:Stage: [^\r\n]*$eol)?)(?(device)(?:Device: [^\r\n]*$eol)?)"

    $Text = [regex]::Replace($Text, "\r?\n$begin\r?\n$join\r?\n$rule$end(?:\r?\n)?\z", '')
    $Text = [regex]::Replace($Text, "(?m)^$original$eol", $StockText.Replace('$', '$$'))
    $ownedLines = "(?m)^(?:$begin$eol|$join$eol|$end$eol|$rule)"
    $Text = [regex]::Replace($Text, "(?ms)^$begin\r?\n.*?^$end$eol", [System.Text.RegularExpressions.MatchEvaluator] {
        param($block)
        [regex]::Replace($block.Value, $ownedLines, '')
    })
    if ($Text -cmatch "(?m)^(?:$begin|$join|$end)\r?$") {
        # One of the markers was deleted by hand, so the block has no clear limits.
        return [regex]::Replace($Text, $ownedLines, '')
    }
    if ($Text -cmatch $script:LegacyWholeFile) { return '' }
    return [regex]::Replace($Text, $script:LegacyAppendedLine, '')
}

function Get-EmbeddedEapoConfig {
    # Bytes of the stock file that Update-EapoConfigFile replaced, or $null.
    param([string]$ConfigPath, [string]$Text)
    if ($Text -cnotmatch '(?m)^# JA_XFi_Original=([A-Za-z0-9+/=]*)\r?$') { return $null }
    try {
        return , [Convert]::FromBase64String($Matches[1])
    } catch [System.FormatException] {
        Write-Warning "The original configuration stored in $ConfigPath is damaged. A copy is in $ConfigPath.orig."
        return $null
    }
}

function Write-RemainingConfigNotes {
    param([string]$ConfigPath, [string]$Text)
    if ($Text -match $script:ActiveRuleInclude) {
        Write-Warning "$ConfigPath still contains your own line '$($script:RuleIncludeLine)'. The file it loads has been removed, so you can delete that line."
    }
    $backupPath = "$ConfigPath.orig"
    if (-not $Text.Trim() -and (Test-Path -LiteralPath $backupPath) -and (Read-TextWithMeta -Path $backupPath).Text.Trim()) {
        Write-Warning "$ConfigPath is now empty. An earlier configuration is saved in $backupPath."
    }
}

function Remove-EapoConfigInclude {
    param([Parameter(Mandatory = $true)][string]$ConfigPath)
    if (-not (Test-Path -LiteralPath $ConfigPath)) {
        return "missing"
    }
    $meta = Read-TextWithMeta -Path $ConfigPath
    if (-not $meta.IsSupported) {
        # Throwing here would block every later uninstall attempt as well.
        Write-Warning "Unsupported encoding, file left unchanged: $ConfigPath. Remove the line '$($script:RuleIncludeLine)' manually if it is present."
        return "unsupported_encoding"
    }
    $begin = [regex]::Escape($script:ManagedBegin)
    $end = [regex]::Escape($script:ManagedEnd)
    $include = '[ \t]*Include:[ \t]*xfi_auto_51_71\.txt[ \t]*'
    $stockBytes = Get-EmbeddedEapoConfig -ConfigPath $ConfigPath -Text $meta.Text
    if ($stockBytes -and $meta.Text -match "\A$begin\r?\n$include\r?\n# JA_XFi_Original=\S+\r?\n$end(?:\r?\n)?\z") {
        Write-EapoConfigBytes -Path $ConfigPath -Bytes $stockBytes
        return "restored_default"
    }
    # Older installers kept what they replaced only in .orig. Use it as long as
    # nothing outside the installer's own lines has been edited since.
    $legacyBackup = "$ConfigPath.orig"
    if ($meta.Text -match "\A(?:$begin\r?\n$include\r?\n$end|$include)(?:\r?\n)*\z" -and (Test-Path -LiteralPath $legacyBackup)) {
        $backup = Read-TextWithMeta -Path $legacyBackup
        if (Test-IsUnmodifiedDefaultEapoConfig -Text $backup.Text) {
            Write-EapoConfigBytes -Path $ConfigPath -Bytes $backup.Bytes
            return "restored_default"
        }
        if ($meta.Text -cmatch $script:LegacyWholeFile -and $backup.Text.Trim()) {
            Write-EapoConfigBytes -Path $ConfigPath -Bytes $backup.Bytes
            return "restored_backup"
        }
    }

    $stockText = ""
    # Loading example.txt twice would apply its filters twice.
    if ($stockBytes -and $meta.Text -notmatch '(?m)^[ \t]*Include:[ \t]*example\.txt[ \t]*\r?$') {
        $stockText = (ConvertFrom-ConfigBytes -Bytes $stockBytes).Text
        if (-not $stockText.EndsWith("`n")) { $stockText += $meta.Newline }
    }
    $updated = Remove-EapoManagedText -Text $meta.Text -StockText $stockText
    Write-RemainingConfigNotes -ConfigPath $ConfigPath -Text $updated
    if ($updated -ceq $meta.Text) {
        return "unchanged"
    }
    Write-EapoConfigBytes -Path $ConfigPath -Bytes ($meta.Encoding.GetPreamble() + $meta.Encoding.GetBytes($updated))
    if ($stockText) { return "restored_with_edits" }
    return "removed"
}

function Restore-RunningAudioService {
    # Stop-Service can time out while the service is still stopping, and a start
    # request fails in that state, so keep trying until the service really runs.
    param([int]$Attempts = 20)
    $lastError = "no start error reported"
    for ($i = 0; $i -lt $Attempts; $i++) {
        try {
            $status = (Get-Service -Name "Audiosrv" -ErrorAction Stop).Status
            if ($status -eq 'Running') { return $true }
            if ($status -eq 'Stopped') { Start-Service -Name "Audiosrv" -ErrorAction Stop }
        } catch {
            $lastError = $_.Exception.Message
        }
        Start-Sleep -Milliseconds 500
    }
    Write-Warning "Windows Audio (Audiosrv) is not running: $lastError. Start it with: Start-Service Audiosrv"
    return $false
}

function Complete-AudioServiceRun {
    param($InitialStatus, [switch]$SkipRestart)
    if ($null -eq $InitialStatus) { return }
    if ($InitialStatus -ne 'Running') {
        # Possibly left over from a killed run. Starting it could override the user's choice.
        Write-Warning "Windows Audio (Audiosrv) was already '$InitialStatus' before this run and was left that way, so there is no sound. Start it with: Start-Service Audiosrv"
        return
    }
    if (-not $SkipRestart) {
        try {
            Restart-Service -Name "Audiosrv" -Force -ErrorAction Stop
        } catch {
            Write-Warning "Windows Audio (Audiosrv) could not be restarted: $($_.Exception.Message). Restart Windows to apply the changes."
        }
    }
    if (-not (Restore-RunningAudioService)) {
        throw "Windows Audio (Audiosrv) did not return to the Running state."
    }
    Write-Host "  Audiosrv is running." -ForegroundColor Green
}

function Get-MachineLogPath {
    # Only administrators can write here, so an unelevated process cannot plant a
    # link for the elevated step to follow. Every user can read the result.
    param([Parameter(Mandatory = $true)][Guid]$RunId)
    $windowsDir = [Environment]::GetFolderPath('Windows')
    return Join-Path $windowsDir "Logs\JA_XFi_Smart_51_71\$($RunId.ToString('N')).log"
}

function ConvertTo-MachineLogLine {
    # Warnings and errors stay on one line so the launcher can pick them out.
    param($Record)
    if ($Record -is [System.Management.Automation.WarningRecord]) {
        return "WARNING: " + ($Record.Message -replace '\s*\r?\n\s*', ' ')
    }
    if ($Record -is [System.Management.Automation.ErrorRecord]) {
        return "ERROR: " + ($Record.Exception.Message -replace '\s*\r?\n\s*', ' ')
    }
    return "$Record"
}

function Test-IsEapoClsid {
    param([string]$Value)
    return ($Value -eq $script:EapoLfxClsid) -or ($Value -eq $script:EapoGfxClsid)
}


function Read-RegistrySnapshot {
    param([string]$Path, [string[]]$Names)
    $key = $null
    try {
        $key = Get-Item -LiteralPath $Path -ErrorAction Stop
    } catch [System.Management.Automation.ItemNotFoundException] {
        # A missing key is an expected snapshot. Permission errors must abort.
    }
    try {
        $keys = if ($key) { @($key.GetValueNames()) } else { @() }
        $values = foreach ($name in $Names) {
            if ($name -in $keys) {
                [PSCustomObject]@{
                    Name = $name
                    Present = $true
                    Kind = $key.GetValueKind($name).ToString()
                    Value = $key.GetValue($name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
                }
            } else {
                [PSCustomObject]@{ Name = $name; Present = $false }
            }
        }
        return [PSCustomObject]@{ KeyPresent = ($null -ne $key); Values = @($values) }
    } finally {
        if ($key) { $key.Dispose() }
    }
}

function Restore-RegistrySnapshot {
    param([string]$Path, $Snapshot, [System.Collections.IDictionary]$Expected)
    $before = Read-RegistrySnapshot -Path $Path -Names @($Snapshot.Values.Name)
    if (-not $before.KeyPresent) { return }
    foreach ($entry in $Snapshot.Values) {
        $current = $before.Values | Where-Object Name -eq $entry.Name
        if ($Expected -and (-not $Expected.Contains($entry.Name) -or
            -not $current.Present -or $current.Kind -notin 'String', 'ExpandString' -or
            $current.Value -ne $Expected[$entry.Name])) {
            continue
        }
        if ($entry.Present) {
            $value = switch ($entry.Kind) {
                'Binary' { ,([byte[]]$entry.Value) }
                'MultiString' { ,([string[]]$entry.Value) }
                default { $entry.Value }
            }
            New-ItemProperty -LiteralPath $Path -Name $entry.Name -Value $value -PropertyType $entry.Kind -Force -ErrorAction Stop | Out-Null
        } elseif ($current.Present) {
            Remove-ItemProperty -LiteralPath $Path -Name $entry.Name -ErrorAction Stop
        }
    }
    if (-not $Snapshot.KeyPresent) {
        $key = Get-Item -LiteralPath $Path -ErrorAction Stop
        try {
            $isEmpty = $key.ValueCount -eq 0 -and $key.SubKeyCount -eq 0
        } finally {
            $key.Dispose()
        }
        if ($isEmpty) { Remove-Item -LiteralPath $Path -ErrorAction Stop }
    }
}

function Get-ManagedChildApoValues {
    param($Original)
    $map = [ordered]@{
        $script:PkeyLfx = if ($Original.HasLfx -and $Original.Lfx) { "$($Original.Lfx)" } else { "!VALUE" }
        $script:PkeyGfx = if ($Original.HasGfx -and $Original.Gfx) { "$($Original.Gfx)" } else { "!VALUE" }
        $script:PkeySfx = if ($Original.HasSfx -and $Original.Sfx) { "$($Original.Sfx)" } else { "!VALUE" }
        $script:PkeyMfx = if ($Original.HasMfx -and $Original.Mfx) { "$($Original.Mfx)" } else { "!VALUE" }
        $script:PkeyEfx = if ($Original.HasEfx -and $Original.Efx) { "$($Original.Efx)" } else { "!VALUE" }
        "AllowSilentBufferModification" = "false"
        "Version" = "2"
    }
    if ($Original.HasLfx -and $Original.Lfx -and -not (Test-IsEapoClsid $Original.Lfx)) {
        $map["PreMixChild"] = "$($Original.Lfx)"
    }
    if ($Original.HasGfx -and $Original.Gfx -and -not (Test-IsEapoClsid $Original.Gfx)) {
        $map["PostMixChild"] = "$($Original.Gfx)"
    }
    return $map
}

function Get-RecordedOriginalApo {
    # DeviceSelector can hook a single slot. The value behind that hook then exists only
    # in Child APOs, where "!VALUE" and "!KEY" mean there was none.
    param([string]$SlotName, $ChildSnapshot)
    $entry = $ChildSnapshot.Values | Where-Object { $_.Name -eq $SlotName -and $_.Present } | Select-Object -First 1
    $recorded = if ($entry) { "$($entry.Value)" } else { "" }
    if ($recorded.StartsWith("!") -or (Test-IsEapoClsid $recorded)) { return "" }
    return $recorded
}

function New-EndpointJournal {
    # The uninstall baseline of one endpoint. ChildSnapshot is added by the caller.
    param([string]$EndpointGuid, $Current, $RecordedApos, $FxSnapshot, [string[]]$Acl)
    $journal = [ordered]@{ EndpointGuid = $EndpointGuid }
    $slots = [ordered]@{
        Lfx = $script:PkeyLfx; Gfx = $script:PkeyGfx; Sfx = $script:PkeySfx; Mfx = $script:PkeyMfx; Efx = $script:PkeyEfx
    }
    foreach ($slot in $slots.Keys) {
        $isPresent = [bool]$Current."Has$slot"
        $value = if ($isPresent) { "$($Current.$slot)" } else { "" }
        # An EAPO CLSID is never an original: EAPO would load itself as its own child.
        if (Test-IsEapoClsid $value) {
            $value = Get-RecordedOriginalApo -SlotName $slots[$slot] -ChildSnapshot $RecordedApos
            $isPresent = $value -ne ""
        }
        $journal["Has$slot"] = $isPresent
        $journal[$slot] = $value
    }
    $journal.OriginalOwnerSid = "$($Acl[0])"
    $journal.OriginalDaclSddl = "$($Acl[1])"
    $journal.FxSnapshot = $FxSnapshot
    $journal.ChildSnapshot = $null
    return [PSCustomObject]$journal
}

function Test-HasExplicitAdminsFullControl {
    param([string]$DaclSddl)
    if (-not $DaclSddl) { return $false }
    $fullControl = 0xF003F
    $descriptor = New-Object System.Security.AccessControl.RawSecurityDescriptor($DaclSddl)
    foreach ($ace in $descriptor.DiscretionaryAcl) {
        if ($ace.AceType -eq 'AccessAllowed' -and -not $ace.IsInherited -and
            $ace.SecurityIdentifier.Value -eq $script:AdminsSid -and
            ($ace.AccessMask -band $fullControl) -eq $fullControl) {
            return $true
        }
    }
    return $false
}

function Test-HasTemporaryFxGrant {
    # Detects what GrantAdminsFullControl leaves behind when its run is killed.
    # Comparing raw SDDL is not enough: Windows may normalise it, and restoring a
    # key that is not in this state fails because Administrators lack WRITE_DAC.
    param([string[]]$Current, [string[]]$Baseline)
    if ($Current[0] -eq $script:AdminsSid -and $Baseline[0] -ne $script:AdminsSid) { return $true }
    return (Test-HasExplicitAdminsFullControl $Current[1]) -and
        -not (Test-HasExplicitAdminsFullControl $Baseline[1])
}

function Get-BaselineSecurity {
    # The journal is written before the first grant, so its ACL is the original
    # one even when the live ACL is still the temporary grant of a killed run.
    param($Journal, [string[]]$Current)
    if ($Journal.OriginalOwnerSid -and $Journal.OriginalDaclSddl) {
        return @("$($Journal.OriginalOwnerSid)", "$($Journal.OriginalDaclSddl)")
    }
    return $Current
}

function Test-IsJournalStale {
    # A killed hook leaves each slot at its journaled value or at an EAPO CLSID.
    # Anything else was written later, for example by a driver update.
    param($Journal, $Current)
    foreach ($slot in 'Lfx', 'Gfx', 'Sfx', 'Mfx', 'Efx') {
        $live = if ($Current."Has$slot") { "$($Current.$slot)" } else { "" }
        $saved = if ($Journal."Has$slot") { "$($Journal.$slot)" } else { "" }
        if (-not (Test-IsEapoClsid $live) -and $live -ne $saved) { return $true }
    }
    return $false
}

function Move-EndpointBackupToArchive {
    # Archived names no longer match the journal filter, so a later install takes
    # a fresh baseline while the old data stays available for manual recovery.
    param(
        [Parameter(Mandatory = $true)][string]$MetaBackup,
        [switch]$KeepJournal
    )
    $dir = Split-Path -Parent $MetaBackup
    $prefix = "archived_{0:yyyyMMdd_HHmmss_fff}_" -f (Get-Date)
    $regBackup = [System.IO.Path]::ChangeExtension($MetaBackup, ".reg")
    # Move the .reg first: if this is interrupted, the journal is still in place.
    if (Test-Path -LiteralPath $regBackup) {
        [System.IO.File]::Move($regBackup, (Join-Path $dir ($prefix + (Split-Path -Leaf $regBackup))))
    }
    $archivedJournal = Join-Path $dir ($prefix + (Split-Path -Leaf $MetaBackup))
    if ($KeepJournal) {
        [System.IO.File]::Copy($MetaBackup, $archivedJournal)
    } else {
        [System.IO.File]::Move($MetaBackup, $archivedJournal)
    }
}

function Test-EndpointUsesEapo {
    param([string]$FxPath)
    $key = Get-Item -LiteralPath $FxPath -ErrorAction Stop
    try {
        foreach ($name in $key.GetValueNames()) {
            # Composite effect slots are multi-strings, so check every element.
            foreach ($value in @($key.GetValue($name))) {
                if (Test-IsEapoClsid "$value") { return $true }
            }
        }
        return $false
    } finally {
        $key.Dispose()
    }
}

function Test-IsXFiEndpoint {
    param($Props)
    $friendly = "$($Props.'{b3f8fa53-0004-438e-9003-51a46e139bfc},6')"
    $hwId = "$($Props.'{83da6326-97a6-4088-9453-a1923f573b29},3')"
    $devPath = "$($Props.'{b3f8fa53-0004-438e-9003-51a46e139bfc},2')"
    return ($friendly -match "Creative SB X-Fi") -or ($hwId -match "VEN_1102&DEV_000B") -or ($devPath -match "VEN_1102&DEV_000B")
}

function Get-HookedXFiEndpoint {
    $renderRoot = "HKLM:\$($script:RenderRootSubKey)"
    foreach ($endpoint in Get-ChildItem -LiteralPath $renderRoot -ErrorAction Stop) {
        $endpointPath = "$renderRoot\$($endpoint.PSChildName)"
        $fxPath = "$endpointPath\FxProperties"
        if (-not (Test-Path -LiteralPath $fxPath) -or -not (Test-Path -LiteralPath "$endpointPath\Properties")) { continue }
        $props = Get-ItemProperty -LiteralPath "$endpointPath\Properties" -ErrorAction Stop
        if ((Test-IsXFiEndpoint -Props $props) -and (Test-EndpointUsesEapo -FxPath $fxPath)) {
            $endpoint.PSChildName
        }
    }
}

function Restore-EndpointHook {
    param($Journal, [string]$FxSubKey, [string]$ChildPath, $ChildValues)
    $fxPath = "HKLM:\$FxSubKey"
    $expectedFx = @{ $script:PkeyLfx = $script:EapoLfxClsid; $script:PkeyGfx = $script:EapoGfxClsid }
    $current = Read-RegistrySnapshot -Path $fxPath -Names @($expectedFx.Keys)
    $hooked = @($current.Values | Where-Object { $_.Present -and $_.Value -eq $expectedFx[$_.Name] })
    $acl = [JaXfiNative.RegOwnershipHelper]::GetSecuritySnapshot($FxSubKey)
    $baselineAcl = Get-BaselineSecurity -Journal $Journal -Current $acl

    if ($hooked.Count -gt 0) {
        try {
            [JaXfiNative.RegOwnershipHelper]::GrantAdminsFullControl($FxSubKey)
            Restore-RegistrySnapshot -Path $ChildPath -Snapshot $Journal.ChildSnapshot -Expected $ChildValues
            Restore-RegistrySnapshot -Path $fxPath -Snapshot $Journal.FxSnapshot -Expected $expectedFx
        } finally {
            [JaXfiNative.RegOwnershipHelper]::RestoreSecurity($FxSubKey, $baselineAcl[0], $baselineAcl[1])
        }
        return
    }
    # Our hook is gone: a killed run stopped early, or a driver replaced it.
    # Clean up what we left, unless EAPO now uses this endpoint another way.
    if (-not (Test-EndpointUsesEapo -FxPath $fxPath)) {
        Restore-RegistrySnapshot -Path $ChildPath -Snapshot $Journal.ChildSnapshot -Expected $ChildValues
    }
    if (Test-HasTemporaryFxGrant -Current $acl -Baseline $baselineAcl) {
        [JaXfiNative.RegOwnershipHelper]::RestoreSecurity($FxSubKey, $baselineAcl[0], $baselineAcl[1])
    }
}

function Restore-InstalledEndpointHooks {
    param([string]$BackupDir)
    if (-not (Test-Path -LiteralPath $BackupDir)) { return }
    foreach ($journal in Get-ChildItem -LiteralPath $BackupDir -Filter 'backup_Creative_SB_X-Fi_*.json' -File) {
        $orig = Get-Content -LiteralPath $journal.FullName -Raw | ConvertFrom-Json
        $guid = [Guid]::Empty
        if (-not [Guid]::TryParse($orig.EndpointGuid, [ref]$guid) -or
            -not $orig.FxSnapshot -or -not $orig.ChildSnapshot) {
            Write-Warning "Endpoint backup is missing rollback data: $($journal.Name)"
            continue
        }
        $endpoint = $guid.ToString("B")
        $fxSubKey = "$($script:RenderRootSubKey)\$endpoint\FxProperties"
        $fxPath = "HKLM:\$fxSubKey"
        $childPath = "HKLM:\SOFTWARE\EqualizerAPO\Child APOs\$endpoint"
        $childValues = Get-ManagedChildApoValues $orig

        if (Test-Path -LiteralPath $fxPath) {
            Restore-EndpointHook -Journal $orig -FxSubKey $fxSubKey -ChildPath $childPath -ChildValues $childValues
        } else {
            # Windows removed the endpoint with its driver, so only our Child APOs are left.
            Restore-RegistrySnapshot -Path $childPath -Snapshot $orig.ChildSnapshot -Expected $childValues
        }

        try {
            Move-EndpointBackupToArchive -MetaBackup $journal.FullName
        } catch {
            # The endpoint is already restored and the next install checks for a stale journal.
            Write-Warning "Endpoint restored, but its backup could not be archived: $($journal.FullName): $($_.Exception.Message)"
        }
    }
}

function Repair-InterruptedFxGrant {
    # A run killed after both slots were written never reached its ACL restore.
    param([string]$MetaBackup, [scriptblock]$GetSecurity, [scriptblock]$RestoreSecurity)
    if (-not (Test-Path -LiteralPath $MetaBackup)) { return $false }
    try {
        $journal = Get-Content -LiteralPath $MetaBackup -Raw | ConvertFrom-Json
    } catch {
        Write-Warning "Cannot read endpoint backup, FxProperties permissions were not checked: ${MetaBackup}: $($_.Exception.Message)"
        return $false
    }
    $currentAcl = & $GetSecurity
    $baselineAcl = Get-BaselineSecurity -Journal $journal -Current $currentAcl
    if (-not (Test-HasTemporaryFxGrant -Current $currentAcl -Baseline $baselineAcl)) { return $false }
    try {
        & $RestoreSecurity $baselineAcl[0] $baselineAcl[1] | Out-Null
    } catch {
        throw "JA_XFI_ROLLBACK_FAILED: could not restore FxProperties permissions: $($_.Exception.Message)"
    }
    return $true
}

function Invoke-SafeFxHook {
    param(
        [Parameter(Mandatory = $true)][string]$EndpointGuid,
        [Parameter(Mandatory = $true)][string]$BackupDir,
        [Parameter(Mandatory = $true)][scriptblock]$ReadFx,
        [Parameter(Mandatory = $true)][scriptblock]$WriteFx,
        [Parameter(Mandatory = $true)][scriptblock]$WriteChildApo,
        [Parameter(Mandatory = $true)][scriptblock]$ExportRegBackup,
        [Parameter(Mandatory = $true)][scriptblock]$GetSecurity,
        [Parameter(Mandatory = $true)][scriptblock]$GrantAccess,
        [Parameter(Mandatory = $true)][scriptblock]$RestoreSecurity,
        [Parameter(Mandatory = $true)][scriptblock]$ReadFxValues,
        [Parameter(Mandatory = $true)][scriptblock]$ReadChildApo,
        [Parameter(Mandatory = $true)][scriptblock]$RestoreFx,
        [Parameter(Mandatory = $true)][scriptblock]$RestoreChildApo
    )

    $safeGuid = $EndpointGuid.Trim()
    $regBackup = Join-Path $BackupDir "backup_Creative_SB_X-Fi_$safeGuid.reg"
    $metaBackup = Join-Path $BackupDir "backup_Creative_SB_X-Fi_$safeGuid.json"

    $current = & $ReadFx
    $curLfx = if ($current.HasLfx) { "$($current.Lfx)" } else { "" }
    $curGfx = if ($current.HasGfx) { "$($current.Gfx)" } else { "" }

    if ($curLfx -eq $script:EapoLfxClsid -and $curGfx -eq $script:EapoGfxClsid) {
        $aclRepaired = Repair-InterruptedFxGrant -MetaBackup $metaBackup -GetSecurity $GetSecurity -RestoreSecurity $RestoreSecurity
        return [PSCustomObject]@{
            Status = "already_hooked"; RegBackup = $regBackup; MetaBackup = $metaBackup; AclRepaired = $aclRepaired
        }
    }

    $beforeFx = & $ReadFxValues
    $beforeAcl = & $GetSecurity
    $baselineAcl = $beforeAcl
    $orig = $null
    $fxAttempted = $false
    # The first successful snapshot is the uninstall baseline.
    if (Test-Path -LiteralPath $metaBackup) {
        $journal = Get-Content -LiteralPath $metaBackup -Raw | ConvertFrom-Json
        if (-not $journal.FxSnapshot -or -not $journal.ChildSnapshot) {
            throw "JA_XFI_UNSAFE_BACKUP: existing endpoint backup lacks rollback data: $metaBackup"
        }
        $baselineAcl = Get-BaselineSecurity -Journal $journal -Current $beforeAcl
        # A killed run may have left one slot hooked. Roll that back too if this run fails.
        $fxAttempted = (Test-IsEapoClsid $curLfx) -or (Test-IsEapoClsid $curGfx)

        if (Test-IsJournalStale -Journal $journal -Current $current) {
            # Undo our old Child APOs first, so the new baseline does not record them.
            # The old journal stays until the new one replaces it atomically.
            & $RestoreChildApo $journal.ChildSnapshot (Get-ManagedChildApoValues $journal)
            Move-EndpointBackupToArchive -MetaBackup $metaBackup -KeepJournal
            # Only the old journal knows the original behind a slot that is still hooked.
            foreach ($slot in 'Lfx', 'Gfx') {
                if (Test-IsEapoClsid "$($current.$slot)") {
                    $current."Has$slot" = [bool]$journal."Has$slot"
                    $current.$slot = "$($journal.$slot)"
                }
            }
            $beforeFx.Values = @(foreach ($entry in $beforeFx.Values) {
                if ($entry.Present -and (Test-IsEapoClsid "$($entry.Value)")) {
                    $journal.FxSnapshot.Values | Where-Object Name -eq $entry.Name
                } else {
                    $entry
                }
            })
            $curLfx = if ($current.HasLfx) { "$($current.Lfx)" } else { "" }
            $curGfx = if ($current.HasGfx) { "$($current.Gfx)" } else { "" }
        } else {
            $orig = $journal
        }
    }

    $isNewBaseline = $null -eq $orig
    if ($isNewBaseline) {
        if (-not (Test-Path $regBackup)) {
            & $ExportRegBackup $regBackup
        }
        if (-not (Test-Path $regBackup) -or (Get-Item $regBackup).Length -le 0) {
            throw "Failed to verify FxProperties registry backup file: $regBackup"
        }

        $recordedApos = & $ReadChildApo @($script:PkeyLfx, $script:PkeyGfx, $script:PkeySfx, $script:PkeyMfx, $script:PkeyEfx)
        $orig = New-EndpointJournal -EndpointGuid $safeGuid -Current $current -RecordedApos $recordedApos -FxSnapshot $beforeFx -Acl $baselineAcl
    }

    $childMap = Get-ManagedChildApoValues $orig
    if ($isNewBaseline) {
        $orig.ChildSnapshot = & $ReadChildApo @($childMap.Keys)
        $json = $orig | ConvertTo-Json -Depth 8
        Write-EapoConfigBytes -Path $metaBackup -Bytes ([Text.Encoding]::UTF8.GetBytes($json))
    }

    $aclAttempted = Test-HasTemporaryFxGrant -Current $beforeAcl -Baseline $baselineAcl
    try {
        & $WriteChildApo $childMap
        $aclAttempted = $true
        & $GrantAccess
        $fxAttempted = $true
        & $WriteFx $script:PkeyLfx $script:EapoLfxClsid
        & $WriteFx $script:PkeyGfx $script:EapoGfxClsid
        $verify = & $ReadFx
        if ($verify.Lfx -ne $script:EapoLfxClsid -or $verify.Gfx -ne $script:EapoGfxClsid) {
            throw "Hook verification failed for $safeGuid."
        }
        & $RestoreSecurity $baselineAcl[0] $baselineAcl[1]
    } catch {
        # Roll back to the baseline, not to the state this run found: after a
        # killed run that state is a half-written hook with a widened ACL.
        $hookError = $_
        $rollbackErrors = @()
        if ($fxAttempted) {
            try { & $RestoreFx $orig.FxSnapshot } catch { $rollbackErrors += $_.Exception.Message }
        }
        try { & $RestoreChildApo $orig.ChildSnapshot } catch { $rollbackErrors += $_.Exception.Message }
        if ($aclAttempted) {
            try { & $RestoreSecurity $baselineAcl[0] $baselineAcl[1] } catch { $rollbackErrors += $_.Exception.Message }
        }
        if ($rollbackErrors.Count -gt 0) {
            throw "JA_XFI_ROLLBACK_FAILED: $($hookError.Exception.Message); $($rollbackErrors -join ' | ')"
        }
        throw $hookError
    }

    return [PSCustomObject]@{ Status = "hooked"; RegBackup = $regBackup; MetaBackup = $metaBackup }
}

function Assert-BinaryVersion {
    # Both binaries talk over shared memory, so a package must not mix two builds.
    param([Parameter(Mandatory = $true)][string]$FilePath, [Parameter(Mandatory = $true)][string]$Version)
    $actual = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($FilePath).FileVersion
    if ($actual -ne "$Version.0") {
        throw "Version mismatch: $(Split-Path -Leaf $FilePath) has FileVersion '$actual', expected '$Version.0'."
    }
}

function Get-PeImportedDlls {
    param([Parameter(Mandatory = $true)][string]$FilePath)
    $bytes = [System.IO.File]::ReadAllBytes($FilePath)
    if ($bytes.Length -lt 64 -or $bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) {
        throw "Not a valid PE file: $FilePath"
    }
    $peOff = [BitConverter]::ToInt32($bytes, 0x3C)
    $sig = [BitConverter]::ToUInt32($bytes, $peOff)
    if ($sig -ne 0x00004550) { throw "Invalid PE signature: $FilePath" }

    $numSections = [BitConverter]::ToUInt16($bytes, $peOff + 6)
    $optSize = [BitConverter]::ToUInt16($bytes, $peOff + 20)
    $optOff = $peOff + 24
    $magic = [BitConverter]::ToUInt16($bytes, $optOff)
    if ($magic -ne 0x20B) { throw "Expected PE32+ (x64) binary: $FilePath" }

    # Import Directory RVA is DataDirectory[1] at optional header offset 112 + 8 = 120
    $importRva = [BitConverter]::ToUInt32($bytes, $optOff + 120)
    if ($importRva -eq 0) { return @() }

    $secTableOff = $optOff + $optSize
    $sections = @()
    for ($i = 0; $i -lt $numSections; $i++) {
        $sOff = $secTableOff + ($i * 40)
        $virtSize = [BitConverter]::ToUInt32($bytes, $sOff + 8)
        $virtAddr = [BitConverter]::ToUInt32($bytes, $sOff + 12)
        $rawSize = [BitConverter]::ToUInt32($bytes, $sOff + 16)
        $rawPtr = [BitConverter]::ToUInt32($bytes, $sOff + 20)
        $span = [Math]::Max($virtSize, $rawSize)
        $sections += [PSCustomObject]@{ VA = $virtAddr; End = ($virtAddr + $span); Raw = $rawPtr }
    }

    function RvaToRaw([uint32]$rva) {
        foreach ($s in $sections) {
            if ($rva -ge $s.VA -and $rva -lt $s.End) {
                return [int]($s.Raw + ($rva - $s.VA))
            }
        }
        return -1
    }

    $dlls = New-Object System.Collections.Generic.List[string]
    $descOff = RvaToRaw $importRva
    if ($descOff -lt 0) { return @() }
    while (($descOff + 20) -le $bytes.Length) {
        $nameRva = [BitConverter]::ToUInt32($bytes, $descOff + 12)
        if ($nameRva -eq 0) { break }
        $nameOff = RvaToRaw $nameRva
        if ($nameOff -ge 0 -and $nameOff -lt $bytes.Length) {
            $end = $nameOff
            while ($end -lt $bytes.Length -and $bytes[$end] -ne 0) { $end++ }
            $dllName = [System.Text.Encoding]::ASCII.GetString($bytes, $nameOff, $end - $nameOff)
            $dlls.Add($dllName)
        }
        $descOff += 20
    }
    return $dlls.ToArray()
}
