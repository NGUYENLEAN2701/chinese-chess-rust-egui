# Gói cài đặt cho Linux: Cờ tướng 0.5.2

## Dành cho bản Linux nào?

File `co-tuong_0.5.2_amd64.deb` dành cho **Debian / Ubuntu và các bản dựa trên chúng, máy 64-bit Intel/AMD (amd64)**, cần glibc 2.39 trở lên:

| Hệ điều hành | Dùng được |
|---|---|
| Debian 13 (Trixie) trở lên | ✅ |
| Ubuntu 24.04 LTS trở lên (cả Kubuntu, Xubuntu...) | ✅ |
| Linux Mint 22 trở lên, LMDE 7 | ✅ |
| Debian 12, Ubuntu 22.04, Linux Mint 21 trở về trước | ❌ glibc quá cũ |
| Fedora, Arch, openSUSE | ❌ không dùng file .deb, hãy build từ mã nguồn |
| Máy ARM (Raspberry Pi...) | ❌ |

Kiểm tra máy của bạn: `ldd --version` (số ở dòng đầu phải từ 2.39) và `dpkg --print-architecture` (phải là `amd64`).

## Cài đặt

Bấm vào file `.deb` ở trên, chọn **Download raw file**, rồi mở terminal ở thư mục vừa tải về:

```bash
sudo apt install ./co-tuong_0.5.2_amd64.deb
```

Mở bằng mục **Cờ tướng** trong menu, hoặc lệnh `co-tuong`. Gỡ: `sudo apt remove co-tuong`.

Chức năng chơi trên Ziga cần Chrome, Chromium, Edge hoặc Brave. Để hiện chữ Hán trên quân cờ: `sudo apt install fonts-noto-cjk`.

## Có gì trong 0.5

- Luật mới: chiếu mãi, bắt mãi, lặp thế cờ, quá 80 nước không ăn quân, hoà vì ít quân.
- Hiệu ứng âm thanh và nhạc nền, chỉnh được âm lượng.
- Gợi ý 0 - 3 nước tốt nhất, mỗi nước một màu mũi tên.
- Chế độ chơi chỉ còn hai ô tick Máy Đỏ / Máy Đen.
- Duyệt nước đi, Kỳ phổ, Thư viện nằm trong ba tab dưới nhật ký.
- Nhật ký: mỗi nước của mỗi bên có số riêng.

## Giấy phép engine

Gói có kèm [Pikafish](https://github.com/official-pikafish/Pikafish) (GPL-3.0, không sửa đổi; mã nguồn ở link này) và file mạng `pikafish.nnue` của dự án Pikafish (không dùng cho mục đích thương mại khi chưa được phép).

SHA-256: `01b18a9e29b392bcbec2b3840b6235ced9c376a0dba9975fd6fa12fca09e981d`
