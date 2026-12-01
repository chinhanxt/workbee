#!/usr/bin/env bash
# Dựng CLI `workbee` cho đúng target rồi đặt vào crates/workbee-gui/binaries/workbee-<target> để Tauri chép vào
# Workbee.app/Contents/MacOS/workbee (externalBin trong tauri.macos.conf.json). GUI gọi CLI này để kiểm và cài tích hợp.
# Dùng: scripts/ci/stage-macos-cli.sh <target> [release|debug]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
TARGET="${1:?cần target, ví dụ aarch64-apple-darwin}"
PROFILE="${2:-release}"

cd "$ROOT"
if [ "$PROFILE" = release ]; then
  cargo build --locked --release -p workbee-cli --target "$TARGET"
else
  cargo build --locked -p workbee-cli --target "$TARGET"
fi
mkdir -p crates/workbee-gui/binaries
cp "target/$TARGET/$PROFILE/workbee" "crates/workbee-gui/binaries/workbee-$TARGET"
echo "đã đặt crates/workbee-gui/binaries/workbee-$TARGET"
