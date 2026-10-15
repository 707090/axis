# Cloud Agent base image for Axis (dev tooling only — Cursor checks out the repo separately).
# Keep in sync with the deploy Dockerfile's Rust/Node pins where practical (root Dockerfile uses rust:1.90 + Node 20).
#
# Multi-stage cargo-chef: cook host + wasm32 dependency graphs into CARGO_TARGET_DIR.
# Host cook uses the default (dev) profile to match install.sh `cargo build`; wasm cook uses
# --release to match wasm-pack (`npm run build:wasm`).
# Cooker copies only recipe.json so dependency layers stay cached unless Cargo manifests/lock change.
# OpenAPI codegen build.rs is stubbed by chef (or absent without an explicit build= key); do not COPY openapi/.
#
# Cursor Cloud Agents reset Dockerfile ENV PATH. Put rustc/cargo on /usr/local/bin and in
# ubuntu's .bashrc so Build `install` and agent shells can find them.
# environment.json must set build.context to ".." (repo root) for planner COPY . .

FROM rust:1.90-bookworm AS chef

ENV DEBIAN_FRONTEND=noninteractive \
    CARGO_HOME=/usr/local/cargo \
    RUSTUP_HOME=/usr/local/rustup \
    CARGO_TARGET_DIR=/usr/local/cargo-target \
    PATH=/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        curl \
        ca-certificates \
        build-essential \
        pkg-config \
        git \
        sudo \
        python3 \
    && curl -fsSL https://deb.nodesource.com/setup_20.x | bash - \
    && apt-get install -y --no-install-recommends nodejs \
    && rm -rf /var/lib/apt/lists/*

# Edition 2024 workspace + client WASM tooling (wasm-pack 0.13.x; 0.15 needs Rust >= 1.91).
RUN rustup component add rustfmt clippy \
    && rustup target add wasm32-unknown-unknown \
    && cargo install wasm-pack --version 0.13.1 --locked \
    && cargo install cargo-chef --version 0.1.78 --locked

# Non-root user (computer use / shared terminals). Own cargo/rustup/target so `install` can refresh caches.
# Symlink the toolchain into /usr/local/bin — that directory stays on Cursor's default PATH.
RUN id -u ubuntu >/dev/null 2>&1 || useradd -m -s /bin/bash ubuntu \
    && usermod -aG sudo ubuntu \
    && echo 'ubuntu ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/ubuntu \
    && chmod 0440 /etc/sudoers.d/ubuntu \
    && mkdir -p /usr/local/cargo-target \
    && chown -R ubuntu:ubuntu /usr/local/cargo /usr/local/rustup /usr/local/cargo-target \
    && chmod -R a+rX /usr/local/cargo /usr/local/rustup \
    && for tool in /usr/local/cargo/bin/*; do \
         [ -f "$tool" ] && [ -x "$tool" ] && ln -sf "$tool" "/usr/local/bin/$(basename "$tool")"; \
       done \
    && printf '%s\n' \
         '# axis-cloud-agent-rust-path' \
         'export CARGO_HOME=/usr/local/cargo' \
         'export RUSTUP_HOME=/usr/local/rustup' \
         'export CARGO_TARGET_DIR=/usr/local/cargo-target' \
         'export PATH="/usr/local/cargo/bin:$HOME/.cargo/bin:$PATH"' \
         >> /home/ubuntu/.bashrc \
    && printf '%s\n' \
         'export CARGO_HOME=/usr/local/cargo' \
         'export RUSTUP_HOME=/usr/local/rustup' \
         'export CARGO_TARGET_DIR=/usr/local/cargo-target' \
         'export PATH="/usr/local/cargo/bin:$PATH"' \
         > /etc/profile.d/rust.sh \
    && chown ubuntu:ubuntu /home/ubuntu/.bashrc

WORKDIR /app

FROM chef AS planner
USER root
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS cooker
USER root
WORKDIR /app
# Recipe only — any full-tree COPY here would invalidate cook on unrelated source edits.
COPY --from=planner /app/recipe.json recipe.json
# /app is root-owned from WORKDIR; cook must write Cargo.lock + skeleton sources there.
RUN chown -R ubuntu:ubuntu /app
USER ubuntu
RUN cargo chef cook --recipe-path recipe.json \
    && cargo chef cook --recipe-path recipe.json \
        --release \
        --target wasm32-unknown-unknown \
        --package axis-engine \
        --features wasm

FROM chef
USER root
COPY --from=cooker /usr/local/cargo-target /usr/local/cargo-target
RUN chown -R ubuntu:ubuntu /usr/local/cargo-target
USER ubuntu
WORKDIR /home/ubuntu
