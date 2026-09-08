# Axis

Rust game engine and HTTP server plus a React web client.

## Layout

- `openapi/` — OpenAPI 3.1 source of truth (`openapi.yaml`) and Rust codegen config
- `engine/` — `axis-engine` lib (rules engine, OpenAPI types/router generated in `build.rs`)
- `server/` — `axis-server` HTTP binary (depends on `axis-engine`)
- `client/` — React + Vite + TypeScript SPA; OpenAPI types/client generated on `predev`/`prebuild`
- `postman/` — API collection for `axis-server`

## Run the server

From the repo root (Cargo workspace):

```bash
cargo run -p axis-server
```

Listens on `0.0.0.0:3000` by default (`AXIS_PORT`, `AXIS_RULESET` optional). Default ruleset is `engine/config/aa_1942.json`.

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

`npm run build:wasm` (also hooked as part of `predev` / `prebuild`) builds `axis-engine` with the `wasm` feature into `client/src/engine/pkg/` (gitignored). `npm run generate:api` bundles `../openapi/openapi.yaml` then regenerates `src/api/generated/` (gitignored). `npm run bake:territory-paths` stitches editor border sections into closed Pixi path strings at `src/data/aa_1942_territory_paths.json` (gitignored).

Open the Vite URL (usually `http://localhost:5173`). Dev requests to `/games` are proxied to `http://127.0.0.1:3000`.

`POST /games` requires one Ed25519 public key per catalog power; `POST /games/{id}/actions` requires a signed `SignedPhaseAction`. The hotseat client generates keys on create and stores them in `localStorage`.

Optional: set `VITE_API_BASE_URL` (e.g. `http://127.0.0.1:3000`) to call the API without the proxy.
