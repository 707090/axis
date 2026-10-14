# Unit profiles: land units and antiaircraft artillery in 1942 Second Edition

Durable write-up of the start of the "Unit Profiles" section (pp. 23–24: the section's framing
paragraph, Industrial Complexes, and the Land Units block through Infantry, Artillery, Tanks, and
Antiaircraft Artillery) against the `axis-engine` rules engine. Tanks' Blitz mechanic and the
infantry/artillery capture-eligibility rule are covered in depth, by name, in the territory-status
survey and are only cross-referenced here — see `## Notes`. Strategic-bombing-raid mechanics
(Industrial Complexes' own built-in air defense, and AAA's explicit non-participation in it) are
covered by the Strategic Bombing Raids audit and are likewise only cross-referenced.

| | |
| --- | --- |
| Edition | Axis & Allies 1942 Second Edition (printed rulebook) |
| Engine baseline | `cc2cd119d39f64ac4d2f8183834d8b6da5efc429` |
| Rules | 10 (9 match, 1 partial) |
| Book references | 20 |
| Pages | 23, 24 (with supporting cross-page citations from 16) |

Each rule has:

- **Engine** — how `axis-engine` implements it.
- **Code** — indexed paths / symbols.
- **Book** — for each printed reference: a short **Summary** (paraphrase) plus an **Exact quote**
  (verbatim from the rulebook text extract; whitespace normalized from PDF extraction).

## Contents

- [Unit profiles give cost/attack/defense/move; only land units capture territories](#unit-profiles-give-costattackdefensemove-only-land-units-capture-territories)
- [Industrial Complex: cost 15, cannot attack, defend, or move, and cannot be transported](#industrial-complex-cost-15-cannot-attack-defend-or-move-and-cannot-be-transported)
- [Infantry: cost 3, attack 1 (2 when supported by artillery), defense 2, move 1](#infantry-cost-3-attack-1-2-when-supported-by-artillery-defense-2-move-1)
- [Artillery: cost 4, attack 2, defense 2, move 1, and supports infantry one-for-one on offense only](#artillery-cost-4-attack-2-defense-2-move-1-and-supports-infantry-one-for-one-on-offense-only)
- [Tanks: cost 6, attack 3, defense 3, move 2](#tanks-cost-6-attack-3-defense-3-move-2)
- [Antiaircraft Artillery: cost 5, attack —, defense is Air Defense only, move 1](#antiaircraft-artillery-cost-5-attack--defense-is-air-defense-only-move-1)
- [AAA has no combat value: it cannot fire in the defending-units-fire step, but can be taken as a casualty](#aaa-has-no-combat-value-it-cannot-fire-in-the-defending-units-fire-step-but-can-be-taken-as-a-casualty)
- [AAA can move only in Noncombat Move, except riding as cargo loaded on a prior turn](#aaa-can-move-only-in-noncombat-move-except-riding-as-cargo-loaded-on-a-prior-turn)
- [AAA-only defense is auto-destroyed after firing — unless the attack is air-only, where a survivor is required](#aaa-only-defense-is-auto-destroyed-after-firing--unless-the-attack-is-air-only-where-a-survivor-is-required)
- [Air Defense: AAA fires only at attacking air, once before round 1, up to 3 shots per gun capped by attacker air count, "1" is a hit](#air-defense-aaa-fires-only-at-attacking-air-once-before-round-1-up-to-3-shots-per-gun-capped-by-attacker-air-count-1-is-a-hit)

## Unit profiles give cost/attack/defense/move; only land units capture territories

**Fit:** match (cross-reference only for the capture rule — ownership is the territory-status
survey's "Only surviving land units capture a hostile territory" grouping)

### Engine

Every catalog unit carries exactly these four stats (`attack`/`defense`/`movement`/`cost`), and a
unit with no combat value simply has `attack: 0, defense: 0` rather than a different field shape —
there is no separate "—" representation; the rulebook's em dash for Industrial Complexes and AAA's
attack value is rendered in-engine as an ordinary numeric 0 (for AAA) or as the complete absence of
combat stats on a `Structure`, which has no attack/defense/move fields at all (Industrial Complex).
Capture eligibility (infantry/artillery/tanks, not AAA) is implemented via `UnitDomain::Land` rather
than an explicit unit-id allowlist; that is equivalent in the 1942 catalog because AAA is the only
other land-domain unit and it cannot be a Combat Move participant (see the Limited Move grouping
below), so it can never be present as a surviving attacker when a territory is concluded. This
equivalence, and the capture mechanic itself, are owned by the territory-status survey's "Only
surviving land units capture a hostile territory" grouping; this document does not re-derive it.

### Code

- `config/components/1942/base.json` — `rules.units.*.stats` (`attack`/`defense`/`movement`/`cost`), one map entry per unit
- `openapi/schemas/game_config/catalogs/Structure.yaml` — `Structure` has only `cost` and `abilities`, no attack/defense/move
- `engine/src/action/transition.rs` — `end_battle` captures when an attacking `UnitDomain::Land` unit survives and no defenders remain (ownership: territory-status survey)

### Book

#### Reference 1 — p. 23

**Summary:** The Unit Profiles section gives, for each unit, its IPC cost, attack and defense
values, and move value (territories/sea zones it can move), plus unit characteristics summarized
below the stat block.

**Exact quote:**

> This section provides detailed information for each unit in the game. Each entry provides a quick statistical reference about that unit’s cost in IPCs, its attack and defense values, and the number of territories or sea zones it can move. Each unit type also has unit characteristics, which are summarized below these statistics.

#### Reference 2 — p. 23

**Summary:** Infantry, artillery, tanks, and antiaircraft artillery can attack and defend only in
territories (not sea zones). Only infantry, artillery, and tanks can capture hostile territories.
Land units can be carried by transports.

**Exact quote:**

> LAND UNITS
> Infantry, artillery, tanks, and antiaircraft artillery can attack and defend only in territories. Only infantry, artillery, and tanks can capture hostile territories. Land units can be carried by transports.

## Industrial Complex: cost 15, cannot attack, defend, or move, and cannot be transported

**Fit:** match

### Engine

Industrial Complex is a `Structure`, not a `Unit` — a completely separate catalog ID space with its
own wire type that has only `cost` and `abilities` fields (`Mobilize`, `BombingTarget`); there is no
attack, defense, or movement field to set to zero or omit, so "cannot attack, defend, or move" holds
by construction rather than by a runtime check. Its only "defense" is the `BombingTarget` ability's
built-in strategic-bombing die roll, which is owned by the Strategic Bombing Raids audit (not
reproduced here). "Cannot be transported" likewise holds by construction: every `Cargo` ability's
`targets` filter is expressed over `UnitId`s, and a `Structure` is never addressable as cargo — there
is no code path anywhere in `engine/src/action/movement/load.rs` that accepts a `StructureId`.

### Code

- `config/components/1942/base.json` — `rules.structures["0"]` = `{cost: 15, abilities: [Mobilize{cap: TerritoryIpc}, BombingTarget{max_damage: DoubleTerritoryIpc}]}`
- `openapi/schemas/game_config/catalogs/Structure.yaml` — `required: [cost, abilities]`, no combat/movement fields
- `openapi/schemas/game_config/catalogs/StructureAbility.yaml` — `oneOf: [StructureAbilityMobilize, StructureAbilityBombingTarget]`
- `engine/src/domain/structure/mod.rs` — `StructureStack` (no attack/defense/move; `is_bombing_target`, `mobilize_capacity` only)
- `engine/src/action/movement/load.rs` — cargo filters are `UnitId`-scoped only; no `StructureId` cargo path exists

### Book

#### Reference 1 — p. 23

**Summary:** Industrial Complex costs 15, cannot attack, cannot move, and its only "defense" is the
Air Defense antiaircraft ability (against strategic bombing).

**Exact quote:**

> INDUSTRIAL COMPLEXES (Cardboard Counter)
> Cost: 15
> Attack: —
> Defense: (Air Defense antiaircraft ability)
> Move: —

#### Reference 2 — p. 23

**Summary:** An industrial complex cannot attack, defend, or move. It cannot be transported. It is
not placed on the battle strip.

**Exact quote:**

> Cannot Attack, Defend, or Move: An industrial complex cannot attack, defend, or move. It cannot be transported. It is not placed on the battle strip.

#### Reference 3 — p. 23 (cross-reference only — ownership is the Strategic Bombing Raids audit)

**Summary:** Industrial complexes have their own built-in air defense against strategic bombing: the
controlling player rolls one die per attacking bomber, and each "1" eliminates one bomber.

**Exact quote:**

> Air Defense: Industrial complexes can defend against a strategic bombing raid. Before bombers can attack a targeted industrial complex, they will be fired on by the built-in air defenses of the industrial complex. The industrial complex’s controlling player rolls a die for each attacking bomber. Each roll of “1” scores a hit and eliminates one bomber.

## Infantry: cost 3, attack 1 (2 when supported by artillery), defense 2, move 1

**Fit:** match

### Engine

Infantry's base stats are stored directly in the catalog; its attack value is boosted only by a
live `Support` ability targeting it (owned by Artillery's entry below), never by its own stats
changing. With no supporting artillery present, infantry attacks at its catalog base value of 1.

### Code

- `config/components/1942/base.json` — `rules.units["0"].stats` = `{attack: 1, defense: 2, movement: 1, cost: 3}`, `domain: Land`, no abilities of its own
- `engine/src/domain/catalog/test.rs` — `UNIT_INFANTRY` test fixture: `CombatStats::new(1, 2, 1, 3)`

### Book

#### Reference 1 — p. 23

**Summary:** Infantry costs 3, attacks at 1 (2 when supported by artillery), defends at 2, and
moves 1.

**Exact quote:**

> Infantry
> Cost: 3
> Attack: 1 (2 when supported by artillery)
> Defense: 2
> Move: 1

## Artillery: cost 4, attack 2, defense 2, move 1, and supports infantry one-for-one on offense only

**Fit:** match

### Engine

Artillery's base stats are stored directly in the catalog (attack 2, defense 2, move 1, cost 4).
Its `Support` ability targets Infantry (`UnitId 0`) with `stat: Attack`, `bonus: 1`, and
`capacity_per_supporter: 1` — one artillery unit supplies exactly one bonus "slot." Support
assignment (`support_roll_segments`) builds a capacity pool of `artillery_count × 1`, then walks the
matching infantry stack claiming up to that many physical units (`available.min(capacity)`), so each
artillery grants its bonus to exactly one infantry unit with no double-counting: two artillery
supporting five infantry claims exactly two of the five (book's own worked example), leaving the
remaining three to roll at their unsupported base attack of 1 — this is covered by an existing
engine test (`two_artillery_support_two_infantry`) that reproduces the book's "two artillery, five
infantry" example verbatim and asserts exactly two infantry get the `(count: 2, bonus: 1)` segment.
The `Support` ability's `stat` is `Attack` only, so when `support_roll_segments` is called for the
`Defender` side (`want_stat = Defense`), the ability never matches and no infantry get a bonus —
confirmed by the existing `support_does_not_apply_on_defense` test. Both of these are pre-existing,
passing tests; this audit did not need to add new coverage for the pairing math, only to confirm
upstream reasoning against the actual algorithm (`engine/src/domain/combat/mod.rs`) rather than
assume it from the ability declaration alone.

### Code

- `config/components/1942/base.json` — `rules.units["1"].stats` = `{attack: 2, defense: 2, movement: 1, cost: 4}`; `abilities: [{Support, stat: Attack, bonus: 1, capacity_per_supporter: 1, targets: {Include: [0]}}]`
- `engine/src/domain/combat/mod.rs` — `support_roll_segments` (capacity = `count × capacity_per_supporter`; one-for-one claim against the target stack, no double-counting)
- `engine/src/domain/combat/mod.rs` — `roll_side` (adds `support.bonus` to the matched segment's base attack; unsupported remainder rolls at base)
- `engine/src/domain/combat/mod.rs` tests — `artillery_supports_one_infantry_on_attack`, `two_artillery_support_two_infantry` (reproduces the book's 2-artillery/5-infantry example: 2 infantry get `(2, bonus 1)`, the other 3 are unsupported), `support_does_not_apply_on_defense`

### Book

#### Reference 1 — p. 24

**Summary:** Artillery costs 4, attacks at 2, defends at 2, and moves 1.

**Exact quote:**

> Artillery
> Cost: 4
> Attack: 2
> Defense: 2
> Move: 1

#### Reference 2 — p. 24

**Summary:** Artillery supports infantry attacking alongside it, raising the infantry's attack to
2, matched one-for-one; artillery does not support infantry on defense.

**Exact quote:**

> Supports Infantry: When an infantry attacks along with an artillery, the infantry’s attack increases to 2. Each infantry must be matched one-for-one with a supporting artillery unit. Artillery does not support infantry on defense.

#### Reference 3 — p. 23 (same rule, stated from infantry's side)

**Summary:** Infantry supported by artillery attacks at 2, matched one-for-one; excess unmatched
infantry still attack at 1 (worked example: two artillery and five infantry → two infantry at 2,
three at 1). Infantry are not supported by artillery on defense.

**Exact quote:**

> Supported by Artillery: When an infantry attacks along with an artillery, the infantry’s attack increases to 2. Each infantry must be matched one-for-one with a supporting artillery unit. If your infantry outnumber your artillery, the excess infantry units still have an attack of 1. For example, if you attack with two artillery and five infantry, two of your infantry have an attack of 2 and the rest have an attack of 1. Infantry are not supported by artillery on defense.

## Tanks: cost 6, attack 3, defense 3, move 2

**Fit:** match (base stat block only — Blitz mechanic ownership is the territory-status survey)

### Engine

Tank's base stats are stored directly in the catalog (attack 3, defense 3, move 2, cost 6), with a
`Blitz` ability tag. The Blitz mechanic itself — moving through an unoccupied hostile territory as
the first leg of Combat Move, taking control of it immediately, and being allowed to end the whole
move in a friendly or hostile territory, including back where it started — is implemented and
audited in depth under the territory-status survey's "Tanks may blitz an unoccupied hostile
territory" grouping (`engine/src/action/movement/path.rs::is_blitzable_territory`,
`engine/src/action/movement/combat.rs::plan_assault_moves`,
`engine/src/action/movement/commit.rs::capture_territory`); this document only confirms the stat
block and that the ability tag is correctly attached, not the mechanic.

### Code

- `config/components/1942/base.json` — `rules.units["2"].stats` = `{attack: 3, defense: 3, movement: 2, cost: 6}`, `abilities: [{Blitz}]`
- `engine/src/domain/catalog/test.rs` — `UNIT_TANK` test fixture: `CombatStats::new(3, 3, 2, 6)`, `UnitAbilityTag::Blitz`
- Blitz mechanic — owned by the territory-status survey's "Tanks may blitz an unoccupied hostile territory" grouping (`engine/src/action/movement/path.rs`, `combat.rs`, `commit.rs`); not re-audited here

### Book

#### Reference 1 — p. 24

**Summary:** Tanks cost 6, attack at 3, defend at 3, and move 2.

**Exact quote:**

> Tanks
> Cost: 6
> Attack: 3
> Defense: 3
> Move: 2

#### Reference 2 — p. 24 (Blitz text itself — cross-reference only, see territory-status survey)

**Summary:** Tanks can blitz through an unoccupied hostile territory as the first part of a
two-space Combat Move, ending in a friendly or hostile territory (even the space they started in);
a tank may not blitz through a territory containing an enemy unit, including an enemy AAA or
industrial complex.

**Exact quote:**

> Blitz: Tanks can “blitz” by moving through an unoccupied hostile territory as the first part of a two-space move that can end in a friendly or hostile territory. This complete move must occur during the Combat Move phase. By blitzing, the tank establishes control of the first territory before it moves to the next. The second territory can be friendly or hostile, or even the space the tank came from. A tank may not blitz through a territory that contains an enemy unit, even if the unit is an antiaircraft artillery or industrial complex.

## Antiaircraft Artillery: cost 5, attack —, defense is Air Defense only, move 1

**Fit:** match

### Engine

AAA's catalog stats are the literal numeric values `attack: 0, defense: 0, movement: 1, cost: 5` —
the rulebook's "—" and "(Air Defense antiaircraft ability)" for attack/defense are not a distinct
representation in the data model; they are exactly a 0/0 combat profile plus the `AntiAircraft`
ability tag that drives the separate Air Defense fire mechanic (below) and the `NoCombatMovement`
tag that drives the Limited Move restriction (below).

### Code

- `config/components/1942/base.json` — `rules.units["3"].stats` = `{attack: 0, defense: 0, movement: 1, cost: 5}`; `abilities: [{AntiAircraft}, {NoCombatMovement}]`
- `engine/src/domain/catalog/test.rs` — `UNIT_AAA` test fixture: `CombatStats::new(0, 0, 1, 5)`, `UnitAbilityTag::AntiAircraft` + `UnitAbilityTag::NoCombatMovement`

### Book

#### Reference 1 — p. 24

**Summary:** Antiaircraft artillery costs 5, has no attack value, defends only via the Air Defense
antiaircraft ability, and moves 1.

**Exact quote:**

> Antiaircraft Artillery
> Cost: 5
> Attack: —
> Defense: (Air Defense antiaircraft ability)
> Move: 1

## AAA has no combat value: it cannot fire in the defending-units-fire step, but can be taken as a casualty

**Fit:** match

### Engine

AAA's literal attack/defense stats are both 0, so it contributes nothing when the engine computes
ordinary round-by-round hits for either side (`roll_side`/`execute_general_combat`) — this achieves
"cannot fire in the defending units fire step" without needing a separate exemption flag, since a
0-value roll never scores a hit under the normal attack/defense-threshold dice rule. It is still an
ordinary member of the defending stack set for casualty-selection purposes in both the normal
casualty step and the dedicated AAA-casualty step, so the attacker (or, for the AAA's own fire,
itself for air casualties) can select it as a casualty like any other unit; "AAA units may never
attack" follows from its `NoCombatMovement` ability making it impossible for it to ever be present
as a Combat Move participant (see the Limited Move grouping below), not from a separate "can't
attack" flag.

### Code

- `config/components/1942/base.json` — AAA `stats.attack = 0`, `stats.defense = 0`
- `engine/src/domain/combat/mod.rs` — `roll_side` (0-value base attack/defense never rolls a hit)
- `engine/src/action/combat/casualties/*` — AAA stacks participate in ordinary casualty selection like any defender
- `engine/src/action/movement/path.rs`, `travel_search.rs`, `combat.rs` — `NoCombatMovement` rejects AAA from Combat Move (so it can never attack)

### Book

#### Reference 1 — p. 24

**Summary:** AAA can defend (alone or with other units) but has a combat value of 0, so it cannot
fire in the defending-units-fire step; it can still be taken as a casualty. AAA units may never
attack.

**Exact quote:**

> No Combat Value: Even though an antiaircraft artillery (AAA) unit can defend, either alone or with other units, it has a combat value of 0. This means that an AAA unit cannot fire in the defending units fire step. It can, however, be taken as a casualty. [...] AAA units may never attack.

#### Reference 2 — p. 16 (General Combat Sequence — supporting context)

**Summary:** AAA and transports have no combat value and are not placed on the battle strip; they
are placed beside it and are still battle participants eligible to be taken as casualties.

**Exact quote:**

> Antiaircraft artillery units and transports have no combat value and are not represented on the battle strip. Place these units beside the battle strip, as they are still participants in the battle and may be taken as casualties.

## AAA can move only in Noncombat Move, except riding as cargo loaded on a prior turn

**Fit:** match

### Engine

The `NoCombatMovement` ability tag is checked everywhere a unit could become a Combat Move
participant: pathing/travel-search reject it outright as a combat-move mover, and loading rejects it
as new cargo during Combat Move (`validate_load_step`). None of those checks fire against a stack
that is already aboard a transport from an earlier turn and simply rides along while the transport
itself travels during Combat Move — the restriction is on becoming a new Combat Move mover or being
newly loaded during Combat Move, not on existing cargo along for the ride, matching "other than
being carried on a transport if the unit was loaded on a prior turn" precisely. The same ability
also blocks a Combat-Move *unload* of such cargo (`validate_unload_step`), so a transport bridging in
Combat Move cannot drop off prior-turn-loaded AAA mid-move either — only Noncombat Move unloading is
available to it, which matches Limited Move's framing that Noncombat Move is this unit's only normal
movement phase.

### Code

- `engine/src/action/movement/travel_search.rs` — `TurnPhase::CombatMove => !stack.unit...has_ability(NoCombatMovement)`
- `engine/src/action/movement/path.rs` — Combat Move rejects `NoCombatMovement` movers
- `engine/src/action/movement/combat.rs` — `MovementError::NoCombatMovement` returned for a Combat Move participant with the tag
- `engine/src/action/movement/load.rs` — `validate_load_step` rejects **new** Combat-Move loading of `NoCombatMovement` cargo; `validate_unload_step` rejects Combat-Move **unloading** of it too (prior-turn cargo rides through untouched, but can't be newly loaded or dropped off mid-Combat-Move)
- `engine/src/action/movement/load.rs` tests — three `NoCombatMovement` rejection cases (lines ~594, 619, 642) for AAA specifically

### Book

#### Reference 1 — p. 24

**Summary:** AAA can normally move only during Noncombat Move. It cannot move during Combat Move,
except as cargo already loaded on a transport from a prior turn.

**Exact quote:**

> Limited Move: Normally this unit can be moved only during the Noncombat Move phase. An antiaircraft artillery unit cannot move during the Combat Move phase (other than being carried on a transport if the unit was loaded on a prior turn).

#### Reference 2 — p. 23 (same restriction, stated in the land-units framing — cross-reference only, ownership is territory-status survey)

**Summary:** Noncombat Move is the only phase in which antiaircraft artillery units can move.

**Exact quote:**

> Note, this is the only phase in which antiaircraft artillery units can move.

## AAA-only defense is auto-destroyed after firing — unless the attack is air-only, where a survivor is required

**Fit:** partial

### Engine

The book states one rule with a carve-out: a territory defended only by AAA (no other combat units)
is auto-resolved — AAA fires at any attacking air, then is unconditionally removed, no round of
normal combat needed (p. 16: "no actual combat is necessary... skip to step 7"). The one exception is
when the *attacker* is air-only: then the AAA's destruction is conditioned on at least one attacking
air unit surviving the Air Defense fire (p. 24). This audit verified both halves empirically
(scratch tests against the live engine, described below and then deleted) rather than reading the
code and assuming correctness, per the task's instruction — the conditional is exactly the kind of
boolean that is easy to get backwards or to leave only half-implemented.

**Land-only attack (no attacking air) against an AAA-only territory — correct, matches the book.**
`GameState::pending_battles` classifies this as a *trivial* pending battle
(`is_trivial_land_takeover` → `land_step_is_trivial`, which requires attacking land present and
**no** attacking air at all), and `resolve_trivial_battle`/`destroy_defending_aaa` unconditionally
removes the AAA and captures the territory with no dice, no UI step, and no possibility of retreat.
This exact scenario has a pre-existing, passing engine test
(`engine/tests/trivial_pending_battles.rs::aaa_only_without_air_auto_captures_and_destroys_aaa`).

**Mixed land+air attack against an AAA-only territory — does not match.** Because
`land_step_is_trivial` requires **no** attacking air, a mixed attack is routed through the full,
non-trivial `ActiveBattle` flow instead of the trivial fast path (presumably so the AAA's opening
fire against the air component can actually roll dice and ask the attacker to pick air casualties,
which the trivial path has no UI for). After that AAA-casualties step, if the AAA defenders are not
already fully wiped out by their own opening fire, `begin_combat_round` does **not** short-circuit to
remove them and conclude combat — it opens an ordinary combat round. A scratch test
(land unit + fighter attacking a lone AAA, AAA fire forced to miss) confirmed the battle lands on
`CombatStep::AttackerDecision` with the AAA still alive and the battle still open, i.e. a real round
of dice (and a press/retreat choice) is required to finish it off, contrary to the book's
unconditional "no actual combat is necessary... remove [the AAA]" for this composition.

**Air-only attack against an AAA-only territory, with a surviving attacker — does not match.** The
book's explicit carve-out says survival alone should destroy the AAA (no further round, no retreat
option). A scratch test (two fighters, no land units, attacking a lone AAA, AAA fire forced to miss
so both fighters survive) found the engine instead reaches `CombatStep::AttackerDecision` with the
AAA and both fighters all still alive and the battle still open — and, critically, playing
`retreat_in_place()` at that point ends the battle with the AAA **still alive** and both fighters
intact. So an attacker whose air unquestionably survived the Air Defense fire can retreat without
ever actually destroying the AAA, which the rulebook's "at least one of them must survive the Air
Defense in order to destroy the AAA" does not allow for — survival is supposed to be sufficient, not
merely necessary.

**Air-only attack against an AAA-only territory, with no surviving attacker — correct, matches the
book.** A scratch test (two fighters attacking a lone AAA, AAA fire forced to hit both) confirmed
`begin_combat_round`'s existing short-circuit (`!side_has_units_in_active_battle(Attacker) ⇒
end_battle`) ends the battle immediately with the AAA surviving and no territory captured (air can't
capture land regardless), which is the correct outcome for this half of the carve-out.

Net: the no-attacking-air case (land-only) and the all-attackers-destroyed case are both correct; the
mixed-composition case and the air-survives case are not — the engine treats "AAA-only defense with
some attacker (land and/or air) still standing after the opening AAA fire" as an ordinary contested
battle requiring real combat rounds and offering a retreat option, rather than as the book's
unconditional (mixed) or survival-conditioned-but-still-unconditional-once-met (air-only) removal.

### Code

- `engine/src/domain/pending_battle.rs` — `land_step_is_trivial` (trivial fast path requires attacking land present **and no attacking air**; this is the gap for the mixed and air-only cases)
- `engine/src/action/combat/trivial.rs` — `resolve_trivial_land` / `destroy_defending_aaa` (unconditional removal + capture; only reached via the trivial path above)
- `engine/src/action/transition.rs` — `attempt_resolve_combat` → `attempt_aaa_defense` (AAA opening fire happens once at battle open, before round 1 — correct for all compositions) → `begin_combat_round` (short-circuits to `end_battle` only when a whole *side* has zero units left; does **not** short-circuit merely because the only remaining defenders are AAA)
- `engine/tests/trivial_pending_battles.rs` — `aaa_only_without_air_auto_captures_and_destroys_aaa` (pre-existing; covers the land-only case correctly)
- Scratch verification (written for this audit, then deleted — not part of the product test suite): `air_only_vs_aaa_only_air_survives_does_it_auto_destroy`, `air_only_vs_aaa_only_all_air_destroyed_aaa_survives`, `mixed_land_air_vs_aaa_only_does_it_need_a_round`, run with `cargo test -p axis-engine --test scratch_aaa_only_audit --features test-support -- --nocapture --test-threads=1` against a temporary `engine/Cargo.toml` `[[test]]` entry

### Book

#### Reference 1 — p. 24

**Summary:** If a territory with AAA and no combat units is attacked, the AAA is automatically
destroyed after it fires — but if only air units are attacking, at least one of them must survive
the Air Defense fire for the AAA to actually be destroyed.

**Exact quote:**

> If a territory containing AAA units and no combat units is attacked, the AAA units are automatically destroyed after they fire (see “Air Defense”, below), but if only air units are attacking, at least one of them must survive the Air Defense in order to destroy the AAA.

#### Reference 2 — p. 16 (General Combat Sequence — same rule, stated unconditionally for any attacker composition)

**Summary:** Moving into an unoccupied hostile territory, or one containing only industrial
complexes and/or AAA, needs no actual combat — AAA still fires at attacking air first — then skip
straight to Conclude Combat and remove the AAA.

**Exact quote:**

> If you moved any units into unoccupied hostile territories or hostile territories that contain only industrial complexes and/or antiaircraft artillery units, no actual combat is necessary (though antiaircraft artillery units will still fire at attacking air units). Simply skip to step 7 (Conclude Combat) for each of these territories and remove any antiaircraft artillery units that may be in them.

## Air Defense: AAA fires only at attacking air, once before round 1, up to 3 shots per gun capped by attacker air count, "1" is a hit

**Fit:** match

### Engine

`attempt_aaa_defense` is called exactly once per battle, right after the battle opens (and after any
shore-bombardment casualties, so bombardment doesn't skip AAA's turn) and before the first combat
round (`begin_combat_round`) — never again on a later round, which a pre-existing test
(`combat_flow.rs::aaa_skipped_on_later_rounds`) explicitly asserts by panicking if `AaaCasualties` is
reached a second time. The dice pool is built by `aaa_opening_fire_dice`: it counts attacking air
units, then walks the defending AAA stacks assigning up to 3 dice per physical AAA unit, stopping the
moment the running total reaches the attacking-air count — so the total dice rolled is exactly
`min(3 × AAA_count, attacking_air_count)`, matching the book's example (five fighters vs. two AAA →
5 shots; five fighters vs. one AAA → 3 shots) and verified by the pre-existing test
`aaa_fires_immediately_on_resolve_and_requires_air_casualties` (1 AAA × up to 3, capped by 2
attacking aircraft → 2 dice). Each die's hit threshold defaults to 1 (`aaa_threshold`, absent the
Radar tech, which is out of this audit's scope) — i.e. "roll a 1" scores a hit — and each hit assigns
one attacking air unit as an immediate casualty, chosen by the attacker, removed before the rest of
the battle (standard casualty-selection flow, restricted to air units for this step). AAA does not
participate in strategic-bombing-raid resolution at all — the IC's own built-in air defense against
SBR is a wholly separate code path (`strategic_bombing.rs::facility_aaa_or_complete` /
`roll_facility_aaa`), owned by the Strategic Bombing Raids audit.

### Code

- `engine/src/domain/combat/mod.rs` — `aaa_opening_fire_dice` (3 dice per AAA unit, capped by attacking-air count via `remaining_dice_cap`)
- `engine/src/domain/combat/mod.rs` — `roll_aaa` (rolls those dice at `aaa_threshold`, records hits per AAA firer)
- `engine/src/domain/tech/mod.rs` — `aaa_threshold` (1, or 2 with Radar — Radar is out of scope for this audit)
- `engine/src/action/transition.rs` — `attempt_aaa_defense` (called once, before `begin_combat_round`; not re-entered on later rounds)
- `engine/tests/combat_flow.rs` — `aaa_fires_immediately_on_resolve_and_requires_air_casualties` (1 AAA vs. 2 fighters → 2 dice, both forced hits, casualty selection required), `aaa_skipped_on_later_rounds` (panics if `AaaCasualties` recurs after round 1)
- `engine/src/action/combat/strategic_bombing.rs` — `facility_aaa_or_complete` / `roll_facility_aaa` — separate IC-only SBR defense; owned by the Strategic Bombing Raids audit, not this one

### Book

#### Reference 1 — p. 24

**Summary:** AAA fires only at attacking air units, once, before round 1 of combat (not every
round). Each AAA unit may fire up to 3 shots, but each attacking air unit can be fired on only once —
so total dice are the lesser of 3× the AAA count or the attacking-air count.

**Exact quote:**

> Air Defense: An Antiaircraft artillery (AAA) unit can fire only at an air unit when that unit attacks the territory containing that AAA unit. AAA units fire only once, before the first round of combat. Each AAA unit in the territory may fire up to three shots, but each attacking air unit may be fired upon only once. In other words, the total number of air defense dice rolled is either three times the number of AAA units, or the number of attacking air units, whichever is the lesser. For example, five fighers attacking a territory containing two AAA units would have five shots fired against them while those same five fighters would have only three shots fired against them if there were only one defending AAA unit.

#### Reference 2 — p. 24

**Summary:** Once the dice count is set, roll them; each "1" forces the attacker to remove one air
unit immediately, before the rest of combat. This fire happens before normal combat in that
territory. AAA does not defend industrial complexes against strategic bombing — that is the IC's own
separate built-in air defense.

**Exact quote:**

> Once the number of air defense dice is determined, the dice are rolled. For each “1” rolled, the attacker must choose one air unit as a casualty. These casualties are removed immediately, and will not participate in the remainder of the battle. This AAA fire occurs immediately before normal combat occurs in the territory containing the AAA unit. AAA units do not defend industrial complexes against strategic bombing. Industrial complexes have their own “built in” air defenses (see “Industrial Complexes”, page 23).

---

## Notes

- Quotes are from a `pdftotext` extract of the printed 1942 2e rulebook (`/tmp/aa1942.txt` at
  generation time). Two-column layouts may leave minor extraction artifacts; wording is otherwise
  verbatim.
- **Scope.** This document covers pp. 23–24 in full: the Unit Profiles section's framing paragraph,
  Industrial Complexes, and the Land Units block (Infantry, Artillery, Tanks, Antiaircraft
  Artillery). It deliberately does **not** cover:
  - The Tank **Blitz** mechanic itself (only the tank's base stat block and that `Blitz` is the
    correct ability tag) — owned by the territory-status survey's "Tanks may blitz an unoccupied
    hostile territory" grouping (sourced from pp. 11, 13, 24).
  - The capture-requires-a-land-unit rule itself (only that the p. 23 framing line correctly maps to
    the engine's `UnitDomain::Land` gate) — owned by the territory-status survey's "Only surviving
    land units capture a hostile territory" grouping.
  - Strategic bombing raid mechanics: the Industrial Complex's own built-in air defense against SBR,
    AAA's explicit non-participation in defending an IC against SBR, and IC damage/repair ("Damaged
    Factories", "Subject to Capture") — owned by the Strategic Bombing Raids audit. This document
    quotes the relevant IC/AAA lines only to establish the cross-reference, not to re-derive the
    mechanic.
  - Mobilization/production use of a controlled Industrial Complex ("Factories" paragraph on p. 23) —
    out of this audit's assigned scope (pages 23–24's *unit-profile* content specifically; production
    timing is covered elsewhere in the broader audit).
- **Verification method for the AAA auto-destroy conditional.** Rather than trust a reading of
  `pending_battle.rs`/`transition.rs`, this audit wrote three throwaway integration tests
  (`engine/tests/scratch_aaa_only_audit.rs`, plus a temporary `[[test]]` entry in `engine/Cargo.toml`)
  that built minimal one-territory battles (AAA-only defender; land-only, air-only, and mixed
  attackers) with a deterministic RNG (`TestGameRng::constant(MISS/HIT)`), stepped them through
  `play_wire`, and printed the resulting phase/board state at each step. Both the test file and the
  `Cargo.toml` entry were deleted after confirming the findings above; they are not part of the
  product test suite.
- Regenerator: none — this document was produced by direct inspection of
  `config/components/1942/base.json`, the OpenAPI `Structure`/`UnitAbility*` schemas, and
  `engine/src/{domain,action}/**`, cross-checked against the pre-existing and scratch test runs
  described above.
