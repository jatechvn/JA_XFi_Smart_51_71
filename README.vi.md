<div align="center">

[English](README.md) · **Tiếng Việt** · [简体中文](README.zh.md)

# JA_XFi_Smart_51_71

**Bộ định tuyến âm thanh thông minh độ trễ 0 ms: 5.1 Legacy (`RL/RR` → `SL/SR`) ↔ 7.1 Native cho Creative SB X-Fi**

![Version](https://img.shields.io/badge/version-1.3.0-2563EB?style=flat-square)
![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D6?style=flat-square)
![Language](https://img.shields.io/badge/language-Rust-EA580C?style=flat-square)
![Latency](https://img.shields.io/badge/latency-0%20ms-10B981?style=flat-square)
![UI%20Languages](https://img.shields.io/badge/UI-EN%20%7C%20VI%20%7C%20ZH-6366F1?style=flat-square)

</div>

---

## Tổng quan

**JA_XFi_Smart_51_71** là **plugin VST 2.4 thời gian thực** viết bằng Rust chạy trong **Equalizer APO**, đi kèm ứng dụng **System Tray Win32** gọn nhẹ. Ứng dụng giải quyết triệt để vấn đề tương thích kênh loa 5.1/7.1 trên card âm thanh **Creative Sound Blaster X-Fi** khi cấu hình **7.1 Surround** trên Windows 10/11 x64.

### Vấn đề & Cơ chế hoạt động

Khi cấu hình loa Windows ở chế độ **7.1 Surround (48 kHz)** trên Creative SB X-Fi, nguồn phát đa kênh thực tế tồn tại hai chuẩn bố trí loa 5.1 khác nhau:

| Loại nội dung | Channel Mask | Kênh vòm sử dụng | Hiện tượng khi chưa có bộ định tuyến |
| :--- | :---: | :---: | :--- |
| **5.1 Hiện đại (Side)** | `0x60F` | `SL / SR` | Phát đúng ra loa vòm bên hông (Side) |
| **5.1 Cổ điển (Back)** | `0x3F` | `RL / RR` | Âm thanh dồn ra loa sau (hoặc câm nếu hệ thống 5.1 đấu vào ngõ Side) |
| **7.1 Native** | `0x63F` | `RL / RR` + `SL / SR` | Cả 8 kênh phải phát độc lập hoàn toàn |

**JA_XFi_Smart_51_71** giám sát tín hiệu `SL/SR` ngay trong `audiodg.exe` với **độ trễ bằng 0 ms**:
- **Phát hiện 5.1 Legacy (có `RL/RR`, `SL/SR` im lặng):** tự động chuyển hướng mượt `RL/RR → SL/SR` kèm giới hạn mềm (soft-limit) chống méo/vỡ tiếng khi chồng lấp.
- **Phát hiện 7.1 Native hoặc 5.1 Hiện đại (`SL/SR` có tín hiệu thực ổn định):** hiện `Auto 7.1 Native` khi `RL/RR` cũng có tiếng, ngược lại hiện `Auto 5.1 Native`. Cả hai đều chốt chế độ passthrough 8 kênh độc lập, loại bỏ hoàn toàn DC offset, nhiễu nền nhỏ, tiếng click ngắn (< 10 ms) và mẫu `NaN/Inf`.
- **Tự động nhả chốt (Unlatch):** tự quay về chế độ chuyển hướng sau khoảng thời gian im lặng tùy chỉnh (mặc định `2.5s`), khi chỉ còn tín hiệu 2.0 Stereo (`5s`), hoặc khi `RL/RR` có tiếng đủ `8s` mà `SL/SR` vẫn im (ví dụ sau khi đổi phim từ track 7.1 sang 5.1).
- **2.0 Stereo & Bypass:** giữ nguyên từng bit gốc (bit-transparent, kể cả `-0.0`).
- **2.0 → 7.1 (tùy chọn, mặc định tắt):** trải nhạc stereo ra đủ loa bằng chính CMSS-3D của Creative (phải đang bật trong bảng Creative). Hoạt động ở chế độ Auto và chỉ làm nguồn 2.0 trễ thêm khoảng 45 ms.

---

## Ảnh chụp màn hình

### Giao diện Tối / Sáng (Bảng theo dõi 8 kênh IN/OUT)

<table>
  <tr>
    <th align="center">Tiếng Việt (Chế độ Tối)</th>
    <th align="center">Chế độ Sáng (English)</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/popup_dark_vi.png" alt="JA_XFi_Smart_51_71 giao diện Tiếng Việt Dark" width="360"></td>
    <td align="center"><img src="docs/screenshots/popup_light_en.png" alt="JA_XFi_Smart_51_71 giao diện Light" width="360"></td>
  </tr>
</table>

### Đa ngôn ngữ & Trang Giới thiệu

<table>
  <tr>
    <th align="center">English (Dark)</th>
    <th align="center">简体中文 (Dark)</th>
    <th align="center">Giới thiệu (About)</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/popup_dark_en.png" alt="JA_XFi_Smart_51_71 English UI" width="265"></td>
    <td align="center"><img src="docs/screenshots/popup_dark_zh.png" alt="JA_XFi_Smart_51_71 Chinese UI" width="265"></td>
    <td align="center"><img src="docs/screenshots/about_dark_en.png" alt="JA_XFi_Smart_51_71 About Panel" width="265"></td>
  </tr>
</table>

### Các trạng thái định tuyến (chế độ Auto)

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
    <td align="center"><sub>Nguồn 5.1 (Side) — SL/SR đi thẳng không đổi, tỷ lệ chuyển hướng 0%.</sub></td>
    <td align="center"><sub>Nguồn 5.1 Legacy (Back) — chuyển hướng RL/RR → SL/SR, tỷ lệ 100%.</sub></td>
    <td align="center"><sub>Nguồn 7.1 Native — đủ 8 kênh độc lập, tỷ lệ chuyển hướng 0%.</sub></td>
  </tr>
</table>

### Trải nhạc 2.0 → 7.1 (CMSS-3D)

<table>
  <tr>
    <th align="center">Chế độ Tối (English)</th>
    <th align="center">Chế độ Sáng (English)</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/popup_dark_en_20upmix.png" alt="Trải nhạc 2.0 sang 7.1 CMSS-3D (Dark)" width="360"></td>
    <td align="center"><img src="docs/screenshots/popup_light_en_20upmix.png" alt="Trải nhạc 2.0 sang 7.1 CMSS-3D (Light)" width="360"></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><sub>Nguồn stereo <code>FL/FR</code> được trải ra <code>FL/FR/FC/RL/RR/SL/SR</code> bằng chính CMSS-3D gốc của Creative (không đụng <code>LFE</code>). Bật/tắt bằng nút <strong>2.0 → 7.1</strong> ở chế độ Auto.</sub></td>
  </tr>
</table>

---

## Tính năng nổi bật

- **DSP VST 2.4 Rust độ trễ 0 ms (`xfi_smart_51_71.dll`)**
  - Độ trễ xử lý thực 0 ms, chuyển mạch crossfade mượt không tiếng click.
  - Chống nhận nhầm 7.1 do DC offset, bước nhảy DC kèm dither/ringing, xung glitch ngắn và mẫu `NaN`/`Inf`.
  - Soft-limit mượt khi tín hiệu `RL/RR` cộng chồng vào `SL/SR` vượt ngưỡng `±1.0`.
  - Bảo toàn bit tuyệt đối ở chế độ `2.0 Stereo` và `Bypass`; tích hợp thông tin phiên bản trong Properties của DLL.
  - Tùy chọn **`2.0 → 7.1` CMSS-3D**: tự nạp CMSS-3D gốc của Creative trên luồng nền khi `FL/FR` có tiếng đủ `1s` và 6 kênh còn lại bằng đúng `0`; tiếng thông báo `< 3s` không làm ngắt nhạc; bộ giới hạn look-ahead chống vỡ tiếng do Center được tăng; chỉ thêm trễ ~`45 ms` với nguồn 2.0, phim 5.1/7.1 giữ nguyên không đổi.
- **IPC Shared Memory v2 Lock-Free (`xfi_shared_ipc`)**
  - Giao tiếp giữa `audiodg.exe` và Tray App không cần quyền Admin qua `Global\JA_XFi_Smart_51_71_SHM_V2` với ACL Medium IL.
  - Đóng gói điều khiển vào 1 biến nguyên tử 64-bit (`AtomicU64`) chống xung đột cập nhật.
  - Đảm bảo đồng hồ mức không trộn lẫn dữ liệu của hai khối âm thanh; tự động bàn giao quyền phát telemetry khi tiến trình cũ thoát/treo, kèm ký hiệu `×N` khi có nhiều tiến trình chạy song song.
- **Ứng dụng Win32 System Tray (`xfi_smart_tray.exe`)**
  - Siêu nhẹ (~2 MB RAM, hỗ trợ DPI Per-Monitor V2, gần ~0.0% CPU khi ẩn, ~30 FPS khi mở popup).
  - Đồng hồ **8 kênh IN (xanh dương) / OUT (xanh lá)** hiển thị Peak & RMS, giá trị dB và vạch giữ đỉnh (peak-hold).
  - Tự động đồng bộ giao diện Sáng/Tối theo Windows hoặc chọn thủ công Dark/Light.
  - Hỗ trợ 3 ngôn ngữ đầy đủ: **English**, **Tiếng Việt**, **简体中文** (tự nhận diện theo Windows hoặc chọn tay).
  - Biểu tượng khay hệ thống đổi chữ & màu trực quan theo trạng thái định tuyến thực tế.
  - Lưu cấu hình an toàn: chế độ chỉ đổi sau khi ghi xong `config.ini` nguyên tử; báo lỗi rõ ràng nếu không đọc/lưu được file.
  - Tích hợp nút bật/tắt nhanh **`2.0 → 7.1`** và hiển thị mã lỗi hex nếu không dùng được CMSS-3D.
- **Trình cài đặt & gỡ cài đặt All-in-One 2 bước an toàn**
  - Kiểm tra mã băm **SHA-256** của bộ cài **Equalizer APO 1.4.2 x64** trước khi cài im lặng.
  - Giữ nguyên filter cá nhân trong `config.txt` bằng khối đánh dấu riêng (hỗ trợ UTF-8, UTF-16 có BOM và ANSI).
  - Hook LFX/GFX cho **Creative SB X-Fi** ở **bước cuối cùng** và bảo toàn Creative Child APOs; tự khôi phục Registry hoàn toàn khi gặp lỗi hoặc khi chạy lại sau lần cài bị ngắt.
  - Ghi log chi tiết tại `C:\Windows\Logs\JA_XFi_Smart_51_71\`.

---

## Yêu cầu hệ thống

- **Hệ điều hành:** Windows 10 hoặc Windows 11 (64-bit)
- **Phần cứng âm thanh:** Creative Sound Blaster X-Fi (`PCI\VEN_1102&DEV_000B`) đã cài driver Creative
- **Cấu hình loa Windows:** **7.1 Surround (48 kHz)**
  1. Nhấn `Win + R`, chạy `mmsys.cpl`.
  2. Chọn **Speakers** (*Creative SB X-Fi*) → **Configure** → **7.1 Surround** → hoàn tất thiết lập.
  3. Mở **Properties** → **Advanced** → chọn định dạng mặc định **24-bit, 48000 Hz** (hoặc 16-bit, 48000 Hz).

---

## Hướng dẫn cài đặt

### Gói All-in-One (Khuyến nghị)

1. Giải nén toàn bộ file **`JA_XFi_Smart_51_71_AllInOne_v1.3.0.zip`** vào một thư mục trên máy.
2. Double-click vào **`Install_AllInOne.cmd`** từ **phiên Windows bình thường**.
   > **Lưu ý quan trọng:** **Không** chọn *"Run as administrator"*. Launcher sẽ tự giữ bước cấu hình HKCU autostart và mở Tray trong phiên người dùng của bạn, chỉ gọi UAC riêng cho bước cài đặt hệ thống.
3. Chọn **Yes** khi Windows hỏi quyền UAC. Trình cài đặt sẽ tự động:
   - Cài đặt **Equalizer APO 1.4.2 x64** nếu chưa có (đã xác thực SHA-256).
   - Triển khai `xfi_smart_51_71.dll` vào `C:\Program Files\EqualizerAPO\VSTPlugins\`.
   - Thêm khối quy tắc tham chiếu `xfi_auto_51_71.txt` vào `C:\Program Files\EqualizerAPO\config\config.txt` mà không ghi đè filter hiện có.
   - Tạo `C:\ProgramData\JA_XFi_Smart_51_71\config.ini` và cấp quyền Modify cho Authenticated Users.
   - Cài đặt `xfi_smart_tray.exe` vào `C:\Program Files\JA_XFi_Smart_51_71\`, tạo shortcut Desktop / Start Menu và bật tự động khởi động cùng Windows.
   - Hook Equalizer APO LFX/GFX vào **Creative SB X-Fi Speakers** (có sao lưu Registry gốc trước khi thao tác).
   - Khởi động lại dịch vụ `Audiosrv` và mở Tray App ở quyền thường (Medium IL).
4. Nếu có lỗi ở bước hệ thống, cửa sổ gốc sẽ hiển thị rõ nguyên nhân, cảnh báo và đường dẫn log trong `C:\Windows\Logs\JA_XFi_Smart_51_71\`.

> **Khi nâng cấp từ v1.2.1 trở về trước:** Bắt buộc cài **cả** DLL và Tray App từ cùng gói `v1.3.0`. Từ phiên bản `1.2.2` trở đi sử dụng **SHM v2**, không tương thích với `v1.2.1`.

### Kiểm tra sau khi cài bằng file mẫu

Nếu gói có kèm thư mục `test_samples\`, hãy phát thử 2 file WAV khi đang mở bảng 8 kênh:

| File mẫu | Kết quả mong đợi |
| :--- | :--- |
| `01_Test_51_Side_0x60F.wav` | Tín hiệu vào **SL/SR** → giữ nguyên, phát thẳng ra loa Side (**Auto 5.1 Native**) |
| `02_Test_51_Back_0x3F.wav` | Tín hiệu vào **RL/RR** → tự chuyển hướng sang **SL/SR** (**Auto 5.1→Side**, tỷ lệ chuyển hướng `100%`) |

---

## Hướng dẫn sử dụng & Cấu hình

### Điều khiển Popup & Tray

- **Click trái biểu tượng Tray:** Mở / ẩn cửa sổ theo dõi 8 kênh thời gian thực.
  - **Thanh chọn chế độ:** `Auto`, `7.1 Native`, `5.1 → Side`, `Bypass`.
  - **Nút trên thanh tiêu đề:** Thông tin (`i` → About), Đổi giao diện Sáng/Tối, Đóng (`×`).
  - **Nút thời gian nhả chốt:** Chọn nhanh `1.5s`, `2.5s`, `5.0s`.
  - **Nút `2.0 → 7.1`:** Bật/tắt trải nhạc stereo qua CMSS-3D của Creative (chế độ Auto).
- **Click phải biểu tượng Tray:** Mở menu ngữ cảnh đầy đủ:
  - Chế độ định tuyến (`Auto (Thông minh)`, `Force 7.1 Native`, `Force 5.1 → Side`, `Bypass (Tắt tạm)`)
  - Bật/tắt **2.0 → 7.1 (CMSS-3D)**
  - **Thời gian nhả chốt im lặng:** `1.5s`, `2.5s (Mặc định)`, `5.0s`
  - **Ngưỡng phát hiện tín hiệu:** `-60 dBFS (Ít nhạy)`, `-72 dBFS (Mặc định)`, `-84 dBFS (Rất nhạy)`
  - **Giao diện:** `Tự động (Windows)`, `Tối (Dark)`, `Sáng (Light)`
  - **Ngôn ngữ:** `Tự động (Windows)`, `English`, `Tiếng Việt`, `简体中文`
  - **Khởi động cùng Windows**, **Giới thiệu**, và **Thoát Tray (giữ plugin âm thanh)**

### Chú thích màu & ký tự biểu tượng khay hệ thống

| Ký tự | Màu nền | Trạng thái | Ý nghĩa |
| :---: | :---: | :--- | :--- |
| **`A`** | Xám xanh (`#64748B`) | Idle / Standby | Chờ `audiodg.exe` hoặc chưa có luồng âm thanh |
| **`2`** | Xanh dương (`#0066FF`) | 2.0 Stereo | Tín hiệu stereo truyền thẳng nguyên bit |
| **`2`** | Xanh cyan (`#06B6D4`) | 2.0 → 7.1 | Nhạc stereo được CMSS-3D trải ra đủ loa |
| **`5`** | Xanh ngọc (`#10B981`) | Auto 5.1→Side | Phát hiện 5.1 Legacy; đang chuyển hướng `RL/RR → SL/SR` |
| **`5`** | Xanh cyan (`#06B6D4`) | Auto 5.1 Native | 5.1 chuẩn đã nằm sẵn ở `SL/SR`; giữ nguyên các kênh |
| **`7`** | Xanh cyan (`#06B6D4`) | Auto 7.1 Native | `SL/SR` và `RL/RR` đều có tiếng; đang passthrough 8 kênh |
| **`7`** | Tím (`#7C3AED`) | Force 7.1 | Cưỡng bức luôn giữ nguyên 7.1 Native |
| **`5`** | Hổ phách (`#F59E0B`) | Force 5.1→Side | Cưỡng bức luôn chuyển hướng `RL/RR → SL/SR` |
| **`B`** | Đỏ hồng (`#E11D48`) | Bypass | Tạm bỏ qua xử lý, truyền thẳng nguyên bit |

### Tệp cấu hình (`config.ini`)

Nằm tại `C:\ProgramData\JA_XFi_Smart_51_71\config.ini` (hỗ trợ UTF-8, UTF-16 có BOM và ANSI):

| Khóa | Mặc định | Giá trị hợp lệ | Mô tả |
| :--- | :---: | :--- | :--- |
| `mode` | `auto` | `auto`, `force_71`, `force_51_side`, `bypass` | Chế độ định tuyến hiện hành |
| `unlatch_silence_ms` | `2500` | `200` – `30000` (ms) | Thời gian im lặng trước khi nhả chốt 7.1 về chuyển hướng 5.1 |
| `threshold_db_x10` | `-720` | `-1200` – `-120` (1/10 dBFS) | Ngưỡng phát hiện tín hiệu (`-720` tương ứng `-72.0 dBFS`) |
| `stereo_upmix` | `0` | `0`, `1` | Phát nguồn 2.0 ra đủ loa 7.1 qua CMSS-3D |

```ini
# JA_XFi_Smart_51_71 configuration
mode=auto
unlatch_silence_ms=2500
threshold_db_x10=-720
stereo_upmix=0
```

> **Lưu ý:** Tùy chọn giao diện (`Theme`, `Language`) được lưu riêng cho từng tài khoản người dùng tại `HKCU\Software\JA_Tech\JA_XFi_Smart_51_71`.

---

## Gỡ cài đặt & Khắc phục sự cố

### Gỡ cài đặt

Chạy **`Uninstall_AllInOne.cmd`** từ phiên Windows bình thường. Trình gỡ sẽ xin quyền UAC chỉ cho bước hệ thống, sau đó xóa autostart HKCU trong phiên của bạn.

Nếu muốn gỡ luôn Equalizer APO hoặc xóa `config.ini`, mở PowerShell **thường** (không Admin) tại thư mục gói đã giải nén và chạy:

```powershell
.\Uninstall_AllInOne.cmd -AlsoUninstallEqualizerAPO -RemoveConfig
```

> Nếu bạn chạy trực tiếp `scripts\uninstall.ps1` bằng quyền Admin, chạy thêm lệnh sau từ phiên thường để xóa autostart của Tray:
> ```powershell
> .\scripts\install_user.ps1 -RemoveAutostart
> ```

### Khắc phục sự cố thường gặp

- **Tray báo *"Chưa đổi được thiết lập"*:** Tài khoản hiện tại không có quyền ghi `C:\ProgramData\JA_XFi_Smart_51_71\config.ini` hoặc file đang bị chương trình khác khóa. Đóng chương trình đó và kiểm tra quyền file.
- **Tính năng `2.0 → 7.1` (CMSS-3D) không chạy hoặc hiện mã lỗi hex:** Kiểm tra plugin đang ở chế độ **Auto** và **CMSS-3D** đã bật trong bảng điều khiển Creative. Tính năng chỉ thêm trễ ~`45 ms` cho nguồn 2.0 — tắt nút này nếu xem video 2.0 thấy lệch tiếng. Nếu CMSS-3D không nạp được, dòng dưới cùng của Popup sẽ hiện mã lỗi `0x...`.
- **Trình gỡ không bỏ hook Equalizer APO:** Nếu hook được tạo bằng `DeviceSelector.exe` hoặc bản cũ, trình gỡ sẽ giữ nguyên để tránh làm hỏng cấu hình kèm cảnh báo. Mở `C:\Program Files\EqualizerAPO\DeviceSelector.exe`, bỏ chọn **Creative SB X-Fi Speakers** rồi khởi động lại máy.
- **Filter cũ từng bị bản v1.2.1 ghi đè:** Trình cài từ v1.2.2 trở đi tự phát hiện filter nằm trong `config.txt.orig` và trả lại khi gỡ (nếu `config.txt` chưa bị sửa thủ công).
- **Xem log cài/gỡ:** Kiểm tra thư mục `C:\Windows\Logs\JA_XFi_Smart_51_71\`.
- **Cập nhật driver âm thanh:** Xem thêm lưu ý đã biết trong [CHANGELOG.md](CHANGELOG.md) khi cập nhật driver rồi hook lại bằng `DeviceSelector.exe`.

---

## Kiến trúc hệ thống

```mermaid
flowchart LR
    subgraph Audio["Windows Audio Engine (audiodg.exe)"]
        APO["Equalizer APO 1.4.2\n(post-mix LFX/GFX)"]
        VST["xfi_smart_51_71.dll\n(Rust VST 2.4 · 0 ms)"]
        APO --> VST
    end

    SHM["Lock-Free Shared Memory v2\nGlobal\\JA_XFi_Smart_51_71_SHM_V2\n(AtomicU64 Control + Telemetry 8 kênh)"]

    subgraph User["Phiên người dùng (Medium IL)"]
        TRAY["xfi_smart_tray.exe\n(Win32 Bento UI · ~2 MB RAM)"]
        INI["config.ini\nC:\\ProgramData\\JA_XFi_Smart_51_71\\"]
        TRAY <-->|"ghi nguyên tử"| INI
    end

    VST <-->|"peak/RMS & điều khiển"| SHM
    SHM <-->|"~30 FPS poll / CAS update"| TRAY
    VST -.->|"đọc khi khởi tạo"| INI
```

### Cấu trúc mã nguồn

```text
JA_XFi_Smart_51_71/
├── crates/
│   ├── shared-ipc/        # Layout SHM v2 lock-free, SDDL/ACL, codec config.ini
│   ├── vst-dll/           # Bộ định tuyến VST 2.4, chống DC/nhiễu, tùy chọn CMSS-3D & limiter, kiểm thử ABI E2E
│   ├── tray-app/          # Tray Win32, bảng 8 kênh, Dark/Light, EN/VI/ZH
│   └── build-support/     # Helper biên dịch tài nguyên phiên bản Windows RC
├── scripts/
│   ├── package_launcher.ps1      # Điểm vào cho Install/Uninstall_AllInOne.cmd
│   ├── install.ps1 / lib_install.ps1
│   ├── install_user.ps1          # Cấu hình HKCU autostart & mở Tray
│   ├── uninstall.ps1             # Gỡ cài đặt an toàn & khôi phục Registry/config.txt
│   ├── package_allinone.ps1      # Build, đối soát version, zip & SHA256SUMS.txt
│   ├── test_e2e.ps1              # Kiểm thử E2E theo từng mẫu kênh/gain/pha
│   ├── test_installer_logic.ps1 / test_uninstall_restore.ps1
│   └── vm_test/                  # Bộ thử trong máy ảo (tự từ chối máy thật)
├── docs/screenshots/      # Ảnh chụp giao diện thực tế
├── CHANGELOG.md           # Lịch sử phiên bản & lưu ý nâng cấp
└── USERGUIDE.md           # Hướng dẫn sử dụng chi tiết
```

### Tự biên dịch từ mã nguồn

Yêu cầu: Rust toolchain (MSVC x86_64) và Windows PowerShell 5.1 trở lên.

```powershell
# Chạy toàn bộ unit test, kiểm tra layout SHM và kiểm thử ABI của DLL
cargo test --workspace

# Biên dịch bản Release tối ưu (DLL + Tray EXE)
cargo build --release --workspace

# Đóng gói All-in-One ZIP + SHA256SUMS.txt (cần có EqualizerAPO-x64-1.4.2.exe trong vendor\)
.\scripts\package_allinone.ps1
```

Để chạy bộ kiểm thử cài/gỡ cô lập trong máy ảo (tự từ chối chạy trên máy thật), xem [scripts/vm_test/HUONG_DAN.md](scripts/vm_test/HUONG_DAN.md).

---

## Tài liệu & Liên kết

- **Nhật ký thay đổi:** [CHANGELOG.md](CHANGELOG.md)
- **Hướng dẫn chi tiết:** [USERGUIDE.md](USERGUIDE.md)
- **Ghi chú phát hành:** [RELEASE_NOTES.md](RELEASE_NOTES.md)
- **Tác giả:** JA-Tech (`jatechvn`) — [https://jatechvn.com](https://jatechvn.com)
