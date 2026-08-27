# Axis

Rust game engine and HTTP server plus a React web client.

## Layout

- `server/` — Rust crate (`axis` lib, `axis` CLI, `axis-server`)
- `client/` — React + Vite + TypeScript SPA
- `postman/` — API collection for `axis-server`

## Run the server

```bash
cargo run --manifest-path server/Cargo.toml --bin axis-server
```

Listens on `0.0.0.0:3000` by default (`AXIS_PORT`, `AXIS_RULESET` optional).

## Run the client

Requires **Node.js 18+** (Vite 5).

```bash
cd client
npm install
npm run dev
```

Open the Vite URL (usually `http://localhost:5173`). Dev requests to `/games` are proxied to `http://127.0.0.1:3000`.

Optional: set `VITE_API_BASE_URL` (e.g. `http://127.0.0.1:3000`) to call the API without the proxy.
