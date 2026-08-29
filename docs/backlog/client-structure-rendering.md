# Client structure rendering

## Problem

The client loads catalogs from ruleset JSON but does not render industrial complexes or damage on the map.

## Why deferred

Server-side catalog, setup, and `GameState.structures` wire field were implemented first.

## Suggested approach

1. Extend client catalog loader to read `structures` from ruleset JSON.
2. Render IC tokens on territories with structure placements (from game state `structures` map).
3. Display damage chips when `damage > 0`.
4. Sync with `server/config/` ruleset data (symlinked to `client/src/data/`).

## File references

- [`server/config/aa_1942.json`](../../server/config/aa_1942.json) — structure catalog and setup
- [`openapi/schemas/domain/GameState.yaml`](../../openapi/schemas/domain/GameState.yaml) — `structures` field
- Client board/catalog modules (paths TBD when client rendering work starts)
