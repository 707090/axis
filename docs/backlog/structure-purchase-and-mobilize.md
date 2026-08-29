# Structure purchase and mobilize

## Problem

Structures exist in the catalog and on the board at game start, but players cannot buy or place new industrial complexes during play.

## Why deferred

Catalog and placement infrastructure landed first; purchase/mobilize actions remain unit-only.

## Suggested approach

1. Extend purchase phase to accept structure orders alongside units (extend `pending_purchases` or add `pending_structure_purchases` on `GameState`).
2. Extend mobilize phase to place purchased structures on eligible territories.
3. Enforce 1942 rules:
   - Mobilize only at complexes controlled since turn start
   - Production cap = territory IPC minus existing damage
   - New ICs cost 15 IPC (from structure catalog `cost`)
4. Validate placement: land territory, IPC ≥ 1, one IC per territory.

## File references

- [`server/src/action/purchase.rs`](../../server/src/action/purchase.rs)
- [`server/src/action/mobilization.rs`](../../server/src/action/mobilization.rs)
- [`openapi/schemas/domain/GameState.yaml`](../../openapi/schemas/domain/GameState.yaml)
- [`server/src/domain/structure.rs`](../../server/src/domain/structure.rs)
