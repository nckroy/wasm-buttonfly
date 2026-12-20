#!/bin/sh
# Build the wasm core and copy it next to the page.
set -eu
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/buttonfly.wasm web/buttonfly.wasm
ls -l web/buttonfly.wasm
