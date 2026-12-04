#!/bin/sh
# Makes browser-demo/site/: the live demo of the website, as static files. Vercel runs this
# script for each push (see vercel.json). It needs Rust and a C compiler. With
# --install-rust it installs them first, for a build computer that does not have them.
#
#   browser-demo/build.sh
#   cd browser-demo/site && python3 -m http.server 4800     then open http://localhost:4800
#
# The site is the real page from server/ui/index.html, with web/demo.js in front of it.
set -e
cd "$(dirname "$0")/.."

if [ "$1" = "--install-rust" ]; then
    # The build scripts of some crates are compiled for the build computer, and need `cc`.
    # The build image of Vercel is Amazon Linux, with dnf.
    if ! command -v cc > /dev/null && command -v dnf > /dev/null; then
        dnf install -y -q gcc
    fi
    if ! command -v cargo > /dev/null; then
        curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --target wasm32-unknown-unknown
        . "$HOME/.cargo/env"
    fi
fi
rustup target add wasm32-unknown-unknown > /dev/null 2>&1 || true

cargo build --release --target wasm32-unknown-unknown -p streamview_engine -p streamview_browser_demo

site=browser-demo/site
rm -rf "$site"
mkdir -p "$site/fonts"
cp target/wasm32-unknown-unknown/release/streamview_engine.wasm "$site/engine.wasm"
cp target/wasm32-unknown-unknown/release/streamview_browser_demo.wasm "$site/demo.wasm"
cp browser-demo/web/demo.js "$site/demo.js"
cp server/ui/fonts/Geist.woff2 server/ui/fonts/GeistMono.woff2 server/ui/fonts/OFL-LICENSE.txt "$site/fonts/"

# The page, with demo.js before its first script, so that demo.js answers the page's first
# request, and with the banner of the demo at the start of <body>.
awk -v banner=browser-demo/web/banner.html '
    !script && /<script>/ { print "<script src=\"/demo.js\"></script>"; script = 1 }
    { print }
    !body && /^<body>/ { while ((getline line < banner) > 0) print line; body = 1 }
' server/ui/index.html > "$site/index.html"
grep -q 'src="/demo.js"' "$site/index.html" || { echo "build.sh: no <script> in server/ui/index.html" >&2; exit 1; }
grep -q 'id="demo-banner"' "$site/index.html" || { echo "build.sh: no <body> in server/ui/index.html" >&2; exit 1; }
echo "built: $site"
