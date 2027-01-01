# Finds out whether Equalizer APO really runs the plugin while sound is playing.

function Read-PluginTelemetry {
    # Offsets follow SharedState in crates/shared-ipc/src/lib.rs. Returns $null if the
    # plugin has not created the mapping. An access error is reported: the Tray, which
    # runs with the same rights, would not get through either.
    param([string]$MappingName = "Global\JA_XFi_Smart_51_71_SHM_V2")
    try {
        $mapping = [System.IO.MemoryMappedFiles.MemoryMappedFile]::OpenExisting($MappingName, [System.IO.MemoryMappedFiles.MemoryMappedFileRights]::Read)
    } catch [System.IO.FileNotFoundException] {
        return $null
    }
    try {
        $view = $mapping.CreateViewAccessor(0, 320, [System.IO.MemoryMappedFiles.MemoryMappedFileAccess]::Read)
        try {
            return [PSCustomObject]@{
                Version   = $view.ReadUInt32(4)
                HostPid   = [int]($view.ReadUInt64(24) -shr 32)
                Heartbeat = $view.ReadUInt64(128)
            }
        } finally {
            $view.Dispose()
        }
    } finally {
        $mapping.Dispose()
    }
}

function New-ToneFile {
    # One second of a quiet 440 Hz tone, 48 kHz stereo; repeats without a click
    param([Parameter(Mandatory = $true)][string]$Path)
    $frames = 48000
    $writer = New-Object System.IO.BinaryWriter([System.IO.File]::Create($Path))
    try {
        $ascii = [System.Text.Encoding]::ASCII
        $writer.Write($ascii.GetBytes("RIFF")); $writer.Write([int](36 + $frames * 4)); $writer.Write($ascii.GetBytes("WAVEfmt "))
        $writer.Write([int]16); $writer.Write([int16]1); $writer.Write([int16]2); $writer.Write([int]48000)
        $writer.Write([int]192000); $writer.Write([int16]4); $writer.Write([int16]16)
        $writer.Write($ascii.GetBytes("data")); $writer.Write([int]($frames * 4))
        for ($frame = 0; $frame -lt $frames; $frame++) {
            $sample = [int16](3000 * [Math]::Sin(2 * [Math]::PI * 440 * $frame / $frames))
            $writer.Write($sample); $writer.Write($sample)
        }
    } finally {
        $writer.Dispose()
    }
}

function Measure-PluginActivity {
    # Returns "" if audiodg.exe keeps processing blocks, otherwise what was seen instead.
    param([Parameter(Mandatory = $true)][string]$TonePath)
    $player = New-Object System.Media.SoundPlayer($TonePath)
    try {
        $player.PlayLooping()
        Start-Sleep -Seconds 3
        $first = Read-PluginTelemetry
        Start-Sleep -Seconds 1
        $second = Read-PluginTelemetry
    } finally {
        $player.Stop()
        $player.Dispose()
    }
    if (-not $first -or -not $second) { return "no shared memory: the plugin was not loaded while the test tone was playing" }
    $hostName = "$((Get-Process -Id $second.HostPid -ErrorAction SilentlyContinue).ProcessName)"
    if ($second.Heartbeat -le $first.Heartbeat) { return "the plugin is loaded but processes no sound (heartbeat stays at $($second.Heartbeat))" }
    if ($hostName -ne "audiodg") { return "the plugin runs in '$hostName' (PID $($second.HostPid)) instead of audiodg" }
    return ""
}
