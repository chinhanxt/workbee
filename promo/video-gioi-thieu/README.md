# Video giới thiệu Workbee

Video 1:41 (1920×1080, 30 fps) giới thiệu Workbee: hook → nỗi khổ → Workbee → đủ các chức năng → lợi ích → tải về.

| Thư mục | Nội dung |
|---|---|
| `video/workbee-gioi-thieu.mp4` | **Bản chính** — giọng VieNeu "Thanh Bình", −14.1 LUFS |
| `video/workbee-gioi-thieu-v1-giong-thuyet-minh.mp4` | Bản trước, giọng "Thuyết Minh" |
| `video/contact.jpg` | Tờ khung hình (6 s một khung) |
| `hyperframes/` | Mã nguồn dựng hình HyperFrames (11 cảnh trong `compositions/`, ảnh giao diện thật 2× trong `assets/ui/`) |
| `san-xuat/` | Kịch bản (`script.json`), script lồng tiếng VieNeu + Whisper chọn bản, giọng đã ghép, mốc thời gian từng chữ |

## Dựng lại

```bash
cd hyperframes
npx hyperframes preview          # xem và chỉnh trong Studio
npx hyperframes render -w 1 -q delivery -o out.mp4
ffmpeg -i out.mp4 -c:v copy -af loudnorm=I=-14:TP=-1.5 -c:a aac -b:a 192k final.mp4
```

Giọng hiện dùng: `hyperframes/assets/audio/vo.wav` (bản Thanh Bình đã chuẩn hoá −15 LUFS).
Nhạc nền: HeyGen "Astral Generated Music 222a874e" (ghép để kick vào đúng 24.3 s).
