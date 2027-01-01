param(
    [ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version = "1.2.2",
    [switch]$SkipBuild,
    [switch]$IncludeTestSamples = $true
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location -LiteralPath $RepoRoot
. (Join-Path $RepoRoot "scripts\lib_install.ps1")

$ExpectedEapoSha256 = "7403BE7427BBE1936A40DDED082829B6E217FC4F5990FEE5CBA501F0AE055AFA"
$EapoSrc = Join-Path $RepoRoot "vendor\EqualizerAPO-x64-1.4.2.exe"
if (-not (Test-Path -LiteralPath $EapoSrc)) {
    throw "Missing bundled Equalizer APO installer: $EapoSrc"
}
$eapoHash = (Get-FileHash -LiteralPath $EapoSrc -Algorithm SHA256).Hash
if ($eapoHash -ne $ExpectedEapoSha256) {
    throw "SHA-256 mismatch for $EapoSrc ($eapoHash)"
}

# Resolve actual Cargo target directory (respects CARGO_TARGET_DIR / config)
$metaJson = cargo metadata --no-deps --format-version 1 | Out-String
if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed" }
$meta = $metaJson | ConvertFrom-Json
$TargetDir = $meta.target_directory
if ([string]::IsNullOrWhiteSpace($TargetDir)) {
    throw "Could not resolve Cargo target_directory."
}

if (-not $SkipBuild) {
    Write-Host "[1/5] Running cargo test --workspace..." -ForegroundColor Yellow
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }

    Write-Host "[2/5] Running cargo build --release --workspace..." -ForegroundColor Yellow
    cargo build --release --workspace
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
}

$DllSrc = Join-Path $TargetDir "release\xfi_smart_51_71.dll"
$TraySrc = Join-Path $TargetDir "release\xfi_smart_tray.exe"
if (-not (Test-Path -LiteralPath $DllSrc)) { throw "Missing $DllSrc" }
if (-not (Test-Path -LiteralPath $TraySrc)) { throw "Missing $TraySrc" }

# Guard against packaging stale binaries or mismatched versions
foreach ($bin in @($DllSrc, $TraySrc)) { Assert-BinaryVersion -FilePath $bin -Version $Version }
if ($SkipBuild) {
    $newestSrc = Get-ChildItem -LiteralPath (Join-Path $RepoRoot "crates") -Recurse -File |
        Where-Object { $_.Extension -in @(".rs", ".toml", ".rc", ".ico") } |
        Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
    if ($newestSrc) {
        if ((Get-Item -LiteralPath $DllSrc).LastWriteTimeUtc -lt $newestSrc.LastWriteTimeUtc -or
            (Get-Item -LiteralPath $TraySrc).LastWriteTimeUtc -lt $newestSrc.LastWriteTimeUtc) {
            throw "Binary is older than source file '$($newestSrc.FullName)'. Re-run without -SkipBuild."
        }
    }
}

Write-Host "[3/5] Verifying PE imports (offline static CRT check)..." -ForegroundColor Yellow
foreach ($bin in @($DllSrc, $TraySrc)) {
    $imports = Get-PeImportedDlls -FilePath $bin
    $bad = $imports | Where-Object { $_ -match '^(VCRUNTIME140|MSVCP140|api-ms-win-crt-)' }
    if ($bad) {
        throw ("Offline check FAILED: {0} imports dynamic CRT DLLs: {1}" -f (Split-Path -Leaf $bin), ($bad -join ", "))
    }
    Write-Host ("  OK (no VC++ Redist dependency): {0}" -f (Split-Path -Leaf $bin)) -ForegroundColor Green
}

Write-Host "[4/5] Staging All-in-One package in temp dir..." -ForegroundColor Yellow
$PkgName = "JA_XFi_Smart_51_71_AllInOne_v$Version"
$DistDir = Join-Path $RepoRoot "dist"
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
$StageTmpRoot = Join-Path $env:TEMP ("ja_xfi_pkg_" + $PID + "_" + [Guid]::NewGuid().ToString("N"))
$StageDir = Join-Path $StageTmpRoot $PkgName
$TmpZip = Join-Path $StageTmpRoot "$PkgName.zip"
$TmpSums = Join-Path $StageTmpRoot "SHA256SUMS.txt"
$FinalZip = Join-Path $DistDir "$PkgName.zip"
$FinalSums = Join-Path $DistDir "SHA256SUMS.txt"

try {
    New-Item -ItemType Directory -Force -Path (Join-Path $StageDir "payload") | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $StageDir "scripts") | Out-Null

    Copy-Item -LiteralPath $EapoSrc (Join-Path $StageDir "payload\EqualizerAPO-x64-1.4.2.exe") -Force
    Copy-Item -LiteralPath $DllSrc (Join-Path $StageDir "payload\xfi_smart_51_71.dll") -Force
    Copy-Item -LiteralPath $TraySrc (Join-Path $StageDir "payload\xfi_smart_tray.exe") -Force

    $ruleContent = @"
# Auto-detect 5.1 Legacy (RL/RR -> SL/SR) vs 7.1 Native (all 8ch independent)
# Managed by JA_XFi_Smart_51_71 v$Version All-in-One
Stage: post-mix
Device: Creative SB X-Fi
Channel: L R C LFE RL RR SL SR
VSTPlugin: Library "C:\Program Files\EqualizerAPO\VSTPlugins\xfi_smart_51_71.dll"
"@
    Set-Content -Path (Join-Path $StageDir "payload\xfi_auto_51_71.txt") -Value $ruleContent -Encoding ASCII

    $iniDefault = "# JA_XFi_Smart_51_71 configuration`r`nmode=auto`r`nunlatch_silence_ms=2500`r`nthreshold_db_x10=-720`r`n"
    Set-Content -Path (Join-Path $StageDir "payload\config.ini.default") -Value $iniDefault -Encoding ASCII

    Copy-Item -LiteralPath (Join-Path $RepoRoot "scripts\lib_install.ps1") (Join-Path $StageDir "scripts\lib_install.ps1") -Force
    Copy-Item -LiteralPath (Join-Path $RepoRoot "scripts\install.ps1") (Join-Path $StageDir "scripts\install.ps1") -Force
    Copy-Item -LiteralPath (Join-Path $RepoRoot "scripts\install_user.ps1") (Join-Path $StageDir "scripts\install_user.ps1") -Force
    Copy-Item -LiteralPath (Join-Path $RepoRoot "scripts\uninstall.ps1") (Join-Path $StageDir "scripts\uninstall.ps1") -Force

    Copy-Item -LiteralPath (Join-Path $RepoRoot "scripts\package_launcher.ps1") (Join-Path $StageDir "scripts\package_launcher.ps1") -Force
    Copy-Item -LiteralPath (Join-Path $RepoRoot "scripts\run_machine_step.ps1") (Join-Path $StageDir "scripts\run_machine_step.ps1") -Force

    $installCmd = @'
@echo off
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\package_launcher.ps1"
set "JA_XFI_EXIT=%ERRORLEVEL%"
pause
exit /b %JA_XFI_EXIT%
'@
    Set-Content -Path (Join-Path $StageDir "Install_AllInOne.cmd") -Value $installCmd -Encoding ASCII

    $uninstallCmd = @'
@echo off
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\package_launcher.ps1" -Uninstall %*
set "JA_XFI_EXIT=%ERRORLEVEL%"
pause
exit /b %JA_XFI_EXIT%
'@
    Set-Content -Path (Join-Path $StageDir "Uninstall_AllInOne.cmd") -Value $uninstallCmd -Encoding ASCII

    if ($IncludeTestSamples) {
        $samplesSrc = "C:\Users\V\Desktop\XFi_51_Test"
        if (Test-Path $samplesSrc) {
            $samplesDst = Join-Path $StageDir "test_samples"
            New-Item -ItemType Directory -Force -Path $samplesDst | Out-Null
            foreach ($f in @("01_Test_51_Side_0x60F.wav", "02_Test_51_Back_0x3F.wav")) {
                $p = Join-Path $samplesSrc $f
                if (Test-Path $p) { Copy-Item $p (Join-Path $samplesDst $f) -Force }
            }
        }
    }

    $readme = @"
JA_XFi_Smart_51_71 v$Version — Gói All-in-One cho Creative SB X-Fi (Windows 10/11 x64)
======================================================================================

Bao gồm:
  - Equalizer APO 1.4.2 x64 (bộ cài gốc, đã kiểm SHA-256)
  - xfi_smart_51_71.dll (VST 2.4 Rust, static CRT, 0 ms latency, lock-free)
  - xfi_smart_tray.exe (Tray Icon + Mini Popup 8 kênh, static CRT, ~2 MB RAM)
  - test_samples\ (2 file WAV kiểm chứng 5.1 Side & 5.1 Back)

Cách cài đặt sau khi cài lại Windows:
  1. Cài driver Creative SB X-Fi và chỉnh cấu hình loa Windows sang 7.1 Surround (48 kHz)
     trong Control Panel -> Sound (mmsys.cpl) -> Speakers -> Configure.
  2. Giải nén gói này rồi double-click vào: Install_AllInOne.cmd (bấm Yes khi hỏi UAC).
  3. Bước 1 cài hệ thống bằng quyền Admin; Bước 2 tự cấu hình HKCU & chạy Tray ở đúng user của bạn.

Gỡ cài đặt:
  - Double-click vào Uninstall_AllInOne.cmd (gỡ sạch plugin, tray, shortcut và giữ nguyên filter riêng trong config.txt).
"@
    Set-Content -Path (Join-Path $StageDir "README.txt") -Value $readme -Encoding UTF8

    Write-Host "[5/5] Creating & verifying ZIP archive and SHA256SUMS.txt..." -ForegroundColor Yellow
    Compress-Archive -Path $StageDir -DestinationPath $TmpZip -CompressionLevel Optimal -Force

    # Verify staged payload checksums match source binaries before replacing final dist files
    $dllHash = (Get-FileHash -LiteralPath $DllSrc -Algorithm SHA256).Hash
    $trayHash = (Get-FileHash -LiteralPath $TraySrc -Algorithm SHA256).Hash
    if ((Get-FileHash -Path (Join-Path $StageDir "payload\xfi_smart_51_71.dll") -Algorithm SHA256).Hash -ne $dllHash) {
        throw "Staged DLL hash mismatch!"
    }
    if ((Get-FileHash -Path (Join-Path $StageDir "payload\xfi_smart_tray.exe") -Algorithm SHA256).Hash -ne $trayHash) {
        throw "Staged Tray EXE hash mismatch!"
    }
    $zipHash = (Get-FileHash -Path $TmpZip -Algorithm SHA256).Hash
    $lines = @(
        "$zipHash  $PkgName.zip",
        "$dllHash  payload/xfi_smart_51_71.dll",
        "$trayHash  payload/xfi_smart_tray.exe",
        "$eapoHash  payload/EqualizerAPO-x64-1.4.2.exe"
    )
    Set-Content -Path $TmpSums -Value ($lines -join "`r`n") -Encoding ASCII

    Copy-Item -LiteralPath $TmpZip -Destination $FinalZip -Force
    Copy-Item -Path $TmpSums -Destination $FinalSums -Force
    $zipSizeMb = [Math]::Round((Get-Item -LiteralPath $FinalZip).Length / 1MB, 2)
    Write-Host "`nDone! Package: $FinalZip ($zipSizeMb MB)" -ForegroundColor Green
    Write-Host "Checksums:     $FinalSums" -ForegroundColor Green
} finally {
    if (Test-Path $StageTmpRoot) {
        Remove-Item -Recurse -Force $StageTmpRoot -ErrorAction SilentlyContinue
    }
}
