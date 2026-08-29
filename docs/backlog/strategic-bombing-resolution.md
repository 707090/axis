# Strategic bombing resolution

## Problem

`BattleKind::StrategicBombing` exists in the phase model and battle ordering logic, but there is no SBR-specific combat pipeline. Strategic bombers that move to an industrial target are indistinguishable from regular battles at resolution time, and facility damage / IPC loss is not applied.

Structures with `BombingTarget` ability (planned in the structures catalog pass) will need a combat path distinct from land/sea unit combat.

## Why deferred

[Combat resolve subphases](combat_resolve_subphases_ca0f017c.plan.md) explicitly deferred “SBR-specific resolution steps” until battle kinds could be derived from moves. Dice/casualty/retreat for regular combat was the first milestone.

## Suggested approach

1. Complete [`derive-battle-kinds.md`](derive-battle-kinds.md) so SBR battles enter `CombatSelectBattle` with `StrategicBombing`.
2. Define SBR round flow: interceptors (optional), AA fire, bomber casualties, damage roll against facility (reduce `StructurePlacement.damage` or IPC).
3. Skip land combat rounds for pure SBR; no territory capture from bombing alone.
4. Wire new phase actions or reuse combat sub-phases with SBR-specific validators in `domain/combat.rs` / `action/`.
5. Coordinate with structures catalog for `BombingTarget` and damage caps tied to territory IPC.

## Code references

- Battle kind: `server/src/action/phase.rs` — `BattleKind::StrategicBombing`
- Combat entry: `server/src/domain/state.rs` — `attempt_resolve_combat`, `pending_battles`
- AAA / air: `server/src/domain/combat.rs` — `roll_aaa` (may share first-round patterns)
- Planned structure ability: structures catalog — `BombingTarget` on Industrial Complex

## Related backlog

- [`derive-battle-kinds.md`](derive-battle-kinds.md)
- Structures catalog work (in progress) — facility placements and damage field
