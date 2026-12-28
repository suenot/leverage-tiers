#!/bin/sh
# Builds js/leverage_tiers.wasm. Local folder names are cut out of the file.
set -eu
cd "$(dirname "$0")/.."
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$PWD=/leverage-tiers"
cargo build --release --locked --target wasm32-unknown-unknown -p leverage-tiers-wasm
cp target/wasm32-unknown-unknown/release/leverage_tiers_wasm.wasm js/leverage_tiers.wasm
