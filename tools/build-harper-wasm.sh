#!/usr/bin/env bash
# Build gazer-harper-wasm for a classic-script worker and for Node tests.
# wasm-bindgen-cli must match the exact wasm-bindgen pin in gazer-harper-wasm/Cargo.toml.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
manifest="$root/gazer-harper-wasm/Cargo.toml"
ver="$(sed -n 's/^wasm-bindgen *= *"=\{0,1\}\([0-9][0-9.]*\)".*/\1/p' "$manifest" | head -n 1)"
if [[ -z "$ver" ]]; then
  echo "wasm-bindgen pin not found in $manifest" >&2
  exit 1
fi

have=""
if command -v wasm-bindgen >/dev/null 2>&1; then
  have="$(wasm-bindgen --version | awk '{print $2}')"
fi
if [[ "$have" != "$ver" ]]; then
  cargo install wasm-bindgen-cli --version "$ver" --locked --force
fi

cargo build --manifest-path "$manifest" --target wasm32-unknown-unknown --release
wasm_file="$root/gazer-harper-wasm/target/wasm32-unknown-unknown/release/gazer_harper_wasm.wasm"

web_out="$root/gazer-web/js/harper"
node_out="$root/gazer-harper-wasm/target/nodejs"
mkdir -p "$web_out" "$node_out"

wasm-bindgen "$wasm_file" --target no-modules --no-typescript --out-dir "$web_out" --out-name gazer_harper_wasm
# `let wasm_bindgen` is script-scoped. A worker that loads this file needs a real global.
printf '\ntry { globalThis.wasm_bindgen = wasm_bindgen; } catch (e) {}\n' >> "$web_out/gazer_harper_wasm.js"
wasm-bindgen "$wasm_file" --target nodejs --no-typescript --out-dir "$node_out" --out-name gazer_harper_wasm

shipped="$web_out/gazer_harper_wasm_bg.wasm"
echo "wasm $(wc -c < "$shipped" | tr -d ' ') bytes $shipped"
echo "web  $web_out"
echo "node $node_out"
