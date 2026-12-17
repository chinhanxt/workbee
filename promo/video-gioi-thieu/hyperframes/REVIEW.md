# REVIEW — Workbee giới thiệu (v1)

1920×1080 · 30 fps · 101.5 s · giọng "Thuyết Minh" (VieNeu) đã qua voice_room · nhạc heygen-222a874e (minimal motivational 120 bpm) ghép để trống kick vào đúng 24.3 s (lúc logo bung).

## Quyết định sáng tạo
- Hook 0–7 s: ảnh chụp công văn thật trên bàn gỗ ↔ trang Word gõ tay chậm; "Một tấm ảnh chụp" → thanh quét vàng nắn thẳng thành bản scan thật (đầu ra Làm sạch ảnh chụp), rồi trang Word điền đầy tức thì (chữ OCR thật).
- Pain 7–24 s: trang giấy thành chồng giấy + đồng hồ 08:00→17:30; 4 việc nhàm (gõ lại, gộp PDF, dò ô Excel, nghe ghi âm) hiện đúng chữ nói; "web lạ" là trang minh hoạ (không phải sản phẩm).
- Reveal: lục giác vàng của logo phủ kín khung đúng nhịp nhạc rồi thu thành logo thật → bay vào góc app thật (carry across).
- Proof: toàn bộ là ảnh chụp app thật 2× từ máy 169; con trỏ bấm → kết quả quét xuống bằng thanh vàng (motif của hook). Dựng lại bằng HTML từ dữ liệu thật: hàng bảng kê hoá đơn, đoạn sửa lỗi có theo dõi thay đổi (4 lỗi thật), màn Ra lệnh bằng lời (nhãn thật).
- Chuyển cảnh: carry (trang Word, logo), colour flood (pain, claim), click match-cut, whip (montage tiện ích, doc), blur swap (Excel→Lệnh). Không zoom nhịp, mỗi shot một lần đẩy.
- End card: lục giác vẽ nét → vàng dâng lên → logo thật, wordmark lau vào; CTA "Windows, macOS, Linux" hiện đúng lúc đọc; nút github.com/chinhanxt/workbee/releases + "Phiên bản 0.2.0".

## Đã đo / đã nhìn
- `hyperframes check`: 0 lỗi (lint, runtime, layout, motion, contrast, audio).
- Snapshot ~70 khung (mọi cảnh + mọi điểm nối) đã xem.
- Âm thanh: đo LUFS sau render (ghi bên dưới) — chưa ai nghe bằng tai; chinhan nghe duyệt.

## Cảnh báo giữ lại có chủ ý
- `text_below_floor` / `line_unread` trên các trang tài liệu (công văn, thông báo, ghi chú nhỏ của màn Lệnh): là "tờ giấy thật" làm chất liệu, không bắt người xem đọc hết.
- `duplicate_media_discovery_risk`: cùng một ảnh dùng 2 lớp (lớp quét + lớp đầy) — cố ý.

## Yếu nhất / làm thêm nếu có thời gian
- Cảnh Excel (63–70 s) và Họp (58–63 s) vẫn là đẩy camera trên ảnh chụp; nếu làm v2 nên dựng lại bảng lỗi / bảng biên bản bằng HTML để các dòng tự điền.
- Khung 0 s chưa có chữ (từ đầu tiên hiện ở 0.0–0.16 s) — nếu làm thumbnail nên dùng khung 2.5 s.

## Âm thanh (đo sau render)
- Bản render thô −12.3 LUFS → bản giao chuẩn hoá −14.2 LUFS, peak −2.8 dBFS (loudnorm, hình giữ nguyên). Đo bằng máy, chưa ai nghe.
