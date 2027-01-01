param(
    [string]$DeviceName = "Creative SB X-Fi",
    [ValidateRange(1, 65536)][int]$BatchSize = 480
)

$ErrorActionPreference = "Stop"
$Benchmark = "C:\Program Files\EqualizerAPO\Benchmark.exe"
if (-not (Test-Path $Benchmark)) { throw "Missing Benchmark.exe: $Benchmark" }

# Isolate Benchmark from live Global\JA_XFi_Smart_51_71_SHM
$oldShmName = $env:JA_XFI_SHM_NAME
$env:JA_XFI_SHM_NAME = "Local\JA_XFi_E2E_$PID"

Add-Type -TypeDefinition @"
using System;
using System.IO;

public static class Wav8VerifyHelper {
    public static void WriteFloatWav(string path, int sampleRate, int frames, uint channelMask, Func<int, int, float> sampleFn) {
        const int channels = 8;
        int dataBytes = frames * channels * 4;
        using (var fs = new FileStream(path, FileMode.Create, FileAccess.Write))
        using (var bw = new BinaryWriter(fs)) {
            bw.Write(System.Text.Encoding.ASCII.GetBytes("RIFF"));
            bw.Write(0);
            bw.Write(System.Text.Encoding.ASCII.GetBytes("WAVE"));
            bw.Write(System.Text.Encoding.ASCII.GetBytes("fmt "));
            bw.Write(40);
            bw.Write((ushort)0xFFFE);
            bw.Write((ushort)channels);
            bw.Write(sampleRate);
            bw.Write(sampleRate * channels * 4);
            bw.Write((ushort)(channels * 4));
            bw.Write((ushort)32);
            bw.Write((ushort)22);
            bw.Write((ushort)32);
            bw.Write(channelMask);
            bw.Write(new Guid("00000003-0000-0010-8000-00aa00389b71").ToByteArray());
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

    public static void VerifyWavAndMeasure(
        string path,
        int expectedSr,
        int expectedChannels,
        int expectedFrames,
        int startFrame,
        int endFrame,
        out double[] rms,
        out float[] rawSamples,
        out uint channelMask,
        out double quantum
    ) {
        using (var fs = new FileStream(path, FileMode.Open, FileAccess.Read))
        using (var br = new BinaryReader(fs)) {
            string riff = System.Text.Encoding.ASCII.GetString(br.ReadBytes(4));
            br.ReadInt32();
            string wave = System.Text.Encoding.ASCII.GetString(br.ReadBytes(4));
            if (riff != "RIFF" || wave != "WAVE") throw new Exception("Invalid WAV header in " + path);

            int channels = 0, bps = 0, sr = 0, frameBytes = 0;
            Guid subtype = Guid.Empty;
            Guid pcm = new Guid("00000001-0000-0010-8000-00aa00389b71");
            Guid ieeeFloat = new Guid("00000003-0000-0010-8000-00aa00389b71");
            channelMask = 0;
            long dataPos = 0;
            int dataSize = 0;
            while (fs.Position + 8 <= fs.Length) {
                string id = System.Text.Encoding.ASCII.GetString(br.ReadBytes(4));
                int sz = br.ReadInt32();
                if (sz < 0 || fs.Position + sz > fs.Length) throw new Exception("Invalid WAV chunk size in " + path);
                long next = fs.Position + sz + (sz & 1);
                if (id == "fmt ") {
                    if (sz < 16) throw new Exception("Truncated WAV format");
                    int tag = br.ReadUInt16();
                    channels = br.ReadUInt16();
                    sr = br.ReadInt32();
                    br.ReadInt32();
                    frameBytes = br.ReadUInt16();
                    bps = br.ReadUInt16();
                    if (tag == 0xFFFE) {
                        if (sz < 40 || br.ReadUInt16() < 22 || br.ReadUInt16() != bps)
                            throw new Exception("Unsupported extensible WAV format");
                        channelMask = br.ReadUInt32();
                        subtype = new Guid(br.ReadBytes(16));
                        if (channelMask != 0x63F) throw new Exception("Unexpected WAV channel mask: " + channelMask);
                    } else if (tag == 1) {
                        subtype = pcm;
                    } else if (tag == 3) {
                        subtype = ieeeFloat;
                    }
                } else if (id == "data") {
                    dataPos = fs.Position;
                    dataSize = sz;
                }
                if (dataPos != 0 && frameBytes != 0) break;
                fs.Position = next;
            }
            if (channels != expectedChannels || sr != expectedSr) throw new Exception("Unexpected WAV channel count or sample rate");
            bool isFloat = subtype == ieeeFloat && bps == 32;
            bool isPcm = subtype == pcm && (bps == 16 || bps == 24 || bps == 32);
            if (!isFloat && !isPcm) throw new Exception("Unsupported WAV sample encoding");
            if (dataPos == 0 || frameBytes != channels * (bps / 8) ||
                dataSize % frameBytes != 0 || dataSize / frameBytes != expectedFrames)
                throw new Exception("Unexpected WAV frame layout or count");

            quantum = isFloat ? 0.0 : 1.0 / Math.Pow(2.0, bps - 1);
            rawSamples = new float[checked(expectedFrames * channels)];
            fs.Position = dataPos;
            for (int i = 0; i < rawSamples.Length; i++) {
                float v;
                if (isFloat) {
                    v = br.ReadSingle();
                } else if (bps == 16) {
                    v = (float)(br.ReadInt16() * quantum);
                } else if (bps == 24) {
                    int packed = br.ReadByte() | (br.ReadByte() << 8) | (br.ReadSByte() << 16);
                    v = (float)(packed * quantum);
                } else {
                    v = (float)(br.ReadInt32() * quantum);
                }
                if (float.IsNaN(v) || float.IsInfinity(v)) {
                    throw new Exception("Non-finite sample detected at index " + i);
                }
                rawSamples[i] = v;
            }

            int totalFrames = expectedFrames;
            int s0 = Math.Max(0, startFrame);
            int s1 = Math.Min(totalFrames, endFrame);
            int count = Math.Max(1, s1 - s0);
            double[] sumSq = new double[channels];
            for (int i = s0; i < s1; i++) {
                for (int ch = 0; ch < channels; ch++) {
                    double v = rawSamples[i * channels + ch];
                    sumSq[ch] += v * v;
                }
            }
            rms = new double[channels];
            for (int ch = 0; ch < channels; ch++) rms[ch] = Math.Sqrt(sumSq[ch] / count);
        }
    }

    // A separate frequency per channel makes a swapped pair visible.
    public static float ToneSample(int frame, int channel) {
        return (float)(0.5 * Math.Sin(2.0 * Math.PI * (440.0 + 110.0 * channel) * frame / 48000.0));
    }

    static readonly string[] ChannelNames = { "L", "R", "C", "LFE", "RL", "RR", "SL", "SR" };

    // Compares every output sample in the window with the input channel that
    // must feed it. An RMS floor alone accepts wrong gain and swapped channels.
    // route[ch] is the source channel, or -1 when that output must be silent.
    // Returns null when the routing is correct.
    public static string FindRouteError(string input, string output, int frames, int startFrame, int endFrame, int[] route) {
        double[] rms;
        float[] source, sink;
        uint mask;
        double quantum;
        int channels = ChannelNames.Length;
        if (route.Length != channels) throw new ArgumentException("route needs one entry per channel");
        VerifyWavAndMeasure(input, 48000, channels, frames, startFrame, endFrame, out rms, out source, out mask, out quantum);
        VerifyWavAndMeasure(output, 48000, channels, frames, startFrame, endFrame, out rms, out sink, out mask, out quantum);
        double tolerance = Math.Max(2e-7, 2 * quantum);
        for (int i = startFrame; i < endFrame; i++) {
            for (int ch = 0; ch < channels; ch++) {
                double expected = route[ch] < 0 ? 0.0 : source[i * channels + route[ch]];
                double actual = sink[i * channels + ch];
                if (Math.Abs(actual - expected) > tolerance) {
                    return String.Format("{0} should carry {1}: frame {2} is {3:F6}, expected {4:F6}",
                        ChannelNames[ch], route[ch] < 0 ? "silence" : "input " + ChannelNames[route[ch]], i, actual, expected);
                }
            }
        }
        return null;
    }
}
"@

$tmp = Join-Path $env:TEMP ("ja_xfi_e2e_" + $PID)
New-Item -ItemType Directory -Force -Path $tmp | Out-Null
$sr = 48000
$names = @("L","R","C","LFE","RL","RR","SL","SR")
# Source input channel for each output channel; -1 means silence.
[int[]]$PassThrough = 0..7
[int[]]$BackToSide = @(0, 1, 2, 3, -1, -1, 4, 5)

function Run-Case {
    param(
        [string]$Label,
        [int]$Frames,
        [System.Func[int,int,float]]$Gen,
        [int]$WinStart,
        [int]$WinEnd,
        [int[]]$ExpectActive,
        [int[]]$ExpectSilent,
        [int[]]$Route
    )
    $inWav = Join-Path $tmp "in.wav"
    $outWav = Join-Path $tmp "out.wav"
    [Wav8VerifyHelper]::WriteFloatWav($inWav, $sr, $Frames, [uint32]0x63F, $Gen)
    if (Test-Path $outWav) { Remove-Item $outWav -Force }

    $outLog = & $Benchmark -i $inWav -o $outWav --devicename $DeviceName --batchsize $BatchSize --nopause 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $outWav)) {
        Write-Host "[FAIL] $Label - Benchmark exited with code $LASTEXITCODE`n$outLog" -ForegroundColor Red
        return $false
    }

    [double[]]$rms = $null
    [float[]]$raw = $null
    [uint32]$mask = 0
    [double]$quantum = 0.0
    [Wav8VerifyHelper]::VerifyWavAndMeasure($outWav, $sr, 8, $Frames, $WinStart, $WinEnd, [ref]$rms, [ref]$raw, [ref]$mask, [ref]$quantum)

    $ok = $true
    foreach ($ch in $ExpectActive) { if ($rms[$ch] -lt 0.20) { $ok = $false } }
    foreach ($ch in $ExpectSilent) { if ($rms[$ch] -gt 0.01) { $ok = $false } }
    $routeError = [Wav8VerifyHelper]::FindRouteError($inWav, $outWav, $Frames, $WinStart, $WinEnd, $Route)
    if ($routeError) {
        Write-Host "  Routing check FAILED: $routeError" -ForegroundColor Red
        $ok = $false
    } else {
        Write-Host "  Every sample matches its source channel within Benchmark output precision" -ForegroundColor DarkGreen
    }

    $parts = for ($i = 0; $i -lt 8; $i++) { "{0}={1:F3}" -f $names[$i], $rms[$i] }
    Write-Host ("{0} {1} (mask=0x{2:X})" -f ($(if ($ok) {"[PASS]"} else {"[FAIL]"}), $Label, $mask)) -ForegroundColor ($(if ($ok) {"Green"} else {"Red"}))
    Write-Host ("  Window {0:F2}s-{1:F2}s: {2}" -f ($WinStart/$sr), ($WinEnd/$sr), ($parts -join " "))
    return $ok
}

try {
    $allOk = $true

    # 1. 2.0 Stereo through Benchmark; the VST ABI test verifies exact float bits.
    $gen1 = [Func[int,int,float]]{ param($i,$ch)
        if ($ch -eq 0 -or $ch -eq 1) { return [Wav8VerifyHelper]::ToneSample($i, $ch) }
        if ($ch -eq 4) { return [BitConverter]::ToSingle([byte[]](0,0,0,0x80), 0) } # -0.0f
        return [float]0.0
    }
    if (-not (Run-Case "Test 1: 2.0 Stereo (sample agreement)" ($sr * 2) $gen1 0 ($sr * 2) @(0,1) @(2,3,4,5,6,7) $PassThrough)) { $allOk = $false }

    # 2. 5.1 Legacy Back (RL/RR -> SL/SR)
    $gen2 = [Func[int,int,float]]{ param($i,$ch)
        if ($ch -eq 4 -or $ch -eq 5) { return [Wav8VerifyHelper]::ToneSample($i, $ch) }
        return [float]0.0
    }
    if (-not (Run-Case "Test 2: 5.1 Legacy Back (RL/RR -> SL/SR)" ($sr * 2) $gen2 ([int]($sr * 0.1)) ([int]($sr * 1.9)) @(6,7) @(0,1,2,3,4,5) $BackToSide)) { $allOk = $false }

    # 3. 5.1 Modern Side (SL/SR passthrough)
    $gen3 = [Func[int,int,float]]{ param($i,$ch)
        if ($ch -eq 6 -or $ch -eq 7) { return [Wav8VerifyHelper]::ToneSample($i, $ch) }
        return [float]0.0
    }
    if (-not (Run-Case "Test 3: 5.1 Modern Side (SL/SR passthrough)" ($sr * 2) $gen3 ([int]($sr * 0.1)) ([int]($sr * 1.9)) @(6,7) @(0,1,2,3,4,5) $PassThrough)) { $allOk = $false }

    # 4. 7.1 Native latch + 2.5s silence unlatch
    $gen4 = [Func[int,int,float]]{ param($i,$ch)
        if ($i -lt 24000) {
            if ($ch -eq 6 -or $ch -eq 7) { return [Wav8VerifyHelper]::ToneSample($i, $ch) }
        } elseif ($i -lt 144000) {
            if ($ch -eq 2 -or $ch -eq 4 -or $ch -eq 5) { return [Wav8VerifyHelper]::ToneSample($i, $ch) }
        } elseif ($i -lt 273600) {
            return [float]0.0
        } else {
            if ($ch -eq 4 -or $ch -eq 5) { return [Wav8VerifyHelper]::ToneSample($i, $ch) }
        }
        return [float]0.0
    }
    $in4 = Join-Path $tmp "in4.wav"
    $out4 = Join-Path $tmp "out4.wav"
    [Wav8VerifyHelper]::WriteFloatWav($in4, $sr, ($sr * 7), [uint32]0x63F, $gen4)
    $log4 = & $Benchmark -i $in4 -o $out4 --devicename $DeviceName --batchsize $BatchSize --nopause 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $out4)) {
        throw "Test 4 Benchmark failed with exit code $LASTEXITCODE`n$log4"
    }
    [double[]]$rmsLatch = $null; [double[]]$rmsPost = $null; [float[]]$raw4 = $null; [uint32]$mask4 = 0; [double]$quantum4 = 0.0
    [Wav8VerifyHelper]::VerifyWavAndMeasure($out4, $sr, 8, ($sr * 7), [int]($sr * 1.0), [int]($sr * 2.8), [ref]$rmsLatch, [ref]$raw4, [ref]$mask4, [ref]$quantum4)
    [Wav8VerifyHelper]::VerifyWavAndMeasure($out4, $sr, 8, ($sr * 7), [int]($sr * 6.0), [int]($sr * 6.9), [ref]$rmsPost, [ref]$raw4, [ref]$mask4, [ref]$quantum4)
    $ok4a = ($rmsLatch[2] -gt 0.20 -and $rmsLatch[4] -gt 0.20 -and $rmsLatch[5] -gt 0.20 -and $rmsLatch[6] -lt 0.01 -and $rmsLatch[7] -lt 0.01)
    $ok4b = ($rmsPost[6] -gt 0.20 -and $rmsPost[7] -gt 0.20 -and $rmsPost[4] -lt 0.01 -and $rmsPost[5] -lt 0.01)
    $latchError = [Wav8VerifyHelper]::FindRouteError($in4, $out4, ($sr * 7), [int]($sr * 1.0), [int]($sr * 2.8), $PassThrough)
    $postError = [Wav8VerifyHelper]::FindRouteError($in4, $out4, ($sr * 7), [int]($sr * 6.0), [int]($sr * 6.9), $BackToSide)
    foreach ($routeError in @($latchError, $postError)) {
        if ($routeError) { Write-Host "  Routing check FAILED: $routeError" -ForegroundColor Red }
    }
    $ok4 = $ok4a -and $ok4b -and -not $latchError -and -not $postError
    if (-not $ok4) { $allOk = $false }
    Write-Host ("{0} Test 4: 7.1 Native latch + 2.5s silence unlatch" -f ($(if ($ok4) {"[PASS]"} else {"[FAIL]"}))) -ForegroundColor ($(if ($ok4) {"Green"} else {"Red"}))
    $pA = for ($i = 0; $i -lt 8; $i++) { "{0}={1:F3}" -f $names[$i], $rmsLatch[$i] }
    $pB = for ($i = 0; $i -lt 8; $i++) { "{0}={1:F3}" -f $names[$i], $rmsPost[$i] }
    Write-Host ("  Latch 1.0s-2.8s (RL/RR kept):      " + ($pA -join " "))
    Write-Host ("  After silence 6.0s-6.9s (->SL/SR): " + ($pB -join " "))
    Write-Host "`n--- Benchmark CPU/Latency Report (isolated SHM=$env:JA_XFI_SHM_NAME) ---" -ForegroundColor Cyan
    $log4.Trim() | Write-Host

    if (-not $allOk) {
        throw "One or more E2E tests FAILED!"
    }
    Write-Host "`nALL 4/4 E2E TESTS PASSED (format, advertised mask, frames, routing, gain, finite samples and exit codes checked)!" -ForegroundColor Green
} finally {
    if ($null -eq $oldShmName) {
        Remove-Item Env:JA_XFI_SHM_NAME -ErrorAction SilentlyContinue
    } else {
        $env:JA_XFI_SHM_NAME = $oldShmName
    }
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
