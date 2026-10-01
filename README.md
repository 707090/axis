# Axis

Rust game engine and HTTP server plus a React web client.

## Layout

- `openapi/` — OpenAPI 3.1 source of truth (`openapi.yaml` Game API, `lobby.yaml` Lobby API) and Rust codegen config
- `config/` — game-config library (`components/`, `profiles/`, `strings/`) loaded via `AXIS_CONFIG_DIR`
- `test_config/` — tiny test map library (same layout); engine/server tests only
- `engine/` — `axis-engine` lib (rules engine, OpenAPI types/router generated in `build.rs`)
- `server/` — `axis-server` HTTP binary (depends on `axis-engine`)
- `client/` — React + Vite + TypeScript SPA (`lobby/`, `game/`, `editor/`); OpenAPI types/client generated on `predev`/`prebuild`
- `postman/` — API collection for `axis-server`

## Run the server

From the repo root (Cargo workspace). For interactive local work (so rebuilds stay in your terminal), prefer the supervisor:

```bash
./scripts/dev-server            # build + run; Ctrl-C stops
./scripts/dev-server-restart    # signal rebuild+restart (agents use this)
```

One-shot without the supervisor:

```bash
cargo run -p axis-server
```

Listens on `0.0.0.0:3000` by default (`PORT` or `AXIS_PORT`; `AXIS_CONFIG_DIR` optional). Default library is `config` (profile `1942`).

Game persistence (optional):

- **Filesystem (local):** `AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-server` writes one event-log JSON per game under `$AXIS_GAME_STORE_DIR/games/{uuid}.json`.
- **Tigris / S3:** set `BUCKET_NAME` (or `AWS_BUCKET_NAME`), `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, and usually `AWS_ENDPOINT_URL_S3` + `AWS_REGION=auto` (as `fly storage create` injects).
- If neither is set, games stay in-memory only (process restart clears them).

When `AXIS_STATIC_DIR` points at a built SPA (`client/dist`), the server serves those files as a fallback after `/games`, `/lobby`, and `/debug`. The production image sets this. Debug dumps require `AXIS_ENABLE_DEBUG=1` (optional `AXIS_DEBUG_DUMP_DIR`).

Lobby HTTP (`/lobby/*`) uses passkey accounts and an HttpOnly `axis_session` cookie (register/login at `/lobby/register` and `/lobby/login`). Host start mints Ed25519 keys, creates a game in-process, and `GET /lobby/me/games` returns that player's private keys to the logged-in client. Table URLs are `/game/{id}` (keys are not put in the query string). Players, rooms, and sessions persist beside games (`lobby/players/`, `lobby/rooms/`, `lobby/sessions/` in the same store). CORS allows Vite on port 5173 with credentials.

WebAuthn is origin-bound. Defaults (local/dev) are `AXIS_WEBAUTHN_RP_ID=localhost` and `AXIS_WEBAUTHN_RP_ORIGIN=http://localhost:5173`. Use the Vite URL `http://localhost:5173` (not `:3000` or `127.0.0.1`) so the relying party matches. Production sets these in `fly.toml` to `axis-kf-ptq.fly.dev`.

**Dev auth bypass:** set `AXIS_DEV_AUTH=1` to enable name-only login (`POST /lobby/dev/session`). The lobby UI shows “Continue with name (dev)” when `GET /lobby/dev/enabled` reports enabled. This mints a real session cookie (same as passkeys) without WebAuthn — useful when the browser origin cannot satisfy the RP (e.g. cloud port forwards). Never set this on Fly.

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

`npm run build:wasm` (also hooked as part of `predev` / `prebuild`) builds `axis-engine` with the `wasm` feature into `client/src/game/engine/pkg/` (gitignored). `npm run generate:api` bundles `../openapi/openapi.yaml` and `../openapi/lobby.yaml` then regenerates `src/game/api/generated/` and `src/lobby/api/generated/` (gitignored). `npm run bake:territory-paths` stitches authored `src/data/unbaked_aa_1942.json` and icon SVGs in `src/data/` into baked playtime geometry at `public/geometry/aa_1942.json` (gitignored; served via ruleset `geometry_url`).

Open the Vite URL (usually `http://localhost:5173`). Dev requests to `/games`, `/lobby`, and `/debug` are proxied to `http://127.0.0.1:3000`. `/` is the lobby (passkeys, rooms, seats). Play via `/game/{id}` table links after signing in. The board editor is a typed-URL-only route at `/editor`. Admin (list/delete all games) is typed-URL-only at `/admin`.

`POST /games` requires one Ed25519 public key per catalog power; `POST /games/{id}/actions` requires a signed `SignedPhaseAction`. Seat clients subscribe on `GET /games/{id}/ws` to `GameWsMessage` JSON: `Snapshot` (full `GameResponse` on hello and after commits) and `Draft` (ephemeral in-progress `PhaseAction`; clients send drafts inbound, the server stores the latest in memory and fans it out). Drafts are not persisted.

Optional: set `VITE_API_BASE_URL` (e.g. `http://127.0.0.1:3000`) to call the Game API without the proxy. Lobby login cookies are same-origin (Vite proxy or production); do not point the lobby at a different origin.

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
- **Clean-slate auth cutover:** before promoting a build that changes lobby identity, wipe production store data (games plus `lobby/players/`, `lobby/rooms/`, `lobby/sessions/`). Admin “delete all games” is not enough because lobby player JSON would remain. Locally, delete `AXIS_GAME_STORE_DIR`.
- `fly.toml` keeps one machine warm (`auto_stop_machines = "off"`) so idle scale-to-zero does not drop live WebSocket sessions.
- The client “Save debug state” action fails unless the app is run with `AXIS_ENABLE_DEBUG=1` (not set in the production image). Live inspection via `GET /games/{id}/debug` (returns `GameResponse` JSON) is always available.
