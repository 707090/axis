# Purchase Units & Mobilize New Units in 1942 Second Edition

Rules-compliance audit of the printed rulebook against `axis-engine`, scoped to pages 10 and 21
(Phase 1: Purchase Units, and Phase 5: Mobilize New Units), with supporting cross-references to
pages 14, 18, and 23 for industrial-complex repair timing and captured/liberated-complex usage.

| | |
| --- | --- |
| Edition | Axis & Allies 1942 Second Edition (printed rulebook) |
| Engine baseline | `cc2cd119d39f64ac4d2f8183834d8b6da5efc429` |
| Rules | 11 (all match) |
| Book references | 24 |

Each rule has:

- **Fit** — `match` \| `partial` \| `gap` \| `missing` \| `n/a` (no sensible digital analog).
- **Engine** — how `axis-engine` implements it.
- **Code** — indexed paths / symbols.
- **Book** — for each printed reference: a short **Summary** (paraphrase) plus an **Exact quote**
  (verbatim from the `pdftotext -layout` extract, whitespace normalized).

## Contents

- [Purchases are paid from the treasury; nothing requires spending it all](#purchases-are-paid-from-the-treasury-nothing-requires-spending-it-all)
- [Purchased units sit in the mobilization zone until Phase 5](#purchased-units-sit-in-the-mobilization-zone-until-phase-5)
- [Repairing a damaged industrial complex happens during Purchase, at 1 IPC per point, effective immediately](#repairing-a-damaged-industrial-complex-happens-during-purchase-at-1-ipc-per-point-effective-immediately)
- [The book's over-purchase refund is a human-error mitigation; the engine correctly enforces the underlying constraint instead](#the-books-over-purchase-refund-is-a-human-error-mitigation-the-engine-correctly-enforces-the-underlying-constraint-instead)
- [Mobilize only through your own industrial complexes, controlled since the start of your turn](#mobilize-only-through-your-own-industrial-complexes-controlled-since-the-start-of-your-turn)
- [Per-complex mobilize cap is the territory's IPC value minus damage, shared by its territory and adjacent sea zones](#per-complexes-mobilize-cap-is-the-territorys-ipc-value-minus-damage-shared-by-its-territory-and-adjacent-sea-zones)
- [New sea units may enter an adjacent hostile sea zone; no combat results](#new-sea-units-may-enter-an-adjacent-hostile-sea-zone-no-combat-results)
- [New fighters land at the complex's territory or on your own carrier, including in a hostile sea](#new-fighters-land-at-the-complexs-territory-or-on-your-own-carrier-including-in-a-hostile-sea)
- [Land units and bombers may be placed only in the complex's own territory, never into the sea or onto a transport](#land-units-and-bombers-may-be-placed-only-in-the-complexs-own-territory-never-into-the-sea-or-onto-a-transport)
- [A new industrial complex needs a turn-start-controlled territory with income value at least 1, one per territory](#a-new-industrial-complex-needs-a-turn-start-controlled-territory-with-income-value-at-least-1-one-per-territory)
- [A captured or liberated industrial complex becomes usable on its controller's own next turn](#a-captured-or-liberated-industrial-complex-becomes-usable-on-its-controllers-own-next-turn)

## Purchases are paid from the treasury; nothing requires spending it all

**Fit:** match

### Engine

A purchase order's total IPC cost (units, new structures, and repairs together, with Improved
Shipyards discounts applied when owned) is computed, then compared against the current power's
wallet. Any shortfall is rejected before anything is spent. There is no requirement to spend
every IPC on hand.

### Code

- `engine/src/action/purchase/mod.rs` — `plan_purchase` (treasury check: `ipc_cost > have` → `InsufficientIpc`)
- `engine/src/action/purchase/error.rs` — `PurchaseError::InsufficientIpc { need, have }`
- `engine/src/domain/purchases.rs` — `Purchases::total_cost` (units + structures + repairs, via `effective_cost`)
- Test: `engine/src/action/purchase/mod.rs` — `purchase_spends_ipc_and_sets_pending`

### Book

#### Reference 1 — p. 10

**Summary:** You may purchase units as you can afford. You don't have to spend all your IPCs.

**Exact quote:**

> You may purchase as many units of any type as you can afford and will have the ability to mobilize (see "Phase 5: Mobilize New Units", page 21) after making repairs to any damaged industrial complexes (see below). Select all the units you wish to purchase. You don't have to spend all of your IPCs.

#### Reference 2 — p. 10

**Summary:** Pay IPCs to the bank equal to the total cost of the units purchased.

**Exact quote:**

> Step 2. Pay for Units & Industrial Complex Repairs Pay IPCs to the bank equal to the total cost of the units (by having the banker adjust the number of IPCs in your power's treasury).

## Purchased units sit in the mobilization zone until Phase 5

**Fit:** match

### Engine

Validated purchases (units, pending structures, pending repairs) are stored as
`state.pending_purchases` once treasury and capacity checks pass; they aren't placed on the board
and have no battle presence until a later `MobilizationAction` consumes them. The wire-level
"mobilization zone" has no board representation of its own — units simply exist nowhere on the
board between Purchase and Mobilization, which is behaviorally equivalent to sitting in an
off-board staging area.

### Code

- `engine/src/action/purchase/mod.rs` — `apply` (`state.pending_purchases = planned.pending`)
- `engine/src/action/mobilization/mod.rs` — `plan_unit_placements` / `plan_structure_placements` (consume `state.pending_purchases`, exact match, no leftovers → `PurchaseMismatch` / `StructurePurchaseMismatch`)
- Test: `engine/tests/purchase_mobilization.rs` — `full_turn_purchase_skip_moves_mobilize`

### Book

#### Reference 1 — p. 10

**Summary:** Place purchased units in the mobilization zone; you deploy them later in the turn, not right away.

**Exact quote:**

> Step 3: Place Units in the Mobilization Zone Place the purchased units in the mobilization zone on the game board. You cannot use these units right away, but you will deploy them later in the turn.

#### Reference 2 — p. 21

**Summary:** If you purchased new units, you must now move all of them from the mobilization zone to eligible spaces.

**Exact quote:**

> If you purchased new units, you must now move all of them from the mobilization zone on the game board to eligible spaces you have controlled since the start of your turn, with certain exceptions (see below).

## Repairing a damaged industrial complex happens during Purchase, at 1 IPC per point, effective immediately

**Fit:** match

### Engine

A repair order targets a territory/structure pair the current power controls right now (no
turn-start requirement — repair happens before any combat this turn, so "controls now" and
"controlled since turn start" coincide in practice). The repair amount must be positive and not
exceed current damage. Cost is 1 IPC per point, folded into the same total-cost check as units.
On success, `structures[territory].damage` is decremented by the repaired amount in the same
action that deducts the IPC — i.e. within the Purchase phase, immediately, not deferred to
Mobilization.

### Code

- `engine/src/action/purchase/mod.rs` — `plan_purchase` (repair ownership/amount validation), `apply` (`placement.damage -= *repair`, same transaction as the IPC deduction)
- `engine/src/domain/purchases.rs` — `StructureRepairs::total_cost` (1 IPC per damage point)
- `engine/src/domain/structure/mod.rs` — `StructureRepairReason` (`NotControlled`, `NoDamage`, `NoStructure`, `StructureMismatch`, `OverRepair`)
- `engine/src/action/purchase/error.rs` — `PurchaseError::InvalidStructureRepair`
- Tests: `engine/src/action/purchase/mod.rs` — `purchase_repairs_damaged_ic_immediately`, `purchase_rejects_over_repair`, `purchase_repairs_only_succeed_without_unit_capacity`

### Book

#### Reference 1 — p. 10

**Summary:** You can pay to remove industrial-complex damage; each point costs 1 IPC; repairs take effect immediately.

**Exact quote:**

> You can also pay to remove damage from industrial complexes that have been damaged (see "Strategic Bombing Raids", page 14). Each point of damage costs 1 IPC to remove. Repairs take effect immediately.

#### Reference 2 — p. 14

**Summary:** Cross-reference: the controlling player repairs bombing damage during their own Purchase Units phase.

**Exact quote:**

> your enemy must spend IPCs to repair them in order to restore those capabilities. Repairs can be made by one of the complexes' controlling player during his or her Purchase Units phase (see "Phase 1: Purchase units", page 10).

#### Reference 3 — p. 23

**Summary:** Damage chips are removed at 1 IPC each, paid for during the Purchase Units phase.

**Exact quote:**

> The plastic chips, each representing a damage point, can be removed at a cost of 1 IPC each. These repairs are paid for (and the chips are removed) during the Purchase Units phase of the turn.

## The book's over-purchase refund is a human-error mitigation; the engine correctly enforces the underlying constraint instead

**Fit:** match

### Engine

Step 1 says you may buy "as many units... as you... will have the ability to mobilize." Read
against a physical board game, that line has to do double duty: it's the rule, *and* it has to
tolerate a human miscounting, hence Phase 5's explicit fallback — if a player "inadvertently
purchased more units than you can actually mobilize due to production limitations," they return
the excess to the box for a refund. That fallback is a mitigation for human error, not a second
legal path the rule intends; a correctly-functioning agent (or engine) never needs it, because it
never miscounts in the first place. The right digital analog of "you may purchase units you will
have the ability to mobilize" is therefore a hard constraint enforced at purchase time, with no
refund path required — which is exactly what `axis-engine` does: Purchase validation computes a
deploy cap across every industrial complex the current power could mobilize from — each site's
`IPC value − damage (net of any repair in the same order)` — and rejects the whole order with
`ExceedsDeployCapacity` (and, for sea units specifically, `ExceedsSeaDeployCapacity`) before any
IPC is spent or any unit is placed. There is no purchase one can submit that later needs
correcting at Mobilization, so there being no "return units, refund IPC" path in
`MobilizationError` is the correct absence, not a missing feature.

This requires Purchase's two aggregate numbers (total capacity across *all* eligible complexes,
and sea-only capacity across the *coastal* subset) to actually guarantee a feasible per-complex
split later, and they do: land units can mobilize through any eligible complex, sea units only
through a coastal one, and new fighters always have an unconstrained land-placement fallback at
their own complex (so they impose no coastal requirement either, even when destined for a
carrier). Given that, any order with `sea_count ≤ sea_cap` and `total_count ≤ total_cap` is always
satisfiable: route sea demand into coastal sites up to `sea_cap` first (which fits, by
hypothesis), then the remaining capacity across *every* site — coastal leftovers plus every
non-coastal site — is at least the land demand, and land has no site restriction to violate. This
was confirmed empirically, not just by inspection: a throwaway integration test reproducing the
exact two-complex example once suspected as a gap here (two coastal ICs, capacity 3 each,
purchasing 6 destroyers) passed Purchase validation and then mobilized cleanly with the natural
3/3 split — there is no order that clears Purchase's caps and then gets stuck at Mobilization.

The `sea_and_land_placements_share_ic_production_cap` test cited below is not a counterexample to
this: it uses a *single* complex (capacity 3) and tries to mobilize 4 units (3 infantry + 1
destroyer) through it — a request that Purchase's own aggregate cap (3) would already have
rejected outright, independent of any multi-complex aggregation question. It bypasses `Purchase`
only for setup convenience, to isolate Mobilization's (separate, and separately correct) rule that
a single complex's capacity is shared between its own-territory land placements and its adjacent
sea placements — see "Per-complex mobilize cap is the territory's IPC value minus damage, shared
by its territory and adjacent sea zones" below, which that test actually belongs to.

### Code

- `engine/src/action/purchase/mod.rs` — `plan_purchase` (`unit_count > total_cap` → `ExceedsDeployCapacity`; `sea_count > sea_cap` → `ExceedsSeaDeployCapacity`)
- `engine/src/domain/structure/mod.rs` — `purchase_deploy_caps` (aggregate across `MobilizationSite::all_mobilization_sites`; land is unrestricted by site, sea is restricted to sites where `can_mobilize_sea` is true)
- `engine/src/action/mobilization/mod.rs` — `plan_unit_placements` (`count > site.capacity` → `MobilizationError::ExceedsMobilizeCapacity`, the per-complex enforcement that Purchase's aggregate caps are proven sufficient to never contradict)
- `engine/src/action/mobilization/error.rs` — `MobilizationError` variants (correctly has no "return for refund" variant, since no purchase can reach Mobilization already knowing it's infeasible)
- Tests: `engine/src/action/purchase/mod.rs` — `purchase_rejects_exceeding_deploy_capacity`, `purchase_allows_full_deploy_capacity`, `purchase_rejects_exceeding_sea_deploy_capacity`, `purchase_rejects_damage_reduced_capacity_without_repair`
- `engine/src/action/mobilization/mod.rs` — `sea_and_land_placements_share_ic_production_cap` (single-complex land+sea capacity sharing — belongs to the "shared by its territory and adjacent sea zones" rule below, not this one)

### Book

#### Reference 1 — p. 10

**Summary:** You may purchase units you can afford and will have the ability to mobilize.

**Exact quote:**

> You may purchase as many units of any type as you can afford and will have the ability to mobilize (see "Phase 5: Mobilize New Units", page 21) after making repairs to any damaged industrial complexes (see below).

#### Reference 2 — p. 21

**Summary:** If you accidentally bought more units than you can actually mobilize, return the excess to the box and get the IPCs back.

**Exact quote:**

> In the event that you inadvertently purchased more units than you can actually mobilize due to production limitations, you must return the over-purchased units to the box (your choice on which units), and the cost of the units is reimbursed to you.

## Mobilize only through your own industrial complexes, controlled since the start of your turn

**Fit:** match

### Engine

A factory is only eligible to mobilize from if the current power owns the territory right now
*and* has controlled it continuously since the start of the turn — this excludes complexes
captured earlier in the same turn. It also requires exact power ownership, not merely
same-alliance: a friendly power's complex is never eligible, no matter how long it's been under
friendly control. A complex purchased this turn (not yet in `state.structures`, only in a pending
structure order) is likewise never a mobilization site for that same action, since site discovery
reads the board's already-placed structures before the action's own structure placements are
applied.

Empirically verified: purchasing a new industrial complex and an infantry stack in the same
Purchase order, then trying to place both the new complex *and* the infantry (routed through that
same new complex) in one Mobilization action, is rejected with `NoMobilizeStructure` — the new
complex is simply not a recognized site yet when unit placements are checked. (Verified with a
throwaway test against this exact scenario; removed after confirming — not part of the permanent
test suite.)

### Code

- `engine/src/domain/structure/mod.rs` — `MobilizationSite::at_location` (`is_territory_owned_by` + `turn_history.controlled_at_turn_start` → `UnownedPlacement` / `NotControlledSinceTurnStart`)
- `engine/src/domain/structure/mod.rs` — `MobilizationSite::all_mobilization_sites` (reads `state.structures`, i.e. only complexes already on the board before this action)
- `engine/src/domain/turn_history.rs` — `controlled_at_turn_start` (exact power match, not alliance)
- `engine/src/action/mobilization/error.rs` — `MobilizationError::NoMobilizeStructure`, `UnownedPlacement`, `NotControlledSinceTurnStart`
- Test: `engine/tests/turn_history.rs` — `mobilization_rejects_ic_not_controlled_since_turn_start`

### Book

#### Reference 1 — p. 21

**Summary:** Move purchased units to spaces you've controlled since the start of your turn. You cannot use a complex captured or purchased this turn, and never one controlled by a friendly power.

**Exact quote:**

> If you purchased new units, you must now move all of them from the mobilization zone on the game board to eligible spaces you have controlled since the start of your turn, with certain exceptions (see below). You cannot use industrial complexes that you captured or purchased this turn. You can never use an industrial complex controlled by a friendly power.

#### Reference 2 — p. 23

**Summary:** You can't place new units at a friendly power's industrial complex, only one you controlled at the beginning of your turn.

**Exact quote:**

> You can't place your new units at an industrial complex owned by a friendly power. Even if you liberate a territory with an industrial complex in it, you can't use the complex; the friendly original controller can use it on his or her next turn. If you capture it, not liberate it, you can use it on your next turn. You can use an industrial complex that you controlled at the beginning of your turn.

#### Reference 3 — p. 23

**Summary:** Newly purchased combat units can only go on a territory you control that has an industrial complex; a new industrial complex can't be placed on a newly captured territory.

**Exact quote:**

> Factories: Industrial complexes are the point of entry for all purchased air, land, and sea units. Newly purchased industrial complexes can't be placed on newly captured territories. Newly purchased combat units can only be placed on a territory you control that has an industrial complex. All newly purchased units are placed on the map during the Mobilize New Units phase.

## Per-complex mobilize cap is the territory's IPC value minus damage, shared by its territory and adjacent sea zones

**Fit:** match

### Engine

Each eligible complex's mobilize capacity equals the resolved territory's IPC income value, minus
any current damage (damage net of a repair ordered in the same Purchase action, when checking the
Purchase-time aggregate cap; damage as actually recorded on the board, when checking the per-complex
cap at Mobilization). This is driven by the config-declared `StructureAbility::Mobilize { cap:
StructureCap::TerritoryIpc }` on the 1942 industrial complex, so the IPC-value tie is a rules-data
fact, not hardcoded. At Mobilization, the total unit count placed through a given complex — land
units at the complex's own territory *and* sea/carrier-borne units in any of its adjacent sea
zones, summed together — is checked against that one capacity figure per complex, matching the
book's explicit combined-cap example (3 units from Italy, land and/or in the Mediterranean sea
zone, not 3 in each).

A fully-damaged complex (damage ≥ IPC value) resolves to zero capacity, so no new units can
mobilize there until repaired; complexes are never otherwise destroyed or removed, consistent with
the book treating complexes as always-repairable rather than destructible.

### Code

- `engine/src/domain/structure/mod.rs` — `StructureStack::mobilize_capacity` (`cap.saturating_sub(self.damage)`)
- `engine/src/domain/catalog/defs.rs` — `mobilize_max_capacity` (`StructureCap::TerritoryIpc => territory_ipc`)
- `config/components/1942/base.json` — `rules.structures["0"].abilities` (`{"ability":"Mobilize","cap":"TerritoryIpc"}`)
- `engine/src/action/mobilization/mod.rs` — `plan_unit_placements` (sums all destinations under one `factory` before comparing to `site.capacity` → `ExceedsMobilizeCapacity`)
- Tests: `engine/src/action/mobilization/mod.rs` — `mobilization_rejects_exceeding_production_cap`, `mobilization_respects_damage_reduced_unit_cap`, `sea_and_land_placements_share_ic_production_cap`

### Book

#### Reference 1 — p. 21

**Summary:** Each complex can mobilize only as many units as its territory's IPC value, land and adjacent sea combined — e.g. 3 units from Italy, in Italy or sea zone 15.

**Exact quote:**

> For each industrial complex, you can mobilize only as many units as the IPC income value of the territory containing the industrial complex. This limit includes units mobilized in sea zones adjacent to the industrial complex. For example, the German player can mobilize 3 units from the Italy territory, either in the territory itself or in sea zone 15.

#### Reference 2 — p. 21

**Summary:** Each damage chip under a complex means one less new unit can mobilize there; complexes are never destroyed, but can be damaged enough that nothing can mobilize until repaired.

**Exact quote:**

> Each plastic chip (damage marker) under an industrial complex means one less new unit can enter the game at that industrial complex. Industrial complexes are never destroyed. They can be heavily damaged, however, and can be damaged to the point where they have at least as many damage markers as they have production ability. In this case, no new units can enter the game through that industrial complex until it's repaired.

#### Reference 3 — p. 23

**Summary:** Unit-profile repeats the damage rule: one chip = one less unit; total damage capped at twice the territory's IPC value.

**Exact quote:**

> Damaged Factories (industrial complexes): Bombers can damage industrial complexes directly. Plastic chips are placed under the targeted industrial complex. For each plastic chip that is under a given industrial complex, that complex can mobilize one less unit. Total damage to an industrial complex cannot exceed twice the IPC value of the territory on which the complex is located.

#### Reference 4 — p. 23

**Summary:** Industrial complexes can't be destroyed, only damaged to the point that nothing can mobilize until repaired.

**Exact quote:**

> Industrial complexes cannot be destroyed. They can be heavily damaged, however, and can be damaged to the point where they have at least as many damage markers as they have production capacity. In this case, no new units can enter the game through that complex until it is repaired.

## New sea units may enter an adjacent hostile sea zone; no combat results

**Fit:** match

### Engine

A sea destination for mobilization only needs to be adjacent to the producing complex's
territory — there is no friendliness/hostility check at all. The placement is a direct board
addition with no battle side-effect, so an enemy-occupied sea zone accepts the new unit exactly as
a friendly one would, and nothing resembling combat is triggered (Conduct Combat for this turn has
already resolved by the time Mobilization runs).

### Code

- `engine/src/action/mobilization/mod.rs` — `valid_mobilize_destination` (`destination.kind == Sea && board.is_adjacent(factory, destination)`, no hostility check)
- `engine/src/action/mobilization/mod.rs` — `apply` (`state.board.add_stack(...)`, no combat state touched)
- Test: `engine/src/action/mobilization/mod.rs` — `mobilizes_sea_unit_into_adjacent_sea_zone`

### Book

#### Reference 1 — p. 21

**Summary:** New sea units can be placed into a sea zone adjacent to an eligible complex, even a hostile one; no combat occurs because Conduct Combat is already over.

**Exact quote:**

> Place sea units only in sea zones adjacent to territories containing eligible industrial complexes. New sea units can enter play even in a hostile sea zone. No combat occurs because the Conduct Combat phase is over.

## New fighters land at the complex's territory or on your own carrier, including in a hostile sea

**Fit:** match

### Engine

A fighter mobilized to the complex's own land territory needs nothing special. A fighter
mobilized to an adjacent sea zone must find deck space on a carrier owned by the *exact same
power* (`CarrierStowPolicy::OwnPower`, stricter than the alliance-wide policy used for ordinary
movement/landing) — an allied carrier, however much spare capacity it has, is never eligible. The
carrier may be an existing one already on the board or one being mobilized in the very same
action (planning collects all placements for a destination before committing, so a new carrier
and its new cargo land together). Lacking deck space on any eligible carrier is rejected with
`NoSeaLanding`, whether the shortfall is because no own carrier exists, an own carrier is already
full, or only an ally's carrier has room.

### Code

- `engine/src/action/movement/air_carrier.rs` — `CarrierStowPolicy::OwnPower` (`carrier.power == aircraft.power`, vs. `Allied` used elsewhere for movement-phase landing)
- `engine/src/action/mobilization/mod.rs` — `validate_sea_air_landing` (planning-time check), `apply` (actual stow, same policy)
- `engine/src/action/mobilization/error.rs` — `MobilizationError::NoSeaLanding`
- Tests: `engine/src/action/mobilization/mod.rs` — `mobilizes_fighter_onto_existing_carrier`, `mobilizes_fighter_onto_newly_placed_carrier`, `rejects_fighter_mobilized_without_carrier_space`, `rejects_fighter_mobilized_onto_ally_carrier_only`, `rejects_fighter_when_own_carrier_full_even_if_ally_has_room`, `mobilizes_fighter_onto_own_carrier_not_ally`

### Book

#### Reference 1 — p. 21

**Summary:** Place fighters in a territory with your own eligible complex, or on your own carrier (new or existing) in an adjacent sea zone, even a hostile one — never on a friendly power's carrier.

**Exact quote:**

> Place fighters into territories containing an industrial complex controlled by your power from the start of your turn, or on an aircraft carrier owned by your power in a sea zone (even a hostile one) adjacent to a territory with such an industrial complex. The aircraft carrier may be either a new one currently being mobilized, or an existing one already in place. You cannot place a new fighter on a carrier owned by a friendly power.

## Land units and bombers may be placed only in the complex's own territory, never into the sea or onto a transport

**Fit:** match

### Engine

Mobilization's destination check (`valid_mobilize_destination`) permits any unit type to target
an adjacent sea zone, but a non-air unit landing in a sea-kind territory is caught by the general
board-placement domain check, which only allows `Land`-domain units on `Land`-kind territories —
there is no transport-cargo special case analogous to the carrier-stow path used for air units, so
a land unit routed toward a sea destination is rejected outright (`DomainMismatch`), regardless of
whether a transport happens to be present there. Bombers are air-domain, so they pass the board's
domain check for a sea destination, but the only carve-out mobilization offers air units is
stowing onto a carrier matching the unit via the catalog's cargo filter — and in the 1942 catalog,
only the fighter unit id is listed in the carrier's cargo filter, so a bomber routed to a sea
destination fails to stow on any carrier and is rejected with `NoSeaLanding`, leaving the
complex's own land territory as the only destination that actually succeeds for a bomber. Neither
path is covered by a dedicated test; the behavior falls out of the general domain/cargo-filter
machinery described above.

### Code

- `engine/src/domain/stack/placed.rs` — `PlacedUnitStacks::merge` (`domain.allowed_on(territory.kind)` → `DomainMismatch`)
- `engine/src/domain/api/impls/mod.rs` — `UnitDomain::allowed_on` (`Land` only on `Land`, `Sea` only on `Sea`, `Air` on either)
- `engine/src/action/mobilization/mod.rs` — `validate_sea_air_landing` / `apply` (air-only carve-out for sea destinations; non-air stacks never get the carrier-stow path)
- `config/components/1942/base.json` — `rules.units["9"].abilities` (carrier `Cargo` filter `Include: [4]`, unit id 4 being the fighter; the bomber, unit id 5, is not included)
- Test: `engine/src/action/mobilization/mod.rs` — `rejects_land_placement_away_from_producing_ic` (land unit rejected off-territory; doesn't specifically exercise the sea/transport case)

### Book

#### Reference 1 — p. 21

**Summary:** Land units and bombers go only in a territory with an eligible complex; land units can never enter play already loaded on a transport.

**Exact quote:**

> Place land units and bombers only in territories containing eligible industrial complexes. Land units cannot enter play on transports.

## A new industrial complex needs a turn-start-controlled territory with income value at least 1, one per territory

**Fit:** match

### Engine

Placing a newly purchased industrial-complex structure checks, in order: the territory is land
(not sea), its IPC income value is at least 1, no structure already sits there (including one
planned earlier in the same action), the current power controls it, and has controlled it
continuously since the start of the turn. All five checks have distinct error variants.

### Code

- `engine/src/domain/structure/mod.rs` — `validate_new_ic_placement` (kind/income/duplicate/ownership/turn-start checks)
- `engine/src/action/mobilization/mod.rs` — `plan_structure_placements` (duplicate-within-action check, exact match against pending structure purchases)
- `engine/src/action/mobilization/error.rs` — `MobilizationError::InvalidStructurePlacement`
- Test: `engine/tests/purchase_mobilization.rs` — `purchase_structure_and_mobilize_on_eligible_territory`

### Book

#### Reference 1 — p. 21

**Summary:** Place a new industrial complex only in a territory you've controlled since the start of your turn, with income value at least 1; never more than one per territory.

**Exact quote:**

> Place new industrial complexes in any territory that you have controlled since the start of your turn and that has an income value of at least 1. You cannot have more than one industrial complex per territory.

## A captured or liberated industrial complex becomes usable on its controller's own next turn

**Fit:** match

### Engine

This falls out of the same turn-start-control check used for every other mobilization-site rule,
with no special-casing needed: a complex you capture this turn is controlled by you, but not since
the start of *this* turn, so it's ineligible now and becomes eligible starting with your next
turn (once "controlled since the start of your turn" is true for the first time). A complex you
liberate reverts to the original friendly controller's ownership immediately on capture
resolution; since it's never *your* territory, it's never a site for you regardless of timing —
and for the original controller, it becomes usable starting with *their* next turn, by the same
mechanism, once it has been theirs since the start of one of their own turns.

### Code

- `engine/src/domain/structure/mod.rs` — `MobilizationSite::at_location` (`is_territory_owned_by` + `controlled_at_turn_start`, the single mechanism behind both captured- and liberated-complex timing)
- `engine/src/action/combat/decision.rs` — `capture_territory` (liberation reverts a friendly original controller's ownership; conquest assigns ownership to the active power) — combat/liberation mechanics are otherwise out of this audit's scope (see Notes)
- `engine/src/domain/turn_history.rs` — `controlled_at_turn_start` (turn-start ownership snapshot)
- Test: `engine/tests/turn_history.rs` — `mobilization_rejects_ic_not_controlled_since_turn_start` (exercises the captured-this-turn case directly; the liberated-complex-to-original-controller timing is not separately exercised by a dedicated test, resting on the same general mechanism)

### Book

#### Reference 1 — p. 18

**Summary:** Capturing a territory with an industrial complex gives it to your side, but you cannot mobilize new units there until your next turn.

**Exact quote:**

> An industrial complex located in the captured territory now belongs to your side (see "Liberating a Territory", page 19). If you capture an industrial complex, you cannot mobilize new units there until your next turn. Any damage previously inflicted on an industrial complex remains in place until it is repaired.

#### Reference 2 — p. 19

**Summary:** Liberating a territory reverts any industrial complex there to the original controller.

**Exact quote:**

> If you capture a territory that was originally controlled by another member of your side, you "liberate" the territory. You do not take control of it; instead, the original controller regains the territory and the national production level is adjusted. Any industrial complex in that territory reverts to the original controller of the territory.

#### Reference 3 — p. 23

**Summary:** You can't use a liberated complex at all — the friendly original controller uses it on their own next turn. A captured (not liberated) complex is usable on your next turn.

**Exact quote:**

> You can't place your new units at an industrial complex owned by a friendly power. Even if you liberate a territory with an industrial complex in it, you can't use the complex; the friendly original controller can use it on his or her next turn. If you capture it, not liberate it, you can use it on your next turn. You can use an industrial complex that you controlled at the beginning of your turn.

#### Reference 4 — p. 23

**Summary:** Unit-profile restates capture timing: the capturing player can use a captured complex starting the turn after capture; damage markers carry over.

**Exact quote:**

> Subject to Capture: If a territory is captured, an industrial complex there is also captured. The capturing player can use it on the turn after it is captured, but any existing damage markers (chips) remain under the industrial complex.

---

## Notes

- Quotes are from a `pdftotext -layout` extract of the printed 1942 2e rulebook
  (`/tmp/aa1942.txt` and the per-page files under
  `.../scratchpad/rulebook_pages/page_NN.txt` at generation time).
- Scope was pages 10 and 21 (Purchase Units / Mobilize New Units), plus cross-references on pages
  7, 14, 18, and 23 that this audit's task explicitly called for. Page 7's plastic-chips /
  national-production-chart material is general bookkeeping flavor already covered by
  `rulebook-audit-1942/victory-conditions-economy.md` and is not repeated here.
- Strategic Bombing Raid mechanics proper (how damage is inflicted, antiaircraft defense, escort/
  interceptor combat) belong to page 14 and are out of this audit's scope; only the repair
  *purchase* mechanic (cost, timing, immediacy) was verified here, per the task's instruction not
  to re-derive SBR mechanics.
- Liberation/capture mechanics in general (who regains a territory, capital-capture IPC theft,
  the capital-held power skipping phases) are the territory-status/liberation audit's subject;
  this file only verified the narrow slice of that mechanism that governs *when a complex becomes
  mobilizable* for the capturing power vs. the liberated original controller.
- The Order of Play / turn-phase sequence (Purchase → Combat Move → Conduct Combat → Noncombat
  Move → Mobilize → Collect Income) and Collect Income itself are not Purchase or Mobilize
  mechanics and were left to whichever audit covers turn structure and income.
- One behavior was verified empirically rather than from a pre-existing test: that a newly
  purchased industrial complex cannot be used to mobilize units in the same Mobilization action
  that places it (`NoMobilizeStructure`). A throwaway integration test was written against a
  purpose-built two-territory config to confirm this, run successfully, and then deleted; it is
  not part of the committed test suite. No product code was modified for this audit.
- `engine/Cargo.toml` shows as modified in the working tree solely because other agents running
  this same parallelized audit registered their own scratch test files there; this audit neither
  made nor relies on that change.
- **Correction (post-review):** the first rule in this file originally carried `Fit: partial`,
  on the reasoning that the book's over-purchase refund describes a legal path the engine
  doesn't implement. On review, that read the refund as a second rule rather than as the
  physical game's mitigation for a human miscount of a single hard constraint — software that
  never miscounts needs no refund path, so enforcing the constraint up front (as the engine
  does) *is* the correct implementation, not a partial one. The review also re-examined the
  "genuine gap" this file originally claimed (that Purchase's aggregate caps could pass an order
  that Mobilization's per-complex cap would then reject) and found it unsupported: the two
  aggregate numbers Purchase checks are mathematically sufficient to guarantee a feasible
  per-complex split always exists, given how land/sea mobilization eligibility actually works in
  this engine, and the specific two-complex example originally cited was verified empirically
  (via a throwaway test, since deleted) to purchase *and* mobilize cleanly with no error. The
  cited `sea_and_land_placements_share_ic_production_cap` test was also re-attributed — it tests
  a single complex's land/sea capacity sharing (a different, correctly-matched rule in this same
  file), not a multi-complex aggregate/per-complex mismatch.
