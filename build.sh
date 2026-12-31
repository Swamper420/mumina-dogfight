#!/bin/sh
# Builds dogfight.mgame. Needs the `mumina-arcade` tool, see README.md.
# Anything given goes to cargo, such as `--features dogfight-client/demo`.
set -eu
cd "$(dirname "$0")"
cargo build --release --locked --target wasm32-wasip1 -p dogfight-server -p dogfight-client "$@"
out="${CARGO_TARGET_DIR:-target}/wasm32-wasip1/release"
"${MUMINA_ARCADE:-mumina-arcade}" pack game.toml --server "$out/dogfight_server.wasm" --client "$out/dogfight_client.wasm" -o "${OUTPUT:-dogfight.mgame}"
