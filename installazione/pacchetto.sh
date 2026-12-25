#!/bin/bash
# Prepara in dist/pacchetto programma e interfaccia, per chi non usa Docker.
# Servono Node, Rust con x86_64-unknown-linux-musl e un compilatore C per musl.
set -euo pipefail
cd "$(dirname "$0")/.."
D=dist/pacchetto W=.
[ -f webui/package.json ] && W=webui # nel repo pubblico l'interfaccia è un repo a parte
(cd $W && npm ci --ignore-scripts && npm run typecheck && npm run build:web)
cargo build --release --locked --target x86_64-unknown-linux-musl --manifest-path motore/Cargo.toml
rm -rf "$D"; mkdir -p "$D"
cp "${CARGO_TARGET_DIR:-motore/target}/x86_64-unknown-linux-musl/release/posta" "$D/posta"
cp -r $W/dist/web "$D/web"
cp LICENSE "$D/"
(cd "$D" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS)
du -sh "$D"
