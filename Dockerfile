# Compila tutto da sola: sul server basta Docker. La prima volta servono qualche GB di RAM e alcuni minuti.
# L'interfaccia sta in un altro repo, collegato nella cartella webui (git clone --recurse-submodules).
FROM node:24-alpine AS web
WORKDIR /s
COPY webui/package.json webui/package-lock.json ./
RUN npm ci --ignore-scripts --no-audit --no-fund
COPY webui/ ./
# Copia privata: password da 8 caratteri, come nel motore (accesso.rs). Se la riga cambia, la build si ferma.
RUN sed -i 's/^export const MIN_PASSWORD = 12;$/export const MIN_PASSWORD = 8;/' web/src/components/Login.tsx && grep -qx 'export const MIN_PASSWORD = 8;' web/src/components/Login.tsx
RUN npm run build:web

FROM rust:1-alpine AS motore
RUN apk add --no-cache gcc make musl-dev
WORKDIR /s
COPY motore motore
RUN cargo build --release --locked --manifest-path motore/Cargo.toml

# Dentro c'è solo il programma: niente shell, niente sistema, nulla da aggiornare o da sfruttare.
FROM scratch
COPY --from=motore --chmod=0555 /s/motore/target/release/posta /posta
COPY --from=web /s/dist/web /web
COPY --chmod=0444 LICENSE /LICENSE
USER 10001:10001
ENV POSTA_ASCOLTO=0.0.0.0:8080 POSTA_DATI=/dati POSTA_WEB=/web POSTA_CHIAVE_FILE=/run/secrets/posta_chiave
EXPOSE 8080
ENTRYPOINT ["/posta"]
