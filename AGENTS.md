# Agent notes

Project architecture, commands, and conventions: [CLAUDE.md](CLAUDE.md).

## Cursor Cloud specific instructions

Cloud Agents use `.cursor/environment.json` + `.cursor/Dockerfile` (not the root deploy `Dockerfile`).

- **Rust 1.90** (edition 2024), `rustfmt`, `clippy`, `wasm32-unknown-unknown`, and **wasm-pack 0.13.1** are in the image. Do **not** install or upgrade a Rust toolchain unless the task explicitly requires a different version.
- Builds run `install`: `npm ci` in `openapi/`, `lobby/`, and `client/`, then warm `cargo` for `axis-engine` / `axis-server` (and compile engine tests with `--no-run`). Prefer those caches; use `npm ci` rather than fresh installs when refreshing deps.
- `cargo build -p axis-engine` needs Redocly from `openapi/node_modules` (OpenAPI codegen in `build.rs`).
- Server default port **3000**; game Vite **5173**; lobby Vite **5174**. Start them only when verifying HTTP or UI behavior.
