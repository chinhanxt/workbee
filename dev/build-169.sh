#!/usr/bin/env bash
# Dựng + test Workbee trên máy 169 (gọi qua ssh). Log: /tmp/wb-build.log
export PATH=$HOME/.local/bin:$HOME/.cargo/bin:$PATH
export CARGO_PROFILE_DEV_DEBUG=0 WORKBEE_PDFIUM_DIR=$HOME/workbee/third_party/pdfium/lib
cd ~/workbee/crates/workbee-gui/ui && npm ci --no-audit --no-fund && npm run build && npx vitest run || exit 1
cd ~/workbee && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && touch crates/workbee-gui/build.rs && cargo build -p workbee-gui -p workbee-cli --features workbee-gui/custom-protocol
