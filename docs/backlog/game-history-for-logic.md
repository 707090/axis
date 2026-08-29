# Game history for logic

## Problem

Several Axis & Allies rules require knowing facts from earlier in the turn (or battle) that are not derivable from current `GameState` alone. A snapshot field per rule (e.g. `control_at_turn_start`) would duplicate state and drift out of sync.

## Why deferred

Structure purchase/mobilize landed with simplified **current-control** checks and `TODO` comments. Full 1942 turn-start ownership rules need historical context, not parallel maps.

## Use cases

| Rule | What history must answer |
|---|---|
| Unit mobilization at IC | Was this territory controlled by the active power at turn start (Purchase phase entry)? |
| New IC placement | Same — territory must have been owned since turn start |
| Structure repair | Same for facilities being repaired |
| Retreat destination | Which territories did attacking land/sea units come from on combat move? (see [`retreat-path-validation.md`](retreat-path-validation.md)) |
| (Future) Scrambling / edition-specific move context | Prior actions in the turn or battle |

## Suggested approach

1. Expose turn-scoped or full action history to validation (via [`Session.history`](../../server/src/domain/session.rs), a dedicated event log on `GameState`, or replay-from-snapshot helpers).
2. Derive turn-start control by replaying control changes since the active power's Purchase action.
3. Derive combat-move origins from recorded `UnitMove.path` values for the current turn.
4. Link feature-specific backlog items rather than adding per-rule snapshot fields.

## Code references

- [`server/src/action/mobilization.rs`](../../server/src/action/mobilization.rs) — `TODO(docs/backlog/game-history-for-logic.md)` on IC control checks
- [`server/src/domain/structure.rs`](../../server/src/domain/structure.rs) — placement and repair validation TODOs
- [`server/src/domain/session.rs`](../../server/src/domain/session.rs) — wire action history today
- [`docs/backlog/retreat-path-validation.md`](retreat-path-validation.md) — retreat path subset

## Related backlog

- [`structure-purchase-and-mobilize.md`](structure-purchase-and-mobilize.md) — turn-start rules deferred here
- [`retreat-path-validation.md`](retreat-path-validation.md)
