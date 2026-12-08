# Trợ lý AI chạy trên máy (Workbee)

Mọi tính năng AI chạy **ngay trên máy người dùng**, không gửi tệp ra ngoài. Người dùng không dùng AI thì
không tải gì: app chỉ hiện nút "Tải gói AI" trong Cài đặt › Thành phần bổ sung. Trong app không ghi tên model
hay tên công nghệ; gói được gọi theo việc ("Gói đọc giấy tờ", "Gói trợ lý", "Gói nghe ghi âm").

## Bộ máy chạy

| Việc | Bộ máy | Bản dựng sẵn |
|---|---|---|
| Chữ, ảnh, giấy tờ | llama.cpp `llama-server` (API kiểu OpenAI, nhận ảnh qua `--mmproj`) | Windows/Linux x64: bản Vulkan ~36 MB (chạy được card NVIDIA/AMD/Intel, không có card thì chạy CPU); macOS arm64: Metal |
| Ghi âm → chữ | whisper.cpp `whisper-cli` | Windows/Linux x64: bản CPU; bản GPU tự dựng trong CI (đợt sau) |

Workbee tự bật máy chủ AI ở `127.0.0.1` khi cần, đổi model theo việc, tự tắt khi rảnh để trả RAM.

## Model đã chọn (đo thật trên máy 169: RTX 5060 Ti 16 GB, 31 GB RAM)

Bộ thử: công văn in sạch, cùng công văn chụp điện thoại (nghiêng, mờ, nhiễu, JPEG 45), bảng lương 5×5,
hoá đơn GTGT (5 trường), 4 việc văn bản (tóm tắt, soạn, sửa lỗi, dịch). Script: máy 169 `~/ai-lab/eval.py`.

| Model (giấy phép) | Dung lượng | OCR in sạch (CER) | OCR ảnh chụp (CER) | Bảng | Hoá đơn | Tốc độ GPU | Tốc độ CPU 6 luồng |
|---|---|---|---|---|---|---|---|
| PaddleOCR-VL 1.6 (Apache 2.0) | 1,8 GB | 0,2% | 0,6% | 25/25 | — | ~1 s/trang | ~17 s/trang |
| PaddleOCR-VL 1.6 bản tinh chỉnh tiếng Việt (Apache 2.0) | 1,8 GB | 0,4% | 0,8% | 24/25 | — | ~1 s/trang | — |
| **Qwen3.5-4B Q4 + mắt nhìn (Apache 2.0)** | 3,4 GB | **0%** | **0%** | 25/25 | **5/5** | ~3 s/trang, 100 token/s | ~36 s/trang, 6 token/s |
| Qwen3.5-2B Q4 + mắt nhìn (Apache 2.0), Gói trợ lý nhẹ | 1,9 GB | 1% | 0,8% | 25/25 | 5/5 | ~1,5 s/trang, 185 token/s | — |
| Qwen3.5-9B Q4 + mắt nhìn (Apache 2.0) | 6,6 GB | 0% | 0% | 25/25 | 5/5 | 64 token/s | — |

Kết luận:
- **Gói trợ lý = Qwen3.5-4B** (văn bản + nhìn ảnh): đúng như 9B ở mọi bài, nhanh hơn 1,6 lần, tiếng Việt
  hành chính tốt (sửa đủ 6/6 lỗi chính tả, tóm tắt đúng việc và hạn chót). Máy RAM 8 GB: bản 2B.
- **PaddleOCR-VL chưa đưa vào app**: nhanh hơn Qwen 4B khoảng 2 lần trên CPU và trả bảng có cấu trúc (OTSL),
  nhưng sai dấu trên ảnh mờ ("để nghị", "hổ sơ") và cần gói riêng 1,8 GB. Giữ làm phương án "Gói đọc giấy tờ
  nhanh" cho máy yếu nếu người dùng cần. Bản tinh chỉnh tiếng Việt kém hơn ở bộ thử (mất xuống dòng).
- **Gói nghe = PhoWhisper medium (VinAI, BSD-3, 1,5 GB)**: sai 5,2% số từ trên 4 phút giọng đọc, Whisper
  large-v3-turbo sai 10,3%. Phải chạy `-nt` (tắt dấu thời gian): bật thì còn 816/930 từ, sai 16,8%.
  Card rời (Vulkan) 22 s cho 4 phút ghi âm; card tích hợp Intel 307 s, CPU ~6 phút → tự chọn card rời
  (cờ `uma: 0`). Bản CPU chính thức quá chậm nên tự dựng bản Vulkan/Metal (`.github/workflows/whisper.yml`).
- **Thêm dấu câu**: AI chỉ được thêm dấu; đoạn lệch quá 8% số từ giữ lời gốc. Lần đầu (không kiểm) AI tóm
  gọn, mất 26% số từ. Cả luồng 4 phút ghi âm: 38 s, 927/930 từ.
- **Giọng người thật (02/12/2026, đúng đường chạy của app, máy 169)**: FLEURS vi_vn dev (Google, CC BY 4.0, 40 câu,
  503 s, giọng nam nhiều vùng) sai 10,6% số từ; VIVOS test (ĐHQG-HCM, 40 câu, 19 người đọc có nữ) sai 4,2% (PhoWhisper
  có thể đã học VIVOS nên số này lạc quan). Bật thêm dấu câu không làm rơi chữ (cùng 10,6% / 4,2%). Lỗi còn lại chủ
  yếu: số đọc thành chữ ("1978" → "một nghìn chín trăm bảy tám", "21 - 20" → "hai mươi mốt, hai mươi") và tên riêng
  nước ngoài phiên âm ("Mozambique" → "Mô Gia Bi"). Phòng thử: `~/ai-lab/asr_real.py`. WAV đã đúng 16 kHz mono 16-bit
  chép thẳng, không cần ffmpeg.
- **Số đọc thành chữ → chữ số** (`vi_number.rs`, bằng luật, sau bước dấu câu): "một nghìn chín trăm bảy tám" → 1978,
  "một triệu hai" → 1.200.000, "ba phẩy năm phần trăm" → 3,5%, "ngày hai mươi tháng mười hai" → ngày 20 tháng 12.
  Số nhỏ đứng một mình giữ chữ ("một số nước", "hai năm", "mỗi ngày một số", "hàng tháng một lần"). FLEURS: sai
  10,6% → 8,5%. VIVOS: 5/5 câu toàn số đổi đúng ("chín mươi chín mươi mốt" → "90 91"); WER VIVOS lên 11,9% chỉ vì lời
  gốc của bộ này ghi số bằng chữ. Soát tay mọi chỗ đổi trong 80 câu: không đổi nhầm.

## Tính năng

Trạng thái (02/12/2026): ✅ đã làm và chạy thử thật trên máy 169 · 🧩 đã làm, mới kiểm bằng test · ⏳ chưa làm.

Đợt 1 (hạ tầng + việc dùng hằng ngày):
1. **Đọc giấy tờ bằng AI** — ✅ (Word/Excel/MD/TXT; ⏳ PDF tìm được chữ): ảnh chụp/PDF scan → Word giữ đoạn và bảng, hoặc Excel (bảng), hoặc PDF tìm được chữ.
2. **Chữ viết tay → chữ gõ** — 🧩 cùng luồng đọc giấy tờ, chưa thử ảnh viết tay thật (phiếu, đơn viết tay).
3. **Hoá đơn, chứng từ → Excel** — ✅: nhiều ảnh hoá đơn → một bảng (số, ngày, MST, tiền hàng, thuế, tổng).
4. **Danh thiếp, CCCD → danh bạ Excel** — ✅ danh thiếp; 🧩 CCCD.
5. **Ảnh bảng giấy / ảnh chụp màn hình bảng → Excel** — ✅.
6. **Tóm tắt văn bản** — ✅: Word/PDF/ảnh → ý chính, việc phải làm, hạn chót, người phụ trách.
7. **Hỏi đáp trên tài liệu** — ✅: hỏi "hạn nộp ngày nào?", trả lời kèm đoạn gốc.
8. **Soạn văn bản từ ý chính** — 🧩 ra tệp Word đúng khung NĐ30: AI viết phần nội dung, đổ vào Mẫu văn bản NĐ30 sẵn có, rồi soát thể thức.
9. **Trả lời công văn đến** — 🧩: đọc công văn → dự thảo công văn trả lời đúng số/ký hiệu, trích yếu.
10. **Sửa chính tả và văn phong hành chính** — ✅ trên chữ dán vào; 🧩 nguyên tệp Word + theo dõi thay đổi: kết quả là Word có theo dõi thay đổi (dùng lại bộ So sánh).
11. **Viết lại** — 🧩: trang trọng hơn / ngắn gọn hơn / dễ hiểu hơn.
12. **Dịch Anh ↔ Việt nguyên tệp Word** — 🧩 giữ định dạng từng đoạn.
13. **Ghi âm cuộc họp → bản chép lời** — ✅ có mốc thời gian.
14. **Biên bản họp** — ✅ theo mẫu NĐ30 từ bản chép lời (thành phần, nội dung, kết luận, phân công).
15. **Phụ đề cho video** — ✅ (SRT) từ giọng nói.

Đợt 2:
16. Hỏi đáp trên cả thư mục tài liệu — ✅ tab Hỏi đáp nhận thư mục: tìm đoạn theo từ khoá (IDF + cặp âm tiết), trả lời kèm tên tệp; 5/5 câu thử đúng, câu không có trong kho thì nói "không nêu". Chưa cần model nhúng.
17. Trích việc cần làm + hạn chót từ nhiều văn bản → bảng theo dõi Excel — ✅ trang Bảng theo dõi việc, xếp theo hạn, bỏ việc chung chung/trùng.
18. Excel: mô tả bằng lời → công thức — ❌ đã làm, đo và gỡ khỏi app: 8 câu có đáp án, tính bằng LibreOffice trên bảng thật: Qwen3.5-4B đúng 1–3/8, 9B đúng 4–5/8, kể cả khi cho AI tự soát hoặc sửa theo lỗi Excel báo. Công thức sai lọt vào báo cáo nguy hiểm hơn không có. Phòng thử: máy 169 `~/ai-lab/formula_eval.py`. Hỏi đáp trên số liệu: không làm (AI tính nhẩm không tin được).
19. Excel: phân loại / chuẩn hoá cột — ✅ Excel bằng AI › Phân loại cột: chọn cột theo tên, nhóm do người dùng gõ hoặc AI tự đặt; 12/12 tên đơn vị viết lộn xộn (HC-TH, P.KT-TV…) đúng cả 2 lần (AI trả cặp giá trị→nhóm, khớp theo giá trị).
20. Đổi tên ảnh hàng loạt theo nội dung ảnh — 🧩 trang Ảnh bằng AI, có hoàn tác.
21. Tìm ảnh trong thư mục bằng mô tả ("ảnh hội nghị có băng rôn") — 🧩 mô tả lưu đệm, lần sau tìm tức thì.
22. Mô tả ảnh / biểu đồ thành đoạn văn để chèn báo cáo — 🧩 đoạn văn, chú thích, số liệu biểu đồ.
23. Ảnh thẻ: xoá nền, đổi nền xanh/trắng/xám, cắt 3×4, 4×6, 2×3 ở 300 DPI + tờ in 10×15 cm — ✅ trang PDF & ảnh › Ảnh thẻ, Gói ảnh thẻ 25 MB: MODNet fp32 (Apache-2.0, tách người) + YuNet (MIT, tìm mặt), chạy bằng tract (Rust thuần) ngay trong app, không bộ máy ngoài. Khung: đầu (đỉnh tóc → cằm) 60% chiều cao, chừa 10% trên tóc, căn giữa mặt; khung không tràn quá chân ảnh. Mép tóc: ước lượng nền cũ quanh mỗi điểm rồi tách lại màu tóc (hết quầng sáng). Đo trên 5 ảnh chân dung thật (Wikimedia, phạm vi công cộng): mặt 5/5, tách nền tốt cả tóc xoăn; MODNet uint8 (6,6 MB) tách hỏng mảng lớn nên không dùng; mặt nạ tract khớp onnxruntime (lệch trung bình 0,2%); ~1,8 s/ảnh trên CPU đang bận. Ảnh không có mặt: báo lỗi rõ, chế độ "Chỉ đổi nền" vẫn chạy.
24. Làm phẳng, khử bóng ảnh chụp tài liệu trước khi in/lưu — ✅ trang PDF & ảnh › Làm sạch ảnh chụp, không cần AI/gói tải: dò mép (Canny) → vùng kín lớn nhất không chạm mép ảnh là tờ giấy → khớp 4 cạnh bằng đường thẳng, giao nhau ra góc → nắn phối cảnh → chia cho nền ước lượng để khử bóng; màu/xám/đen trắng; một PDF hoặc từng JPG. Thử thật: giấy nghiêng 6° trên bàn gỗ, giấy chụp xiên (hình thang) trên bàn màu be có bóng, ảnh đã sát mép (không cắt nhầm), CCCD; góc lệch < 10 px trên ảnh 2000 px; ~0,4 s/ảnh, ảnh 12 MP 1,1 s, 130 MB RAM. Mép giấy lẫn vào nền thì chỉ khử bóng, không cắt.
25. Tài liệu → bài trình chiếu PowerPoint — ✅ tự dựng .pptx (bìa + trang nội dung, số trang), LibreOffice mở và xuất PDF đúng.
26. Giải thích chỗ khác nhau giữa hai bản — ✅ nút Giải thích bằng AI trong So sánh văn bản: bắt đủ 5/5 thay đổi nội dung (ngày, đơn vị, hạn, kinh phí, thành phần), ghi cũ → mới.
27. Trợ lý ra lệnh bằng lời — ✅ trang Trợ lý AI › Ra lệnh bằng lời: AI chỉ chọn trong 14 hành động (Word/Excel/PowerPoint → PDF, ảnh → PDF, ảnh chụp → PDF như scan, gộp/tách/đánh số/nén PDF, chữ chìm, xoay/xoá/lấy trang, nhận dạng chữ, nén ảnh, gộp dữ liệu Excel) kèm tuỳ chọn đã lọc; đường dẫn tệp do app cấp, chọn được cả thư mục. Người dùng xem các bước (app tự viết mô tả) rồi mới bấm Chạy; đầu ra bước trước là đầu vào bước sau, tệp trung gian tự dọn, tệp gốc giữ nguyên. App tự kiểm: bước nối không hợp loại tệp, thiếu chữ chìm/số trang → không cho chạy; gộp bước lặp; mẫu số trang gõ trong lệnh ("kiểu 1/10") thắng lựa chọn của AI; "nén mạnh" chỉ khi lệnh có ý đó. Đo 17 lệnh (Gói trợ lý 4B): đúng chuỗi bước + tuỳ chọn 15/17, ổn định 2 lần chạy; 2 lệnh ngoài khả năng (in, dịch) AI vẫn đặt bước nhưng đều bị lớp kiểm tra chặn, không chạy nhầm. Chạy thật: 2 Word → PDF → gộp → số trang "1/10" bỏ bìa → nén, 3,5 s. Phòng thử: máy 169 `~/ai-lab/cmd_eval.py`.

## Sàng lọc CV (đo 05/12/2026, Gói trợ lý 4B, máy 169)

Tin tuyển Kế toán tổng hợp (3 tiêu chí bắt buộc, 3 ưu tiên) + 8 CV Word có đáp án (đủ chuẩn; 2 năm; 8 năm nhưng SAP không MISA;
trái ngành; cao đẳng; mới tốt nghiệp…) + tin tuyển dụng lẫn trong thư mục: rút đúng 6 tiêu chí và cờ bắt buộc; đủ/thiếu tiêu chí
bắt buộc đúng 8/8, top 3 đúng; tin tuyển dụng tự loại (không có họ tên, SĐT, email); 36 s cho 8 CV. "Đạt" phải có câu trích
thật trong CV (không thấy → Chưa rõ). Số năm kinh nghiệm tính bằng luật từ các mốc thời gian (AI đếm sai: 3 thay vì 11,5).
Phòng thử: `~/ai-lab/mk_cv.py`, `~/ai-lab/cv_eval.py`.

## Chữ viết tay (30 dòng thật, HenryBui/vietnamese_handwriting_line_ocr phần test)

| Model | Đúng ký tự |
|---|---|
| Qwen3.5-4B (Gói trợ lý) | 77% |
| Qwen3.5-2B (Gói nhẹ) | 70% |
| PaddleOCR-VL 1.6 | 61% |
| MiniCPM-V 4.7 1B (Apache 2.0) | 61% |
| MiniCPM-V 4.6 (Apache 2.0) | 54% |

MiniCPM-V trên bộ thử chính: lỗi ký tự 4,4% (4.7) / 11% (4.6) trên công văn in, bảng 18/25 và 14/25, hoá đơn 4/5 —
kém Qwen ở mọi bài nên không dùng. Chữ viết tay vẫn phải soát lại (tốt nhất mới đúng ~77% ký tự).

## Chưa kiểm

- Chạy thật trên Windows và macOS (CI mới biên dịch + test đơn vị).
- Máy văn phòng chỉ có card tích hợp / chỉ có CPU (đang đo trên card Intel của máy 169).
- Số đo CPU trên máy 169 lấy khi máy đang chạy chương trình đào coin (xmrig, SRBMiner) → là cận trên, máy
  văn phòng rảnh có thể nhanh hơn.

## Nguyên tắc

- Kết quả AI luôn là **bản nháp** có nhãn rõ; chỗ trích dẫn kèm đoạn gốc để đối chiếu.
- Tải model qua nút, có tiến độ, tiếp tục khi đứt mạng, kiểm SHA-256, xoá được.
- App tự đề xuất gói theo máy (RAM, card đồ hoạ); đặt tên gói theo việc, không theo tên model.
