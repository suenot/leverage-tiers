#!/bin/sh
# Builds js/leverage_tiers.wasm. Local folder names are cut out of the file.
set -eu
cd "$(dirname "$0")/.."
unset RUSTFLAGS
# The encoded form keeps folder names with spaces in one piece.
CARGO_ENCODED_RUSTFLAGS="$(printf -- '--remap-path-prefix=%s=/cargo\037--remap-path-prefix=%s=/leverage-tiers' "${CARGO_HOME:-$HOME/.cargo}" "$PWD")"
export CARGO_ENCODED_RUSTFLAGS
cargo build --release --locked --target wasm32-unknown-unknown --target-dir target -p leverage-tiers-wasm
cp target/wasm32-unknown-unknown/release/leverage_tiers_wasm.wasm js/leverage_tiers.wasm
