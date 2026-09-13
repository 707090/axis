# Axis

Rust game engine and HTTP server plus a React web client.

## Layout

- `openapi/` — OpenAPI 3.1 source of truth (`openapi.yaml` Game API, `lobby.yaml` Lobby API) and Rust codegen config
- `engine/` — `axis-engine` lib (rules engine, OpenAPI types/router generated in `build.rs`)
- `server/` — `axis-server` HTTP binary (depends on `axis-engine`)
- `lobby/` — React + Vite lobby SPA; OpenAPI types from `lobby.yaml` on `predev`/`prebuild`
- `client/` — React + Vite + TypeScript game SPA; OpenAPI types/client generated on `predev`/`prebuild`
- `postman/` — API collection for `axis-server`

## Run the server

From the repo root (Cargo workspace):

```bash
cargo run -p axis-server
```

Listens on `0.0.0.0:3000` by default (`PORT` or `AXIS_PORT`; `AXIS_RULESET` optional). Default ruleset is `engine/config/aa_1942.json`.

Game persistence (optional):

- **Filesystem (local):** `AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-server` writes one event-log JSON per game under `$AXIS_GAME_STORE_DIR/games/{uuid}.json`.
- **Tigris / S3:** set `BUCKET_NAME` (or `AWS_BUCKET_NAME`), `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, and usually `AWS_ENDPOINT_URL_S3` + `AWS_REGION=auto` (as `fly storage create` injects).
- If neither is set, games stay in-memory only (process restart clears them).

When `AXIS_STATIC_DIR` points at a built SPA (`client/dist`), the server serves those files as a fallback after `/games`, `/lobby`, and `/debug`. Set `AXIS_LOBBY_STATIC_DIR` as well to serve the lobby SPA at `/` and the game client at `/play`. The production image sets both. Debug dumps require `AXIS_ENABLE_DEBUG=1` (optional `AXIS_DEBUG_DUMP_DIR`).

Lobby HTTP (`/lobby/*`) uses typed identity via `X-Player-Name` (except `POST /lobby/session`, which upserts `{ name }`). Host start mints Ed25519 keys, creates a game in-process, and `GET /lobby/me/games` returns that player's private keys. Players and rooms persist beside games (`lobby/players/`, `lobby/rooms/` in the same store). CORS allows Vite on ports 5173 and 5174 and the `X-Player-Name` header.

OpenAPI Rust models and Axum scaffolding are regenerated automatically during `cargo build -p axis-engine` from `openapi/openapi.yaml` (not committed).

## Run the lobby

Requires **Node.js 18.18+**. Types come from `openapi/lobby.yaml` only (no WASM, no Game API types).

```bash
cd openapi && npm install && cd ../lobby
npm install
npm run dev
```

Open `http://127.0.0.1:5174`. Dev requests to `/lobby` are proxied to `http://127.0.0.1:3000`. Seat handoff links go to the game SPA (`http://127.0.0.1:5173/game?...` in dev; `/play/game?...` in production). Optional: `VITE_API_BASE_URL`, `VITE_GAME_ORIGIN`.

## Run the game client

Requires **Node.js 18.18+** (Vite 5), **wasm-pack 0.13.x** (0.15 needs Rust ≥1.91), and the **`wasm32-unknown-unknown`** Rust target. OpenAPI TypeScript codegen uses `@hey-api/openapi-ts@0.73` (pinned for Node 18 compatibility).

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-pack --version 0.13.1 --locked   # once
cd openapi && npm install && cd ../client
npm install
npm run dev
```

`npm run build:wasm` (also hooked as part of `predev` / `prebuild`) builds `axis-engine` with the `wasm` feature into `client/src/engine/pkg/` (gitignored). `npm run generate:api` bundles `../openapi/openapi.yaml` then regenerates `src/api/generated/` (gitignored). `npm run bake:territory-paths` stitches authored `public/geometry/unbaked_aa_1942.json` into baked playtime geometry at `public/geometry/aa_1942.json` (gitignored; served via ruleset `geometry_url`).

Open the Vite URL (usually `http://localhost:5173`). Dev requests to `/games` are proxied to `http://127.0.0.1:3000`. The game-client `/` page points at the lobby SPA. Play via `/game` seat links (production: `/play/game`); `/admin` is the board editor.

`POST /games` requires one Ed25519 public key per catalog power; `POST /games/{id}/actions` requires a signed `SignedPhaseAction`. Seat clients subscribe to live board snapshots on `GET /games/{id}/ws` (full `GameResponse` JSON after commits).

Optional: set `VITE_API_BASE_URL` (e.g. `http://127.0.0.1:3000`) to call the API without the proxy.

## Deploy (Fly.io)

Same-origin deploy: one Docker image runs `axis-server` and serves `lobby/dist` at `/` plus `client/dist` at `/play`.

Prerequisites: Docker, [flyctl](https://fly.io/docs/flyctl/install/), and `fly auth login`.

Local image smoke test:

```bash
docker build -t axis .
docker run --rm -p 8080:8080 axis
# open http://localhost:8080
```

First deploy (adjust `app` / `primary_region` in `fly.toml` if the name is taken):

```bash
fly launch --no-deploy   # or: fly apps create <name> && edit fly.toml
fly storage create       # provisions Tigris and sets AWS_* / BUCKET_NAME secrets on the app
fly deploy
```

Notes:

- Games persist as **event-log JSON blobs** in Tigris (or locally via `AXIS_GAME_STORE_DIR`). Without a store configured, restart/redeploy clears in-memory games.
- `fly.toml` keeps one machine warm (`auto_stop_machines = "off"`) so idle scale-to-zero does not drop live WebSocket sessions.
- The client “Save debug state” action fails unless the app is run with `AXIS_ENABLE_DEBUG=1` (not set in the production image).
