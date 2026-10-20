# Agent notes

Project architecture, commands, and conventions: [CLAUDE.md](CLAUDE.md).

## Cursor Cloud specific instructions

Cloud Agents use `.cursor/environment.json` + `.cursor/Dockerfile` (not the root deploy `Dockerfile`). Builds run `.cursor/install.sh`.

- **Rust 1.90** (edition 2024), `rustfmt`, `clippy`, `wasm32-unknown-unknown`, and **wasm-pack 0.13.1** are in the image. Do **not** install or upgrade a Rust toolchain unless the task explicitly requires a different version.
- Cursor resets Dockerfile `ENV PATH`. `cargo` lives in `/usr/local/cargo/bin`; the image and `install.sh` also expose it via `/usr/local/bin` and `~/.bashrc`. If `cargo` is still missing, `/usr/local/cargo/bin` and `~/.cargo/bin` are the lookup paths — `install.sh` bootstraps 1.90 via rustup only when no toolchain is present.
- The Cloud Dockerfile is multi-stage (`cargo-chef` 0.1.78): it cooks host (dev) and `wasm32` / `axis-engine --features wasm` (**release**, matching wasm-pack) dependency graphs into `CARGO_TARGET_DIR=/usr/local/cargo-target`. `environment.json` sets `build.context` to `..` (repo root) for the planner stage. Cook layers key off `recipe.json` only (not OpenAPI or app source).
- Builds run `install`: `npm ci` in `openapi/` and `client/`, then warm host `cargo` for `axis-engine` / `axis-server` (and compile engine tests with `--no-run`), plus `npm run build:wasm` so workspace crates and wasm artifacts match the checked-out commit. Prefer those caches (and the image-cooked deps under `CARGO_TARGET_DIR`); use `npm ci` rather than fresh installs when refreshing deps.
- `cargo build -p axis-engine` needs Redocly from `openapi/node_modules` (OpenAPI codegen in `build.rs`).
- Server default port **3000**; Vite **5173**.
- **Dev servers (Cloud):** There is no user-owned `./scripts/dev-server` supervisor in Cloud VMs. When the user needs to browser-test, or when verifying HTTP/UI behavior, start the stack yourself: `AXIS_GAME_STORE_DIR=./.game-store AXIS_DEV_AUTH=1 cargo run -p axis-server` (port 3000) and `npm run dev` in `client/` (port 5173). Always set `AXIS_GAME_STORE_DIR` (repo-root `./.game-store` is gitignored) so games persist as event-log JSON under `$AXIS_GAME_STORE_DIR/games/{uuid}.json` and remain inspectable after restart; without it the server is in-memory only. Prefer `AXIS_DEV_AUTH=1` so lobby name login works in the VM. Reuse ports that are already listening. Do **not** apply the local-agent rule of asking the user to run `./scripts/dev-server` — that applies only to local Desktop agents (see `.cursor/rules/no-browser-testing.mdc`).
- **Fs-only playtest store:** Cloud VMs often inject Tigris `BUCKET_NAME` / `AWS_*`. `axis-server` may prefer Tigris over `AXIS_GAME_STORE_DIR` when those are set. For a dedicated local playtest dir (same path as `axis-cli --store fs`), **unset** `BUCKET_NAME` / `AWS_*` in the server process. See [`.cursor/skills/axis-cli/SKILL.md`](.cursor/skills/axis-cli/SKILL.md).
- **Store delete vs hot cache:** `axis-cli game delete` (or deleting blobs under `AXIS_GAME_STORE_DIR`) removes the durable record only. A running `axis-server` keeps games in an in-process hot cache and will keep serving deleted ids until that entry is dropped. For Cloud playtesting, **bounce `axis-server`** after out-of-band deletes (or after a panic left corrupted in-memory state) so GET/debug stop returning ghosts. Engine compile caches stay warm — restarting the binary is cheap; do not invent cache-invalidate APIs for this.
- Still do **not** drive or screenshot the browser unless the user explicitly asks for browser testing; bring the stack up and give them a clickable URL (or follow an explicit browser-test request).
- **Public-facing link:** Cursor port forwarding is desktop `localhost` only. For a URL the user can open in any browser, follow [`.cursor/skills/cloud-public-link/SKILL.md`](.cursor/skills/cloud-public-link/SKILL.md) (Vite + `axis-server`, then a Cloudflare quick tunnel to `:5173`).

### Plan execution stop gates

Cursor’s **Build** / **Build in Cloud** button injects a canned prompt that often includes “Don't stop until you have completed all the to-dos.” That phrase does **not** override a plan’s own execution workflow.

When a plan (or the user) says to implement **one todo at a time**, **commit after each todo**, and **stop for feedback** before the next:

1. Do exactly that — one todo, one commit, then stop and wait.
2. Do **not** start the next todo until the user explicitly says to continue (e.g. “continue”, “next”, “LGTM”).
3. Prefer the plan’s Execution workflow over any Build-template wording that tells you to finish everything in one run.
