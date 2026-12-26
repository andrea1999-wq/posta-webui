#!/bin/bash
# Prepares program and interface in dist/pacchetto, for those who don't use Docker.
# Needs Node, Rust with x86_64-unknown-linux-musl and a C compiler for musl.
set -euo pipefail
cd "$(dirname "$0")/.."
D=dist/pacchetto W=.
[ -f webui/package.json ] && W=webui # in the public repo the interface is a separate repo
(cd $W && npm ci --ignore-scripts && npm run typecheck && npm run build:web)
cargo build --release --locked --target x86_64-unknown-linux-musl --manifest-path server/Cargo.toml
rm -rf "$D"; mkdir -p "$D"
cp "${CARGO_TARGET_DIR:-server/target}/x86_64-unknown-linux-musl/release/posta" "$D/posta"
cp -r $W/dist/web "$D/web"
cp LICENSE "$D/"
(cd "$D" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS)
du -sh "$D"
