# Movement rules gaps (blitz, neutral, AAA, warships, sub escape)

## Problem

Shared movement validation in `movement.rs` covers adjacency, movement points, ally-controlled passability, and basic combat destinations, but several 1942 rules are missing or incomplete. Code TODOs mark the gaps; behavior diverges from the rulebook where noted below.

| Gap | Current behavior | Rule intent |
|-----|------------------|-------------|
| Tank blitz | Intermediate passability only checks ally control | Armor may move through an empty hostile land territory once per turn if the full path continues |
| Neutral territories (air) | Air passability is always `Ok(())` | Air units cannot fly over neutrals (when neutral rules exist) |
| AAA in combat move | Not rejected | Anti-aircraft guns may not move during combat move |
| Transports as surface warships | `is_surface_warship` includes non-sub sea units | Transports do not block hostile sea zone entry the way warships do |
| Submarine escape | Only `Submersible` ability from origin with hostiles | Other sea units may also retreat to empty/neutral under specific conditions |

## Why deferred

[Next phase transition](next_phase_transition_c372e7fd.plan.md) and [moved stack identity](moved_stack_identity_6b879654.plan.md) scoped “path exists + adjacency + movement limit” first; blitz and neutral rules were called out as follow-on hooks on the stored `path` vec. Combat-move destination rules were added incrementally in [Next area of work](b47a5e3d-71fa-4a29-bd6b-564e68db9960).

## Suggested approach

1. **Blitz** — extend `is_territory_passable` or add `check_blitz_path` for land armor: allow one empty hostile intermediate; validate destination separately.
2. **AAA combat move** — reject in `validate_combat_move` when stack unit has `AntiAircraft` ability (or domain-specific catalog tag).
3. **Transports** — exclude units with `Transport` cargo ability (or sea domain + no combat stats) from `is_surface_warship`.
4. **Neutral air** — once neutral territories are modeled on `Territory`, fail air path checks over neutral land.
5. **Sub escape** — generalize `is_submarine_escape` or rename to sea-unit retreat eligibility per edition rules.
6. Add focused tests per rule in `server/src/domain/state.rs` movement tests.

## Code references

- `server/src/action/movement.rs` — TODOs at `is_surface_warship`, `is_territory_passable`, `is_submarine_escape`, `validate_combat_move`
- `server/src/domain/state.rs` — combat/noncombat move integration tests
- Unit abilities: `openapi/schemas/domain/UnitAbilityTag.yaml`, `Unit.yaml`

## Related backlog

- [`carrier-aircraft-movement.md`](carrier-aircraft-movement.md)
- [`canal-strait-restrictions.md`](canal-strait-restrictions.md)
