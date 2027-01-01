# JA_XFi_Smart_51_71

![Version](https://img.shields.io/badge/version-1.2.2-blue)
![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D6)
![Language](https://img.shields.io/badge/language-Rust-orange)

Bộ định tuyến âm thanh thông minh tự động nhận diện **5.1 Legacy (`RL/RR` → `SL/SR`)** và **7.1 Native (8 kênh độc lập)** dành cho card âm thanh **Creative SB X-Fi** trên Windows 10/11 x64 thông qua Equalizer APO (VST 2.4).

## Thành phần chính
- **`crates/shared-ipc` (`xfi_shared_ipc`)**: Giao tiếp IPC lock-free qua Shared Memory (DACL/Medium IL) và quản lý cấu hình bền vững `C:\ProgramData\JA_XFi_Smart_51_71\config.ini`.
- **`crates/vst-dll` (`xfi_smart_51_71.dll`)**: Plugin VST 2.4 viết bằng Rust, độ trễ 0 ms, chuyển mạch crossfade không tiếng click, hỗ trợ các chế độ `Auto`, `Force 5.1 -> Side`, `Force 7.1 Native`, `Bypass`.
- **`crates/tray-app` (`xfi_smart_tray.exe`)**: Ứng dụng Win32 System Tray nhẹ (~2 MB RAM) với cửa sổ popup hiển thị mức Peak/RMS 8 kênh IN/OUT theo thời gian thực và hỗ trợ autostart.
- **`scripts/`**:
  - `package_launcher.ps1`: Điểm vào của `Install_AllInOne.cmd` và `Uninstall_AllInOne.cmd`, chạy trong phiên của người dùng và gọi bước hệ thống qua UAC.
  - `install.ps1`: Bước hệ thống (kiểm tra SHA-256 Equalizer APO 1.4.2, triển khai DLL + Tray, cấu hình ACL `ProgramData`, hook LFX/GFX bảo toàn Creative Child APOs, khởi động lại `Audiosrv`).
  - `install_user.ps1`: Bước của người dùng (autostart trong HKCU và mở Tray).
  - `uninstall.ps1`: Gỡ plugin & Tray (hỗ trợ `-AlsoUninstallEqualizerAPO` và `-RemoveConfig`).
  - `package_allinone.ps1`: Kiểm thử, biên dịch release, đóng gói `dist/JA_XFi_Smart_51_71_AllInOne_v1.2.2.zip` và sinh `dist/SHA256SUMS.txt`.
  - `test_installer_logic.ps1`, `test_uninstall_restore.ps1`: Kiểm thử logic cài/gỡ trên dữ liệu giả, không đụng Registry thật.
  - `test_e2e.ps1`: Kịch bản kiểm thử end-to-end.
  - `vm_test/`: Bộ thử cài/gỡ thật trong máy ảo với endpoint X-Fi giả, tự từ chối máy thật. Xem [hướng dẫn](scripts/vm_test/HUONG_DAN.md). `test_vm_kit.ps1` kiểm tra chính bộ thử này mà không cần máy ảo.

## Cài đặt nhanh
Xem chi tiết tại [USERGUIDE.md](USERGUIDE.md). Gói All-in-One là `JA_XFi_Smart_51_71_AllInOne_v1.2.2.zip`: giải nén rồi double-click `Install_AllInOne.cmd` từ phiên Windows bình thường.

## Thay đổi gần đây
Chi tiết trong [CHANGELOG.md](CHANGELOG.md).
- **v1.2.2** (bản thử): Giữ nguyên filter của người dùng, khôi phục Registry khi cài lỗi hoặc gỡ, không nhận nhầm 7.1 vì DC/nhiễu, Tray báo lỗi khi không lưu được cấu hình.
- **v1.2.1**: Popup mới, giao diện sáng/tối, ba ngôn ngữ, shortcut Desktop và Start Menu.
- **v1.1.0**: Khởi tạo repository và đóng gói phát hành đầu tiên `JA_XFi_Smart_51_71_AllInOne_v1.1.0.zip` bao gồm VST DLL 0 ms latency, Tray App theo dõi 8 kênh IN/OUT, IPC Shared Memory lock-free và bộ script cài đặt/gỡ cài đặt tự động.
