# Structure purchase and mobilize

**Status: delivered** (2026-08-28). Turn-start ownership deferred to [`game-history-for-logic.md`](game-history-for-logic.md).

## Problem

Structures exist in the catalog and on the board at game start, but players could not buy or place new industrial complexes during play.

## Delivered

- Unified `Purchases { units, structures, repairs }` on `GameState.pending_purchases` and `PurchaseAction`
- Structure purchase during Purchase phase (catalog `cost`, e.g. 15 IPC for 1942 IC)
- Structure mobilization during Mobilize phase (land, IPC ≥ 1, no duplicate IC, current control)
- Structure damage repair during Purchase phase (1 IPC per point; applied immediately)
- Unit mobilization production cap via `Mobilize` ability (`TerritoryIpc - damage`)

## Deferred

- Mobilize / place new ICs only on territories controlled **since turn start** — see [`game-history-for-logic.md`](game-history-for-logic.md)
- Multiple structures per territory (1940) — see [`multiple-structures-per-territory.md`](multiple-structures-per-territory.md)
- Sea unit mobilization in adjacent sea zones — see [`structure-sea-zone-mobilization.md`](structure-sea-zone-mobilization.md)
- Strategic bombing that causes damage — see [`structure-bombing-combat.md`](structure-bombing-combat.md)

## File references

- [`server/src/domain/purchases.rs`](../../server/src/domain/purchases.rs)
- [`server/src/action/purchase.rs`](../../server/src/action/purchase.rs)
- [`server/src/action/mobilization.rs`](../../server/src/action/mobilization.rs)
- [`server/src/domain/structure.rs`](../../server/src/domain/structure.rs)
- [`openapi/schemas/domain/Purchases.yaml`](../../openapi/schemas/domain/Purchases.yaml)
