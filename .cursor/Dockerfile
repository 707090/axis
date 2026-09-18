# Cloud Agent base image for Axis (dev tooling only — Cursor checks out the repo separately).
# Keep in sync with the deploy Dockerfile's Rust/Node pins where practical (root Dockerfile uses rust:1.90 + Node 20).
#
# Cursor Cloud Agents reset Dockerfile ENV PATH. Put rustc/cargo on /usr/local/bin and in
# ubuntu's .bashrc so Build `install` and agent shells can find them.

FROM rust:1.90-bookworm

ENV DEBIAN_FRONTEND=noninteractive \
    CARGO_HOME=/usr/local/cargo \
    RUSTUP_HOME=/usr/local/rustup \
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
    && cargo install wasm-pack --version 0.13.1 --locked

# Non-root user (computer use / shared terminals). Own cargo/rustup so `install` can refresh caches.
# Symlink the toolchain into /usr/local/bin — that directory stays on Cursor's default PATH.
RUN id -u ubuntu >/dev/null 2>&1 || useradd -m -s /bin/bash ubuntu \
    && usermod -aG sudo ubuntu \
    && echo 'ubuntu ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/ubuntu \
    && chmod 0440 /etc/sudoers.d/ubuntu \
    && chown -R ubuntu:ubuntu /usr/local/cargo /usr/local/rustup \
    && chmod -R a+rX /usr/local/cargo /usr/local/rustup \
    && for tool in /usr/local/cargo/bin/*; do \
         [ -f "$tool" ] && [ -x "$tool" ] && ln -sf "$tool" "/usr/local/bin/$(basename "$tool")"; \
       done \
    && printf '%s\n' \
         '# axis-cloud-agent-rust-path' \
         'export CARGO_HOME=/usr/local/cargo' \
         'export RUSTUP_HOME=/usr/local/rustup' \
         'export PATH="/usr/local/cargo/bin:$HOME/.cargo/bin:$PATH"' \
         >> /home/ubuntu/.bashrc \
    && printf '%s\n' \
         'export CARGO_HOME=/usr/local/cargo' \
         'export RUSTUP_HOME=/usr/local/rustup' \
         'export PATH="/usr/local/cargo/bin:$PATH"' \
         > /etc/profile.d/rust.sh \
    && chown ubuntu:ubuntu /home/ubuntu/.bashrc

USER ubuntu
WORKDIR /home/ubuntu
