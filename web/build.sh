#!/usr/bin/env bash
# Build the browser version of LoomTrak into web/dist/.
# Needs: rustup target add wasm32-unknown-unknown
#        cargo install wasm-bindgen-cli --version 0.2.130 --locked
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown
rm -rf dist
wasm-bindgen --target web --no-typescript --out-dir dist \
  target/wasm32-unknown-unknown/release/loomtrak_web.wasm
cp www/index.html www/main.js dist/
if command -v wasm-opt >/dev/null; then
  wasm-opt -O3 dist/loomtrak_web_bg.wasm -o dist/loomtrak_web_bg.wasm
fi
echo "Built web/dist. Serve it with: python3 -m http.server -d web/dist 8080"
