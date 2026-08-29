# Structure ownership by edition

We investigated whether `StructurePlacement` needs an explicit `owner` field, or whether structure control can always be derived from the territory controller (`GameState.control`). This mattered because a duplicate owner field would go stale on capture/liberation and force extra sync logic. The conclusion: for the **territory-keyed facility model** used by 1942 and 1940, ownership is always implied by territory control — so `owner` was removed from `StructurePlacement` and `StructureSetupPlacement`. Three outlier editions need different representations.

## Standard model (1942, 1940, Revised, Classic, Anniversary)

Industrial complexes and 1940 facilities (minor/major IC, air base, naval base) **belong to whoever controls the territory**:

| Event | Ownership outcome |
|---|---|
| Capture | Facility "belongs to your side" / "controlled by your side" |
| Liberation | Facility reverts with territory to original controller |
| Capital captured, ally takes partner territory | Liberator **captures** territory and may use facility until capital is liberated |
| Major IC captured (1940) | Downgraded to minor — **type** change, not independent ownership |
| Axis IC in Chinese territory recaptured (1940) | IC **removed** — not reassigned |

Mobilization rules that say "cannot use an IC owned by a friendly power" refer to **territory control** plus liberation/capital edge cases, not a separate owner field on the structure.

### Engine implication

- `StructurePlacement` stores `structure` + `damage` only; territory is the map key.
- Controller = `GameState.control[territory]` (via `state.owner(territory)`).
- Capture/liberation updates `control` only; no structure-owner sync step.

---

## Outlier editions (need different models)

### Guadalcanal — split airfield control

Guadalcanal is the clearest exception to territory-derived ownership.

- **Airfields are not territory-keyed.** An island can hold up to two airfield slots; **each player can control one airfield on the same island**.
- **"You control the airfield you build, even if you don't control that island."**
- Island zone control and airfield control **diverge**: you can control an island but not its enemy-built airfields (while enemy land units remain), and vice versa.
- Airfields change control only when all defending units at that airfield are eliminated.

**Engine implication:** Do not model Guadalcanal airfields as `GameState.structures[territory]`. Use per-slot placements on island zones with an explicit controller (or a dedicated `AirfieldPlacement` type). Treat separately from 1940 air bases, which are territory-keyed and follow standard capture rules.

### North Africa — mines as power-owned hazards

North Africa mine tokens behave differently from territory facilities:

| Token | Ownership | Territory tie-in |
|---|---|---|
| **Land mine** | Generic (both sides use same tokens); can be captured in some cases | Active only where the owning power has a control marker and/or combat land units |
| **Sea mine** | **Power-specific** (green Allied / brown Axis, emblems per power) | Deployed in sea zones; always active; **cannot** be captured or used by opponents |

Land mines are border hazards between territories, not fixtures inside a territory. Sea mines are tied to the **deploying power**, not to whoever controls the sea zone.

**Engine implication:** Model as hazards or power-owned tokens, not as `StructurePlacement`. Sea mines especially need an explicit `owner` (or `deployed_by`) field. See [`edition-specific-structure-catalogs.md`](../backlog/edition-specific-structure-catalogs.md).

### D-Day — blockhouses as combat units

D-Day blockhouses are **not territory fixtures**:

- Axis-only; they do not move.
- They attack/defend as land units in their zone.
- Zone control is determined by surviving land units (including blockhouses).
- Some blockhouses fire on beachhead boxes via firing arcs; others only participate in land combat.

**Engine implication:** Model blockhouses as **units** (or a unit-like placement), not structures in the catalog. Ownership follows whoever holds the zone after combat resolution — same as any other land unit, not a separate structure-owner field.

---

## Edition quick reference

| Edition | Fits territory-keyed `StructurePlacement`? | Notes |
|---|---|---|
| 1942 2e | Yes | IC only |
| 1940 E/P/Global | Yes | IC, air base, naval base; major→minor on capture |
| Revised / Classic / Anniversary / 50th | Yes | IC (+ AA gun as separate piece in some editions) |
| 1914 | N/A | No purchasable facilities |
| **Guadalcanal** | **No** | Per-slot airfields with independent control |
| **North Africa** | **No** | Mines as hazards / power-owned tokens |
| **D-Day** | **No** | Blockhouses are units |

## Related files

- [`openapi/schemas/domain/StructurePlacement.yaml`](../../openapi/schemas/domain/StructurePlacement.yaml)
- [`server/src/domain/structure.rs`](../../server/src/domain/structure.rs)
- [`server/src/domain/state.rs`](../../server/src/domain/state.rs) — `control` map
- [`docs/backlog/edition-specific-structure-catalogs.md`](../backlog/edition-specific-structure-catalogs.md)
