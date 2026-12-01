# Morphix

Đổi định dạng, nén, đổi cỡ và xử lý file ngay trên máy của bạn (Windows, macOS và Linux), không gửi gì ra ngoài. Bấm chuột phải lên file (Windows, Linux), chọn Morphix rồi chọn việc cần làm; file kết quả nằm cạnh file gốc và file gốc không bao giờ bị ghi đè. Khi việc xong, Morphix gửi một thông báo hệ thống.

**Trang chủ và tải về:** https://morphix.neuro.io.vn

Hỗ trợ: ảnh (JPG, PNG, WebP, AVIF, GIF, TIFF, BMP, sang PDF), âm thanh và video (MP3, M4A, WAV, FLAC, OGG, OPUS, MP4, MKV, WebM, MOV, AVI, GIF), văn bản và phụ đề (TXT, MD, SRT, VTT, CSV, TSV, HTML, DOCX), PDF sang TXT hoặc MD, nén/giải nén ZIP, TAR.GZ, 7Z.

## Tiện ích văn phòng

Morphix gộp các tính năng của **Tiện ích văn phòng v3.1** (bản AutoIt + add-in VBA chỉ chạy trên Windows có Microsoft Office). Morphix sửa thẳng file DOCX/XLSX nên dùng được trên cả ba hệ điều hành mà **không cần cài Office**:

- **Word:** font, cỡ chữ, khổ giấy, lề, giãn dòng, thụt lề; đánh số trang hoặc xoá số trang; xoay một số trang hoặc đổi hướng cả tài liệu; xoá và đếm Section; đầu trang, chân trang, mục lục; Heading theo Nghị định 30; sửa ngắt dòng mềm, khoảng trắng thừa, bảng bị tách đôi; đổi ngoặc kép; tác giả, xoá thông tin cá nhân, khoá chỉ xem.
- **Excel:** số trang ở header/footer, thiết lập trang in (thu phóng vừa trang, lề, căn giữa, lặp dòng tiêu đề), chuẩn hoá ngày dd/mm/yyyy, khoá, dọn Name ẩn và style thừa.
- **Chữ tiếng Việt:** đổi bảng mã TCVN3, VNI, VIQR... sang Unicode và ngược lại, đổi chữ hoa/thường, đọc số thành chữ, tách họ tên.
- **Hệ thống:** cài font chữ Tiểu học, từ điển chính tả tiếng Việt (Office hoặc LibreOffice), add-in Word/Excel, đặt mặc định Normal.dotm, gỡ macro virus khỏi DOCM/XLSM. Bật macro, tắt Protected View và màn hình Start chỉ có trên Windows.

- **Văn bản hành chính:** trộn thư (danh sách Excel/CSV + mẫu Word → giấy mời, quyết định, giấy khen hàng loạt), kiểm tra và tự sửa thể thức theo NĐ30, 10 mẫu văn bản NĐ30 dựng sẵn (Quyết định, Công văn, Tờ trình, Báo cáo, Kế hoạch, Thông báo, Biên bản, Giấy mời, Giấy giới thiệu, Hợp đồng).
- **PDF:** Word/Excel/PowerPoint sang PDF (Microsoft Office trên Windows hoặc LibreOffice), gộp, tách, trích/xoay/xoá trang, đánh số trang, nén PDF; chữ chìm "MẬT", "BẢN NHÁP"... cho Word và PDF.
- **OCR:** ảnh chụp, PDF scan → Word, TXT hoặc PDF tìm kiếm được (cần Tesseract có gói tiếng Việt).
- **Excel nâng cao:** tách/ghép họ tên, đọc số thành chữ cả cột, chuẩn hoá họ tên và số điện thoại, tính tuổi/thâm niên, tô ô trùng (CCCD, mã), xoá dòng trống; gộp dữ liệu nhiều file, gộp sheet, tách mỗi sheet ra một file, hiện sheet ẩn; nén ảnh trong Word/Excel/PowerPoint.
- **Tiện ích file:** so sánh hai văn bản (xuất bản so sánh Track Changes), đếm từ, đổi tên file hàng loạt có hoàn tác.
- **Menu chuột phải trên file Word/Excel:** Sang PDF, Chuẩn hoá thể thức NĐ30, Trang in A4 vừa khổ, Ngày tháng dd/mm/yyyy, Đổi mã TCVN3/VNI → Unicode, Xoá thông tin cá nhân, Gỡ macro. Dòng lệnh: `morphix van-phong --action office:pdf file.docx`.

Mỗi việc chạy trên một file hoặc cả thư mục. Mặc định kết quả ghi ra file mới `tên-vp.docx` cạnh file gốc.

## Cài đặt trên Windows

- **Microsoft Store:** tìm "Morphix" trên Microsoft Store. Bản này đặt mục Morphix ngay trong menu chuột phải chính của Windows 11.
- **Bản exe (`MorphixSetup.exe`):** tải từ [trang tải về của Morphix](https://morphix.neuro.io.vn), kèm file `MorphixSetup.exe.sha256` để đối chiếu (`certutil -hashfile MorphixSetup.exe SHA256`). Cài cho người dùng hiện tại, **không cần quyền quản trị**, và tự cài WebView2 Runtime nếu máy chưa có.
- **Cảnh báo SmartScreen:** bản exe chưa được ký số nên lần chạy đầu Windows hiện "Windows protected your PC". Bấm **More info** rồi **Run anyway**. Đối chiếu SHA256 ở trên nếu bạn muốn chắc file không bị thay.
- **Vị trí menu:** trên Windows 10 mục Morphix nằm ngay trong menu chuột phải. Trên Windows 11, bản exe nằm trong **Show more options**; bản Store nằm ở menu chính.
- Gỡ: Settings → Apps, hoặc `morphix uninstall-integration` rồi xoá thư mục cài.

## Cài đặt trên macOS

- Tải `Morphix-<phiên bản>-macos-arm64.dmg` (Mac chip Apple M1 trở lên) hoặc `Morphix-<phiên bản>-macos-x64.dmg` (Mac chip Intel) từ [trang tải về](https://morphix.neuro.io.vn), kèm file `.sha256` để đối chiếu (`shasum -a 256 -c Morphix-*.dmg.sha256`).
- Mở file `.dmg` rồi kéo **Morphix** vào **Applications**. Cần macOS 11 trở lên.
- **Bản chưa ký số và chưa notarize:** lần mở đầu macOS báo không mở được ứng dụng của nhà phát triển không xác định. Trong Applications, **chuột phải → Open → Open**. Trên macOS 15 trở lên: mở một lần cho macOS chặn, rồi vào **System Settings → Privacy & Security** và bấm **Open Anyway**.
- macOS chưa có menu chuột phải trong Finder: mở Morphix từ Applications hoặc Launchpad rồi chọn file trong cửa sổ chính.
- Đổi định dạng âm thanh và video cần ffmpeg: `brew install ffmpeg` (Morphix tự tìm trong `/opt/homebrew/bin` và `/usr/local/bin`). Ảnh, PDF, văn bản và tiện ích văn phòng dùng được ngay.
- Gỡ: kéo Morphix từ Applications vào Thùng rác. Dữ liệu (lịch sử, cài đặt, log) nằm ở `~/Library/Application Support/Morphix`.
- Tự dựng từ mã nguồn: chạy `scripts/ci/setup-macos-deps.sh` trước (tải PDFium cho đúng chip), rồi `npm ci && npm run build` trong `crates/morphix-gui/ui` và `ui/node_modules/.bin/tauri build --bundles app,dmg --features custom-protocol` trong `crates/morphix-gui`.

## Cài đặt trên Linux

```bash
curl -fsSL https://github.com/chinhanxt/morphix-van-phong/releases/latest/download/install.sh | sh
```

- Cài cho người dùng hiện tại vào `~/.local`; **chỉ hỏi mật khẩu sudo khi máy thiếu thư viện**. Chạy lại đúng lệnh trên để cập nhật.
- Cần Linux x86_64, glibc 2.35 trở lên (Ubuntu 22.04+, Debian 12+, Fedora 36+, Arch, openSUSE Tumbleweed, Mint 21+…) và hai thư viện hệ thống `webkit2gtk-4.1`, `libayatana-appindicator3`. Thiếu thư viện, hoặc máy có Nautilus mà thiếu `nautilus-python`, thì lệnh cài hỏi `Cài luôn bằng sudo? [Y/n]` rồi tự cài bằng `apt`/`dnf`/`zypper`/`pacman`. Từ chối hoặc không có terminal để hỏi thì nó in đúng lệnh `sudo` để bạn tự chạy.
- Menu chuột phải được thêm cho trình quản lý file có trên máy: Nautilus (Files), Dolphin, Nemo, Thunar, Caja. Mỗi việc là một mục trong submenu **Morphix**, bấm là chạy ngay, không mở cửa sổ nào:
  - **Nautilus có `nautilus-python`:** submenu Morphix liệt kê đúng các việc hợp với các file đang chọn (đọc theo nội dung file), giống Windows.
  - **Dolphin, Thunar:** submenu Morphix lọc theo loại file (ảnh, âm thanh, video, văn bản, PDF, file nén).
  - **Nemo, Caja, và Nautilus thiếu `nautilus-python`:** chuột phải → Scripts → *Morphix việc nhanh* → nhóm loại file → việc.
  - Ở hai kiểu sau menu liệt kê mọi việc của nhóm nên có thể có việc không hợp với file cụ thể (ví dụ PNG sang PNG); bấm vào sẽ hiện thông báo lỗi rõ ràng, không làm gì với file. `morphix doctor` cho biết máy bạn đang dùng menu động hay menu tĩnh.
- Lệnh trên cần `curl` (Kubuntu 24.04 live không có sẵn; cài bằng `sudo apt install curl`).
- Gói Python của Nautilus (`nautilus-python` trên Fedora, Arch, openSUSE; `python3-nautilus` trên Debian, Ubuntu) cho menu động trong Files. Thiếu nó thì Files dùng menu Scripts như trên. `morphix doctor` sẽ in đúng lệnh nếu thiếu.
- Trên GNOME chưa bật AppIndicator (icon khay), lệnh cài tự bật; nếu chưa cài thì hỏi rồi cài `gnome-shell-extension-appindicator`, sau đó cần đăng nhập lại. openSUSE không có gói này: cài từ extensions.gnome.org, hoặc dùng `morphix tray`.
- Phím **Alt+C** (mở Morphix với các file đang chọn) chỉ có trên GNOME chạy X11. Trên Wayland và các desktop khác, dùng menu chuột phải.
- **Menu chuột phải trên desktop GNOME** (Ubuntu và các bản GNOME có desktop icon): lệnh cài dựng một bản chép của DING mang menu Morphix một cấp như trong Files, không cần sudo. Cần đăng xuất rồi đăng nhập lại một lần; Morphix tự kiểm mỗi lần đăng nhập và quay lại DING gốc nếu bản chép lỗi. Muốn ẩn icon desktop khi đang dùng bản chép, tắt "Desktop Icons (Morphix)" trong ứng dụng Extensions.
- Từng cài gói `.deb` trước đây: chạy `sudo apt remove morphix` rồi chạy lại lệnh curl.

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
- **Menu theo trình quản lý file:** GNOME Files → Morphix (có `nautilus-python`) hoặc Scripts → Morphix việc nhanh (không có); KDE Dolphin → Morphix; Xfce Thunar → Morphix; Cinnamon (Nemo) và MATE (Caja) → Scripts → Morphix việc nhanh. Nemo và Caja chưa từng kiểm được vì máy thử không có các trình quản lý này.
- **GNOME Wayland:** không có phím Alt+C; dùng chuột phải.
- **GNOME X11:** Alt+C mở Morphix với các file đang chọn (chưa kiểm trên máy thật).
- **Tray (icon khay) trên GNOME:** GNOME Fedora, Debian, Arch và openSUSE không có sẵn AppIndicator. Lệnh cài curl hỏi rồi tự cài và bật (trừ openSUSE, không có gói: cài từ extensions.gnome.org); cài xong đăng nhập lại. Không muốn cài thì dùng `morphix tray`.
- **Kiểm tra lại:** `morphix doctor` liệt kê từng tích hợp và báo đúng lệnh còn thiếu.

Cài một phiên bản cụ thể: `curl -fsSL …/install.sh | MORPHIX_VERSION=v0.1.7 sh`.

## Gỡ cài đặt

```bash
morphix uninstall
```

Gỡ chương trình và các mục menu; dữ liệu của bạn (`~/.local/share/morphix`: lịch sử, cài đặt, log) được giữ lại.
## Dòng lệnh

`morphix --help` liệt kê mọi lệnh, ví dụ `morphix convert --to webp ảnh.png`, `morphix doctor` để kiểm tra cài đặt.

## Giấy phép

Morphix phát hành theo [GPL-3.0-or-later](LICENSE). ffmpeg và PDFium đi kèm có giấy phép riêng, xem `packaging/LICENSES-THIRD-PARTY.md`.
