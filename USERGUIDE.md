# Hướng dẫn sử dụng JA_XFi_Smart_51_71 v1.1.0

## 1. Yêu cầu hệ thống
- Windows 10/11 64-bit
- Card âm thanh **Creative SB X-Fi** (`PCI\VEN_1102&DEV_000B`) đã cài driver gốc
- Cấu hình loa Windows đặt ở **7.1 Surround (48 kHz)**: mở `mmsys.cpl` → **Speakers** → **Configure** → chọn **7.1 Surround**

## 2. Cài đặt gói All-in-One
1. Giải nén toàn bộ file `JA_XFi_Smart_51_71_AllInOne_v1.1.0.zip`.
2. Double-click vào **`Install_AllInOne.cmd`** và chọn **Yes** khi Windows hỏi quyền Administrator (UAC).
3. Trình cài đặt sẽ tự động:
   - Cài đặt **Equalizer APO 1.4.2 x64** (nếu chưa có, kiểm tra SHA-256 trước khi chạy).
   - Hook Equalizer APO LFX/GFX vào **Creative SB X-Fi Speakers** (bảo toàn Child APOs và sao lưu registry gốc).
   - Triển khai `xfi_smart_51_71.dll` vào `C:\Program Files\EqualizerAPO\VSTPlugins\`.
   - Thiết lập rule `xfi_auto_51_71.txt` trong `C:\Program Files\EqualizerAPO\config\`.
   - Cấp quyền ghi `config.ini` tại `C:\ProgramData\JA_XFi_Smart_51_71\`.
   - Cài đặt `xfi_smart_tray.exe` vào `C:\Program Files\JA_XFi_Smart_51_71\`, bật tự động khởi động cùng Windows và khởi chạy ở quyền người dùng thường (Medium IL).
   - Khởi động lại dịch vụ `Audiosrv`.

## 3. Sử dụng hàng ngày
- **Click trái** vào biểu tượng trên khay hệ thống để mở cửa sổ theo dõi **8 kênh IN/OUT** theo thời gian thực.
- **Click phải** vào biểu tượng để chuyển nhanh chế độ hoạt động (`Auto`, `Force 5.1 -> Side`, `Force 7.1 Native`, `Bypass`) hoặc bật/tắt khởi động cùng Windows.
- Cấu hình mặc định (`mode=auto`, `unlatch_silence_ms=2500`, `threshold_db_x10=-720`) được lưu tại `C:\ProgramData\JA_XFi_Smart_51_71\config.ini`.

## 4. Kiểm tra bằng file mẫu
Trong gói có sẵn thư mục `test_samples\` (nếu được đóng gói kèm):
- `01_Test_51_Side_0x60F.wav`: Kiểm chứng phát 5.1 kênh Side.
- `02_Test_51_Back_0x3F.wav`: Kiểm chứng tự động chuyển hướng 5.1 Back (`RL/RR` → `SL/SR`).

## 5. Gỡ cài đặt
- Chạy **`Uninstall_AllInOne.cmd`** với quyền Administrator để gỡ plugin và tray app sạch sẽ.
- Nếu muốn gỡ luôn Equalizer APO hoặc xóa file cấu hình, chạy:
  ```powershell
  .\scripts\uninstall.ps1 -AlsoUninstallEqualizerAPO -RemoveConfig
  ```
