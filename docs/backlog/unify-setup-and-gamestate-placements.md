# Unify setup and game-state placement representation

## Problem

Unit and structure placements use inconsistent shapes across OpenAPI wire types, domain models, and runtime game state.

| Layer | Units | Structures |
|---|---|---|
| **Ruleset wire** (`unit_setup`, `structure_setup`) | Array of `{ territory, stack }` | Array of `{ territory, structure }` |
| **Ruleset domain** (`Ruleset`) | `BTreeMap<TerritoryId, UnitStacks>` | `Vec<StructureSetupPlacement>` (still wire-shaped) |
| **GameState wire** (`stacks`, `structures`) | Map keyed by territory id → `UnitStacks` | Map keyed by territory id → `StructurePlacement` |

Setup is **array + explicit territory field**; game state is **territory-keyed map with territory implied by the key**. Units are normalized to a map in domain code; structures are not. Conversion logic in `loaded.rs` fans unit setup out on serialize and folds it in on deserialize; structure setup round-trips as-is.

This forces asymmetric code paths, makes client rendering/API consumers handle two patterns for the same concept (“what is on this territory?”), and will get worse as more placement kinds are added (mines, airfields, etc.).

## Why deferred

The structures catalog landed with minimal churn to existing ruleset JSON and domain `Ruleset` shape. Unifying wire schemas is a breaking API/data change best done deliberately once placement patterns stabilize.

## Suggested approach

Pick one canonical territory-keyed map shape and use it everywhere placements are keyed by territory:

```yaml
# Example target shape for ruleset setup (mirrors GameState stacks/structures)
unit_setup:
  type: object
  additionalProperties:
    $ref: './UnitStacks.yaml'

structure_setup:
  type: object
  additionalProperties:
    $ref: './StructureId.yaml'   # or a thin SetupStructure ref if damage/setup metadata needed
```

Steps:

1. **OpenAPI** — change `Ruleset.unit_setup` and `Ruleset.structure_setup` from placement arrays to territory-keyed maps (same `additionalProperties` / `propertyNames` pattern as `GameState.stacks` and `GameState.structures`).
2. **Domain** — align `Ruleset.structure_setup` with `BTreeMap<TerritoryId, …>` (matching `unit_setup`); drop `StructureSetupPlacement` if the map value is sufficient.
3. **Conversion** — simplify `loaded.rs` `to_file()` / `from_file()` (no expand/fold for units; single code path for both kinds).
4. **Edition data** — rewrite `unit_setup` / `structure_setup` in `aa_1942.json`, `tiny.json`, and any future rulesets.
5. **Client** — update types and any setup consumers; regenerate OpenAPI client types.
6. **Validation** — one validator for “territory-keyed placement map” (unknown territory, duplicate keys impossible by shape, domain/structure catalog refs).

### Edge cases to preserve

- **Multiple unit stacks per territory** — map value is `UnitStacks` (array), not a single stack; multiple setup entries per territory today become multiple elements under one key.
- **One structure per territory** — map value can be `StructureId` or `StructurePlacement` without damage at setup time.
- **Guadalcanal-style split ownership** — per-slot airfields may still need a non-territory-keyed model; see [`structure-ownership-by-edition.md`](../summary/structure-ownership-by-edition.md). Do not force those into this map without a separate backlog item.

## File references

- [`openapi/schemas/domain/Ruleset.yaml`](../../openapi/schemas/domain/Ruleset.yaml)
- [`openapi/schemas/domain/GameState.yaml`](../../openapi/schemas/domain/GameState.yaml)
- [`openapi/schemas/domain/UnitSetupPlacement.yaml`](../../openapi/schemas/domain/UnitSetupPlacement.yaml)
- [`openapi/schemas/domain/StructureSetupPlacement.yaml`](../../openapi/schemas/domain/StructureSetupPlacement.yaml)
- [`server/src/domain/ruleset.rs`](../../server/src/domain/ruleset.rs) — `Ruleset.unit_setup` vs `structure_setup`
- [`server/src/domain/loaded.rs`](../../server/src/domain/loaded.rs) — wire ↔ domain conversion
- [`server/src/domain/structure.rs`](../../server/src/domain/structure.rs) — runtime structure placements
- [`server/config/aa_1942.json`](../../server/config/aa_1942.json)

## Related

- [`structure-ownership-by-edition.md`](../summary/structure-ownership-by-edition.md) — outlier editions that may not fit territory-keyed setup maps
