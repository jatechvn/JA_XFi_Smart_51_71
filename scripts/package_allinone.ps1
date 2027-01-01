param(
    [string]$Version = "1.2.1",
    [switch]$SkipBuild,
    [switch]$IncludeTestSamples = $true
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $RepoRoot

$ExpectedEapoSha256 = "7403BE7427BBE1936A40DDED082829B6E217FC4F5990FEE5CBA501F0AE055AFA"
$EapoSrc = Join-Path $RepoRoot "vendor\EqualizerAPO-x64-1.4.2.exe"
if (-not (Test-Path $EapoSrc)) {
    throw "Missing bundled Equalizer APO installer: $EapoSrc"
}
$eapoHash = (Get-FileHash -Path $EapoSrc -Algorithm SHA256).Hash
if ($eapoHash -ne $ExpectedEapoSha256) {
    throw "SHA-256 mismatch for $EapoSrc ($eapoHash)"
}

if (-not $SkipBuild) {
    Write-Host "[1/4] Running cargo test --workspace..." -ForegroundColor Yellow
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }

    Write-Host "[2/4] Running cargo build --release --workspace..." -ForegroundColor Yellow
    cargo build --release --workspace
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
}

$DllSrc = Join-Path $RepoRoot "target\release\xfi_smart_51_71.dll"
$TraySrc = Join-Path $RepoRoot "target\release\xfi_smart_tray.exe"
if (-not (Test-Path $DllSrc)) { throw "Missing $DllSrc" }
if (-not (Test-Path $TraySrc)) { throw "Missing $TraySrc" }

Write-Host "[3/4] Staging All-in-One package..." -ForegroundColor Yellow
$PkgName = "JA_XFi_Smart_51_71_AllInOne_v$Version"
$DistDir = Join-Path $RepoRoot "dist"
$StageDir = Join-Path $DistDir $PkgName
$ZipPath = Join-Path $DistDir "$PkgName.zip"
$SumsPath = Join-Path $DistDir "SHA256SUMS.txt"

if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }

New-Item -ItemType Directory -Force -Path (Join-Path $StageDir "payload") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $StageDir "scripts") | Out-Null

Copy-Item $EapoSrc (Join-Path $StageDir "payload\EqualizerAPO-x64-1.4.2.exe") -Force
Copy-Item $DllSrc (Join-Path $StageDir "payload\xfi_smart_51_71.dll") -Force
Copy-Item $TraySrc (Join-Path $StageDir "payload\xfi_smart_tray.exe") -Force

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

Copy-Item (Join-Path $RepoRoot "scripts\install.ps1") (Join-Path $StageDir "scripts\install.ps1") -Force
Copy-Item (Join-Path $RepoRoot "scripts\uninstall.ps1") (Join-Path $StageDir "scripts\uninstall.ps1") -Force

$installCmd = @'
@echo off
chcp 65001 >nul
net session >nul 2>&1
if %errorlevel% neq 0 (
    echo Requesting Administrator privileges...
    powershell -NoProfile -ExecutionPolicy Bypass -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
    exit /b
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\install.ps1" -PayloadDir "%~dp0payload" -EnableAutostart
echo.
pause
'@
Set-Content -Path (Join-Path $StageDir "Install_AllInOne.cmd") -Value $installCmd -Encoding ASCII

$uninstallCmd = @'
@echo off
chcp 65001 >nul
net session >nul 2>&1
if %errorlevel% neq 0 (
    powershell -NoProfile -ExecutionPolicy Bypass -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
    exit /b
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\uninstall.ps1"
echo.
pause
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
  - xfi_smart_51_71.dll (VST 2.4 Rust, 0 ms latency, lock-free)
  - xfi_smart_tray.exe (Tray Icon + Mini Popup theo dõi 8 kênh IN/OUT, ~2 MB RAM)
  - test_samples\ (2 file WAV kiểm chứng 5.1 Side & 5.1 Back)

Cách cài đặt sau khi cài lại Windows:
  1. Cài driver Creative SB X-Fi và chỉnh cấu hình loa Windows sang 7.1 Surround (48 kHz)
     trong Control Panel -> Sound (mmsys.cpl) -> Speakers -> Configure.
  2. Giải nén gói này rồi double-click vào: Install_AllInOne.cmd (bấm Yes khi hỏi UAC).
  3. Kiểm tra bằng cách mở biểu tượng trên khay hệ thống (click trái để mở bảng 8 kênh)
     và phát thử 2 file trong thư mục test_samples\.

Gỡ cài đặt:
  - Double-click vào Uninstall_AllInOne.cmd (plugin & tray được gỡ sạch).
  - Nếu muốn gỡ luôn Equalizer APO: chạy scripts\uninstall.ps1 -AlsoUninstallEqualizerAPO.
"@
Set-Content -Path (Join-Path $StageDir "README.txt") -Value $readme -Encoding UTF8

Write-Host "[4/4] Creating ZIP archive and SHA256SUMS.txt..." -ForegroundColor Yellow
Compress-Archive -Path $StageDir -DestinationPath $ZipPath -CompressionLevel Optimal -Force

$lines = @()
$zipHash = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash
$lines += "$zipHash  $PkgName.zip"
$dllHash = (Get-FileHash -Path $DllSrc -Algorithm SHA256).Hash
$lines += "$dllHash  payload/xfi_smart_51_71.dll"
$trayHash = (Get-FileHash -Path $TraySrc -Algorithm SHA256).Hash
$lines += "$trayHash  payload/xfi_smart_tray.exe"
$lines += "$eapoHash  payload/EqualizerAPO-x64-1.4.2.exe"
Set-Content -Path $SumsPath -Value ($lines -join "`r`n") -Encoding ASCII

$zipSizeMb = [Math]::Round((Get-Item $ZipPath).Length / 1MB, 2)
Write-Host "`nDone! Package: $ZipPath ($zipSizeMb MB)" -ForegroundColor Green
Write-Host "Checksums:     $SumsPath" -ForegroundColor Green
