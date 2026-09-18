# Axis

Rust game engine and HTTP server plus a React web client.

## Layout

- `openapi/` — OpenAPI 3.1 source of truth (`openapi.yaml` Game API, `lobby.yaml` Lobby API) and Rust codegen config
- `engine/` — `axis-engine` lib (rules engine, OpenAPI types/router generated in `build.rs`)
- `server/` — `axis-server` HTTP binary (depends on `axis-engine`)
- `client/` — React + Vite + TypeScript SPA (`lobby/`, `game/`, `editor/`); OpenAPI types/client generated on `predev`/`prebuild`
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

When `AXIS_STATIC_DIR` points at a built SPA (`client/dist`), the server serves those files as a fallback after `/games`, `/lobby`, and `/debug`. The production image sets this. Debug dumps require `AXIS_ENABLE_DEBUG=1` (optional `AXIS_DEBUG_DUMP_DIR`).

Lobby HTTP (`/lobby/*`) uses typed identity via `X-Player-Name` (except `POST /lobby/session`, which upserts `{ name }`). Host start mints Ed25519 keys, creates a game in-process, and `GET /lobby/me/games` returns that player's private keys. Players and rooms persist beside games (`lobby/players/`, `lobby/rooms/` in the same store). CORS allows Vite on port 5173 and the `X-Player-Name` header.

OpenAPI Rust models and Axum scaffolding are regenerated automatically during `cargo build -p axis-engine` from `openapi/openapi.yaml` (not committed).

## Run the client

Requires **Node.js 18.18+** (Vite 5), **wasm-pack 0.13.x** (0.15 needs Rust ≥1.91), and the **`wasm32-unknown-unknown`** Rust target. OpenAPI TypeScript codegen uses `@hey-api/openapi-ts@0.73` (pinned for Node 18 compatibility).

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-pack --version 0.13.1 --locked   # once
cd openapi && npm install && cd ../client
npm install
npm run dev
```

`npm run build:wasm` (also hooked as part of `predev` / `prebuild`) builds `axis-engine` with the `wasm` feature into `client/src/game/engine/pkg/` (gitignored). `npm run generate:api` bundles `../openapi/openapi.yaml` and `../openapi/lobby.yaml` then regenerates `src/game/api/generated/` and `src/lobby/api/generated/` (gitignored). `npm run bake:territory-paths` stitches authored `public/geometry/unbaked_aa_1942.json` into baked playtime geometry at `public/geometry/aa_1942.json` (gitignored; served via ruleset `geometry_url`).

Open the Vite URL (usually `http://localhost:5173`). Dev requests to `/games`, `/lobby`, and `/debug` are proxied to `http://127.0.0.1:3000`. `/` is the lobby (name, rooms, seats). Play via `/game` seat links. The board editor is a typed-URL-only route at `/editor`. Admin (list/delete all games) is typed-URL-only at `/admin`.

`POST /games` requires one Ed25519 public key per catalog power; `POST /games/{id}/actions` requires a signed `SignedPhaseAction`. Seat clients subscribe on `GET /games/{id}/ws` to `GameWsMessage` JSON: `Snapshot` (full `GameResponse` on hello and after commits) and `Draft` (ephemeral in-progress `PhaseAction`; clients send drafts inbound, the server stores the latest in memory and fans it out). Drafts are not persisted.

Optional: set `VITE_API_BASE_URL` (e.g. `http://127.0.0.1:3000`) to call the API without the proxy.

## Deploy (Fly.io)

Same-origin deploy: one Docker image runs `axis-server` and serves `client/dist` at `/`.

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
