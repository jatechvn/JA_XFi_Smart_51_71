# Shared by the offline Registry tests: remaps HKLM to a private hive file for THIS
# PROCESS ONLY, so the machine's Registry is never opened for writing.

function Mount-PrivateHklm {
    param([Parameter(Mandatory = $true)][string]$HiveFile)
    Add-Type -TypeDefinition @"
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
public static class PrivateHive {
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode)]
    static extern int RegLoadAppKeyW(string file, out IntPtr key, int access, int options, int reserved);
    [DllImport("advapi32.dll")]
    static extern int RegOverridePredefKey(IntPtr predefined, IntPtr replacement);
    public static void MountAsHklm(string file) {
        IntPtr key;
        int rc = RegLoadAppKeyW(file, out key, 0xF003F, 0, 0);
        if (rc == 0) rc = RegOverridePredefKey(new IntPtr(unchecked((int)0x80000002)), key);
        if (rc != 0) throw new Win32Exception(rc);
    }
}
"@
    # ConvertTo-Json loads assemblies that read HKLM, so load them before the remap.
    $null = [PSCustomObject]@{ a = 1 } | ConvertTo-Json | ConvertFrom-Json
    $null = Get-Item HKLM:\SOFTWARE
    [PrivateHive]::MountAsHklm($HiveFile)
    if (Test-Path "HKLM:\SOFTWARE\Microsoft\Windows NT") { throw "HKLM was not remapped; refusing to continue." }
}
