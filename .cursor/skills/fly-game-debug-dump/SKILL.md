---
name: fly-game-debug-dump
description: >-
  Fetch a live GameResponse JSON dump by game UUID from Fly or the local
  server. Use when debugging, inspecting, or investigating a specific game by
  ID.
---

# Live game debug dumps

When the user asks to debug, inspect, or investigate a **specific game by ID** (UUID), fetch the live dump before reasoning about rules/state.

## Base URL

Read the current Fly app host from [`fly.toml`](fly.toml):

- Prefer `AXIS_WEBAUTHN_RP_ORIGIN` under `[env]` (e.g. `https://axis-kf-ptq.fly.dev`)
- Else `https://{app}.fly.dev` from the top-level `app = '…'` field

Do not hardcode an old hostname across deploys; re-read `fly.toml` each time.

## Fetch

```bash
curl -fsS "{origin}/games/{id}/debug"
```

Example: `curl -fsS "https://axis-kf-ptq.fly.dev/games/4f5c8a78-73f4-4d7b-8f83-9781a82a9e51/debug"`

The response is a `GameResponse` JSON blob (`id`, `state`, `history`, `roll_log`). Save or inspect that payload; do not ask the user to paste state when the dump is reachable.

## Notes

- Endpoint is always on (not gated by `AXIS_ENABLE_DEBUG`).
- Local stack: same path on `http://127.0.0.1:3000` (or via Vite `/games` proxy) when the game exists locally.
- On 404, say the game is missing on that host; do not invent state.
