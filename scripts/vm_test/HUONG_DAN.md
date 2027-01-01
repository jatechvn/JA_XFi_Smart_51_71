# Thử gói cài đặt trong máy ảo

Bộ thử này cài rồi gỡ gói All-in-One trong máy ảo Windows, sau đó so hệ thống trước và sau: Registry, quyền của khóa Registry, `config.txt`, file, shortcut, tự khởi động và Windows Audio.

Máy ảo không có card X-Fi, nên bộ thử đổi tên đầu ra âm thanh của máy ảo thành `Creative SB X-Fi` và gắn vào đó hai hiệu ứng có sẵn của Windows, giống kiểu driver X-Fi.

**Bộ thử tự từ chối chạy trên máy thật** và trên mọi máy có card X-Fi. Nó chỉ nhận VirtualBox, VMware, Hyper-V và QEMU.

## Chuẩn bị máy ảo

1. Dùng Windows 10 hoặc 11 bản 64-bit, có card âm thanh **Intel HD Audio**.
2. Mở `mmsys.cpl`, để đúng **một** đầu ra âm thanh hoạt động. Tắt các đầu ra khác.
3. Chép cả thư mục `v1.2.2` (có file ZIP, `SHA256SUMS.txt` và thư mục `vm_test`) vào ổ đĩa trong máy ảo. Đừng chạy từ thư mục chia sẻ, vì phần chạy bằng quyền quản trị có thể không thấy thư mục đó.
4. **Tạo snapshot của máy ảo.** Sau mỗi lần có `FAIL`, quay về snapshot này rồi mới chạy lại. **Trước khi quay về, chép thư mục `C:\JA_XFi_VmTest` ra khỏi máy ảo**, vì snapshot sẽ xóa cả báo cáo.

## Chạy

Bấm đúp `vm_test\Run_VmTest.cmd`, không dùng "Run as administrator". Chọn **Yes** mỗi khi UAC hỏi (khoảng 10 lần cho cả ba kịch bản).

Muốn chạy riêng một kịch bản, mở PowerShell trong thư mục `vm_test`:

```powershell
.\Run_VmTest.cmd -Scenario CustomConfig
```

| Kịch bản | Nội dung |
| --- | --- |
| `Clean` | Cài và gỡ trên máy chưa có gì |
| `CustomConfig` | `config.txt` đã có bộ lọc riêng và kết thúc trong phần của thiết bị khác |
| `Interrupted` | Lần cài đầu bị ngắt đúng lúc quyền Registry đang mở, sau đó cài lại rồi gỡ |
| `DriverUpdate` | Giả lập cập nhật driver; bạn tự chọn lại thiết bị trong DeviceSelector. Phải gọi riêng |

Không chọn gì thì ba kịch bản đầu chạy lần lượt và dừng ở kịch bản đầu tiên có `FAIL`.

Nên chạy thêm hai lần, mỗi lần từ snapshot sạch:

- Từ tài khoản thường, nhập mật khẩu của một tài khoản quản trị khác khi UAC hỏi. Lần này kiểm tra tự khởi động có vào đúng tài khoản không.
- Khi UAC đã tắt, hoặc từ tài khoản `Administrator` có sẵn.

## Đọc kết quả

Mỗi lần chạy có một thư mục trong `C:\JA_XFi_VmTest`. Trong đó có `report.txt`, trạng thái đã ghi trước và sau (`state_*.json`) và log của trình cài đặt.

| Kết quả | Ý nghĩa |
| --- | --- |
| `PASS` | Đúng như mong đợi |
| `FAIL` | Sai, hoặc một bước không chạy xong |
| `CHECK` | Bộ thử không kết luận được, cần người xem. Đây không phải là đạt |
| `KNOWN` | Lỗi đã biết: gỡ sau khi cập nhật driver có thể đưa hiệu ứng của driver cũ trở lại |

Dòng `audiodg.exe runs the plugin` thường ra `CHECK` nếu đầu ra của máy ảo chỉ có 2 kênh, vì quy tắc của plugin cần 8 kênh.

## Những gì vẫn phải thử trên card X-Fi thật

- Driver X-Fi thật và quyền Registry do driver đó đặt.
- Nghe đủ 8 kênh ở 7.1, 48 kHz và chuyển đổi 5.1/7.1.
- Benchmark của Equalizer APO.
