---
id: 20261210-1600-workbee-gioi-thieu
title: "Workbee — video giới thiệu sản phẩm"
route: post-only
status: script
destination: youtube
aspect: 1920x1080
length: 90-110s
language: vi
voice: clone (voices/Thuyết Minh.wav, VieNeu)
music: library/music — chọn ở bước sound
created: 2026-12-10
---

## Yêu cầu nguyên văn của chinhan
> dùng Hyperframe làm 1 video giới thiệu về sản phẩm này , có lồng tiếng thuyết minh chậm rải nói đúng chủ đề chính ,
> motion đẹp mắt , nói đủ các chức năng , thu hút , hook 3s phải thật thu hút người xem , nói lên pain point , giúp gì đc lợi ích gì

## Brief (đạo diễn chốt)
- Thông điệp 1 câu: Workbee gom mọi việc giấy tờ lặp lại của dân văn phòng vào một phần mềm chạy ngay trên máy, có AI, tài liệu không rời máy.
- Khán giả: nhân viên văn phòng, hành chính, kế toán, nhân sự, chủ cửa hàng nhỏ ở Việt Nam.
- Hook (0–3 s): câu hỏi trúng nỗi đau "Bạn vẫn đang gõ lại giấy tờ bằng tay à?" + ảnh chụp tờ công văn trên bàn gỗ tự nắn thẳng, khử bóng thành bản sạch (tính năng thật, chạy thật).
- CTA: "Tải Workbee cho Windows, macOS và Linux" + github.com/chinhanxt/workbee/releases (v0.2.0).
- Nguồn / tài sản: app thật trên máy 169 (chụp 2× = 2560×1640, ~/qa/hd), logo thật crates/workbee-gui/ui/app-icon.svg, README (chức năng).

## Giả định (đạo diễn tự quyết, chinhan sửa được)
- 16:9 1920×1080 30 fps cho YouTube/website (giới thiệu sản phẩm, không phải TikTok); bản dọc làm sau nếu cần.
- Giọng "Thuyết Minh" (VieNeu clone) đọc chậm (~0.93×); chinhan nghe rồi đổi sang "Giọng tâm sự" nếu muốn.
- Không ghi "miễn phí" vì nguồn không nói; chỉ nói tải ở GitHub.
- Không nêu số giây xử lý (máy người dùng khác máy 169).

## Kịch bản lời (text = chữ chuẩn · say = cách đọc cho TTS)
Xem script.json.

## Bảng giao việc
| Giai đoạn | Ai | Trạng thái | Đầu ra |
|---|---|---|---|
| script | đạo diễn | xong | script.json |
| voice | đạo diễn (voice_engine + voice_room) | xong | audio/vo.wav 100.4 s |
| capture UI | đạo diễn (máy 169, ~/qa/hd.sh) | xong | 46 ảnh 2560×1640 |
| motion | đạo diễn (lead, giữ cả chuỗi) | xong v1 | post-projects/workbee-gioi-thieu (11 cảnh) |
| qc | check + snapshot + review | xong | REVIEW.md (0 lỗi) |
| render | heavy, -w 1 | xong | deliver/final.mp4 (−14.2 LUFS) |

## Nhật ký
- 2026-12-10 16:00 mở job, chốt brief + kịch bản.
- 2026-12-11 dựng xong HyperFrames v1 (11 cảnh khớp words.json), check 0 lỗi, render -w 1 → renders/workbee-gioi-thieu-v1.mp4; chờ chinhan nghe/duyệt.
- 2026-12-11 chinhan đổi giọng → VieNeu preset "Thanh Bình" (vo.py VOICE/VO_DIR, assemble_fit.py giữ mốc câu cũ), dời nhịp Excel/Lệnh/tiện ích theo words mới; v2 −14.1 LUFS → deliver/final.mp4 (v1 giữ final-v1-thuyet-minh.mp4).
