# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

Axis & Allies (1942 Second Edition) implemented as a Rust rules engine + HTTP server, with a React web client. The default composed profile is `1942` (`config/components/1942/base.json` plus geometry / strings / optional layers).

Workspace layout (Cargo workspace at repo root, members `engine`, `store`, `server`, and `cli`):

- `openapi/` — OpenAPI 3.1 source of truth: Game API (`openapi.yaml`) and Lobby API (`lobby.yaml`); the game schema drives Rust and game-client TypeScript codegen.
- `config/` — on-disk game-config library (`components/`, `profiles/`, `strings/`) composed into a `GameConfig` (`name` / `rules` / `setup` / `geometry` / `strings`); default for `AXIS_CONFIG_DIR`.
- `test_config/` — tiny test map library (same layout as `config/`); used by engine/server tests only.
- `engine/` (`axis-engine`) — the rules engine library. OpenAPI Rust types and (with the `http` feature) Axum router scaffolding are generated into `OUT_DIR` by `engine/build.rs` on every `cargo build` — nothing under `openapi_gen` is hand-written or committed.
- `store/` (`axis-store`) — durable game/lobby blob store (`GameStore` backends: filesystem, Tigris/S3, memory), persisted lobby documents, and on-disk config library loading. Shared by `axis-server` and `axis-cli`.
- `server/` (`axis-server`) — Axum HTTP binary; thin adapter over `axis-engine` + `axis-store` (read-through hot caches, Ed25519 action signing/verification, lobby HTTP, static file serving for the SPA at `/`).
- `cli/` (`axis-cli`) — host-side agent tooling; scenario editor today (`scenario list|run|expand`), more store CRUD later.
- `client/` — React + Vite + TypeScript SPA (`src/lobby`, `src/game`, `src/editor`). Compiles `axis-engine` to WASM (`wasm` feature) for client-side query/preview logic, and generates TS API types from `openapi.yaml` (game) and `lobby.yaml` (lobby).
- `postman/` — API collection for manual testing of `axis-server`.
- Backlog lives on the **Axis** Trello board (https://trello.com/b/sUbHXXbv/axis), not in-repo markdown. See `.cursor/skills/backlog-maintenance/SKILL.md`.

## Commands

### Server / engine (Rust)

```bash
./scripts/dev-server                      # preferred interactive run: user-owned supervisor on :3000; agents reload via ./scripts/dev-server-restart
cargo run -p axis-server                  # one-shot run (0.0.0.0:3000 by default; PORT/AXIS_PORT, AXIS_CONFIG_DIR env vars)
cargo build -p axis-engine                # regenerates OpenAPI types/scaffolding from openapi/openapi.yaml via build.rs
cargo fmt --all                           # from repo root, so the root rustfmt.toml applies — always run before presenting a commit diff
cargo test -p axis-engine                 # unit tests + integration tests (engine/tests/*.rs)
cargo test -p axis-engine --test movement # run one integration test file
cargo test -p axis-engine some_test_name  # run a single test by name (substring match)
cargo test -p axis-server                 # server tests
```

Integration tests under `engine/tests/` require the `test-support` feature (each is registered in `engine/Cargo.toml` with `required-features = ["test-support"]`); `cargo test -p axis-engine` builds it automatically for the test profile. Shared test helpers live in colocated `test` modules next to their live counterparts (for example `domain/catalog/test.rs`, `domain/rules/test/`, `domain/api/convert/test.rs`).

Env vars for `axis-server`: `PORT`/`AXIS_PORT`, `AXIS_CONFIG_DIR` (defaults to `config`; loads `components/`, `profiles/`, `strings/`), `AXIS_STATIC_DIR` (SPA at `/`), `AXIS_ENABLE_DEBUG=1` (required for `POST /debug/game-states` file dumps; optional `AXIS_DEBUG_DUMP_DIR`), `AXIS_STORE` (`fs` / `tigris` / `memory` — pins the store; when unset, auto-try Tigris → fs → memory), `AXIS_GAME_STORE_DIR` (filesystem event-log store), Tigris/S3 (`BUCKET_NAME`/`AWS_BUCKET_NAME`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_ENDPOINT_URL_S3`, `AWS_REGION`). Lobby passkeys: `AXIS_WEBAUTHN_RP_ID` and `AXIS_WEBAUTHN_RP_ORIGIN` (defaults `localhost` / `http://localhost:5173`). Dev-only name login: `AXIS_DEV_AUTH=1` enables `POST /lobby/dev/session` (never on Fly). `GET /games/{id}/debug` returns the live `GameResponse` dump and is always available (used for Fly live-game inspection).

#### Host CLI (`axis-cli`)

Agent-oriented store editor over a `GameStore`. Global `--store fs|tigris` (default `fs`). Parsed with slim clap derive.

**Entity CRUD** (`game` | `player` | `room` | `session`):

```bash
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- player list
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- game get <uuid>
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- player create --file body.json   # or stdin via default `--file -`
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- room put <uuid> --file body.json
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- session delete <uuid>
# Tigris (same S3/bucket env as the Fly app):
cargo run -p axis-cli -- --store tigris player list
```

- `list` — one uuid per line; `get` / `create` / `put` — pretty JSON; `create` generates id; `put` requires matching id (or empty id filled from path); missing get/delete → non-zero exit.

**Scenarios:** each folder under `cli/scenario/<name>/` has `derivation.json` + `scenario.rs`. `cli/build.rs` emits per-scenario catalog consts. `scenario run` **requires** an existing lobby player UUID (positional); seats attach to that player (no Scott auto-upsert). Checked-in templates: `scratch/` (empty stub — **copy** for playtests) and `sample/` (demo). Other scenario folders are gitignored. Workflow: `.cursor/skills/axis-cli/SKILL.md`.

```bash
# Start a playtest from the checked-in stub (copy is gitignored)
cp -r cli/scenario/scratch cli/scenario/my_playtest

# Local / Cloud with AXIS_DEV_AUTH: create Scott first, then run with the returned id
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- player create --file - <<'EOF'
{"name":"Scott","rating":1000,"games":[]}
EOF
AXIS_CONFIG_DIR=config AXIS_GAME_STORE_DIR=./.game-store \
  cargo run -p axis-cli -- scenario run my_playtest <scott-uuid>

# Fly / Tigris: pass a real passkey player uuid already in the bucket
cargo run -p axis-cli -- --store tigris scenario run my_playtest <lobby-player-uuid>
```

Also: `scenario list`, `scenario expand <derivation.json>`, `scenario expand --profile <id>`.

- `AXIS_CONFIG_DIR` — config library root for compose (defaults to workspace `config/`). Prefer component refs and/or **inline** `GameConfigLayer` steps in `derivation.json`.
- `--store fs` (default) — requires `AXIS_GAME_STORE_DIR`.
- `--store tigris` — requires `BUCKET_NAME`/`AWS_BUCKET_NAME`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` (optional `AWS_ENDPOINT_URL_S3` / `AWS_REGION`); no memory/fs fallback.
- Play (local): start `axis-server` with the **same** `AXIS_GAME_STORE_DIR` and `AXIS_DEV_AUTH=1`; if Cloud/AWS bucket env is set, pin `AXIS_STORE=fs` so auto-detect does not pick Tigris. Log in as the player you attached seats to, open `/game/{id}`.

### Client (TypeScript/React)

Requires Node.js 18.18+, wasm-pack 0.13.x (pinned — 0.15 needs Rust ≥1.91), and the `wasm32-unknown-unknown` Rust target.

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-pack --version 0.13.1 --locked   # once
cd openapi && npm install && cd ../client && npm install

npm run dev              # predev runs build:wasm + generate:api + bake:territory-paths, then vite
npm run build             # tsc -b && vite build (prebuild runs the same three generators first)
npm run build:wasm        # wasm-pack build ../engine --features wasm -> client/src/game/engine/pkg/ (gitignored)
npm run generate:api      # bundles openapi.yaml + lobby.yaml, regenerates src/game/api/generated/ and src/lobby/api/generated/ (gitignored) via @hey-api/openapi-ts (pinned 0.73 for Node 18)
npm run bake:territory-paths  # src/data/unbaked_*.json + icon SVGs → config/components/1942/geometry.json (committed `geometry` component)
```

Dev server (`http://localhost:5173`) proxies `/games`, `/lobby`, `/debug`, and `/configs` to `http://127.0.0.1:3000`; set `VITE_API_BASE_URL` to bypass the proxy for the Game API (lobby cookies need same-origin / the Vite proxy). `POST /games` requires one Ed25519 public key per catalog power; `POST /games/{id}/actions` requires a signed `SignedPhaseAction`. `/` is the lobby (passkey accounts); play via `/game/{id}` table links. The board editor is typed-URL-only at `/editor`.

### Deploy

Same-origin Docker image (`axis-server` binary serving `client/dist` at `/`); see [README.md](README.md#deploy-flyio) for `fly.toml`/`flyctl` steps. Games persist to Tigris (or `AXIS_GAME_STORE_DIR`) as event-log JSON; without a store they remain in-memory only.

## Architecture

### Rules engine (`engine/`)

- `domain/` — core game model: `Game` (`Arc<Rules>` + `GameState`, append-only wire-format `history`), `GameState`, `rules/` (`Rules` — the ambient play config, a domain projection of `GameConfig.rules`: ID-keyed alliances/powers/units/structures/techs with `try_*`/`expect_*`/`iter_*` lookups, `Board` (territories + adjacency + canals), `victory` (per-alliance any/all control goals), and `options`; built via `Rules::try_from_wire` and validated there), `catalog/` (domain definition types, ids, and resolved views that `Rules` stores), `stack/` (unit stacks, movement, cargo/layering), `phase.rs` (`TurnPhase`), `combat/` (`BattleKind`, `CombatError`, hit/casualty rules), `turn_history.rs`, `purchases.rs`, `structure.rs`, `board/` (graph helpers / canals). `domain/api/` bridges internal types to the generated OpenAPI wire types (`convert.rs`), and holds `action_signing.rs` (the Ed25519 signing-message format shared by client and server).
- **GameConfig** (wire, `openapi/schemas/game_config/`): `name` / `rules` / `setup` / `geometry` / `strings`. On-disk components and derivation inline layers are partial `GameConfigLayer` documents with the same keys; `domain/api/compose/` deep-merges them (see schema prose for per-key semantics). `rules` = alliances, powers, units, structures, techs (ID-keyed maps), `board` (`territories` / `edges` / `canals`), `victory` (when + per-alliance OR-of-AND `control` goals), and `options` (dice mode, SBR escorts, research). `setup` (starting `units` / `structures` by territory) is init-only: it seeds `GameState` and is not part of domain `Rules`. `geometry` is frontend-only; the engine ignores it.
- `action/` — phase-action resolution and rules logic, one module per phase family: `movement/` (combat vs. noncombat move, pathing, travel search, commit), `combat/` (battle order, bombard, resolve, casualties, submerge, decision, strategic bombing), `mobilization/`, `purchase/`, plus `air_landing.rs`, `air_carrier.rs`, `load.rs`, and `transition.rs` (the `TurnPhase` state machine).
- A turn is a sequence of `TurnPhase` values (`Purchase → CombatMove → CombatSelectBattle → ... → NoncombatMove → Mobilization`); combat phases branch further per pending battle (casualty assignment, AAA, submerge, press/retreat decision). `Game::play`/`play_wire` advance this state machine one `PhaseAction` at a time; `Game::replay` rebuilds a game from wire history.
- OpenAPI-generated types/scaffolding (`openapi_gen`) are regenerated by `build.rs` on every build from `openapi/openapi.yaml` — never hand-edit or expect these files to be visible in the repo (they live in `OUT_DIR`). The `http` feature enables Axum server scaffolding (used only by `axis-server`); the `wasm` feature enables `wasm-bindgen` exports (`WasmQueries` in `wasm.rs`) used only by the client build.
- `queries.rs` exposes read-only derived-state queries shared between the native engine and the WASM build.

### Server (`server/`)

Single-file (`main.rs`) Axum adapter plus `lobby/` and `store/` backends: in-memory `HashMap` hot cache behind an `RwLock`, durable event-log blobs (Tigris/S3 or filesystem), Ed25519 seat-key verification for game creation and signed action submission, lobby players/rooms, and static-file serving (SPA at `/`). All game rules logic lives in `axis-engine`; the server itself has none.

### Client (`client/`)

Feature-folder structure under `src/`: `lobby/` (rooms and seats), `game/` (play UI, Game OpenAPI, board geometry, WASM queries), `editor/` (unbaked geometry authoring, typed-URL-only). `src/game/engine/pkg/` (gitignored) is the WASM build of `axis-engine`; `src/game/api/generated/` and `src/lobby/api/generated/` (gitignored) are the OpenAPI-generated TS clients. Board rendering uses Pixi.js; playtime `BoardGeometry` is baked from `client/src/data/unbaked_*.json` and icon SVGs in that folder into the committed `config/components/1942/geometry.json` component and delivered at runtime as `GameConfig.geometry`. The client reads play config straight from the wire document (`gameConfig.rules.*`, `rules.options`, `setup`, `name`) — there is no separate catalogs facade.

## Working conventions

- **rustfmt**: config lives only at the workspace root (`rustfmt.toml`, `max_width = 160`); ignore any per-crate config. Run `cargo fmt --all` from repo root before presenting a commit diff — do not skip this.
- **Helper functions**: don't extract 1–2 line wrappers (a single `match`, field access, thin `map`/`filter`) used at one call site. Only extract when called from more than one site, or the body is substantial (~5+ lines).
- **Backlog** (Trello **Axis** board): deferred 1942 2e feature work and engine gaps. Lists: Backend / Frontend / Lobby / RL / Later Editions / Low Priority / Shared. Full vs short card format, launch-link procedures, and close-out rules: `.cursor/skills/backlog-maintenance/SKILL.md`. If a plan surfaces out-of-scope future work, ask whether to file a card. When the user says "move this to future work," create the card (with launch links) and remove the item from the current plan/todos. Do not use `docs/` for backlog.
- **Research summaries**: after a substantive research/investigation answer, ask whether to capture a distilled summary as a Trello card (see `.cursor/rules/research-summary-prompt.mdc`) — not turn-by-turn transcript; not under `docs/`.
