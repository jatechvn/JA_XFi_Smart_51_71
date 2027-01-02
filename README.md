<div align="center">

**English** · [Tiếng Việt](README.vi.md) · [简体中文](README.zh.md)

# JA_XFi_Smart_51_71

**Smart Zero-Latency 5.1 Legacy (`RL/RR` → `SL/SR`) ↔ 7.1 Native Audio Router for Creative SB X-Fi**

![Version](https://img.shields.io/badge/version-1.3.0-2563EB?style=flat-square)
![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D6?style=flat-square)
![Language](https://img.shields.io/badge/language-Rust-EA580C?style=flat-square)
![Latency](https://img.shields.io/badge/latency-0%20ms-10B981?style=flat-square)
![UI%20Languages](https://img.shields.io/badge/UI-EN%20%7C%20VI%20%7C%20ZH-6366F1?style=flat-square)

</div>

---

## Overview

**JA_XFi_Smart_51_71** is a lightweight, real-time **VST 2.4 audio router** written in Rust for **Equalizer APO** paired with a native Win32 system tray monitor. It solves a classic surround-sound issue on **Creative Sound Blaster X-Fi** cards configured in **7.1 Surround** mode on Windows 10/11 x64.

### The Problem & How It Works

When Windows is configured for **7.1 Surround (48 kHz)** on a Creative SB X-Fi, two different 5.1 speaker layouts exist in real-world media:

| Content Type | Channel Mask | Surround Channels Used | Result Without Smart Routing |
| :--- | :---: | :---: | :--- |
| **Modern 5.1 (Side)** | `0x60F` | `SL / SR` | Plays correctly from side speakers |
| **Legacy 5.1 (Back)** | `0x3F` | `RL / RR` | Rear-only channels play behind you (or silent on 5.1 speaker setups wired to Side) |
| **Native 7.1** | `0x63F` | `RL / RR` + `SL / SR` | All 8 channels should remain independent |

**JA_XFi_Smart_51_71** monitors `SL/SR` inside `audiodg.exe` with **0 ms added latency**:
- **5.1 Legacy detected (`RL/RR` active, `SL/SR` silent):** smoothly redirects `RL/RR → SL/SR` with headroom soft-limiting so overlapping signals never clip.
- **7.1 Native or Modern 5.1 detected (sustained audio on `SL/SR`):** named `Auto 7.1 Native` when `RL/RR` is heard too, otherwise `Auto 5.1 Native`. Both latch to native 8-channel passthrough, ignoring DC offsets, sub-threshold noise, short glitches (< 10 ms), and `NaN/Inf` samples.
- **Unlatch timeout:** returns automatically to redirect mode after configurable silence (default `2.5 s`), stereo-only playback (`5 s`), or `8 s` of audio on `RL/RR` with silent `SL/SR` (for example after switching a film from its 7.1 to its 5.1 track).
- **2.0 Stereo & Bypass:** bit-transparent passthrough (preserving exact bits, including `-0.0`).
- **2.0 → 7.1 (optional, off by default):** spreads stereo music over all speakers with Creative's own CMSS-3D, which must be on in the Creative panel. Works in Auto and adds about 45 ms to 2.0 sources only.

---

## Screenshots

### Dark & Light Themes (8-Channel IN/OUT Monitor)

<table>
  <tr>
    <th align="center">Dark Theme (English)</th>
    <th align="center">Light Theme (English)</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/popup_dark_en.png" alt="JA_XFi_Smart_51_71 Dark Theme English" width="360"></td>
    <td align="center"><img src="docs/screenshots/popup_light_en.png" alt="JA_XFi_Smart_51_71 Light Theme English" width="360"></td>
  </tr>
</table>

### Multi-Language UI & About Panel

<table>
  <tr>
    <th align="center">Tiếng Việt (Dark)</th>
    <th align="center">简体中文 (Dark)</th>
    <th align="center">About Panel</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/popup_dark_vi.png" alt="JA_XFi_Smart_51_71 Vietnamese UI" width="265"></td>
    <td align="center"><img src="docs/screenshots/popup_dark_zh.png" alt="JA_XFi_Smart_51_71 Chinese UI" width="265"></td>
    <td align="center"><img src="docs/screenshots/about_dark_en.png" alt="JA_XFi_Smart_51_71 About Panel" width="265"></td>
  </tr>
</table>

### Routing States (Auto Mode)

<table>
  <tr>
    <th align="center">Auto 5.1 Native</th>
    <th align="center">Auto 5.1→Side</th>
    <th align="center">Auto 7.1 Native</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/popup_dark_en.png" alt="Auto 5.1 Native (Dark)" width="265"></td>
    <td align="center"><img src="docs/screenshots/popup_dark_en_51side.png" alt="Auto 5.1→Side (Dark)" width="265"></td>
    <td align="center"><img src="docs/screenshots/popup_dark_en_71.png" alt="Auto 7.1 Native (Dark)" width="265"></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/popup_light_en.png" alt="Auto 5.1 Native (Light)" width="265"></td>
    <td align="center"><img src="docs/screenshots/popup_light_en_51side.png" alt="Auto 5.1→Side (Light)" width="265"></td>
    <td align="center"><img src="docs/screenshots/popup_light_en_71.png" alt="Auto 7.1 Native (Light)" width="265"></td>
  </tr>
  <tr>
    <td align="center"><sub>5.1 (Side) source — SL/SR passed through unchanged, Redirect Mix 0%.</sub></td>
    <td align="center"><sub>Legacy 5.1 (Back) source — RL/RR redirected to SL/SR, Redirect Mix 100%.</sub></td>
    <td align="center"><sub>Native 7.1 source — all 8 channels independent, Redirect Mix 0%.</sub></td>
  </tr>
</table>

### 2.0 → 7.1 Stereo Upmix (CMSS-3D)

<table>
  <tr>
    <th align="center">Dark Theme (English)</th>
    <th align="center">Light Theme (English)</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/popup_dark_en_20upmix.png" alt="2.0 to 7.1 CMSS-3D Stereo Upmix (Dark)" width="360"></td>
    <td align="center"><img src="docs/screenshots/popup_light_en_20upmix.png" alt="2.0 to 7.1 CMSS-3D Stereo Upmix (Light)" width="360"></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><sub>Stereo <code>FL/FR</code> input spread across <code>FL/FR/FC/RL/RR/SL/SR</code> via Creative's native CMSS-3D (<code>LFE</code> untouched). Toggle with the <strong>2.0 → 7.1</strong> button in Auto mode.</sub></td>
  </tr>
</table>

---

## Key Features

- **Zero-Latency Rust VST 2.4 DSP (`xfi_smart_51_71.dll`)**
  - True 0 ms processing delay with click-free crossfading on mode switches.
  - Hardened against DC offsets, DC steps with dither/ringing, short glitches, and non-finite (`NaN`/`Inf`) samples.
  - Smooth soft-limiting when `RL/RR` overlaps active `SL/SR` above full scale.
  - Bit-transparent `2.0 Stereo` and `Bypass` modes; embedded Windows version metadata in DLL Properties.
  - Optional **`2.0 → 7.1` CMSS-3D stereo upmix**: loads Creative's native CMSS-3D on a background thread when `FL/FR` plays for `1 s` with the other 6 channels silent; immune to `< 3 s` notifications; look-ahead safety limiter prevents Center-boost clipping; adds ~`45 ms` latency to 2.0 sources only while 5.1/7.1 movies remain untouched.
- **Lock-Free Shared Memory IPC v2 (`xfi_shared_ipc`)**
  - Communicates between `audiodg.exe` (audio service) and the non-elevated Tray App via `Global\JA_XFi_Smart_51_71_SHM_V2` with Medium IL DACL.
  - Single 64-bit atomic packed control word (`AtomicU64`) ensures race-free updates.
  - Snapshot integrity guarantees meters never mix samples from two audio blocks; automatic publisher handoff if one host instance exits or stalls, with `×N` badge when multiple instances run.
- **Native Win32 System Tray Monitor (`xfi_smart_tray.exe`)**
  - Ultra-lightweight (~2 MB RAM, Per-Monitor V2 DPI aware, ~0.0% CPU when hidden, ~30 FPS when popup is visible).
  - Real-time **8-channel IN (blue) / OUT (green)** Peak & RMS meters with dB readout and peak-hold ticks.
  - Follows Windows Dark/Light theme automatically or lets you pick Dark/Light manually.
  - Full localization in **English**, **Tiếng Việt**, and **简体中文** (auto-detected from Windows UI language or overridden manually).
  - Dynamic tray icon reflecting live routing state at a glance.
  - Safe configuration writes: live mode only changes after `config.ini` is saved atomically; clear error message if the file cannot be read or written.
  - Includes a quick **`2.0 → 7.1` toggle button** and surfaces CMSS-3D error codes (hex) if the effect is unavailable.
- **Safe Two-Step All-in-One Installer & Uninstaller**
  - Verifies the bundled **Equalizer APO 1.4.2 x64** installer with SHA-256 before silent installation.
  - Preserves existing user filters in `config.txt` using a managed block (supports UTF-8, UTF-16 BOM, and ANSI).
  - Hooks Equalizer APO LFX/GFX on **Creative SB X-Fi** as the **final step** while preserving Creative Child APOs; full Registry rollback on failure and clean recovery after interrupted runs.
  - Logs full diagnostics to `C:\Windows\Logs\JA_XFi_Smart_51_71\`.

---

## System Requirements

- **OS:** Windows 10 or Windows 11 (64-bit)
- **Audio Hardware:** Creative Sound Blaster X-Fi (`PCI\VEN_1102&DEV_000B`) with Creative driver installed
- **Windows Speaker Setup:** **7.1 Surround (48 kHz)**
  1. Press `Win + R`, run `mmsys.cpl`.
  2. Select **Speakers** (*Creative SB X-Fi*) → **Configure** → **7.1 Surround** → finish the wizard.
  3. Open **Properties** → **Advanced** → set default format to **24-bit, 48000 Hz** (or 16-bit, 48000 Hz).

---

## Installation Guide

### All-in-One Package (Recommended)

1. Extract the entire archive **`JA_XFi_Smart_51_71_AllInOne_v1.3.0.zip`** to a local folder.
2. Double-click **`Install_AllInOne.cmd`** from your **normal Windows desktop session**.
   > **Important:** Do **not** right-click and choose *"Run as administrator"*. The launcher keeps HKCU autostart and Tray execution in your own user session, and requests UAC automatically only for the system-level step.
3. Accept the UAC prompt when asked. The installer performs:
   - Installs **Equalizer APO 1.4.2 x64** if missing (SHA-256 verified).
   - Deploys `xfi_smart_51_71.dll` → `C:\Program Files\EqualizerAPO\VSTPlugins\`.
   - Adds a managed rule block referencing `xfi_auto_51_71.txt` inside `C:\Program Files\EqualizerAPO\config\config.txt` without overwriting your filters.
   - Initializes `C:\ProgramData\JA_XFi_Smart_51_71\config.ini` with Modify ACL for Authenticated Users.
   - Installs `xfi_smart_tray.exe` → `C:\Program Files\JA_XFi_Smart_51_71\`, creates Desktop and Start Menu shortcuts, and enables HKCU autostart.
   - Hooks Equalizer APO LFX/GFX onto **Creative SB X-Fi Speakers** (backing up original Registry values first).
   - Restarts `Audiosrv` and launches the Tray App at standard Medium IL.
4. If any step fails, the launcher window displays the exact cause, warnings, and log file path in `C:\Windows\Logs\JA_XFi_Smart_51_71\`.

> **Upgrading from v1.2.1 or earlier:** Always install **both** the DLL and Tray App from the same `v1.3.0` package. Versions `1.2.2` and later use **SHM v2**, which is not compatible with `v1.2.1`.

### Verifying Installation with Test Samples

If included in the package under `test_samples\`, play both WAV files while watching the 8-channel monitor popup:

| Sample File | Expected Behavior |
| :--- | :--- |
| `01_Test_51_Side_0x60F.wav` | Signal enters **SL/SR** → passed through unchanged to the Side speakers (**Auto 5.1 Native**) |
| `02_Test_51_Back_0x3F.wav` | Signal enters **RL/RR** → router redirects to **SL/SR** (**Auto 5.1→Side**, Redirect Mix `100%`) |

---

## Usage & Configuration

### Popup & Tray Controls

- **Left-click tray icon:** Open/hide the 8-channel real-time monitor popup.
  - **Mode Dock:** Switch between `Auto`, `7.1 Native`, `5.1 → Side`, and `Bypass`.
  - **Header Icons:** Info (`i` → About panel), Theme toggle (Sun/Moon), Close (`×`).
  - **Unlatch Timeout Buttons:** Quick-select `1.5s`, `2.5s`, or `5.0s`.
  - **2.0 → 7.1 Button:** Toggle Creative CMSS-3D stereo upmix on/off (Auto mode).
- **Right-click tray icon:** Access the full context menu:
  - Routing mode (`Auto (Smart)`, `Force 7.1 Native`, `Force 5.1 → Side`, `Bypass (Temporary)`)
  - **2.0 → 7.1 (CMSS-3D)** toggle
  - **Unlatch silence timeout:** `1.5s`, `2.5s (Default)`, `5.0s`
  - **Activity threshold:** `-60 dBFS (Less sensitive)`, `-72 dBFS (Default)`, `-84 dBFS (Very sensitive)`
  - **Theme:** `Auto (Windows)`, `Dark`, `Light`
  - **Language:** `Auto (Windows)`, `English`, `Tiếng Việt`, `简体中文`
  - **Start with Windows**, **About**, and **Exit Tray (keep audio plugin)**

### Tray Icon Status Legend

| Glyph | Color | State | Meaning |
| :---: | :---: | :--- | :--- |
| **`A`** | Slate (`#64748B`) | Idle / Standby | Waiting for `audiodg.exe` or audio stream inactive |
| **`2`** | Blue (`#0066FF`) | 2.0 Stereo | Stereo content passing through bit-transparently |
| **`2`** | Cyan (`#06B6D4`) | 2.0 → 7.1 | Stereo spread over all speakers by CMSS-3D |
| **`5`** | Emerald (`#10B981`) | Auto 5.1→Side | Legacy 5.1 detected; `RL/RR` redirected to `SL/SR` |
| **`5`** | Cyan (`#06B6D4`) | Auto 5.1 Native | Standard 5.1 already on `SL/SR`; passed through unchanged |
| **`7`** | Cyan (`#06B6D4`) | Auto 7.1 Native | `SL/SR` and `RL/RR` both active; native 8ch passthrough |
| **`7`** | Violet (`#7C3AED`) | Force 7.1 | Manual override: always native 7.1 passthrough |
| **`5`** | Amber (`#F59E0B`) | Force 5.1→Side | Manual override: always redirect `RL/RR` to `SL/SR` |
| **`B`** | Rose (`#E11D48`) | Bypass | Temporary bit-transparent bypass |

### Configuration File (`config.ini`)

Stored at `C:\ProgramData\JA_XFi_Smart_51_71\config.ini` (supports UTF-8, UTF-16 BOM, and ANSI):

| Key | Default | Valid Values / Range | Description |
| :--- | :---: | :--- | :--- |
| `mode` | `auto` | `auto`, `force_71`, `force_51_side`, `bypass` | Active routing mode |
| `unlatch_silence_ms` | `2500` | `200` – `30000` (ms) | Silence duration before unlatching 7.1 back to 5.1 redirect |
| `threshold_db_x10` | `-720` | `-1200` – `-120` (tenths of dBFS) | Signal activity threshold (`-720` = `-72.0 dBFS`) |
| `stereo_upmix` | `0` | `0`, `1` | Play 2.0 sources on all 7.1 speakers through CMSS-3D |

```ini
# JA_XFi_Smart_51_71 configuration
mode=auto
unlatch_silence_ms=2500
threshold_db_x10=-720
stereo_upmix=0
```

> **Note:** UI preferences (`Theme`, `Language`) are stored per-user in `HKCU\Software\JA_Tech\JA_XFi_Smart_51_71`.

---

## Uninstallation & Troubleshooting

### Uninstalling

Run **`Uninstall_AllInOne.cmd`** from your normal Windows session. It elevates only for the system step, then removes HKCU autostart in your user session.

To also uninstall Equalizer APO or remove `config.ini`, run from a **non-elevated** PowerShell in the extracted package folder:

```powershell
.\Uninstall_AllInOne.cmd -AlsoUninstallEqualizerAPO -RemoveConfig
```

> If you ran `scripts\uninstall.ps1` directly as Administrator, remove leftover autostart from your normal user session with:
> ```powershell
> .\scripts\install_user.ps1 -RemoveAutostart
> ```

### Troubleshooting

- **Tray shows *"Setting not changed"*:** The current account cannot write `C:\ProgramData\JA_XFi_Smart_51_71\config.ini` or another editor holds a lock on it. Close other editors and verify file permissions.
- **`2.0 → 7.1` (CMSS-3D) not activating or shows a hex error code:** Make sure the router is in **Auto** mode and **CMSS-3D** is enabled in the Creative Console. This feature adds ~`45 ms` latency to 2.0 sources only — toggle it off if watching 2.0 video with lip-sync drift. If CMSS-3D cannot load, the popup footer displays the `0x...` error code.
- **Equalizer APO hook not removed on uninstall:** If the hook was created externally (e.g., via `DeviceSelector.exe`) or by an older installer, the uninstaller preserves it safely with a warning. Open `C:\Program Files\EqualizerAPO\DeviceSelector.exe`, uncheck **Creative SB X-Fi Speakers**, and reboot.
- **Previous filters overwritten by v1.2.1 or earlier:** Installers from v1.2.2 on detect filters saved in `config.txt.orig` and restore them automatically on uninstall (if `config.txt` has not been manually edited since).
- **Installation / uninstall logs:** Check `C:\Windows\Logs\JA_XFi_Smart_51_71\`.
- **Upgrading driver:** Always note the known limitation documented in [CHANGELOG.md](CHANGELOG.md) when re-hooking via `DeviceSelector.exe` after a driver update.

---

## Architecture

```mermaid
flowchart LR
    subgraph Audio["Windows Audio Engine (audiodg.exe)"]
        APO["Equalizer APO 1.4.2\n(post-mix LFX/GFX)"]
        VST["xfi_smart_51_71.dll\n(Rust VST 2.4 · 0 ms)"]
        APO --> VST
    end

    SHM["Lock-Free Shared Memory v2\nGlobal\\JA_XFi_Smart_51_71_SHM_V2\n(AtomicU64 Control + 8ch Telemetry)"]

    subgraph User["User Session (Medium IL)"]
        TRAY["xfi_smart_tray.exe\n(Win32 Bento UI · ~2 MB RAM)"]
        INI["config.ini\nC:\\ProgramData\\JA_XFi_Smart_51_71\\"]
        TRAY <-->|"atomic save"| INI
    end

    VST <-->|"peak/RMS & control"| SHM
    SHM <-->|"~30 FPS poll / CAS update"| TRAY
    VST -.->|"reads on init"| INI
```

### Repository Layout

```text
JA_XFi_Smart_51_71/
├── crates/
│   ├── shared-ipc/        # Lock-free SHM v2 layout, SDDL/ACL, config.ini codec
│   ├── vst-dll/           # VST 2.4 DSP router, DC/noise hardening, optional CMSS-3D upmix & limiter, ABI e2e tests
│   ├── tray-app/          # Native Win32 tray icon, 8ch meter popup, Dark/Light, EN/VI/ZH
│   └── build-support/     # Windows RC version resource compiler helper
├── scripts/
│   ├── package_launcher.ps1      # Entry point for Install/Uninstall_AllInOne.cmd
│   ├── install.ps1 / lib_install.ps1
│   ├── install_user.ps1          # Per-user HKCU autostart & tray launch
│   ├── uninstall.ps1             # Safe uninstall & Registry/config.txt restoration
│   ├── package_allinone.ps1      # Build, verify versions, zip & SHA256SUMS.txt
│   ├── test_e2e.ps1              # Sample-exact channel/gain/phase E2E verification
│   ├── test_installer_logic.ps1 / test_uninstall_restore.ps1
│   └── vm_test/                  # Isolated VM test kit (refuses physical machines)
├── docs/screenshots/      # Real captured UI screenshots
├── CHANGELOG.md           # Full release history & upgrade notes
└── USERGUIDE.md           # Detailed Vietnamese user guide
```

### Building from Source

Prerequisites: Rust toolchain (MSVC x86_64 target) and Windows PowerShell 5.1+.

```powershell
# Run all workspace unit, layout, and VST ABI tests
cargo test --workspace

# Build optimized release binaries (DLL + Tray EXE)
cargo build --release --workspace

# Package All-in-One ZIP + SHA256SUMS.txt (requires EqualizerAPO-x64-1.4.2.exe in vendor\)
.\scripts\package_allinone.ps1
```

To run the isolated VM installer/uninstaller test kit (automatically refuses to run on physical hosts), see [scripts/vm_test/HUONG_DAN.md](scripts/vm_test/HUONG_DAN.md).

---

## Documentation & Links

- **Changelog:** [CHANGELOG.md](CHANGELOG.md)
- **User Guide (VI):** [USERGUIDE.md](USERGUIDE.md)
- **Release Notes:** [RELEASE_NOTES.md](RELEASE_NOTES.md)
- **Author:** JA-Tech (`jatechvn`) — [https://jatechvn.com](https://jatechvn.com)
