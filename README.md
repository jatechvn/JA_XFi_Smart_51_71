# JA_XFi_Smart_51_71

![Version](https://img.shields.io/badge/version-1.1.0-blue)
![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D6)
![Language](https://img.shields.io/badge/language-Rust-orange)

Bộ định tuyến âm thanh thông minh tự động nhận diện **5.1 Legacy (`RL/RR` → `SL/SR`)** và **7.1 Native (8 kênh độc lập)** dành cho card âm thanh **Creative SB X-Fi** trên Windows 10/11 x64 thông qua Equalizer APO (VST 2.4).

## Thành phần chính
- **`crates/shared-ipc` (`xfi_shared_ipc`)**: Giao tiếp IPC lock-free qua Shared Memory (DACL/Medium IL) và quản lý cấu hình bền vững `C:\ProgramData\JA_XFi_Smart_51_71\config.ini`.
- **`crates/vst-dll` (`xfi_smart_51_71.dll`)**: Plugin VST 2.4 viết bằng Rust, độ trễ 0 ms, chuyển mạch crossfade không tiếng click, hỗ trợ các chế độ `Auto`, `Force 5.1 -> Side`, `Force 7.1 Native`, `Bypass`.
- **`crates/tray-app` (`xfi_smart_tray.exe`)**: Ứng dụng Win32 System Tray nhẹ (~2 MB RAM) với cửa sổ popup hiển thị mức Peak/RMS 8 kênh IN/OUT theo thời gian thực và hỗ trợ autostart.
- **`scripts/`**:
  - `install.ps1`: Cài đặt All-in-One tự động (kiểm tra SHA-256 Equalizer APO 1.4.2, hook LFX/GFX bảo toàn Creative Child APOs, triển khai DLL + Tray, cấu hình ACL `ProgramData`, khởi động lại `Audiosrv`).
  - `uninstall.ps1`: Gỡ cài đặt plugin & tray sạch sẽ (hỗ trợ `-AlsoUninstallEqualizerAPO` và `-RemoveConfig`).
  - `package_allinone.ps1`: Kiểm thử, biên dịch release, đóng gói `dist/JA_XFi_Smart_51_71_AllInOne_v1.1.0.zip` và sinh `dist/SHA256SUMS.txt`.
  - `test_e2e.ps1`: Kịch bản kiểm thử end-to-end.

## Cài đặt nhanh
Xem chi tiết tại [USERGUIDE.md](USERGUIDE.md). Gói All-in-One được đóng gói tại `dist/JA_XFi_Smart_51_71_AllInOne_v1.1.0.zip` (chỉ cần giải nén và chạy `Install_AllInOne.cmd`).

## Thay đổi gần đây
- **v1.1.0**: Khởi tạo repository và đóng gói phát hành đầu tiên `JA_XFi_Smart_51_71_AllInOne_v1.1.0.zip` bao gồm VST DLL 0 ms latency, Tray App theo dõi 8 kênh IN/OUT, IPC Shared Memory lock-free và bộ script cài đặt/gỡ cài đặt tự động.
