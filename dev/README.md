# dev/ — công cụ phát triển và kiểm thử nội bộ

Các script dùng trên máy dựng (Linux) khi phát triển Workbee, không thuộc bản phát hành.

| Thư mục | Nội dung |
|---|---|
| `build-169.sh` | Dựng + test đủ bộ (UI vitest, clippy, cargo test, build GUI có custom-protocol) |
| `ai-lab/` | Thử và chấm các model AI chạy trên máy: OCR/chữ viết tay (`hw_eval.py`, `formula_eval.py`), nhận giọng tiếng Việt (`asr_*.py`), sàng lọc CV (`cv_eval.py`, `mk_cv.py`), lệnh bằng lời (`cmd_eval.py`), kiểm QR (`qr_check.py`), dựng dữ liệu demo (`mk_demo.py`); kết quả đo ở `results/` |
| `qa/` | Harness chụp giao diện thật trên Xvfb: `hd.sh` (2×, 2560×1640), `qa.sh`; ảnh chụp QA ở `shots/` |

Không đưa lên git (tải lại bằng `ai-lab/fetch.sh`, `fetch2.sh`, `make_samples*.py`): models (~19 GB), venv, llama.cpp/whisper build, asr-data, mẫu âm thanh tải từ mạng, ảnh CCCD mẫu.
