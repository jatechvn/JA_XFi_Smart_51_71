<div align="center">

[English](README.md) · [Tiếng Việt](README.vi.md) · **简体中文**

# JA_XFi_Smart_51_71

**适用于 Creative SB X-Fi 的零延迟智能 5.1 传统 (`RL/RR` → `SL/SR`) ↔ 7.1 原生音频路由**

![Version](https://img.shields.io/badge/version-1.3.0-2563EB?style=flat-square)
![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D6?style=flat-square)
![Language](https://img.shields.io/badge/language-Rust-EA580C?style=flat-square)
![Latency](https://img.shields.io/badge/latency-0%20ms-10B981?style=flat-square)
![UI%20Languages](https://img.shields.io/badge/UI-EN%20%7C%20VI%20%7C%20ZH-6366F1?style=flat-square)

</div>

---

## 项目简介

**JA_XFi_Smart_51_71** 是一款使用 Rust 编写的轻量级实时 **VST 2.4 音频路由插件**（运行于 **Equalizer APO**），并配套原生 Win32 系统托盘监视器。它专门解决 **Creative Sound Blaster X-Fi** 声卡在 Windows 10/11 x64 的 **7.1 环绕声** 模式下遇到的 5.1/7.1 声道映射兼容问题。

### 问题背景与工作原理

当 Windows 上的 Creative SB X-Fi 设置为 **7.1 Surround (48 kHz)** 时，实际音源存在两种不同的 5.1 声道布局：

| 音源类型 | 声道掩码 | 使用的环绕声道 | 未启用智能路由时的表现 |
| :--- | :---: | :---: | :--- |
| **现代 5.1（侧环绕）** | `0x60F` | `SL / SR` | 正常从侧环绕音箱输出 |
| **传统 5.1（后环绕）** | `0x3F` | `RL / RR` | 仅输出到后置声道（若 5.1 音箱接在 Side 接口则可能无声） |
| **原生 7.1** | `0x63F` | `RL / RR` + `SL / SR` | 全部 8 个声道必须保持独立输出 |

**JA_XFi_Smart_51_71** 在 `audiodg.exe` 中以 **0 ms 附加延迟** 实时分析 `SL/SR`：
- **检测到传统 5.1（`RL/RR` 有信号、`SL/SR` 静音）：** 平滑地将 `RL/RR` 重定向至 `SL/SR`，并在叠加超满刻度时进行柔限幅（soft-limit）防破音。
- **检测到原生 7.1 或现代 5.1（`SL/SR` 持续有有效信号）：** `RL/RR` 也有信号时显示「自动 7.1 原生」，否则显示「自动 5.1 原生」。两者都锁定为 8 声道原生直通，免疫直流偏置（DC）、底噪、短时毛刺（< 10 ms）以及 `NaN/Inf` 异常采样。
- **自动解锁延迟：** 在可配置的静音时间（默认 `2.5s`）、纯 2.0 立体声播放（`5s`），或 `RL/RR` 累计有信号 `8s` 而 `SL/SR` 始终静音（例如影片从 7.1 音轨切换到 5.1 音轨）后，自动回到重定向模式。
- **2.0 立体声与直通模式：** 逐位无损直通（bit-transparent，完整保留 `-0.0`）。
- **2.0 → 7.1（可选，默认关闭）：** 使用 Creative 自带的 CMSS-3D 将立体声音乐输出到全部扬声器（需在 Creative 面板中开启）。仅在自动模式下生效，且只使 2.0 音源增加约 45 ms 延迟。

---

## 界面截图

### 深色 / 浅色主题（8 声道输入/输出监视器）

<table>
  <tr>
    <th align="center">简体中文（深色主题）</th>
    <th align="center">浅色主题（English）</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/popup_dark_zh.png" alt="JA_XFi_Smart_51_71 简体中文深色界面" width="360"></td>
    <td align="center"><img src="docs/screenshots/popup_light_en.png" alt="JA_XFi_Smart_51_71 浅色界面" width="360"></td>
  </tr>
</table>

### 多语言界面与关于页面

<table>
  <tr>
    <th align="center">English（深色）</th>
    <th align="center">Tiếng Việt（深色）</th>
    <th align="center">关于（About）</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/popup_dark_en.png" alt="JA_XFi_Smart_51_71 English UI" width="265"></td>
    <td align="center"><img src="docs/screenshots/popup_dark_vi.png" alt="JA_XFi_Smart_51_71 Vietnamese UI" width="265"></td>
    <td align="center"><img src="docs/screenshots/about_dark_en.png" alt="JA_XFi_Smart_51_71 About Panel" width="265"></td>
  </tr>
</table>

### 路由状态（自动模式）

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
    <td align="center"><sub>5.1（侧环绕）音源 — SL/SR 原样直通，重定向混合 0%。</sub></td>
    <td align="center"><sub>传统 5.1（后环绕）音源 — RL/RR 重定向至 SL/SR，重定向混合 100%。</sub></td>
    <td align="center"><sub>原生 7.1 音源 — 8 声道完全独立，重定向混合 0%。</sub></td>
  </tr>
</table>

### 2.0 → 7.1 立体声扩展（CMSS-3D）

<table>
  <tr>
    <th align="center">深色主题（English）</th>
    <th align="center">浅色主题（English）</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/popup_dark_en_20upmix.png" alt="2.0 转 7.1 CMSS-3D 立体声扩展（深色）" width="360"></td>
    <td align="center"><img src="docs/screenshots/popup_light_en_20upmix.png" alt="2.0 转 7.1 CMSS-3D 立体声扩展（浅色）" width="360"></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><sub>立体声 <code>FL/FR</code> 输入经 Creative 原生 CMSS-3D 扩展到 <code>FL/FR/FC/RL/RR/SL/SR</code>（不处理 <code>LFE</code>）。在自动模式下点击 <strong>2.0 → 7.1</strong> 按钮即可开关。</sub></td>
  </tr>
</table>

---

## 核心特性

- **零延迟 Rust VST 2.4 DSP（`xfi_smart_51_71.dll`）**
  - 真正的 0 ms 处理延迟，模式切换采用无爆音交叉淡入淡出（crossfade）。
  - 抗误判强化：过滤直流偏置、带抖动/振铃的 DC 阶跃、短毛刺以及非有限值（`NaN`/`Inf`）。
  - 当 `RL/RR` 与 `SL/SR` 叠加超过 `±1.0` 时自动柔限幅，避免削波与跳变。
  - `2.0 立体声` 与 `直通` 逐位透明；DLL 文件属性内嵌版本信息。
  - 可选 **`2.0 → 7.1` CMSS-3D 立体声扩展**：当 `FL/FR` 持续播放 `1s` 且其余 6 声道均为 `0` 时在后台线程加载 Creative 原生 CMSS-3D；`< 3s` 的系统提示音不会打断音乐；前瞻安全限幅器防止中置增益破音；仅对 2.0 音源增加约 `45 ms` 延迟，5.1/7.1 影片不受影响。
- **无锁共享内存 IPC v2（`xfi_shared_ipc`）**
  - 通过 `Global\JA_XFi_Smart_51_71_SHM_V2`（Medium IL DACL）实现 `audiodg.exe` 与非管理员托盘程序之间的无锁通信。
  - 单一 64 位原子控制字（`AtomicU64`）确保并发更新安全无竞态。
  - 快照完整性校验杜绝电平表混入两帧数据；宿主进程退出或卡顿时自动移交遥测发布权，多实例运行时在标题栏显示 `×N`。
- **原生 Win32 系统托盘监视器（`xfi_smart_tray.exe`）**
  - 极致轻量（约 2 MB 内存，支持 Per-Monitor V2 DPI，隐藏时 CPU 约 0.0%，弹窗可见时约 30 FPS）。
  - 实时 **8 声道输入 IN（蓝色）/ 输出 OUT（绿色）** 峰值/RMS 电平表、dB 读数及峰值保持线。
  - 自动跟随 Windows 深浅主题，也可手动锁定深色或浅色。
  - 内置完整三语支持：**English**、**Tiếng Việt**、**简体中文**（默认跟随系统语言，可随时切换）。
  - 托盘图标根据当前路由状态动态变更字符与底色。
  - 安全配置写入：仅在 `config.ini` 原子保存成功后才切换运行模式；无法读写时清晰提示原因。
  - 内置 **`2.0 → 7.1` 快捷开关按钮**，无法加载 CMSS-3D 时在底部显示十六进制错误码。
- **安全两步式一体化安装与卸载**
  - 静默安装内置 **Equalizer APO 1.4.2 x64** 前校验 **SHA-256**。
  - 通过独立标记块修改 `config.txt`，完整保留用户原有滤镜（兼容 UTF-8、带 BOM 的 UTF-16 与 ANSI）。
  - 将 **Creative SB X-Fi** LFX/GFX 挂接放在**最后一步**执行并保留原厂 Child APO；失败自动完整回滚注册表，中断后重跑可自动收尾。
  - 诊断日志统一写入 `C:\Windows\Logs\JA_XFi_Smart_51_71\`。

---

## 系统要求

- **操作系统：** Windows 10 或 Windows 11（64 位）
- **声卡硬件：** Creative Sound Blaster X-Fi（`PCI\VEN_1102&DEV_000B`），已安装原厂驱动
- **Windows 扬声器配置：** **7.1 Surround (48 kHz)**
  1. 按 `Win + R` 运行 `mmsys.cpl`。
  2. 选中 **Speakers**（*Creative SB X-Fi*）→ **配置** → **7.1 环绕** → 完成向导。
  3. 打开 **属性** → **高级** → 将默认格式设为 **24 位，48000 Hz**（或 16 位，48000 Hz）。

---

## 安装指南

### 一体化安装包（推荐）

1. 将 **`JA_XFi_Smart_51_71_AllInOne_v1.3.0.zip`** 完整解压到本地目录。
2. 在**普通 Windows 桌面会话**中双击 **`Install_AllInOne.cmd`**。
   > **重要提示：** 请**不要**右键选择“以管理员身份运行”。启动器会在您当前用户会话中保留 HKCU 开机自启与托盘启动，仅在系统级步骤时弹出 UAC 请求提权。
3. 在 UAC 提示中点击 **是**，安装程序将自动完成以下步骤：
   - 若未安装则静默安装 **Equalizer APO 1.4.2 x64**（校验 SHA-256）。
   - 部署 `xfi_smart_51_71.dll` → `C:\Program Files\EqualizerAPO\VSTPlugins\`。
   - 在 `C:\Program Files\EqualizerAPO\config\config.txt` 中追加引用 `xfi_auto_51_71.txt` 的托管块，不覆盖现有滤镜。
   - 初始化 `C:\ProgramData\JA_XFi_Smart_51_71\config.ini` 并为 Authenticated Users 授予修改权限。
   - 安装 `xfi_smart_tray.exe` → `C:\Program Files\JA_XFi_Smart_51_71\`，创建桌面与开始菜单快捷方式，并配置开机自启。
   - 备份原注册表后，为 **Creative SB X-Fi Speakers** 挂接 Equalizer APO LFX/GFX。
   - 重启 `Audiosrv` 服务并以普通权限（Medium IL）启动托盘程序。
4. 若系统级步骤出错，原窗口将直接显示失败原因、警告及 `C:\Windows\Logs\JA_XFi_Smart_51_71\` 中的日志路径。

> **从 v1.2.1 或更早版本升级：** 必须同时从同一个 `v1.3.0` 包安装 DLL 与托盘程序。`1.2.2` 及更高版本使用 **SHM v2** 共享内存布局，与 `v1.2.1` 不兼容。

### 使用测试音频验证

若安装包附带 `test_samples\` 目录，请打开 8 声道监视器弹窗并依次播放两个 WAV 文件：

| 测试文件 | 预期现象 |
| :--- | :--- |
| `01_Test_51_Side_0x60F.wav` | 信号进入 **SL/SR** → 原样直通侧环绕音箱（**自动 5.1 原生**） |
| `02_Test_51_Back_0x3F.wav` | 信号进入 **RL/RR** → 自动重定向至 **SL/SR**（**自动 5.1→侧置**，重定向混合 `100%`） |

---

## 日常使用与配置说明

### 弹窗与托盘操作

- **左键点击托盘图标：** 打开 / 隐藏 8 声道实时监视弹窗。
  - **模式切换栏：** `自动`、`7.1 原生`、`5.1→侧置`、`直通`。
  - **顶部按钮：** 信息（`i` → 关于页面）、主题切换（深/浅）、关闭（`×`）。
  - **静音解锁延迟按钮：** 快速切换 `1.5s`、`2.5s`、`5.0s`。
  - **`2.0 → 7.1` 按钮：** 开关 Creative CMSS-3D 立体声扩展（仅自动模式）。
- **右键点击托盘图标：** 打开完整菜单：
  - 路由模式（`自动 (智能)`、`强制 7.1 原生`、`强制 5.1 → 侧环绕`、`直通 (Bypass)`）
  - **2.0 → 7.1 (CMSS-3D)** 开关
  - **静音解锁延迟：** `1.5s`、`2.5s (默认)`、`5.0s`
  - **信号检测阈值：** `-60 dBFS (低灵敏)`、`-72 dBFS (默认)`、`-84 dBFS (高灵敏)`
  - **主题外观：** `跟随系统 (Windows)`、`深色 (Dark)`、`浅色 (Light)`
  - **语言：** `跟随系统 (Windows)`、`English`、`Tiếng Việt`、`简体中文`
  - **开机自动启动**、**关于**、**退出托盘 (保留音频插件)**

### 托盘图标状态说明

| 字符 | 底色 | 状态 | 含义 |
| :---: | :---: | :--- | :--- |
| **`A`** | 灰蓝（`#64748B`） | 空闲 / 待机 | 等待 `audiodg.exe` 或当前无音频流 |
| **`2`** | 蓝色（`#0066FF`） | 2.0 立体声 | 立体声逐位无损直通 |
| **`2`** | 青色（`#06B6D4`） | 2.0 → 7.1 | 立体声经 CMSS-3D 输出到全部扬声器 |
| **`5`** | 翠绿（`#10B981`） | 自动 5.1→侧置 | 检测到传统 5.1，已将 `RL/RR` 重定向到 `SL/SR` |
| **`5`** | 青色（`#06B6D4`） | 自动 5.1 原生 | 标准 5.1 已位于 `SL/SR`，各声道保持不变 |
| **`7`** | 青色（`#06B6D4`） | 自动 7.1 原生 | `SL/SR` 与 `RL/RR` 均有信号，保持 8 声道原生直通 |
| **`7`** | 紫色（`#7C3AED`） | 强制 7.1 | 手动强制原生 7.1 直通 |
| **`5`** | 琥珀（`#F59E0B`） | 强制 5.1→侧置 | 手动强制 `RL/RR → SL/SR` |
| **`B`** | 玫红（`#E11D48`） | 直通 | 临时直通，不做任何声道处理 |

### 配置文件（`config.ini`）

路径：`C:\ProgramData\JA_XFi_Smart_51_71\config.ini`（兼容 UTF-8、带 BOM 的 UTF-16 与 ANSI）：

| 配置项 | 默认值 | 有效值 / 范围 | 说明 |
| :--- | :---: | :--- | :--- |
| `mode` | `auto` | `auto`, `force_71`, `force_51_side`, `bypass` | 当前路由模式 |
| `unlatch_silence_ms` | `2500` | `200` – `30000`（毫秒） | 7.1 解锁回退到 5.1 重定向前的静音等待时长 |
| `threshold_db_x10` | `-720` | `-1200` – `-120`（0.1 dBFS） | 信号检测阈值（`-720` 表示 `-72.0 dBFS`） |
| `stereo_upmix` | `0` | `0`、`1` | 通过 CMSS-3D 将 2.0 音源输出到全部 7.1 扬声器 |

```ini
# JA_XFi_Smart_51_71 configuration
mode=auto
unlatch_silence_ms=2500
threshold_db_x10=-720
stereo_upmix=0
```

> **提示：** 界面偏好（`Theme`、`Language`）按用户独立保存于 `HKCU\Software\JA_Tech\JA_XFi_Smart_51_71`。

---

## 卸载与故障排查

### 卸载

在普通 Windows 会话中双击 **`Uninstall_AllInOne.cmd`**。卸载器仅在系统级步骤请求 UAC，并在您的用户会话中清除 HKCU 开机自启。

如需同时卸载 Equalizer APO 或删除 `config.ini`，请在解压目录打开**普通（非管理员）** PowerShell 执行：

```powershell
.\Uninstall_AllInOne.cmd -AlsoUninstallEqualizerAPO -RemoveConfig
```

> 若此前以管理员身份直接运行了 `scripts\uninstall.ps1`，请在普通会话中补跑以下命令清理自启项：
> ```powershell
> .\scripts\install_user.ps1 -RemoveAutostart
> ```

### 常见问题

- **托盘提示 *“设置未更改”*：** 当前账户没有 `C:\ProgramData\JA_XFi_Smart_51_71\config.ini` 写入权限，或该文件正被其他程序占用。关闭占用程序并检查文件权限。
- **`2.0 → 7.1`（CMSS-3D）未生效或显示错误码：** 请确认插件处于 **自动（Auto）** 模式，且 Creative 控制面板中已开启 **CMSS-3D**。此功能仅使 2.0 音源增加约 `45 ms` 延迟，若观看 2.0 视频出现音画略微不同步可随时关闭。若加载失败，弹窗底部会显示 `0x...` 错误码。
- **卸载时保留了 Equalizer APO 挂接：** 若挂接由 `DeviceSelector.exe` 或旧版安装器创建，卸载器会安全保留并提示警告。请打开 `C:\Program Files\EqualizerAPO\DeviceSelector.exe`，取消勾选 **Creative SB X-Fi Speakers** 后重启系统。
- **旧版 v1.2.1 曾覆盖个人滤镜：** v1.2.2 及更高版本的安装器可识别保存在 `config.txt.orig` 中的旧滤镜，并在卸载时自动还原（前提是 `config.txt` 未被手动改动）。
- **安装/卸载日志：** 位于 `C:\Windows\Logs\JA_XFi_Smart_51_71\`。
- **驱动更新后重新挂接：** 请参阅 [CHANGELOG.md](CHANGELOG.md) 中关于更新驱动后通过 `DeviceSelector.exe` 重新挂接的已知说明。

---

## 系统架构

```mermaid
flowchart LR
    subgraph Audio["Windows 音频引擎 (audiodg.exe)"]
        APO["Equalizer APO 1.4.2\n(post-mix LFX/GFX)"]
        VST["xfi_smart_51_71.dll\n(Rust VST 2.4 · 0 ms)"]
        APO --> VST
    end

    SHM["无锁共享内存 v2\nGlobal\\JA_XFi_Smart_51_71_SHM_V2\n(AtomicU64 控制 + 8 声道遥测)"]

    subgraph User["用户会话 (Medium IL)"]
        TRAY["xfi_smart_tray.exe\n(Win32 Bento UI · ~2 MB 内存)"]
        INI["config.ini\nC:\\ProgramData\\JA_XFi_Smart_51_71\\"]
        TRAY <-->|"原子保存"| INI
    end

    VST <-->|"峰值/RMS 与控制"| SHM
    SHM <-->|"~30 FPS 轮询 / CAS 更新"| TRAY
    VST -.->|"初始化读取"| INI
```

### 仓库结构

```text
JA_XFi_Smart_51_71/
├── crates/
│   ├── shared-ipc/        # 无锁 SHM v2 布局、SDDL/ACL 与 config.ini 编解码
│   ├── vst-dll/           # VST 2.4 DSP 路由、抗直流/噪音强化、可选 CMSS-3D 扩展与限幅器、ABI 端到端测试
│   ├── tray-app/          # 原生 Win32 托盘、8 声道电平表、深浅主题、英/越/中
│   └── build-support/     # Windows RC 版本资源编译辅助
├── scripts/
│   ├── package_launcher.ps1      # Install/Uninstall_AllInOne.cmd 入口
│   ├── install.ps1 / lib_install.ps1
│   ├── install_user.ps1          # 用户级 HKCU 自启与托盘启动
│   ├── uninstall.ps1             # 安全卸载与注册表/config.txt 还原
│   ├── package_allinone.ps1      # 构建、版本校验、ZIP 打包与 SHA256SUMS.txt
│   ├── test_e2e.ps1              # 逐采样声道/增益/相位端到端测试
│   ├── test_installer_logic.ps1 / test_uninstall_restore.ps1
│   └── vm_test/                  # 虚拟机隔离测试套件（自动拒绝物理机）
├── docs/screenshots/      # 实机截取的界面截图
├── CHANGELOG.md           # 完整变更日志与升级说明
└── USERGUIDE.md           # 详细使用指南（越南语）
```

### 从源码构建

前置条件：Rust 工具链（MSVC x86_64 目标）与 Windows PowerShell 5.1+。

```powershell
# 运行全部单元测试、共享内存布局测试与 DLL ABI 测试
cargo test --workspace

# 编译优化后的 Release 产物（DLL + Tray EXE）
cargo build --release --workspace

# 打包一体化 ZIP 与 SHA256SUMS.txt（需在 vendor\ 放入 EqualizerAPO-x64-1.4.2.exe）
.\scripts\package_allinone.ps1
```

如需在虚拟机中运行隔离的安装/卸载测试套件（自动拒绝在物理机上运行），请参阅 [scripts/vm_test/HUONG_DAN.md](scripts/vm_test/HUONG_DAN.md)。

---

## 文档与链接

- **变更日志：** [CHANGELOG.md](CHANGELOG.md)
- **使用指南（越语）：** [USERGUIDE.md](USERGUIDE.md)
- **发布说明：** [RELEASE_NOTES.md](RELEASE_NOTES.md)
- **作者：** JA-Tech（`jatechvn`）— [https://jatechvn.com](https://jatechvn.com)
