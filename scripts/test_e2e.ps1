param(
    [string]$DeviceName = "Creative SB X-Fi",
    [int]$BatchSize = 480
)

$ErrorActionPreference = "Stop"
$Benchmark = "C:\Program Files\EqualizerAPO\Benchmark.exe"
if (-not (Test-Path $Benchmark)) { throw "Missing Benchmark.exe: $Benchmark" }

Add-Type -TypeDefinition @"
using System;
using System.IO;

public static class Wav8Helper {
    public static void WriteFloatWav(string path, int sampleRate, int frames, Func<int, int, float> sampleFn) {
        const int channels = 8;
        int dataBytes = frames * channels * 4;
        using (var fs = new FileStream(path, FileMode.Create, FileAccess.Write))
        using (var bw = new BinaryWriter(fs)) {
            bw.Write(System.Text.Encoding.ASCII.GetBytes("RIFF"));
            bw.Write(36 + 24 + dataBytes); // approximate, overwritten below
            bw.Write(System.Text.Encoding.ASCII.GetBytes("WAVE"));
            // fmt chunk (WAVEFORMATEXTENSIBLE, 40 bytes)
            bw.Write(System.Text.Encoding.ASCII.GetBytes("fmt "));
            bw.Write(40);
            bw.Write((ushort)0xFFFE); // WAVE_FORMAT_EXTENSIBLE
            bw.Write((ushort)channels);
            bw.Write(sampleRate);
            bw.Write(sampleRate * channels * 4);
            bw.Write((ushort)(channels * 4));
            bw.Write((ushort)32);
            bw.Write((ushort)22);
            bw.Write((ushort)32);
            bw.Write((uint)0x63F); // 7.1 surround
            bw.Write(new Guid("00000003-0000-0010-8000-00aa00389b71").ToByteArray()); // KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
            // data chunk
            bw.Write(System.Text.Encoding.ASCII.GetBytes("data"));
            bw.Write(dataBytes);
            for (int i = 0; i < frames; i++) {
                for (int ch = 0; ch < channels; ch++) {
                    bw.Write(sampleFn(i, ch));
                }
            }
            long fileLen = fs.Length;
            fs.Position = 4;
            bw.Write((int)(fileLen - 8));
        }
    }

    public static double[] MeasureRms(string path, int startFrame, int endFrame) {
        using (var fs = new FileStream(path, FileMode.Open, FileAccess.Read))
        using (var br = new BinaryReader(fs)) {
            br.ReadBytes(12); // RIFF + size + WAVE
            int channels = 0, bps = 0;
            ushort fmtTag = 0;
            Guid subType = Guid.Empty;
            long dataPos = 0;
            int dataSize = 0;
            while (fs.Position < fs.Length) {
                string id = System.Text.Encoding.ASCII.GetString(br.ReadBytes(4));
                int sz = br.ReadInt32();
                long next = fs.Position + sz + (sz & 1);
                if (id == "fmt ") {
                    fmtTag = br.ReadUInt16();
                    channels = br.ReadUInt16();
                    br.ReadInt32(); // sr
                    br.ReadInt32(); // byteRate
                    br.ReadUInt16(); // blockAlign
                    bps = br.ReadUInt16();
                    if (fmtTag == 0xFFFE && sz >= 40) {
                        br.ReadUInt16(); // cbSize
                        br.ReadUInt16(); // validBits
                        br.ReadUInt32(); // chMask
                        subType = new Guid(br.ReadBytes(16));
                    }
                } else if (id == "data") {
                    dataPos = fs.Position;
                    dataSize = sz;
                    break;
                }
                fs.Position = next;
            }
            int frameBytes = channels * (bps / 8);
            int totalFrames = dataSize / frameBytes;
            int s0 = Math.Max(0, startFrame);
            int s1 = Math.Min(totalFrames, endFrame);
            int count = Math.Max(1, s1 - s0);
            double[] sumSq = new double[channels];
            fs.Position = dataPos + (long)s0 * frameBytes;
            for (int i = s0; i < s1; i++) {
                for (int ch = 0; ch < channels; ch++) {
                    double v = (bps == 32) ? br.ReadSingle() : (br.ReadInt16() / 32768.0);
                    sumSq[ch] += v * v;
                }
            }
            double[] rms = new double[channels];
            for (int ch = 0; ch < channels; ch++) rms[ch] = Math.Sqrt(sumSq[ch] / count);
            return rms;
        }
    }
}
"@

$tmp = Join-Path $env:TEMP ("ja_xfi_e2e_" + $PID)
New-Item -ItemType Directory -Force -Path $tmp | Out-Null

$sr = 48000
$amp = 0.5
$twoPi = 2.0 * [Math]::PI
$names = @("L","R","C","LFE","RL","RR","SL","SR")

function Run-Case {
    param(
        [string]$Label,
        [int]$Frames,
        [System.Func[int,int,float]]$Gen,
        [int]$WinStart,
        [int]$WinEnd,
        [int[]]$ExpectActive,
        [int[]]$ExpectSilent
    )
    $inWav = Join-Path $tmp "in.wav"
    $outWav = Join-Path $tmp "out.wav"
    [Wav8Helper]::WriteFloatWav($inWav, $sr, $Frames, $Gen)
    if (Test-Path $outWav) { Remove-Item $outWav -Force }

    $outLog = & $Benchmark -i $inWav -o $outWav --devicename $DeviceName --batchsize $BatchSize --nopause 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $outWav)) {
        Write-Host "[FAIL] $Label - Benchmark failed:`n$outLog" -ForegroundColor Red
        return $false
    }

    $rms = [Wav8Helper]::MeasureRms($outWav, $WinStart, $WinEnd)
    $ok = $true
    foreach ($ch in $ExpectActive) {
        if ($rms[$ch] -lt 0.20) { $ok = $false }
    }
    foreach ($ch in $ExpectSilent) {
        if ($rms[$ch] -gt 0.01) { $ok = $false }
    }

    $parts = for ($i = 0; $i -lt 8; $i++) { "{0}={1:F3}" -f $names[$i], $rms[$i] }
    $color = if ($ok) { "Green" } else { "Red" }
    $tag = if ($ok) { "[PASS]" } else { "[FAIL]" }
    Write-Host "$tag $Label" -ForegroundColor $color
    Write-Host ("  Window {0:F2}s-{1:F2}s: {2}" -f ($WinStart/$sr), ($WinEnd/$sr), ($parts -join " "))
    if ($outLog -match "Processing time:.*") {
        Write-Host ("  " + ($Matches[0].Trim())) -ForegroundColor DarkGray
    }
    if ($outLog -match "Latency:.*") {
        Write-Host ("  " + ($Matches[0].Trim())) -ForegroundColor DarkGray
    }
    return $ok
}

try {
    $allOk = $true

    # 1. 2.0 Stereo bit-transparent
    $gen1 = [Func[int,int,float]]{ param($i,$ch)
        if ($ch -eq 0 -or $ch -eq 1) { return [float](0.5 * [Math]::Sin(2.0 * [Math]::PI * 440.0 * $i / 48000.0)) }
        return [float]0.0
    }
    if (-not (Run-Case "Test 1: 2.0 Stereo (bit-transparent)" ($sr * 2) $gen1 ([int]($sr * 0.2)) ([int]($sr * 1.8)) @(0,1) @(2,3,4,5,6,7))) { $allOk = $false }

    # 2. 5.1 Legacy Back (RL/RR -> SL/SR)
    $gen2 = [Func[int,int,float]]{ param($i,$ch)
        if ($ch -eq 4 -or $ch -eq 5) { return [float](0.5 * [Math]::Sin(2.0 * [Math]::PI * 440.0 * $i / 48000.0)) }
        return [float]0.0
    }
    if (-not (Run-Case "Test 2: 5.1 Legacy Back (RL/RR -> SL/SR)" ($sr * 2) $gen2 ([int]($sr * 0.1)) ([int]($sr * 1.9)) @(6,7) @(0,1,2,3,4,5))) { $allOk = $false }

    # 3. 5.1 Modern Side (SL/SR passthrough)
    $gen3 = [Func[int,int,float]]{ param($i,$ch)
        if ($ch -eq 6 -or $ch -eq 7) { return [float](0.5 * [Math]::Sin(2.0 * [Math]::PI * 440.0 * $i / 48000.0)) }
        return [float]0.0
    }
    if (-not (Run-Case "Test 3: 5.1 Modern Side (SL/SR passthrough)" ($sr * 2) $gen3 ([int]($sr * 0.1)) ([int]($sr * 1.9)) @(6,7) @(0,1,2,3,4,5))) { $allOk = $false }

    # 4. 7.1 Native latch (0-0.5s SL/SR active, 0.5-3.0s C+RL/RR active while SL/SR silent -> RL/RR must stay on RL/RR)
    $gen4 = [Func[int,int,float]]{ param($i,$ch)
        if ($i -lt 24000) {
            if ($ch -eq 6 -or $ch -eq 7) { return [float](0.5 * [Math]::Sin(2.0 * [Math]::PI * 440.0 * $i / 48000.0)) }
        } elseif ($i -lt 144000) {
            if ($ch -eq 2 -or $ch -eq 4 -or $ch -eq 5) { return [float](0.5 * [Math]::Sin(2.0 * [Math]::PI * 440.0 * $i / 48000.0)) }
        } elseif ($i -lt 273600) {
            return [float]0.0 # 2.7s silence -> unlatch
        } else {
            if ($ch -eq 4 -or $ch -eq 5) { return [float](0.5 * [Math]::Sin(2.0 * [Math]::PI * 440.0 * $i / 48000.0)) }
        }
        return [float]0.0
    }
    $in4 = Join-Path $tmp "in4.wav"
    $out4 = Join-Path $tmp "out4.wav"
    [Wav8Helper]::WriteFloatWav($in4, $sr, ($sr * 7), $gen4)
    $log4 = & $Benchmark -i $in4 -o $out4 --devicename $DeviceName --batchsize $BatchSize --nopause 2>&1 | Out-String
    $rmsLatch = [Wav8Helper]::MeasureRms($out4, [int]($sr * 1.0), [int]($sr * 2.8))
    $rmsPost = [Wav8Helper]::MeasureRms($out4, [int]($sr * 6.0), [int]($sr * 6.9))
    $ok4a = ($rmsLatch[2] -gt 0.20 -and $rmsLatch[4] -gt 0.20 -and $rmsLatch[5] -gt 0.20 -and $rmsLatch[6] -lt 0.01 -and $rmsLatch[7] -lt 0.01)
    $ok4b = ($rmsPost[6] -gt 0.20 -and $rmsPost[7] -gt 0.20 -and $rmsPost[4] -lt 0.01 -and $rmsPost[5] -lt 0.01)
    $ok4 = $ok4a -and $ok4b
    if (-not $ok4) { $allOk = $false }
    Write-Host ("{0} Test 4: 7.1 Native latch + 2.5s silence unlatch" -f ($(if ($ok4) {"[PASS]"} else {"[FAIL]"}))) -ForegroundColor ($(if ($ok4) {"Green"} else {"Red"}))
    $pA = for ($i = 0; $i -lt 8; $i++) { "{0}={1:F3}" -f $names[$i], $rmsLatch[$i] }
    $pB = for ($i = 0; $i -lt 8; $i++) { "{0}={1:F3}" -f $names[$i], $rmsPost[$i] }
    Write-Host ("  Latch 1.0s-2.8s (RL/RR kept):      " + ($pA -join " "))
    Write-Host ("  After silence 6.0s-6.9s (->SL/SR): " + ($pB -join " "))
    Write-Host "`n--- Benchmark CPU/Latency Report (7s 8ch 48kHz) ---" -ForegroundColor Cyan
    $log4.Trim() | Write-Host

    if (-not $allOk) {
        throw "One or more E2E tests FAILED!"
    }
    Write-Host "`nALL 4/4 E2E TESTS PASSED!" -ForegroundColor Green
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
