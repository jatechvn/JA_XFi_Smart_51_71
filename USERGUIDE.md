# Hướng dẫn sử dụng JA_XFi_Smart_51_71 v1.3.0

## 1. Yêu cầu hệ thống
- Windows 10/11 64-bit
- Card âm thanh **Creative SB X-Fi** (`PCI\VEN_1102&DEV_000B`) đã cài driver gốc
- Cấu hình loa Windows đặt ở **7.1 Surround (48 kHz)**: mở `mmsys.cpl` → **Speakers** → **Configure** → chọn **7.1 Surround**

## 2. Cài đặt gói All-in-One
1. Giải nén toàn bộ file `JA_XFi_Smart_51_71_AllInOne_v1.3.0.zip`.
2. Double-click vào **`Install_AllInOne.cmd`** từ phiên Windows của bạn. Chấp nhận UAC cho bước cài hệ thống. Bước cấu hình HKCU và mở Tray tiếp tục trong phiên gốc.
   Khi nâng cấp, cài DLL và Tray từ cùng gói. Cặp này dùng mapping IPC v2 riêng.
3. Trình cài đặt sẽ tự động:
   - Cài đặt **Equalizer APO 1.4.2 x64** (nếu chưa có, kiểm tra SHA-256 trước khi chạy).
   - Hook Equalizer APO LFX/GFX vào **Creative SB X-Fi Speakers** (bảo toàn Child APOs và sao lưu registry gốc).
   - Triển khai `xfi_smart_51_71.dll` vào `C:\Program Files\EqualizerAPO\VSTPlugins\`.
   - Thiết lập rule `xfi_auto_51_71.txt` trong `C:\Program Files\EqualizerAPO\config\`.
   - Cấp quyền ghi `config.ini` tại `C:\ProgramData\JA_XFi_Smart_51_71\`.
   - Cài đặt `xfi_smart_tray.exe` vào `C:\Program Files\JA_XFi_Smart_51_71\`, bật tự động khởi động cùng Windows và khởi chạy ở quyền người dùng thường (Medium IL).
   - Khởi động lại dịch vụ `Audiosrv`.
4. Nếu bước cài hệ thống lỗi, cửa sổ gốc hiện nguyên nhân và đường dẫn log trong `C:\Windows\Logs\JA_XFi_Smart_51_71\`.

## 3. Sử dụng hàng ngày
- **Click trái** vào biểu tượng trên khay hệ thống để mở cửa sổ theo dõi **8 kênh IN/OUT** theo thời gian thực.
- **Click phải** vào biểu tượng để chuyển nhanh chế độ hoạt động (`Auto`, `Force 5.1 -> Side`, `Force 7.1 Native`, `Bypass`), bật/tắt `2.0 → 7.1` (CMSS-3D), hoặc bật/tắt khởi động cùng Windows.
- Ở chế độ `Auto`, biểu tượng và Popup cho biết nguồn đang phát:
  - **2 xanh cyan, `2.0 → 7.1`:** nhạc 2.0 đang ra đủ loa qua CMSS-3D. Bật bằng nút `2.0 → 7.1` trong Popup; CMSS-3D phải đang bật trong bảng điều khiển Creative. Nhạc trễ thêm khoảng 45 ms.
  - **5 xanh cyan, `Auto 5.1 Native`:** phim 5.1 chuẩn, surround đã ở loa Side nên giữ nguyên (ví dụ Stremio).
  - **7 xanh cyan, `Auto 7.1 Native`:** phim 7.1, giữ nguyên cả 8 kênh.
  - **5 xanh ngọc, `Auto 5.1→Side`:** đang chuyển tiếng Rear sang loa Side. Đầu phim, khi loa Side chưa có tiếng, mọi phim nhiều kênh đều hiện như vậy.
- Ở chế độ `Auto`, khi bạn đổi phim từ track 7.1 sang 5.1, tiếng Rear tự chuyển sang loa Side sau khoảng 8 giây có tiếng ở Rear. Popup hiện đếm ngược trong 4 giây cuối. Muốn chuyển ngay, chọn `5.1 → Side` rồi chọn lại `Auto`.
- Cấu hình mặc định (`mode=auto`, `unlatch_silence_ms=2500`, `threshold_db_x10=-720`, `stereo_upmix=0`) được lưu tại `C:\ProgramData\JA_XFi_Smart_51_71\config.ini`.

## 4. Kiểm tra bằng file mẫu
Trong gói có sẵn thư mục `test_samples\` (nếu được đóng gói kèm):
- `01_Test_51_Side_0x60F.wav`: Kiểm chứng phát 5.1 kênh Side (`Auto 5.1 Native`).
- `02_Test_51_Back_0x3F.wav`: Kiểm chứng tự động chuyển hướng 5.1 Back (`RL/RR` → `SL/SR`).

## 5. Gỡ cài đặt
- Chạy **`Uninstall_AllInOne.cmd`** từ phiên Windows của bạn. Sau bước gỡ hệ thống qua UAC, launcher xóa autostart ở HKCU của phiên gốc.
- Nếu X-Fi được hook bởi bản cũ, hoặc bởi chính bạn qua DeviceSelector, trình gỡ giữ nguyên hook đó và hiện cảnh báo. Muốn bỏ hook, mở `C:\Program Files\EqualizerAPO\DeviceSelector.exe`, bỏ chọn thiết bị rồi khởi động lại Windows.
- Nếu muốn gỡ luôn Equalizer APO hoặc xóa file cấu hình, mở PowerShell thường (không cần quyền Admin) trong thư mục gói rồi chạy:
  ```powershell
  .\Uninstall_AllInOne.cmd -AlsoUninstallEqualizerAPO -RemoveConfig
  ```
  Nếu chạy thẳng `scripts\uninstall.ps1` bằng quyền Admin, tự động khởi động của Tray vẫn còn. Chạy thêm `scripts\install_user.ps1 -RemoveAutostart` từ phiên thường để xóa.
- Trình gỡ chỉ xóa những dòng do trình cài đặt ghi vào `config.txt`. Nếu bạn tự viết dòng `Include: xfi_auto_51_71.txt`, dòng đó được giữ lại kèm cảnh báo.
- Nếu một bản cài cũ (đến 1.2.1) từng thay filter của bạn, trình gỡ trả lại filter từ `config.txt.orig`.
