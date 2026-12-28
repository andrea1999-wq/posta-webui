# Builds everything by itself: the server only needs Docker. The first time takes a few GB of RAM and some minutes.
# The interface comes from another repo and lives in the webui folder.
FROM node:24-alpine AS web
WORKDIR /s
COPY webui/package.json webui/package-lock.json ./
RUN npm ci --ignore-scripts --no-audit --no-fund
COPY webui/ ./
RUN npm run build:web

FROM rust:1-alpine AS server
RUN apk add --no-cache gcc make musl-dev
WORKDIR /s
# First only the libraries, with a program that names them and does nothing: this slow layer is reused until Cargo.toml or Cargo.lock change.
COPY server/Cargo.toml server/Cargo.lock server/
RUN mkdir server/src && (sed -n '/^\[dependencies\]/,/^\[profile/s/^\([a-z0-9_-]*\) *= .*/\1/p' server/Cargo.toml | tr - _ | sed 's/.*/use & as _;/'; echo 'fn main() {}') > server/src/main.rs && \
     cargo build --release --locked --manifest-path server/Cargo.toml
# Then our code; the new date makes sure that program is replaced.
COPY server/src server/src
RUN touch server/src/main.rs && cargo build --release --locked --manifest-path server/Cargo.toml

# Only the program is inside: no shell, no system, nothing to update or exploit.
FROM scratch
COPY --from=server --chmod=0555 /s/server/target/release/posta /posta
COPY --from=web /s/dist/web /web
COPY --chmod=0444 LICENSE /LICENSE
LABEL org.opencontainers.image.source="https://github.com/vinciraia99/posta-webui" org.opencontainers.image.description="Posta: webmail for your own mailboxes" org.opencontainers.image.licenses="AGPL-3.0-only"
USER 10001:10001
ENV POSTA_ASCOLTO=0.0.0.0:8080 POSTA_DATI=/dati POSTA_WEB=/web POSTA_CHIAVE_FILE=/run/secrets/posta_chiave
EXPOSE 8080
ENTRYPOINT ["/posta"]
