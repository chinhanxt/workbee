#!/usr/bin/env bash
# Tải PDFium đã ghim trong packaging/macos-deps.txt cho đúng kiến trúc, kiểm SHA256, đặt
# libpdfium.dylib vào third_party/pdfium/lib (cargo test và bundle.resources của tauri.macos.conf.json đọc ở đó)
# và giấy phép vào third_party/pdfium/licenses.
# Dùng: scripts/ci/setup-macos-deps.sh [arm64|x64]   (mặc định theo máy đang chạy)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
ARCH="${1:-}"
if [ -z "$ARCH" ]; then
  case "$(uname -m)" in
    arm64|aarch64) ARCH=arm64 ;;
    *) ARCH=x64 ;;
  esac
fi
case "$ARCH" in
  arm64) KEY=ARM64 ;;
  x64) KEY=X64 ;;
  *) echo "kiến trúc không hỗ trợ: $ARCH (cần arm64 hoặc x64)" >&2; exit 2 ;;
esac

value() {
  sed -n "s/^$1=//p" "$ROOT/packaging/macos-deps.txt"
}
URL="$(value "PDFIUM_${KEY}_URL")"
SHA="$(value "PDFIUM_${KEY}_SHA256")"
if [ -z "$URL" ] || [ -z "$SHA" ]; then
  echo "packaging/macos-deps.txt thiếu PDFIUM_${KEY}_URL hoặc PDFIUM_${KEY}_SHA256" >&2
  exit 1
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
curl -fsSL -o "$WORK/pdfium.tgz" "$URL"
echo "$SHA  $WORK/pdfium.tgz" | shasum -a 256 -c -
tar -xzf "$WORK/pdfium.tgz" -C "$WORK"
test -f "$WORK/lib/libpdfium.dylib" || { echo "gói PDFium không có lib/libpdfium.dylib" >&2; exit 1; }

mkdir -p "$ROOT/third_party/pdfium/lib" "$ROOT/third_party/pdfium/licenses"
cp "$WORK/lib/libpdfium.dylib" "$ROOT/third_party/pdfium/lib/libpdfium.dylib"
cp "$WORK/LICENSE" "$ROOT/third_party/pdfium/LICENSE"
cp -R "$WORK/licenses/." "$ROOT/third_party/pdfium/licenses/"
echo "PDFium ($ARCH) đã đặt ở third_party/pdfium/lib/libpdfium.dylib"
