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
- **Gói đọc giấy tờ = PaddleOCR-VL 1.6 bản gốc**: nhanh nhất trên CPU, trả bảng có cấu trúc (OTSL
  `<fcel>…<nl>`) đổ thẳng ra Excel/Word. Bản tinh chỉnh tiếng Việt kém hơn ở bộ thử (mất xuống dòng).
- Lỗi còn lại của PaddleOCR là dấu trên ảnh mờ ("để nghị", "hổ sơ") → bước soát bằng Gói trợ lý (nếu có).
- **Gói nghe = PhoWhisper medium (VinAI, BSD-3, 1,5 GB)**: sai 5,2% số từ trên 4 phút giọng đọc, Whisper
  large-v3-turbo sai 10,3%. Phải chạy `-nt` (tắt dấu thời gian): bật thì còn 816/930 từ, sai 16,8%.
  Card rời (Vulkan) 22 s cho 4 phút ghi âm; card tích hợp Intel 307 s, CPU ~6 phút → tự chọn card rời
  (cờ `uma: 0`). Bản CPU chính thức quá chậm nên tự dựng bản Vulkan/Metal (`.github/workflows/whisper.yml`).
- **Thêm dấu câu**: AI chỉ được thêm dấu; đoạn lệch quá 8% số từ giữ lời gốc. Lần đầu (không kiểm) AI tóm
  gọn, mất 26% số từ. Cả luồng 4 phút ghi âm: 38 s, 927/930 từ.

## Tính năng

Đợt 1 (hạ tầng + việc dùng hằng ngày):
1. **Đọc giấy tờ bằng AI**: ảnh chụp/PDF scan → Word giữ đoạn và bảng, hoặc Excel (bảng), hoặc PDF tìm được chữ.
2. **Chữ viết tay → chữ gõ** (phiếu, đơn viết tay).
3. **Hoá đơn, chứng từ → Excel**: nhiều ảnh hoá đơn → một bảng (số, ngày, MST, tiền hàng, thuế, tổng).
4. **Danh thiếp, CCCD → danh bạ Excel**.
5. **Ảnh bảng giấy / ảnh chụp màn hình bảng → Excel**.
6. **Tóm tắt văn bản**: Word/PDF/ảnh → ý chính, việc phải làm, hạn chót, người phụ trách.
7. **Hỏi đáp trên tài liệu**: hỏi "hạn nộp ngày nào?", trả lời kèm đoạn gốc.
8. **Soạn văn bản từ ý chính**: AI viết phần nội dung, đổ vào Mẫu văn bản NĐ30 sẵn có, rồi soát thể thức.
9. **Trả lời công văn đến**: đọc công văn → dự thảo công văn trả lời đúng số/ký hiệu, trích yếu.
10. **Sửa chính tả và văn phong hành chính**: kết quả là Word có theo dõi thay đổi (dùng lại bộ So sánh).
11. **Viết lại**: trang trọng hơn / ngắn gọn hơn / dễ hiểu hơn.
12. **Dịch Anh ↔ Việt nguyên tệp Word** giữ định dạng từng đoạn.
13. **Ghi âm cuộc họp → bản chép lời** có mốc thời gian.
14. **Biên bản họp** theo mẫu NĐ30 từ bản chép lời (thành phần, nội dung, kết luận, phân công).
15. **Phụ đề cho video** (SRT) từ giọng nói.

Đợt 2:
16. Hỏi đáp trên cả thư mục tài liệu (tìm theo nghĩa, model nhúng tiếng Việt Apache 2.0).
17. Trích việc cần làm + hạn chót từ nhiều văn bản → bảng theo dõi Excel.
18. Excel: mô tả bằng lời → công thức, kèm giải thích; hỏi đáp trên bảng số liệu.
19. Excel: phân loại / chuẩn hoá cột theo mô tả (vd. gom tên đơn vị viết khác nhau).
20. Đổi tên ảnh hàng loạt theo nội dung ảnh (nối vào Đổi tên hàng loạt).
21. Tìm ảnh trong thư mục bằng mô tả ("ảnh hội nghị có băng rôn").
22. Mô tả ảnh / biểu đồ thành đoạn văn để chèn báo cáo.
23. Ảnh thẻ: xoá nền, đổi nền xanh/trắng, cắt 3×4, 4×6 (model tách nền giấy phép MIT).
24. Làm phẳng, khử bóng ảnh chụp tài liệu trước khi in/lưu.
25. Tài liệu → dàn ý trình chiếu PowerPoint.
26. Giải thích chỗ khác nhau giữa hai bản văn bản (bổ sung cho So sánh văn bản).
27. Trợ lý ra lệnh bằng lời: "gộp các PDF trong thư mục này rồi đánh số trang" → chạy công cụ sẵn có.

## Nguyên tắc

- Kết quả AI luôn là **bản nháp** có nhãn rõ; chỗ trích dẫn kèm đoạn gốc để đối chiếu.
- Tải model qua nút, có tiến độ, tiếp tục khi đứt mạng, kiểm SHA-256, xoá được.
- App tự đề xuất gói theo máy (RAM, card đồ hoạ); đặt tên gói theo việc, không theo tên model.
