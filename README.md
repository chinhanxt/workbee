# Workbee

Trợ lý văn phòng chạy ngay trên máy (Windows, macOS, Linux), không gửi gì ra ngoài: chuẩn hoá văn bản Word theo NĐ30, trộn thư, mẫu văn bản hành chính, trang in và công cụ Excel, đổi mã tiếng Việt, PDF và OCR, so sánh văn bản, đổi tên file hàng loạt, cùng đổi định dạng/nén ảnh, âm thanh, video, file nén. Bấm chuột phải lên file (Windows, Linux), chọn Workbee rồi chọn việc; file kết quả nằm cạnh file gốc, file gốc không bao giờ bị ghi đè.

**Tải về:** https://github.com/chinhanxt/workbee/releases

## Video giới thiệu

[![Xem video giới thiệu Workbee (1:41)](promo/video-gioi-thieu/video/thumb.jpg)](promo/video-gioi-thieu/video/workbee-gioi-thieu.mp4)

▶ [Xem video giới thiệu (1:41, MP4)](promo/video-gioi-thieu/video/workbee-gioi-thieu.mp4) · [mã nguồn dựng video](promo/video-gioi-thieu/)

Hỗ trợ: ảnh (JPG, PNG, WebP, AVIF, GIF, TIFF, BMP, sang PDF), âm thanh và video (MP3, M4A, WAV, FLAC, OGG, OPUS, MP4, MKV, WebM, MOV, AVI, GIF), văn bản và phụ đề (TXT, MD, SRT, VTT, CSV, TSV, HTML, DOCX), PDF sang TXT hoặc MD, nén/giải nén ZIP, TAR.GZ, 7Z.

## Tiện ích văn phòng

Workbee gộp các tính năng của **Tiện ích văn phòng v3.1** (bản AutoIt + add-in VBA chỉ chạy trên Windows có Microsoft Office). Workbee sửa thẳng file DOCX/XLSX nên dùng được trên cả ba hệ điều hành mà **không cần cài Office**:

- **Word:** font, cỡ chữ, khổ giấy, lề, giãn dòng, thụt lề; đánh số trang hoặc xoá số trang; xoay một số trang hoặc đổi hướng cả tài liệu; xoá và đếm Section; đầu trang, chân trang, mục lục; Heading theo Nghị định 30; sửa ngắt dòng mềm, khoảng trắng thừa, bảng bị tách đôi; đổi ngoặc kép; tác giả, xoá thông tin cá nhân, khoá chỉ xem.
- **Excel:** số trang ở header/footer, thiết lập trang in (thu phóng vừa trang, lề, căn giữa, lặp dòng tiêu đề), chuẩn hoá ngày dd/mm/yyyy, khoá, dọn Name ẩn và style thừa.
- **Chữ tiếng Việt:** đổi bảng mã TCVN3, VNI, VIQR... sang Unicode và ngược lại, đổi chữ hoa/thường, đọc số thành chữ, tách họ tên.
- **Hệ thống:** cài font chữ Tiểu học, từ điển chính tả tiếng Việt (Office hoặc LibreOffice), add-in Word/Excel, đặt mặc định Normal.dotm, gỡ macro virus khỏi DOCM/XLSM. Bật macro, tắt Protected View và màn hình Start chỉ có trên Windows.

- **Văn bản hành chính:** trộn thư (danh sách Excel/CSV + mẫu Word → giấy mời, quyết định, giấy khen hàng loạt), kiểm tra và tự sửa thể thức theo NĐ30, 10 mẫu văn bản NĐ30 dựng sẵn (Quyết định, Công văn, Tờ trình, Báo cáo, Kế hoạch, Thông báo, Biên bản, Giấy mời, Giấy giới thiệu, Hợp đồng).
- **PDF:** Word/Excel/PowerPoint sang PDF (Microsoft Office trên Windows hoặc LibreOffice), gộp, tách, trích/xoay/xoá trang, đánh số trang, nén PDF; chữ chìm "MẬT", "BẢN NHÁP"... cho Word và PDF.
- **OCR:** ảnh chụp, PDF scan → Word, TXT hoặc PDF tìm kiếm được (cần Tesseract có gói tiếng Việt).
- **Excel nâng cao:** tách/ghép họ tên, đọc số thành chữ cả cột, chuẩn hoá họ tên và số điện thoại, tính tuổi/thâm niên, tô ô trùng (CCCD, mã), xoá dòng trống; gộp dữ liệu nhiều file, gộp sheet, tách mỗi sheet ra một file, hiện sheet ẩn; nén ảnh trong Word/Excel/PowerPoint.
- **Soát & đối chiếu Excel:** soát lỗi dữ liệu cả bảng (tự nhận cột SĐT, email, CCCD, mã số thuế, ngày, số; bắt sai định dạng, mất số 0 đầu, số/ngày lưu dạng chữ, thừa khoảng trắng, ô trống, mã trùng, dòng trùng → bản tô vàng + danh sách lỗi có gợi ý sửa); đối chiếu hai bảng theo cột mã (khác nhau kèm chênh lệch, chỉ có ở A/B, mã trùng); tổng hợp báo cáo từ nhiều tệp cùng mẫu (gom theo một/hai cột, cột ngày gom theo tháng, cộng cột số, tỉ trọng).
- **Tạo mã QR:** chuyển khoản VietQR chuẩn NAPAS 247 (48 ngân hàng/ví, có sẵn số tiền và nội dung, mọi app ngân hàng quét được — đã quét thử bằng app ngân hàng thật 12/2026: tự điền đúng ngân hàng, số tài khoản, tên chủ tài khoản, số tiền, nội dung; mã không số tiền để khách tự nhập), Wi-Fi, đường link, danh thiếp vCard; ảnh PNG có chú thích tiếng Việt hoặc SVG để in.
- **Sàng lọc CV (AI chạy trên máy):** rút tiêu chí từ tin tuyển dụng (sửa được, đánh dấu bắt buộc), chấm từng CV PDF/Word/ảnh theo từng tiêu chí kèm câu trích làm bằng chứng (app kiểm câu trích có thật trong CV), SĐT/email/số năm kinh nghiệm tính bằng luật, xếp hạng ra Excel; không xét giới tính, tuổi, quê quán, ngoại hình.
- **Dọn thư mục:** xếp Downloads/Desktop vào thư mục con theo loại (hoá đơn điện tử XML/PDF, tài liệu, bảng tính, trình chiếu, ảnh, ảnh chụp màn hình, video, âm thanh, tệp nén, bộ cài), tách tệp trùng nội dung, chia theo tháng; xem trước rồi mới dọn, hoàn tác một bấm; thư mục con, tệp ẩn, tệp đang tải dở và tệp lạ để nguyên.
- **Tiện ích file:** so sánh hai văn bản (xuất bản so sánh Track Changes), đếm từ, đổi tên file hàng loạt có hoàn tác.
- **Menu chuột phải trên file Word/Excel:** Sang PDF, Chuẩn hoá thể thức NĐ30, Trang in A4 vừa khổ, Ngày tháng dd/mm/yyyy, Đổi mã TCVN3/VNI → Unicode, Xoá thông tin cá nhân, Gỡ macro. Dòng lệnh: `workbee van-phong --action office:pdf file.docx`.

Mỗi việc chạy trên một file hoặc cả thư mục. Mặc định kết quả ghi ra file mới `tên-vp.docx` cạnh file gốc.

## Cài đặt trên Windows

- **Microsoft Store:** tìm "Workbee" trên Microsoft Store. Bản này đặt mục Workbee ngay trong menu chuột phải chính của Windows 11.
- **Bản exe (`WorkbeeSetup.exe`):** tải từ [trang tải về của Workbee](https://github.com/chinhanxt/workbee/releases), kèm file `WorkbeeSetup.exe.sha256` để đối chiếu (`certutil -hashfile WorkbeeSetup.exe SHA256`). Cài cho người dùng hiện tại, **không cần quyền quản trị**, và tự cài WebView2 Runtime nếu máy chưa có.
- **Cảnh báo SmartScreen:** bản exe chưa được ký số nên lần chạy đầu Windows hiện "Windows protected your PC". Bấm **More info** rồi **Run anyway**. Đối chiếu SHA256 ở trên nếu bạn muốn chắc file không bị thay.
- **Vị trí menu:** trên Windows 10 mục Workbee nằm ngay trong menu chuột phải. Trên Windows 11, bản exe nằm trong **Show more options**; bản Store nằm ở menu chính.
- Gỡ: Settings → Apps, hoặc `workbee uninstall-integration` rồi xoá thư mục cài.

## Cài đặt trên macOS

- Tải `Workbee-<phiên bản>-macos-arm64.dmg` (Mac chip Apple M1 trở lên) hoặc `Workbee-<phiên bản>-macos-x64.dmg` (Mac chip Intel) từ [trang tải về](https://github.com/chinhanxt/workbee/releases), kèm file `.sha256` để đối chiếu (`shasum -a 256 -c Workbee-*.dmg.sha256`).
- Mở file `.dmg` rồi kéo **Workbee** vào **Applications**. Cần macOS 11 trở lên.
- **Bản chưa ký số và chưa notarize:** lần mở đầu macOS báo không mở được ứng dụng của nhà phát triển không xác định. Trong Applications, **chuột phải → Open → Open**. Trên macOS 15 trở lên: mở một lần cho macOS chặn, rồi vào **System Settings → Privacy & Security** và bấm **Open Anyway**.
- macOS chưa có menu chuột phải trong Finder: mở Workbee từ Applications hoặc Launchpad rồi chọn file trong cửa sổ chính.
- Đổi định dạng âm thanh và video cần ffmpeg: `brew install ffmpeg` (Workbee tự tìm trong `/opt/homebrew/bin` và `/usr/local/bin`). Ảnh, PDF, văn bản và tiện ích văn phòng dùng được ngay.
- Gỡ: kéo Workbee từ Applications vào Thùng rác. Dữ liệu (lịch sử, cài đặt, log) nằm ở `~/Library/Application Support/Workbee`.
- Tự dựng từ mã nguồn: chạy `scripts/ci/setup-macos-deps.sh` trước (tải PDFium cho đúng chip), rồi `npm ci && npm run build` trong `crates/workbee-gui/ui` và `ui/node_modules/.bin/tauri build --bundles app,dmg --features custom-protocol` trong `crates/workbee-gui`.

## Cài đặt trên Linux

```bash
curl -fsSL https://github.com/chinhanxt/workbee/releases/latest/download/install.sh | sh
```

- Cài cho người dùng hiện tại vào `~/.local`; **chỉ hỏi mật khẩu sudo khi máy thiếu thư viện**. Chạy lại đúng lệnh trên để cập nhật.
- Cần Linux x86_64, glibc 2.35 trở lên (Ubuntu 22.04+, Debian 12+, Fedora 36+, Arch, openSUSE Tumbleweed, Mint 21+…) và hai thư viện hệ thống `webkit2gtk-4.1`, `libayatana-appindicator3`. Thiếu thư viện, hoặc máy có Nautilus mà thiếu `nautilus-python`, thì lệnh cài hỏi `Cài luôn bằng sudo? [Y/n]` rồi tự cài bằng `apt`/`dnf`/`zypper`/`pacman`. Từ chối hoặc không có terminal để hỏi thì nó in đúng lệnh `sudo` để bạn tự chạy.
- Menu chuột phải được thêm cho trình quản lý file có trên máy: Nautilus (Files), Dolphin, Nemo, Thunar, Caja. Mỗi việc là một mục trong submenu **Workbee**, bấm là chạy ngay, không mở cửa sổ nào:
  - **Nautilus có `nautilus-python`:** submenu Workbee liệt kê đúng các việc hợp với các file đang chọn (đọc theo nội dung file), giống Windows.
  - **Dolphin, Thunar:** submenu Workbee lọc theo loại file (ảnh, âm thanh, video, văn bản, PDF, file nén).
  - **Nemo, Caja, và Nautilus thiếu `nautilus-python`:** chuột phải → Scripts → *Workbee việc nhanh* → nhóm loại file → việc.
  - Ở hai kiểu sau menu liệt kê mọi việc của nhóm nên có thể có việc không hợp với file cụ thể (ví dụ PNG sang PNG); bấm vào sẽ hiện thông báo lỗi rõ ràng, không làm gì với file. `workbee doctor` cho biết máy bạn đang dùng menu động hay menu tĩnh.
- Lệnh trên cần `curl` (Kubuntu 24.04 live không có sẵn; cài bằng `sudo apt install curl`).
- Gói Python của Nautilus (`nautilus-python` trên Fedora, Arch, openSUSE; `python3-nautilus` trên Debian, Ubuntu) cho menu động trong Files. Thiếu nó thì Files dùng menu Scripts như trên. `workbee doctor` sẽ in đúng lệnh nếu thiếu.
- Trên GNOME chưa bật AppIndicator (icon khay), lệnh cài tự bật; nếu chưa cài thì hỏi rồi cài `gnome-shell-extension-appindicator`, sau đó cần đăng nhập lại. openSUSE không có gói này: cài từ extensions.gnome.org, hoặc dùng `workbee tray`.
- Phím **Alt+C** (mở Workbee với các file đang chọn) chỉ có trên GNOME chạy X11. Trên Wayland và các desktop khác, dùng menu chuột phải.
- **Menu chuột phải trên desktop GNOME** (Ubuntu và các bản GNOME có desktop icon): lệnh cài dựng một bản chép của DING mang menu Workbee một cấp như trong Files, không cần sudo. Cần đăng xuất rồi đăng nhập lại một lần; Workbee tự kiểm mỗi lần đăng nhập và quay lại DING gốc nếu bản chép lỗi. Muốn ẩn icon desktop khi đang dùng bản chép, tắt "Desktop Icons (Workbee)" trong ứng dụng Extensions.
- Từng cài gói `.deb` trước đây: chạy `sudo apt remove workbee` rồi chạy lại lệnh curl.

### Theo từng bản Linux

Lệnh cài giống nhau cho mọi bản. Khác nhau là thư viện hệ thống và gói để Files (Nautilus) hiện menu động. Các lệnh dưới đây là lệnh đã dùng khi kiểm thử; nếu `install.sh` in ra lệnh khác cho máy bạn, hãy chạy lệnh đó.

> **Chưa kiểm lại sau khi đổi menu.** Cột "Đã kiểm trên" ghi các máy đã kiểm với bản cũ (menu một mục mở vòng tròn). Menu submenu mới mới được kiểm bằng test tự động và với thư viện Nautilus thật; chưa kiểm trên Dolphin, Thunar, Nemo, Caja hay từng bản Linux dưới đây.

| Bản Linux | Thư viện còn thiếu | Gói Nautilus cho menu Files | Đã kiểm trên |
|---|---|---|---|
| Fedora 44 | `sudo dnf install webkit2gtk4.1 libayatana-appindicator-gtk3` | `sudo dnf install nautilus-python` | GNOME, Wayland |
| openSUSE Tumbleweed | `sudo zypper install libwebkit2gtk-4_1-0 libayatana-appindicator3-1` | `sudo zypper install python3-nautilus` | GNOME, Wayland |
| Debian 13 | `sudo apt install libwebkit2gtk-4.1-0 libayatana-appindicator3-1` | `sudo apt install python3-nautilus` | GNOME, Wayland |
| Arch Linux | `sudo pacman -S webkit2gtk-4.1 libayatana-appindicator` | `sudo pacman -S nautilus-python` | XFCE, X11 |
| Ubuntu 24.04 và các biến thể (Kubuntu, Xubuntu, Ubuntu MATE, Linux Mint 22) | `sudo apt install libwebkit2gtk-4.1-0 libayatana-appindicator3-1` | `sudo apt install python3-nautilus` (chưa kiểm trên Ubuntu GNOME) | Kubuntu KDE, Xubuntu XFCE, Ubuntu MATE, Mint Cinnamon, X11 |

- **Lệnh curl cần `curl`.** Kubuntu 24.04 live không có sẵn: `sudo apt update && sudo apt install curl`.
- **Menu theo trình quản lý file:** GNOME Files → Workbee (có `nautilus-python`) hoặc Scripts → Workbee việc nhanh (không có); KDE Dolphin → Workbee; Xfce Thunar → Workbee; Cinnamon (Nemo) và MATE (Caja) → Scripts → Workbee việc nhanh. Nemo và Caja chưa từng kiểm được vì máy thử không có các trình quản lý này.
- **GNOME Wayland:** không có phím Alt+C; dùng chuột phải.
- **GNOME X11:** Alt+C mở Workbee với các file đang chọn (chưa kiểm trên máy thật).
- **Tray (icon khay) trên GNOME:** GNOME Fedora, Debian, Arch và openSUSE không có sẵn AppIndicator. Lệnh cài curl hỏi rồi tự cài và bật (trừ openSUSE, không có gói: cài từ extensions.gnome.org); cài xong đăng nhập lại. Không muốn cài thì dùng `workbee tray`.
- **Kiểm tra lại:** `workbee doctor` liệt kê từng tích hợp và báo đúng lệnh còn thiếu.

Cài một phiên bản cụ thể: `curl -fsSL …/install.sh | WORKBEE_VERSION=v0.2.0 sh`.

## Gỡ cài đặt

```bash
workbee uninstall
```

Gỡ chương trình và các mục menu; dữ liệu của bạn (`~/.local/share/workbee`: lịch sử, cài đặt, log) được giữ lại.
## Dòng lệnh

`workbee --help` liệt kê mọi lệnh, ví dụ `workbee convert --to webp ảnh.png`, `workbee doctor` để kiểm tra cài đặt.

## Phát triển và dựng lại từ đầu

Toàn bộ mã nguồn, công cụ dev và video giới thiệu đều nằm trong repo này, không máy nào giữ bản riêng. Dựng lại trên một máy Linux mới (Ubuntu 22.04/24.04):

### 1. Chuẩn bị máy

```bash
git clone https://github.com/chinhanxt/workbee.git ~/workbee && cd ~/workbee
curl --proto '=https' -sSf https://sh.rustup.rs | sh -s -- -y      # Rust stable (CI dùng stable)
# Node 22 (CI dùng 22; 24 cũng chạy) — cài qua nvm hoặc gói của distro
bash scripts/ci/setup-build-deps.sh   # apt: webkit2gtk-4.1, appindicator, rsvg, xdo...; tải PDFium đã ghim vào third_party/pdfium
```

Biến môi trường khi dựng/chạy bản dev:

```bash
export PATH=$HOME/.local/bin:$HOME/.cargo/bin:$PATH
export WORKBEE_PDFIUM_DIR=$HOME/workbee/third_party/pdfium/lib   # PDFium cho bản dev (bản phát hành đóng gói sẵn)
export CARGO_PROFILE_DEV_DEBUG=0                                  # bỏ debuginfo: target/ ~23 GB → nhỏ hơn nhiều
```

### 2. Dựng và kiểm

`dev/build-169.sh` chạy đủ bộ: UI (`npm ci`, `npm run build`, `vitest`), `cargo clippy -D warnings`, `cargo test --workspace`, rồi dựng GUI + CLI.

```bash
cd crates/workbee-gui/ui && npm ci && npm run build && cd ../../..
touch crates/workbee-gui/build.rs
cargo build -p workbee-gui -p workbee-cli --features workbee-gui/custom-protocol
./target/debug/workbee-gui      # app;   ./target/debug/workbee --help  (dòng lệnh)
```

Lưu ý: `cargo test`/`clippy` ghi đè `target/debug/workbee-gui` bằng bản **không** có `custom-protocol` → app báo "Could not connect to localhost". Luôn dựng lại với `--features workbee-gui/custom-protocol` trước khi mở app.

### 3. Phát hành

- Phiên bản ghi ở 2 chỗ và phải khớp: `version` trong `[workspace.package]` của `Cargo.toml` và `crates/workbee-gui/tauri.conf.json` (`scripts/ci/check_version.py` kiểm).
- `git tag vX.Y.Z && git push origin vX.Y.Z` → `release.yml` chạy lại test, dựng `WorkbeeSetup.exe`, 2 bản `.dmg` (arm64, x64), `workbee-x86_64-linux.tar.gz`, `install.sh` kèm `.sha256`, kiểm thử app thật trên Windows/macOS rồi đăng Release.
- Chỉ muốn dựng + kiểm 3 nền tảng mà không đăng: `gh workflow run release.yml --ref main`.
- `ci.yml` chạy mỗi lần push lên `main`; commit chỉ đổi tài liệu/media thêm `[skip ci]`.
- Workflow chạy tay khác: `ai-smoke` (thử gói AI thật: `photo`, `lite`, `listen`), `smoke-windows`, `whisper` (dựng whisper.cpp Vulkan/Metal, đính vào release `whisper-<tag>-workbee.<rev>`), `ffmpeg` (ffmpeg rút gọn).

### 4. AI chạy trên máy

- App **không** đóng gói model; người dùng bấm "Tải gói AI" trong Cài đặt, app tải từ các URL + SHA-256 ghim trong `crates/workbee-ai/src/catalog.rs` và lưu vào `~/.local/share/workbee/ai` (Linux):
  llama.cpp `b12893` (Vulkan/Metal), whisper.cpp từ release `whisper-1.9.6-workbee.1` của repo này, Qwen3.5-4B / 2B (Gói trợ lý), PhoWhisper medium (Gói nghe), MODNet + YuNet (ảnh thẻ).
- Đổi model/bộ máy: sửa URL + SHA-256 trong `catalog.rs`, chạy `ai-smoke`. Lý do chọn từng model và số đo: [`docs/AI.md`](docs/AI.md).
- Phòng thử model: `dev/ai-lab/`. Các script giả định nằm ở `~/ai-lab` → `cp -r dev/ai-lab ~/ai-lab && cd ~/ai-lab && mkdir -p bin models && bash fetch.sh && bash fetch2.sh` (tải ~19 GB model ứng viên), rồi `eval.py`, `asr_real.py`, `cv_eval.py`, `cmd_eval.py`…; `mk_demo.py`, `mk_cv.py` tạo bộ tài liệu demo.

### 5. Chụp giao diện để QA / làm video

`dev/qa/hd.sh` (chụp 2×, 2560×1640) và `dev/qa/qa.sh` chạy app thật trên Xvfb; cần `xvfb xdotool xclip ffmpeg dbus`.
Dùng: `mkdir -p ~/qa/hd; . dev/qa/hd.sh; start; go "tên công cụ"; snap ten-anh` → ảnh ở `~/qa/hd/`. Script đặt app ở `~/workbee`. Kiểm Xvfb bằng `pgrep -a -x Xvfb | grep " :78"` (`pgrep -f` tự khớp chính lệnh).

### 6. Video giới thiệu

Mã nguồn dựng (HyperFrames), kịch bản, lồng tiếng và MP4 ở [`promo/video-gioi-thieu/`](promo/video-gioi-thieu/) — cách dựng lại xem README trong đó.
