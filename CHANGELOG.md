# Changelog

## [v1.1.0] - 2027-01-01

### 🚀 Tính năng & Thành phần
- **VST 2.4 Router (`xfi_smart_51_71.dll`):** Tự động nhận diện 5.1 Legacy (`RL/RR` → `SL/SR`) và 7.1 Native (giữ nguyên 8 kênh độc lập), độ trễ 0 ms, crossfade mượt khi chuyển chế độ, giữ bit-transparent cho tín hiệu stereo 2.0 và bypass.
- **Lock-free IPC (`xfi_shared_ipc`):** Chia sẻ telemetry và điều khiển thời gian thực qua Windows Shared Memory với ACL Medium IL cho Tray App không cần quyền Admin, lưu cấu hình bền vững tại `C:\ProgramData\JA_XFi_Smart_51_71\config.ini`.
- **System Tray Monitor (`xfi_smart_tray.exe`):** Biểu tượng khay hệ thống gọn nhẹ với cửa sổ popup theo dõi mức âm 8 kênh IN/OUT, chuyển chế độ nhanh và hỗ trợ khởi động cùng Windows (`HKCU\...\Run`).
- **All-in-One Installer & Packager:** Tích hợp cài đặt tự động Equalizer APO 1.4.2 (xác thực SHA-256), hook LFX/GFX cho Creative SB X-Fi (bảo toàn Child APOs), cập nhật cấu hình `config.txt` và `MPC-HC64`, kèm gói đóng gói `JA_XFi_Smart_51_71_AllInOne_v1.1.0.zip`.

### 📦 Phát hành
- Đồng bộ tài liệu phát hành (`ABOUT.txt`, `README.md`, `CHANGELOG.md`, `USERGUIDE.md`, `RELEASE_NOTES.md`) với phiên bản `1.1.0` trong 3 `Cargo.toml` và `scripts/package_allinone.ps1`.
- Khởi tạo Git repository và đẩy bản phát hành `v1.1.0` lên GitHub (private).
