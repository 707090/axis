# Retreat destination path validation

## Problem

When the attacker retreats from battle, the destination territory must be one the attacking **land or sea** units could legally retreat to — in practice, a territory that at least one non-air attacking stack **came from** on its combat move path.

`attacker_combat_decision.rs` validates retreat against board adjacency and battle state, but does not verify the destination against the originating combat-move paths. Players can currently retreat to any valid neighbor the validator accepts.

## Why deferred

[Combat resolution](d1fef260-6916-45cd-b3c6-4fffe225e05f) scoped retreat to “valid neighbor for now” with an explicit TODO to tighten to path origins. Storing full `UnitMove.path` on moves made this follow-up feasible but it was not in the first combat slice.

## Suggested approach

1. Persist attack paths per battle: when combat move creates a contested zone, record `(territory, power, unit, path)` or derive retreat candidates from `UnitMoves` history for the turn.
2. On `AttackOrder::Retreat(destination)`, require `destination` ∈ union of origins from participating non-air stacks (or last hop before assault for amphibious — coordinate with [`derive-battle-kinds.md`](derive-battle-kinds.md)).
3. Air units do not retreat to land territories in 1942; keep air on carrier or destroy per edition (may be no-op until [`carrier-aircraft-movement.md`](carrier-aircraft-movement.md)).
4. Return a distinct `NextPhaseError` variant for illegal retreat destination.

## Code references

- TODO: `server/src/action/attacker_combat_decision.rs` — retreat validation
- Retreat apply: `server/src/domain/state.rs` — `attempt_attacker_combat_decision`, `end_battle`
- Move paths: `server/src/domain/stack.rs` — `UnitMove`, `UnitMoves`
- Wire: `openapi/schemas/domain/AttackOrderRetreat.yaml`

## Related backlog

- [`derive-battle-kinds.md`](derive-battle-kinds.md) — amphibious assault paths affect retreat set
