#!/bin/sh
# Builds the one binary: the server, with the WASM engine, the page and the fonts inside.
# The server's build script builds the engine, so this is the whole build.
set -e
cd "$(dirname "$0")"
cargo build --release -p streamview
echo "built: target/release/streamview"
