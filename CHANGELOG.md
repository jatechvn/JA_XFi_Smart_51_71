# Changelog

## [v1.3.0] - 2027-01-02

### ✨ Nhạc 2.0 ra đủ loa 7.1 qua CMSS-3D
- **Vì sao cần:** CMSS-3D chỉ trải các luồng 2 kênh. Nhiều trình phát (Apple Music, YouTube trên Edge, MPC-HC) gửi luồng 8 kênh chỉ có `FL/FR`, nên loa Side và Rear im. Plugin giờ tự đưa `FL/FR` qua chính CMSS-3D của Creative.
- **Cách bật:** nút `2.0 → 7.1` trong Popup, menu chuột phải, hoặc `stereo_upmix=1` trong `config.ini`. Mặc định tắt. Chỉ hoạt động ở chế độ Auto, và CMSS-3D phải đang bật trong bảng điều khiển Creative.
- **Nhận nhạc 2.0:** khi `FL/FR` có tiếng đủ 1 giây mà sáu kênh kia bằng đúng 0. Tiếng thông báo dưới 3 giây không làm nhạc bị ngắt. Phim 5.1 và 7.1 đi đường cũ, không đổi.
- **Hiển thị:** trạng thái mới `2.0 → 7.1`, số 2 màu xanh cyan. Popup báo kèm mã lỗi nếu không dùng được CMSS-3D.
- **Chống vỡ tiếng:** CMSS-3D tăng Center đến khoảng 8 dB, nên plugin hạ âm lượng trong chốc lát khi tiếng sắp vượt mức tối đa.

### ⚠️ Giới hạn
- CMSS-3D làm nhạc trễ thêm khoảng 45 ms; khi xem video 2.0, tiếng có thể hơi chậm hơn hình.
- Plugin chạy mã của Creative trong dịch vụ âm thanh Windows. Nếu mã đó gặp lỗi nặng, âm thanh có thể mất đến khi dịch vụ chạy lại.
- Nguồn 2 kênh đã được Windows trải sẵn vẫn mang tên 7.1.
- Tray từ 1.2.4 trở về trước không hiểu trạng thái mới; cài cả DLL và Tray từ cùng gói.

## [v1.2.4] - 2027-01-02

### 🔊 Plugin
- **Nhãn 7.1 bị giữ lại khi chuyển sang phim 5.1 chuẩn:** sau một nguồn 7.1, phim 5.1 có surround ở `SL/SR` (ví dụ phát bằng Stremio) từng còn mang tên `Auto 7.1 Native` đến 60 giây. Giờ tên đổi về `Auto 5.1 Native` khi `SL/SR` có tiếng đủ 5 giây mà `RL/RR` bằng đúng 0. Trong các đoạn Rear im, phim 7.1 thường vẫn giữ tên, vì kênh Rear của nó gần như luôn còn nhiễu nhỏ. Âm thanh không đổi.

### ⚠️ Giới hạn
- Nếu `RL/RR` có nhiễu nhỏ thay vì bằng đúng 0, tên 7.1 vẫn giữ đến 60 giây như ở 1.2.3.
- Game 7.1 và một số đoạn phim 7.1 (ví dụ phần mở đầu) có thể để `RL/RR` bằng đúng 0 lâu hơn 5 giây. Khi đó nhãn tạm ghi 5.1, rồi về 7.1 ngay khi Rear và Side lại cùng có tiếng.

### 🔍 Cần kiểm tra trước khi phát hành
- Chuyển từ phim 7.1 sang phim 5.1 chuẩn trong khi phát trên X-Fi, xem biểu tượng và nhãn.
- Các mục còn lại của phần "Cần kiểm tra trước khi phát hành" ở 1.2.3.

## [v1.2.3] - 2027-01-02

### 🔊 Plugin
- **Chốt 7.1 bị giữ lại khi xem phim 5.1:** sau khi đổi từ track 7.1 sang 5.1, chế độ Auto từng giữ chốt 7.1 đến khi phim im hẳn 2,5 giây. Giờ chốt tự nhả khi `RL/RR` có tiếng đủ 8 giây mà `SL/SR` vẫn im. Cảnh chỉ có thoại không được tính, và bộ đếm bắt đầu lại khi `SL/SR` có tiếng.
- **Phân biệt 5.1 chuẩn và 7.1:** phim 5.1 đã có sẵn surround ở `SL/SR` (ví dụ phát bằng Stremio) từng bị gọi là 7.1. Giờ chỉ gọi là 7.1 khi `RL/RR` cũng có tiếng. Âm thanh không đổi.

### 🖥️ Tray
- **Trạng thái mới `Auto 5.1 Native`:** số 5 màu xanh cyan trên biểu tượng, kèm nhãn trong Popup và tooltip. `Auto 7.1 Latch` đổi tên thành `Auto 7.1 Native`.
- **Popup:** hiện đếm ngược trong 4 giây cuối trước khi nhả chốt. Dòng tỷ lệ chuyển hướng `0%` và dòng nhả chốt không còn ghi "7.1" cho mọi nguồn.
- **Màn hình Giới thiệu (About) & nhãn phiên bản:** hiển thị số phiên bản trên tiêu đề Popup, thêm nút `i` mở thẻ Giới thiệu (tác giả JA-Tech, liên kết `https://jatechvn.com`) và mục tương ứng trong menu chuột phải.

### ⚠️ Giới hạn
- Khi âm lượng trong trình phát rất nhỏ (khoảng 5%), nhiều đoạn Rear nằm dưới ngưỡng `-72 dBFS` nên chốt nhả chậm hơn.
- Trước khi loa Side có tiếng lần đầu, Popup vẫn ghi `Auto 5.1→Side` vì chưa đủ dữ liệu để phân biệt.
- Nếu chuyển thẳng từ phim 7.1 sang phim 5.1 chuẩn mà không có khoảng lặng, tên 7.1 còn giữ đến 60 giây có tiếng ở Side.
- DLL 1.2.3 cần Tray 1.2.3: Tray cũ hiện "Idle" khi phát phim 5.1 chuẩn.

### 🔍 Cần kiểm tra trước khi phát hành
- Đổi track 7.1 sang 5.1 trong khi phát phim trên X-Fi.
- Biểu tượng và nhãn khi phát phim 5.1 chuẩn bằng Stremio.
- Các mục còn lại của phần "Cần kiểm tra trước khi phát hành" ở 1.2.2.

## [v1.2.2] - 2027-01-01

### 🛠️ Cài đặt và gỡ cài đặt
- **Cấu hình Equalizer APO:** trình cài không còn thay filter của bạn trong `config.txt`. Nó chỉ thêm một khối có đánh dấu, và khi gỡ chỉ xóa phần do nó ghi. Nếu file còn nguyên mẫu mặc định của Equalizer APO, các dòng mẫu được cất trong khối đó và trả lại khi gỡ. Hỗ trợ file UTF-8, UTF-16 có BOM và ANSI.
- **Filter bị bản cũ ghi đè:** trình cài báo filter đang nằm trong `config.txt.orig`. Khi gỡ, filter được trả lại nếu `config.txt` chưa bị sửa.
- **Dòng `Device:`/`Stage:` có sẵn:** plugin vẫn được nạp khi `config.txt` kết thúc bằng phạm vi của thiết bị khác, ví dụ `Device: Headphones`.
- **Registry:** nếu bước hook lỗi, giá trị và quyền của endpoint trở về như trước khi cài. Nếu bị ngắt giữa chừng, chạy lại trình cài hoặc trình gỡ sẽ xử lý phần dở dang. Bản sao lưu đã dùng được cất đi, nên không bị áp lên driver mới hơn.
- **Hook tạo bằng DeviceSelector:** hiệu ứng gốc của driver được giữ lại; gỡ xong endpoint trở về đúng hook đó. Hook không do trình cài tạo thì được giữ nguyên kèm cảnh báo.
- **Thứ tự cài:** endpoint được hook ở bước cuối, nên lỗi ở các bước trước không ảnh hưởng đến âm thanh.
- **Audiosrv:** được khởi động lại cả khi một bước bị lỗi; nếu không chạy lại được, script báo lỗi thay vì báo hoàn tất.
- **Báo lỗi:** cửa sổ gốc hiện nguyên nhân, cảnh báo và đường dẫn log trong `C:\Windows\Logs\JA_XFi_Smart_51_71\`.
- **Hai bước tách biệt:** bước hệ thống chạy qua UAC, còn autostart và Tray được thiết lập trong phiên của bạn. Máy tắt UAC cũng cài được.
- **Gỡ kèm tùy chọn:** `Uninstall_AllInOne.cmd` nhận `-AlsoUninstallEqualizerAPO` và `-RemoveConfig`.

### 🔊 Plugin
- **Nhận diện 7.1:** DC, nhiễu nhỏ hoặc một bước nhảy ở SL/SR không còn làm phim 5.1 bị chuyển nhầm sang 7.1.
- **Mẫu NaN/Inf:** không còn làm chế độ Auto ngừng nhận 7.1 hoặc làm kẹt đồng hồ mức.
- **Trộn Rear vào Side:** không còn bước nhảy khi Side vượt ±1.0.
- **Thông tin file:** DLL có số phiên bản trong Properties.

### 🖥️ Tray và IPC
- **Lưu cấu hình:** chế độ chỉ đổi sau khi `config.ini` đã lưu xong. Nếu không lưu được, Tray hiện lý do. Tray đọc được `config.ini` dạng UTF-16 có BOM và ANSI.
- **Trạng thái plugin:** nếu tiến trình đang gửi trạng thái bị dừng, tiến trình còn lại tiếp quản. Tray hiện `×N` khi có nhiều tiến trình đang chạy.
- **Đồng hồ mức:** không còn lẫn số liệu của hai khối âm thanh.

### 📦 Đóng gói và kiểm thử
- Trình đóng gói từ chối DLL hoặc Tray lệch số phiên bản. Đường dẫn có `[ ]` dùng được.
- `test_e2e.ps1` so từng mẫu với đúng kênh nguồn, nên phát hiện được sai gain, đảo kênh, đảo pha và lệch mẫu.
- Thêm `test_installer_logic.ps1`, `test_uninstall_restore.ps1` và test ABI cho plugin.
- Thêm `scripts/vm_test/`: cài rồi gỡ gói trong máy ảo có endpoint X-Fi giả, so Registry, quyền, `config.txt` và file trước và sau. Bộ thử không chạy trên máy thật.

### ⚠️ Khi nâng cấp
- DLL và Tray dùng vùng nhớ chung v2, không tương thích với 1.2.1. Cài cả hai từ cùng một gói.
- Tài khoản không có quyền ghi `config.ini` sẽ không đổi được chế độ từ Tray.
- Âm trầm 16–40 Hz đứng một mình ở kênh Side được nhận là 7.1 sau khoảng 20–70 ms, thay vì 11–20 ms.

### 🔍 Cần kiểm tra trước khi phát hành
- UAC, quyền Registry và vòng đời `audiodg` trên Windows thật; `Benchmark.exe` và nghe thử 7.1 48 kHz trên X-Fi.
- Lỗi đã biết: cài → driver cập nhật → tự hook lại bằng DeviceSelector → gỡ thì giá trị của driver cũ có thể bị ghi lại.

## [v1.2.1] - 2027-01-01

- **Tray:** cửa sổ popup mới, giao diện sáng/tối theo Windows, ba ngôn ngữ (Anh, Việt, Trung) và biểu tượng riêng.
- **Plugin:** Auto bỏ qua tiếng click ngắn hơn 10 ms ở SL/SR, và rời chế độ 7.1 khi chỉ còn stereo trong 5 giây.
- **Trình cài:** tạo shortcut trên Desktop và Start Menu.

## [v1.1.0] - 2027-01-01

### 🚀 Tính năng & Thành phần
- **VST 2.4 Router (`xfi_smart_51_71.dll`):** Tự động nhận diện 5.1 Legacy (`RL/RR` → `SL/SR`) và 7.1 Native (giữ nguyên 8 kênh độc lập), độ trễ 0 ms, crossfade mượt khi chuyển chế độ, giữ bit-transparent cho tín hiệu stereo 2.0 và bypass.
- **Lock-free IPC (`xfi_shared_ipc`):** Chia sẻ telemetry và điều khiển thời gian thực qua Windows Shared Memory với ACL Medium IL cho Tray App không cần quyền Admin, lưu cấu hình bền vững tại `C:\ProgramData\JA_XFi_Smart_51_71\config.ini`.
- **System Tray Monitor (`xfi_smart_tray.exe`):** Biểu tượng khay hệ thống gọn nhẹ với cửa sổ popup theo dõi mức âm 8 kênh IN/OUT, chuyển chế độ nhanh và hỗ trợ khởi động cùng Windows (`HKCU\...\Run`).
- **All-in-One Installer & Packager:** Tích hợp cài đặt tự động Equalizer APO 1.4.2 (xác thực SHA-256), hook LFX/GFX cho Creative SB X-Fi (bảo toàn Child APOs), cập nhật cấu hình `config.txt` và `MPC-HC64`, kèm gói đóng gói `JA_XFi_Smart_51_71_AllInOne_v1.1.0.zip`.

### 📦 Phát hành
- Đồng bộ tài liệu phát hành (`ABOUT.txt`, `README.md`, `CHANGELOG.md`, `USERGUIDE.md`, `RELEASE_NOTES.md`) với phiên bản `1.1.0` trong 3 `Cargo.toml` và `scripts/package_allinone.ps1`.
- Khởi tạo Git repository và đẩy bản phát hành `v1.1.0` lên GitHub (private).
