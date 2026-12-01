#!/usr/bin/env bash
# Kiểm Workbee-*.dmg như người dùng thật trên macOS: mở dmg, chép Workbee.app, chạy CLI đi kèm, đổi ảnh, đọc PDF
# (PDFium đi kèm), việc văn phòng trên file Word, mở GUI, chụp màn hình, thoát êm. Ảnh chụp và log vào thư mục đầu ra.
# Dùng: scripts/ci/smoke-macos.sh <Workbee-*.dmg> <thư mục đầu ra>
set -uo pipefail

DMG="${1:?cần đường dẫn .dmg}"
OUT="${2:?cần thư mục đầu ra}"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
FAILS=0
pass() { echo "OK: $*"; }
fail() { echo "LỖI: $*"; FAILS=$((FAILS + 1)); }
check() { if "$@" >/dev/null 2>&1; then pass "${LABEL}"; else fail "${LABEL}"; fi; }

echo "### 1. Mở dmg và chép Workbee.app"
MNT="$(mktemp -d)"
hdiutil attach -nobrowse -readonly -mountpoint "$MNT" "$DMG" >/dev/null || { echo "LỖI: không mở được $DMG"; exit 1; }
ls -la "$MNT"
APPS="${RUNNER_TEMP:-/tmp}/Applications"
rm -rf "$APPS" && mkdir -p "$APPS"
cp -R "$MNT/Workbee.app" "$APPS/"
hdiutil detach "$MNT" >/dev/null || true
APP="$APPS/Workbee.app"
MAIN="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$APP/Contents/Info.plist")"
GUI="$APP/Contents/MacOS/$MAIN"
CLI="$APP/Contents/MacOS/workbee"
LABEL="có binary GUI ($MAIN)" check test -x "$GUI"
LABEL="có CLI workbee đi kèm trong gói" check test -x "$CLI"
LABEL="có libpdfium.dylib đi kèm" check test -f "$APP/Contents/Resources/pdfium/libpdfium.dylib"
LABEL="chữ ký ad-hoc hợp lệ" check codesign --verify --deep "$APP"
lipo -archs "$GUI" | tee "$OUT/archs.txt"

echo "### 2. CLI đi kèm"
VERSION="$("$CLI" --version 2>&1)"
echo "$VERSION"
LABEL="workbee --version: $VERSION" check grep -Eq '^workbee [0-9]+\.[0-9]+\.[0-9]+' <<<"$VERSION"
"$CLI" doctor >"$OUT/doctor.txt" 2>&1
cat "$OUT/doctor.txt"
"$CLI" doctor --json >"$OUT/doctor.json" 2>/dev/null
LABEL="doctor --json đọc được" check python3 -c 'import json,sys; json.load(open(sys.argv[1]))["integration"]["components"]' "$OUT/doctor.json"

echo "### 3. Đổi ảnh, đọc PDF"
WORK="$(mktemp -d)"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cp "$ROOT/crates/workbee-gui/icons/128x128.png" "$WORK/anh.png"
cd "$WORK" || exit 1
for to in webp jpg pdf; do
  LABEL="convert --to $to anh.png" check "$CLI" convert --to "$to" anh.png
done
LABEL="nén ảnh JPG" check "$CLI" compress anh.jpg
"$CLI" convert --to txt anh.pdf >"$OUT/pdf-txt.txt" 2>&1
cat "$OUT/pdf-txt.txt"
# WHY không đòi mã thoát 0: PDF từ ảnh không có lớp chữ; điều cần kiểm là PDFium đi kèm nạp được.
LABEL="PDFium đi kèm nạp được (PDF → TXT không báo thiếu bộ đọc PDF)" check bash -c "! grep -q 'không tải được bộ đọc PDF' '$OUT/pdf-txt.txt'"
ls -la "$WORK" | tee "$OUT/files.txt"

echo "### 4. Việc văn phòng trên file Word"
python3 - "$WORK/van-ban.docx" <<'PY'
import sys, zipfile
body = "".join(
    f'<w:p><w:r><w:t xml:space="preserve">{t}</w:t></w:r></w:p>'
    for t in ["Céng hoµ x· héi chñ nghÜa ViÖt Nam", "§éc lËp - Tù do - H¹nh phóc", "Kính gửi: Phòng Hành chính"]
)
with zipfile.ZipFile(sys.argv[1], "w") as z:
    z.writestr("[Content_Types].xml", '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
    z.writestr("_rels/.rels", '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
    z.writestr("word/document.xml", f'<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}<w:sectPr/></w:body></w:document>')
PY
LABEL="van-phong tcvn3-unicode" check "$CLI" van-phong --action tcvn3-unicode van-ban.docx
LABEL="kết quả có chữ Unicode đúng (Cộng hoà)" check python3 -c 'import zipfile,sys; assert "Cộng hoà" in zipfile.ZipFile(sys.argv[1]).read("word/document.xml").decode()' "$WORK/van-ban-vp.docx"
LABEL="van-phong nd30" check "$CLI" van-phong --action nd30 van-ban.docx
cd "$ROOT" || exit 1

echo "### 5. Mở GUI như bấm vào biểu tượng"
open "$APP" --args --show-khay
for _ in $(seq 1 40); do pgrep -f "$GUI" >/dev/null && break; sleep 0.5; done
sleep 12
screencapture -x "$OUT/khay.png" || true
LABEL="GUI đang chạy sau 12 giây (không thoát/crash)" check pgrep -f "$GUI"
"$CLI" menu "$WORK/van-ban.docx" >"$OUT/menu.txt" 2>&1 || true
sleep 6
screencapture -x "$OUT/menu.png" || true
LABEL="GUI vẫn chạy sau khi nhận file từ menu" check pgrep -f "$GUI"

echo "### 6. Thoát êm"
"$CLI" quit >"$OUT/quit.txt" 2>&1 || true
for _ in $(seq 1 30); do pgrep -f "$GUI" >/dev/null || break; sleep 0.5; done
LABEL="workbee quit đóng GUI" check bash -c "! pgrep -f '$GUI'"
pkill -f "$GUI" 2>/dev/null || true
if ls ~/Library/Logs/DiagnosticReports/ 2>/dev/null | grep -i workbee; then
  cp ~/Library/Logs/DiagnosticReports/*orkbee* "$OUT/" 2>/dev/null || true
  fail "có báo cáo crash của Workbee"
else
  pass "không có báo cáo crash"
fi
cp -R ~/Library/Logs/vn.workbee.app "$OUT/logs" 2>/dev/null || true

echo
if [ "$FAILS" -gt 0 ]; then
  echo "### $FAILS mục LỖI"
  exit 1
fi
echo "### Tất cả mục đều OK"
