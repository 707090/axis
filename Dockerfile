# Multi-stage build: axis-server + lobby SPA + game SPA (same-origin).
# Requires openapi npm deps before cargo/wasm (engine build.rs uses Redocly).

FROM rust:1.90-bookworm AS builder

RUN apt-get update \
    && apt-get install -y --no-install-recommends curl ca-certificates \
    && curl -fsSL https://deb.nodesource.com/setup_20.x | bash - \
    && apt-get install -y --no-install-recommends nodejs \
    && rm -rf /var/lib/apt/lists/*

RUN rustup target add wasm32-unknown-unknown \
    && cargo install wasm-pack --version 0.13.1 --locked

WORKDIR /app
COPY . .

WORKDIR /app/openapi
RUN if [ -f package-lock.json ]; then npm ci; else npm install; fi

WORKDIR /app
RUN cargo build --release -p axis-server

WORKDIR /app/lobby
RUN if [ -f package-lock.json ]; then npm ci; else npm install; fi \
    && npm run build

WORKDIR /app/client
RUN if [ -f package-lock.json ]; then npm ci; else npm install; fi \
    && npm run build

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --uid 1000 axis

WORKDIR /app
COPY --from=builder /app/target/release/axis-server /app/bin/axis-server
COPY --from=builder /app/engine/config/aa_1942.json /app/config/aa_1942.json
COPY --from=builder /app/engine/config/aa_1942_larry_harris.json /app/config/aa_1942_larry_harris.json
COPY --from=builder /app/lobby/dist /app/lobby-static
COPY --from=builder /app/client/dist /app/play-static

ENV AXIS_RULESET=/app/config/aa_1942.json \
    AXIS_LOBBY_STATIC_DIR=/app/lobby-static \
    AXIS_STATIC_DIR=/app/play-static \
    PORT=8080 \
    RUST_LOG=axis_server=info,tower_http=info

USER axis
EXPOSE 8080
CMD ["/app/bin/axis-server"]
