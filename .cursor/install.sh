#!/usr/bin/env bash
# Cloud Agent Build install: npm ci + warm native and wasm cargo caches.
#
# Cursor resets Dockerfile ENV PATH for Build `install` and agent shells to
# something like /home/ubuntu/.local/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
# — which omits /usr/local/cargo/bin (rust:* image). Without this, `cargo` is
# installed but `install` dies with `cargo: command not found`.
set -euo pipefail

export PATH="/usr/local/cargo/bin:${HOME}/.cargo/bin:${PATH}"
if [[ -x /usr/local/cargo/bin/cargo ]]; then
  export CARGO_HOME="${CARGO_HOME:-/usr/local/cargo}"
  export RUSTUP_HOME="${RUSTUP_HOME:-/usr/local/rustup}"
fi
# Prefer image-cooked deps from the multi-stage Dockerfile (cargo-chef).
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/usr/local/cargo-target}"
mkdir -p "${CARGO_TARGET_DIR}"

if ! command -v cargo >/dev/null 2>&1; then
  if ! command -v cc >/dev/null 2>&1; then
    sudo apt-get update
    sudo DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      build-essential pkg-config curl ca-certificates
  fi
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain 1.90.0 --profile minimal
  # shellcheck disable=SC1091
  . "${HOME}/.cargo/env"
  rustup component add rustfmt clippy
  rustup target add wasm32-unknown-unknown
fi

cargo_bin="$(dirname "$(command -v cargo)")"
link=(ln -sf)
if [[ ! -w /usr/local/bin ]]; then
  link=(sudo ln -sf)
fi
if [[ -d "${cargo_bin}" ]]; then
  for tool in "${cargo_bin}"/*; do
    [[ -f "${tool}" && -x "${tool}" ]] || continue
    "${link[@]}" "${tool}" "/usr/local/bin/$(basename "${tool}")"
  done
fi

bashrc="${HOME}/.bashrc"
marker="# axis-cloud-agent-rust-path"
if [[ ! -f "${bashrc}" ]] || ! grep -qF "${marker}" "${bashrc}"; then
  {
    echo ""
    echo "${marker}"
    echo "export PATH=\"${cargo_bin}:\$HOME/.cargo/bin:\$PATH\""
    if [[ -n "${CARGO_HOME:-}" ]]; then
      echo "export CARGO_HOME=\"${CARGO_HOME}\""
    fi
    if [[ -n "${RUSTUP_HOME:-}" ]]; then
      echo "export RUSTUP_HOME=\"${RUSTUP_HOME}\""
    fi
    echo "export CARGO_TARGET_DIR=\"${CARGO_TARGET_DIR:-/usr/local/cargo-target}\""
  } >> "${bashrc}"
fi

if ! command -v wasm-pack >/dev/null 2>&1; then
  cargo install wasm-pack --version 0.13.1 --locked
  if [[ -x "${cargo_bin}/wasm-pack" ]]; then
    "${link[@]}" "${cargo_bin}/wasm-pack" /usr/local/bin/wasm-pack
  fi
fi

(cd openapi && npm ci)
(cd client && npm ci)
cargo fetch
cargo build -p axis-engine
cargo build -p axis-server
cargo test -p axis-engine --no-run
# wasm32 graph is separate from the host target/ warm above; needed before npm run dev (predev).
(cd client && npm run build:wasm)
