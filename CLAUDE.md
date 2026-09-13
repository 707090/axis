# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

Axis & Allies (1942 Second Edition) implemented as a Rust rules engine + HTTP server, with a React web client. The default loaded ruleset is `engine/config/aa_1942.json` (1942 Second Edition).

Workspace layout (Cargo workspace at repo root, members `engine` and `server`):

- `openapi/` — OpenAPI 3.1 source of truth: Game API (`openapi.yaml`) and Lobby API (`lobby.yaml`); the game schema drives Rust and game-client TypeScript codegen.
- `engine/` (`axis-engine`) — the rules engine library. OpenAPI Rust types and (with the `http` feature) Axum router scaffolding are generated into `OUT_DIR` by `engine/build.rs` on every `cargo build` — nothing under `openapi_gen` is hand-written or committed.
- `server/` (`axis-server`) — Axum HTTP binary; thin adapter over `axis-engine` (in-memory hot cache + durable event-log store via Tigris/S3 or filesystem, Ed25519 action signing/verification, lobby HTTP, static file serving for lobby `/` and game `/play`).
- `lobby/` — React + Vite lobby SPA. OpenAPI-TS from `openapi/lobby.yaml` only; no imports from `client/` or engine WASM.
- `client/` — React + Vite + TypeScript game SPA. Also compiles `axis-engine` to WASM (`wasm` feature) for client-side query/preview logic, and generates its own TS API types from the Game OpenAPI spec.
- `postman/` — API collection for manual testing of `axis-server`.
- Backlog lives on the **Axis** Trello board (https://trello.com/b/sUbHXXbv/axis), not in-repo markdown. See `.cursor/rules/backlog-maintenance.mdc`.

## Commands

### Server / engine (Rust)

```bash
cargo run -p axis-server                 # run the server (0.0.0.0:3000 by default; PORT/AXIS_PORT, AXIS_RULESET env vars)
cargo build -p axis-engine                # regenerates OpenAPI types/scaffolding from openapi/openapi.yaml via build.rs
cargo fmt --all                           # from repo root, so the root rustfmt.toml applies — always run before presenting a commit diff
cargo test -p axis-engine                 # unit tests + integration tests (engine/tests/*.rs)
cargo test -p axis-engine --test movement # run one integration test file
cargo test -p axis-engine some_test_name  # run a single test by name (substring match)
cargo test -p axis-server                 # server tests
```

Integration tests under `engine/tests/` require the `test-support` feature (each is registered in `engine/Cargo.toml` with `required-features = ["test-support"]`); `cargo test -p axis-engine` builds it automatically for the test profile. Shared test helpers live in `engine/src/test_support/` (ruleset builders, wire-format helpers, unit/structure/combat fixtures).

Env vars for `axis-server`: `PORT`/`AXIS_PORT`, `AXIS_RULESET` (defaults to `engine/config/aa_1942.json`), `AXIS_LOBBY_STATIC_DIR` (lobby SPA at `/`), `AXIS_STATIC_DIR` (game SPA at `/play` when the lobby dir is also set; otherwise served at `/`), `AXIS_ENABLE_DEBUG=1` (required for debug-dump endpoints, optional `AXIS_DEBUG_DUMP_DIR`), `AXIS_GAME_STORE_DIR` (filesystem event-log store), or Tigris/S3 (`BUCKET_NAME`/`AWS_BUCKET_NAME`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_ENDPOINT_URL_S3`, `AWS_REGION`).

### Lobby (TypeScript/React)

Node.js 18.18+. Generates types from `openapi/lobby.yaml` only (no WASM, no Game API types).

```bash
cd openapi && npm install && cd ../lobby && npm install
npm run dev   # Vite 5174; proxies /lobby to 127.0.0.1:3000
```

`VITE_GAME_ORIGIN` (default `http://127.0.0.1:5173` in dev) is the game SPA origin used for seat handoff URLs. Production uses same-origin `/play/game?...`.

### Client (TypeScript/React)

Requires Node.js 18.18+, wasm-pack 0.13.x (pinned — 0.15 needs Rust ≥1.91), and the `wasm32-unknown-unknown` Rust target.

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-pack --version 0.13.1 --locked   # once
cd openapi && npm install && cd ../client && npm install

npm run dev              # predev runs build:wasm + generate:api + bake:territory-paths, then vite
npm run build             # tsc -b && vite build (prebuild runs the same three generators first)
npm run build:wasm        # wasm-pack build ../engine --features wasm -> client/src/engine/pkg/ (gitignored)
npm run generate:api      # bundles ../openapi/openapi.yaml, regenerates src/api/generated/ (gitignored) via @hey-api/openapi-ts (pinned 0.73 for Node 18)
npm run bake:territory-paths  # unbaked_*.json → public/geometry/*.json (paths + labels; gitignored)
```

Dev server (`http://localhost:5173`) proxies `/games` requests to `http://127.0.0.1:3000`; set `VITE_API_BASE_URL` to bypass the proxy. `POST /games` requires one Ed25519 public key per catalog power; `POST /games/{id}/actions` requires a signed `SignedPhaseAction`. The game-client `/` page points at the lobby SPA (Vite 5174 in dev, `/` in production). Play via `/game` seat links (production: `/play/game`); `/admin` is the board editor.

### Deploy

Same-origin Docker image (`axis-server` binary serving `lobby/dist` at `/` and `client/dist` at `/play`); see [README.md](README.md#deploy-flyio) for `fly.toml`/`flyctl` steps. Games persist to Tigris (or `AXIS_GAME_STORE_DIR`) as event-log JSON; without a store they remain in-memory only.

## Architecture

### Rules engine (`engine/`)

- `domain/` — core game model: `Session` (borrowed `Catalogs` + `Ruleset` + `GameState`, append-only wire-format `history`), `GameState`, `catalog/` (data-driven unit/territory/power/structure/alliance definitions loaded from the ruleset JSON), `stack/` (unit stacks, movement, cargo/layering), `phase.rs` (`TurnPhase`), `combat/` (`BattleKind`, `CombatError`, hit/casualty rules), `turn_history.rs`, `purchases.rs`, `structure.rs`, `board.rs`. `domain/api/` bridges internal types to the generated OpenAPI wire types (`convert.rs`), and holds `action_signing.rs` (the Ed25519 signing-message format shared by client and server).
- `action/` — phase-action resolution and rules logic, one module per phase family: `movement/` (combat vs. noncombat move, pathing, travel search, commit), `combat/` (battle order, bombard, resolve, casualties, submerge, decision, strategic bombing), `mobilization/`, `purchase/`, plus `air_landing.rs`, `air_carrier.rs`, `load.rs`, and `transition.rs` (the `TurnPhase` state machine).
- A turn is a sequence of `TurnPhase` values (`Purchase → CombatMove → CombatSelectBattle → ... → NoncombatMove → Mobilization`); combat phases branch further per pending battle (casualty assignment, AAA, submerge, press/retreat decision). `Session::play`/`play_wire` advance this state machine one `PhaseAction` at a time; `Session::replay` rebuilds a session from wire history.
- OpenAPI-generated types/scaffolding (`openapi_gen`) are regenerated by `build.rs` on every build from `openapi/openapi.yaml` — never hand-edit or expect these files to be visible in the repo (they live in `OUT_DIR`). The `http` feature enables Axum server scaffolding (used only by `axis-server`); the `wasm` feature enables `wasm-bindgen` exports (`WasmQueries` in `wasm.rs`) used only by the client build.
- `queries.rs` exposes read-only derived-state queries shared between the native engine and the WASM build.

### Server (`server/`)

Single-file (`main.rs`) Axum adapter plus `lobby/` and `store/` backends: in-memory `HashMap` hot cache behind an `RwLock`, durable event-log blobs (Tigris/S3 or filesystem), Ed25519 seat-key verification for game creation and signed action submission, lobby players/rooms, and static-file serving (lobby SPA at `/`, game SPA at `/play`). All game rules logic lives in `axis-engine`; the server itself has none.

### Client (`client/`)

Feature-folder structure under `src/` mirroring the engine's action domains (`movement/`, `combat/`, `mobilization/`, `purchase/`, plus `board/`, `units/`, `game/`, `lobby/` pointer page, `editor/`, `admin/`, `auth/`). `src/engine/pkg/` (gitignored) is the WASM build of `axis-engine`; `src/api/generated/` (gitignored) is the OpenAPI-generated TS client/types. Board rendering uses Pixi.js; territory geometry is baked from `client/public/geometry/unbaked_*.json` into `client/public/geometry/*.json` (normalized paths + labels) and loaded at runtime via ruleset `geometry_url`.

## Working conventions

- **rustfmt**: config lives only at the workspace root (`rustfmt.toml`, `max_width = 160`); ignore any per-crate config. Run `cargo fmt --all` from repo root before presenting a commit diff — do not skip this.
- **Helper functions**: don't extract 1–2 line wrappers (a single `match`, field access, thin `map`/`filter`) used at one call site. Only extract when called from more than one site, or the body is substantial (~5+ lines).
- **Backlog** (Trello **Axis** board): deferred 1942 2e feature work and engine gaps. Lists: Backend / Frontend / Lobby / Later Editions / Low Priority / Shared. Full vs short card format, launch-link procedures, and close-out rules: `.cursor/rules/backlog-maintenance.mdc`. If a plan surfaces out-of-scope future work, ask whether to file a card. When the user says "move this to future work," create the card (with launch links) and remove the item from the current plan/todos. Do not use `docs/` for backlog.
- **Research summaries**: after a substantive research/investigation answer, ask whether to capture a distilled summary as a Trello card (see `.cursor/rules/research-summary-prompt.mdc`) — not turn-by-turn transcript; not under `docs/`.
