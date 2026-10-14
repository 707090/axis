# Strategic bombing raids in 1942 Second Edition

Rules-compliance audit of `axis-engine` against the printed 1942 Second Edition rulebook,
scoped to **page 14 in full** (Phase 3 / Conduct Combat, step 1: Strategic Bombing Raids,
including the "Optional Rule" escort/interceptor sub-system). Follows the quote-by-quote,
grouped-by-rule-identity format of the prior territory-status audit.

| | |
| --- | --- |
| Edition | Axis & Allies 1942 Second Edition (printed rulebook) |
| Engine baseline | `cc2cd119d39f64ac4d2f8183834d8b6da5efc429` |
| Scope | Page 14 (Strategic Bombing Raids, base rule + Optional Rule escorts/interceptors) |
| Rules | 12 (all match on that baseline) |
| Book references | 14 (page 14) + 6 brief cross-references (pp. 23–26) |

Each rule has:

- **Fit** — `match` / `gap` / `bug`, as the base-rule audit convention uses.
- **Engine** — how `axis-engine` implements it.
- **Code** — indexed paths / symbols.
- **Book** — for each printed reference: a short **Summary** (paraphrase) plus an **Exact quote**
  (verbatim from the rulebook text extract; whitespace normalized from PDF extraction).

## Contents

- [A strategic bombing raid is a direct attack on an industrial complex](#a-strategic-bombing-raid-is-a-direct-attack-on-an-industrial-complex)
- [Ground antiaircraft artillery does not fire against a strategic bombing raid](#ground-antiaircraft-artillery-does-not-fire-against-a-strategic-bombing-raid)
- [The industrial complex rolls one die per attacking bomber, killing it before any damage roll](#the-industrial-complex-rolls-one-die-per-attacking-bomber-killing-it-before-any-damage-roll)
- [Surviving bombers each roll one die for damage, tracked as chips on the industrial complex](#surviving-bombers-each-roll-one-die-for-damage-tracked-as-chips-on-the-industrial-complex)
- [Industrial complex damage is capped at twice the territory's IPC value](#industrial-complex-damage-is-capped-at-twice-the-territorys-ipc-value)
- [A raiding bomber cannot fight again that turn and must return to a friendly territory in Noncombat Move](#a-raiding-bomber-cannot-fight-again-that-turn-and-must-return-to-a-friendly-territory-in-noncombat-move)
- [Repairs are paid for during the controlling player's Purchase Units phase (cross-reference)](#repairs-are-paid-for-during-the-controlling-players-purchase-units-phase-cross-reference)
- [Optional Rule: escort and interceptor fighters may join a raid, gated by a rules option](#optional-rule-escort-and-interceptor-fighters-may-join-a-raid-gated-by-a-rules-option)
- [Optional Rule: committed interceptors fight a one-round air duel before the facility's AAA fire](#optional-rule-committed-interceptors-fight-a-one-round-air-duel-before-the-facilitys-aaa-fire)
- [Optional Rule: after the air duel, surviving escorts retreat without bombing or facing AAA](#optional-rule-after-the-air-duel-surviving-escorts-retreat-without-bombing-or-facing-aaa)
- [Optional Rule: escorting/intercepting fighters cannot fight elsewhere that turn, including a same-territory land battle](#optional-rule-escortingintercepting-fighters-cannot-fight-elsewhere-that-turn-including-a-same-territory-land-battle)
- [Optional Rule: a captured interceptor's home gives it the one-space stranded landing before the active player's noncombat moves](#optional-rule-a-captured-interceptors-home-gives-it-the-one-space-stranded-landing-before-the-active-players-noncombat-moves)

## A strategic bombing raid is a direct attack on an industrial complex

**Fit:** match

### Engine

Strategic bombing is its own `BattleKind::StrategicBombing`, a separate pending battle from
general combat (`BattleKind::Regular`) and amphibious assaults (`BattleKind::Amphibious`) even
when they occur in the same territory on the same turn (confirmed by the
`split_bombers_identical_path_create_regular_and_sbr_pending` test, where a bomber flown to
`StructureAirspace` on the same combat-move path as other attackers lands in a distinct
`StrategicBombing` pending battle). `BattleKind`'s derived `Ord` (declaration order: strategic
bombing, amphibious, general) is the resolve priority, matching the rulebook's printed Combat
Sequence (1. Strategic bombing raids, 2. Amphibious assaults, 3. General combat); resolving a
later-priority battle first is rejected (`sbr_must_resolve_before_regular_battle` test /
`CombatError::MustResolveFirst`). A combat-move destination only accepts a bomber (or, with the
escort option on, an escort fighter) into the `StructureAirspace` overlay layer when the
destination holds a structure with the `StructureAbilityBombingTarget` ability — i.e. only an
industrial complex is targetable; this is a dedicated move-validation path, not general combat.

### Code

- `engine/src/domain/combat/mod.rs` — `BattleKind` declaration order is resolve priority (doc
  comment "Combat resolve priority is variant declaration order")
- `engine/src/domain/pending_battle.rs` — `validate_battle_order`
- `engine/src/action/movement/strategic_bombing.rs` — `validate_strategic_bombing_destination`
  (bomber/escort eligibility; destination must be hostile land with a bombing-target structure)
- `engine/src/domain/structure/mod.rs` — `StructureStack::is_bombing_target`
- `engine/tests/strategic_bombing.rs` — `split_bombers_identical_path_create_regular_and_sbr_pending`,
  `sbr_must_resolve_before_regular_battle`

### Book

#### Reference 1 — p. 14

**Summary:** Combat is resolved in three steps: strategic bombing raids, then amphibious
assaults, then general combat.

**Exact quote:**

> Combat Sequence
>      1.   Strategic bombing raids
>      2.   Amphibious assaults
>      3.   General combat

#### Reference 2 — p. 14

**Summary:** A strategic bombing raid is a direct attack on an industrial complex, carried out
with bombers.

**Exact quote:**

> A strategic bombing raid is a direct attack on an industrial complex. During this step, you can bomb the enemy’s industrial complexes with your bombers.

#### Reference 3 — p. 23 (Industrial Complexes unit profile — brief cross-reference, owned by another agent)

**Summary:** Industrial complexes don't participate in general combat; they can only be attacked
and damaged by strategic bombing raids.

**Exact quote:**

> Industrial complexes don’t participate in general combat, as they may only be attacked and damaged by strategic bombing raids.

## Ground antiaircraft artillery does not fire against a strategic bombing raid

**Fit:** match

### Engine

Facility AAA (`roll_facility_aaa`) is a code path entirely separate from general-combat AAA
(`combat::roll_aaa` / `domain::combat::roll_aaa`): it takes only the raiding bomber count and the
defending power's tech, never the defending ground stack's AAA units, so a ground AAA unit's mere
presence in the targeted territory has no effect on the raid. The dedicated
`sbr_uses_facility_aa_not_ground_aaa` test plants three ground AAA units (which would roll three
dice against air attackers in general combat) alongside a single raiding bomber, and confirms
exactly one die is rolled (one per bomber) rather than three (one per AAA unit) — i.e. the ground
AAA's own three-shots-per-unit capacity is not consulted at all for SBR.

### Code

- `engine/src/action/combat/roll.rs` — `roll_facility_aaa` (bomber-count/tech only, no AAA-unit
  input) vs. `roll_aaa` (general combat, built on ground AAA units)
- `engine/src/action/combat/strategic_bombing.rs` — `facility_aaa_or_complete` calls
  `roll_facility_aaa`, never `roll_aaa`
- `engine/tests/strategic_bombing.rs` — `sbr_uses_facility_aa_not_ground_aaa`

### Book

#### Reference 1 — p. 14

**Summary:** Each industrial complex has its own antiaircraft system; if an AAA unit is present
in the targeted territory, don't roll for it — those units protect combat units, not the complex.

**Exact quote:**

> Each industrial complex has its own antiaircraft system. If there is an antiaircraft artillery unit in the targeted territory, don’t roll for it. Those units are used to protect combat units.

#### Reference 2 — p. 24 (Antiaircraft Artillery unit profile — brief cross-reference)

**Summary:** AAA units do not defend industrial complexes against strategic bombing; industrial
complexes have their own built-in air defenses instead.

**Exact quote:**

> AAA units do not defend industrial complexes against strategic bombing. Industrial complexes have their own “built in” air defenses (see “Industrial Complexes”, page 23).

#### Reference 3 — p. 23 (Industrial Complexes unit profile — brief cross-reference)

**Summary:** Industrial complexes can defend against a strategic bombing raid themselves: before
bombers attack, the complex's built-in air defense fires, rolling one die per attacking bomber,
each "1" eliminating a bomber.

**Exact quote:**

> Air Defense: Industrial complexes can defend against a strategic bombing raid. Before bombers can attack a targeted industrial complex, they will be fired on by the built-in air defenses of the industrial complex. The industrial complex’s controlling player rolls a die for each attacking bomber. Each roll of “1” scores a hit and eliminates one bomber.

## The industrial complex rolls one die per attacking bomber, killing it before any damage roll

**Fit:** match

### Engine

`roll_facility_aaa` rolls exactly `bombers` dice (`raiding_bomber_count`, i.e. one per raiding
`StrategicBomber`-tagged unit, regardless of total bomber count), each compared against the
facility threshold (face `1` in the base game). Any hits move the raid into
`SbrRaidStep::FacilityAaaCasualties`, where the attacker must remove that many bombers
(`attempt_sbr_aaa_casualties` → `combat::casualties::apply`, which mutates the live board,
removing the casualty stacks) before `facility_aaa_or_complete` is re-entered and, finding no
further pending hits, calls `apply_structure_damage`. Because casualty removal happens on the
board before the damage-roll function runs, and `apply_structure_damage` only rolls dice for the
bombers still present at that point (`roll_bombing_damage` iterates `battle_stacks` re-fetched
from `stacks_in_airspace` after casualties), a bomber killed by facility AAA never contributes a
damage die — sequencing (AAA-kill-then-damage) is structurally enforced by phase ordering, not by
a post-hoc filter.

### Code

- `engine/src/action/combat/roll.rs` — `roll_facility_aaa`, `raiding_bomber_count`
- `engine/src/action/combat/strategic_bombing.rs` — `facility_aaa_or_complete` (rolls AAA; on hits
  returns `FacilityAaaCasualties` instead of calling `apply_structure_damage`)
- `engine/src/action/transition.rs` — `attempt_sbr_aaa_casualties` (applies casualties to the live
  board, then re-enters `after_sbr_raid_step`, which — with no further step — calls `end_battle`
  via `apply_structure_damage` having already run inside `facility_aaa_or_complete`'s `None` arm)
- `engine/tests/strategic_bombing.rs` — `sbr_uses_facility_aa_not_ground_aaa` (asserts the phase
  stops at `FacilityAaaCasualties` with exactly 1 hit before any damage is applied)

### Book

#### Reference 1 — p. 14

**Summary:** Each industrial complex rolls one die against each bomber directly attacking it,
regardless of the number of bombers; each "1" immediately removes a bomber, before any surviving
bomber rolls for damage.

**Exact quote:**

> Each industrial complex rolls one die against each bomber directly attacking it (regardless of the number of bombers). For each “1” rolled, a bomber is immediately removed. Any surviving bombers each roll one die.

## Surviving bombers each roll one die for damage, tracked as chips on the industrial complex

**Fit:** match

### Engine

`apply_structure_damage` is called only after the facility-AAA step completes (with or without
casualties); it re-fetches the bombers still present at the territory
(`stacks_in_airspace(...).filter_units(... & StrategicBomber)`) and rolls `roll_bombing_damage`,
which sums one `roll_damage_die` per surviving bomber (per-bomber, not per-stack-of-N-bombers
collapsed to one die — `bombing_damage_sums_one_die_per_bomber` test covers 3 bombers → 3 dice).
The resulting hit total is applied via `StructureStack::apply_bombing_damage`, which adds to the
structure's `damage: u16` field — the engine's analog of the rulebook's physical gray plastic
chips, one point of `damage` per chip.

### Code

- `engine/src/action/combat/strategic_bombing.rs` — `apply_structure_damage`
- `engine/src/action/combat/roll.rs` — `roll_bombing_damage` (one `roll_damage_die` per surviving
  bomber, Heavy Bombers tech keeps the higher of two faces — an addition beyond base rules)
- `engine/src/domain/structure/mod.rs` — `StructureStack { damage: u16, .. }`,
  `apply_bombing_damage`
- `engine/tests/strategic_bombing.rs` /
  `engine/src/action/combat/roll.rs` tests — `bombing_damage_sums_one_die_per_bomber`,
  `sbr_resolve_applies_structure_damage_without_combat_rounds`

### Book

#### Reference 1 — p. 14

**Summary:** Surviving bombers each roll one die; the damage done is marked by placing one gray
plastic chip under the targeted industrial complex per damage point rolled.

**Exact quote:**

> Any surviving bombers each roll one die. To mark the damage done by the attacking bomber(s), place one gray plastic chip under the targeted industrial complex per damage point rolled.

#### Reference 2 — p. 23 (Industrial Complexes unit profile — brief cross-reference)

**Summary:** Plastic chips are placed under the bombed complex; each chip reduces the number of
units it can mobilize by one.

**Exact quote:**

> Damaged Factories (industrial complexes): Bombers can damage industrial complexes directly. Plastic chips are placed under the targeted industrial complex. For each plastic chip that is under a given industrial complex, that complex can mobilize one less unit.

## Industrial complex damage is capped at twice the territory's IPC value

**Fit:** match

### Engine

`StructureStack::bombing_damage_cap` resolves the structure's
`StructureAbilityBombingTarget.max_damage` cap, which the 1942 catalog sets to
`StructureCap::DoubleTerritoryIpc` for the industrial complex — i.e. `territory_ipc * 2` via
`Structure::bombing_target_max_damage`. `apply_bombing_damage(hits, cap)` adds only
`hits.min(cap - damage)` to the running damage total, discarding any excess above the cap rather
than saturating or erroring. The unit test `bombing_damage_respects_cap` (territory IPC 3 → cap 6)
applies 5 then 3 more damage and asserts the stored damage stops at 6, confirming the excess 2
points are silently dropped.

### Code

- `engine/src/domain/structure/mod.rs` — `StructureStack::bombing_damage_cap`,
  `apply_bombing_damage` (`hits.min(room)`, where `room = cap.saturating_sub(self.damage)`)
- `engine/src/domain/catalog/defs.rs` — `Structure::bombing_target_max_damage`
  (`StructureCap::DoubleTerritoryIpc => territory_ipc.saturating_mul(2)`)
- `config/components/1942/base.json` — industrial complex `BombingTarget` ability,
  `"max_damage": "DoubleTerritoryIpc"`
- `engine/src/domain/structure/mod.rs` tests — `bombing_damage_respects_cap`

### Book

#### Reference 1 — p. 14

**Summary:** An industrial complex cannot receive more total damage than twice the IPC value of
its territory; excess damage is not applied.

**Exact quote:**

> An industrial complex cannot receive more total damage than twice the IPC value of the territory on which it is located. Any excess damage is not applied.

#### Reference 2 — p. 23 (Industrial Complexes unit profile — brief cross-reference)

**Summary:** Total damage cannot exceed twice the territory's IPC value; a complex cannot be
destroyed, only heavily damaged, and once damage markers reach or exceed its production capacity
no new units can enter through it until repaired.

**Exact quote:**

> Total damage to an industrial complex cannot exceed twice the IPC value of the territory on which the complex is located. Industrial complexes cannot be destroyed. They can be heavily damaged, however, and can be damaged to the point where they have at least as many damage markers as they have production capacity. In this case, no new units can enter the game through that complex until it is repaired.

#### Reference 3 — p. 25 (Bomber unit profile — brief cross-reference)

**Summary:** The unit profile repeats that the maximum total SBR damage to an industrial complex
is twice the territory's IPC value.

**Exact quote:**

> Strategic Bombing Raids: A bomber can either participate in normal combat or make an economic attack against an enemy industrial complex. Such an attack on an industrial complex is a strategic bombing raid (see “Strategic Bombing Raids”, page 14). The maximum total damage strategic bombing raids can inflict on an industrial complex is twice the territory’s IPC value.

## A raiding bomber cannot fight again that turn and must return to a friendly territory in Noncombat Move

**Fit:** match

### Engine

Two independent mechanisms jointly enforce this. (1) *No other combat*: a bomber that moves to
the `StructureAirspace` layer in Combat Move is removed from its origin's `Default`-layer stack
(`take_unit` in `validate_for_commit_interceptors`/move application), so the same physical stack
cannot also be routed to a different destination within the same Combat Move order batch — it is
structurally spent for the turn's other combat moves. (2) *Must return to friendly territory*:
after the raid resolves, surviving bombers are moved to the `Retreated` overlay layer at the
bombed (hostile) territory (`apply_structure_damage`'s `transfer_stacks_board_layer`), and overlay
layers flatten into `Default` only when the combat phase as a whole ends — so the bomber re-
appears, still at the hostile target territory, once Noncombat Move begins. `attempt_noncombat_move`
then runs `air_landing::validate_active_power_aircraft_landed`, which rejects submission of the
Noncombat Move action unless every one of the active power's airborne-capable units, moved or not,
sits on alliance-held land (or valid carrier) as of turn start — the bombed territory is enemy-
held, so the player is forced to move the bomber out in that same action.

### Code

- `engine/src/action/combat/strategic_bombing.rs` — `apply_structure_damage` (bombers →
  `BoardLayer::Retreated` at the raid territory)
- `engine/src/domain/stack/board_placements.rs` — `BoardLayer::OVERLAYS` flatten to `Default`
  "only on combat phase exit"
- `engine/src/action/transition.rs` — `attempt_noncombat_move` (`flatten_overlays_to_default`,
  then `air_landing::validate_active_power_aircraft_landed`)
- `engine/src/action/movement/air_landing.rs` — `validate_active_power_aircraft_landed`,
  `is_ally_land_landing_zone`
- `engine/tests/strategic_bombing.rs` — `sbr_resolve_applies_structure_damage_without_combat_rounds`
  (comment: "Surviving bombers retreat then flatten into Default when combat ends")

### Book

#### Reference 1 — p. 14

**Summary:** A bomber that performed a strategic bombing raid cannot participate in any other
combat that turn and must return to a friendly territory during Noncombat Move.

**Exact quote:**

> A bomber that performed a strategic bombing raid cannot participate in any other combat this turn and must return to a friendly territory during the Noncombat Move phase.

## Repairs are paid for during the controlling player's Purchase Units phase (cross-reference)

**Fit:** match (cross-reference only — ownership of purchase/mobilization repair mechanics
belongs to another agent's file)

### Engine

This section verifies only that SBR correctly feeds a damage value that Purchase-phase repair
consumes, not the repair mechanic itself. `StructureStack::apply_bombing_damage` writes directly
into `structure.damage: u16`, the same field `axis-engine`'s purchase-order validation
(`engine/src/action/purchase/mod.rs`) reads when validating a `StructureRepairs` order
(`*repair > placement.damage` is rejected as over-repair) and when committing it
(`placement.damage -= *repair`). So the value SBR writes is exactly the value Purchase-phase
repair later reads and decrements — the two subsystems share one field with no separate
"pending repair" ledger.

### Code

- `engine/src/domain/structure/mod.rs` — `StructureStack.damage`
- `engine/src/action/purchase/mod.rs` — repair validation (`*repair > placement.damage`) and
  commit (`placement.damage -= *repair`)
- `engine/src/action/purchase/mod.rs` tests — `purchase_repairs_damaged_ic_immediately`,
  `purchase_rejects_over_repair`

### Book

#### Reference 1 — p. 14

**Summary:** Damaging an industrial complex decreases or eliminates its capabilities; the
enemy must spend IPCs to repair it, done by the complex's controlling player during his or her
Purchase Units phase.

**Exact quote:**

> When you damage these complexes, their capabilities are decreased or eliminated, and your enemy must spend IPCs to repair them in order to restore those capabilities. Repairs can be made by one of the complexes’ controlling player during his or her Purchase Units phase (see “Phase 1: Purchase units”, page 10).

#### Reference 2 — p. 23 (Industrial Complexes unit profile — brief cross-reference)

**Summary:** Damage chips can be removed at a cost of 1 IPC each, paid for during the Purchase
Units phase.

**Exact quote:**

> The plastic chips, each representing a damage point, can be removed at a cost of 1 IPC each. These repairs are paid for (and the chips are removed) during the Purchase Units phase of the turn.

## Optional Rule: escort and interceptor fighters may join a raid, gated by a rules option

**Fit:** match

### Engine

This entire sub-system is implemented (not merely absent), and is correctly gated behind an
explicit optional-rule toggle rather than being always-on: `Rules.options.sbr_escorts_interceptors`
(`escorts_allowed` in `next_phase`), surfaced in `config/` as the `1942` profile's `sbr_escorts`
slot (`config/profiles/1942.json`), **defaulting to `"off"`** — i.e. the stock 1942 profile plays
without escorts/interceptors unless a room explicitly turns the `1942/sbr_escorts_on` component on,
matching the book's labeling of this as an Optional Rule. With the flag off, an escort-tagged
fighter routed to `StructureAirspace` is rejected outright
(`escort_sbr_move_rejected_when_flag_off` test). With the flag on: escort eligibility is the
`BomberEscort` unit ability (Fighter, in the 1942 catalog), validated with the same travel/fuel
search as any other Combat Move destination (`travel_search.rs`'s `is_escort` gate), so an escort
may originate from any territory or sea zone its fuel can reach — matching "range permitting." An
escort-only order to `StructureAirspace` with no `StrategicBomber` sibling on the same path is
rejected (`validate_no_lone_escorts_without_bomber` /
`NeedsCompanion::EscortWithoutBomber`), matching the implicit requirement that escorts accompany
bombers. On the defending side, `BomberInterceptor` (also Fighter) fighters based in the raided
territory are *not* auto-committed from the move orders; they go through a dedicated
`TurnPhase::CommitInterceptors { power }` step entered after Combat Move resolves (when SBR
battles are pending) and before the raid itself begins, letting the defending power(s) choose how
many (zero or more) to commit (`powers_needing_sbr_interceptor_commit`,
`validate_for_commit_interceptors`).

### Code

- `engine/src/action/transition.rs` — `escorts_allowed = options.map(|o| o.sbr_escorts_interceptors).unwrap_or(false)`;
  `attempt_combat_move` enters `TurnPhase::CommitInterceptors` only when the flag is on and an
  SBR battle is pending
- `config/profiles/1942.json` — `"sbr_escorts": { "default": "off", "choices": { "off": null, "on": { "component": "1942/sbr_escorts_on" } } }`
- `config/components/1942/sbr_escorts_on.json` — sets `sbr_escorts_interceptors: true`
- `config/components/1942/base.json` — Fighter has `BomberEscort` + `BomberInterceptor` abilities;
  Bomber has `StrategicBomber`
- `engine/src/action/movement/strategic_bombing.rs` — `validate_strategic_bombing_destination`,
  `validate_no_lone_escorts_without_bomber`, `validate_for_commit_interceptors`
- `engine/src/action/movement/travel_search.rs` — `is_escort` gate in the fuel/range search
- `engine/src/domain/state/mod.rs` — `powers_needing_sbr_interceptor_commit`
- `engine/tests/strategic_bombing.rs` — `escort_sbr_move_rejected_when_flag_off`,
  `escort_alone_needs_bomber_when_flag_on`, `escort_sbr_move_and_commit_when_flag_on`

### Book

#### Reference 1 — p. 14

**Summary:** Optional Rule: both attacking and defending fighters can participate in strategic
bombing raids as escorts or interceptors. Escort fighters can originate from any territory or sea
zone, range permitting.

**Exact quote:**

> Optional Rule: Both attacking and defending fighters can participate in strategic bombing raids as escorts or interceptors. Escort fighters (those accompanying the attacking bombers) can escort and protect the bombers, and they can originate from any territory or sea zone, range permitting.

#### Reference 2 — p. 14

**Summary:** Any number of defending fighters based in the raided territory may be committed as
interceptors, whether or not there are attacking escorts; the owning player decides the number
after the attacker's Combat Move phase ends and before Conduct Combat begins.

**Exact quote:**

> Any number of defending fighters based in a territory that is about to be strategically bombed can be committed to participate in the defense of the industrial complex as interceptors, whether or not there are attacking fighter escorts. The number of defending fighters that will intercept is decided by the owning player(s) after the attacker’s Combat Move phase is completed and before the Conduct Combat phase begins.

## Optional Rule: committed interceptors fight a one-round air duel before the facility's AAA fire

**Fit:** match

### Engine

When interceptors are present, `begin_raid` routes to `start_air_duel_attacker_fire` instead of
straight to facility AAA. Step 1 ("attacker fire"): all attacker units in `StructureAirspace`
(bombers and escorts together, no ability filter beyond "belongs to the attacker") roll at
threshold 1 (`escort_intercept_threshold`, base value 1; Jet Fighters tech raises it to 2, an
addition beyond the base rule) — one hit per die at that threshold, matching "fire with an attack
value of 1." Hits route to `SbrRaidStep::DefenderCasualties`, where the defender must remove that
many `BomberInterceptor` stacks. Step 2 ("interceptor return fire"):
`after_defender_intercept_casualties` rolls the surviving interceptor count at a hardcoded
threshold of 2 (`roll_hits(rng, interceptor_count, 2, dice_mode)`), matching "fire with a defense
value of 2. For each result of '2' or less...". Hits route to `SbrRaidStep::AttackerCasualties`,
where the *attacker* chooses the casualty from eligible `StructureAirspace` stacks (escorts or
bombers both eligible — `eligible_casualty_stacks` does not restrict by ability during this step),
matching "the attacker chooses a casualty." The whole exchange is exactly one round (no repeat
loop back to step 1), and it is sequenced strictly before `facility_aaa_or_complete` is reached —
confirmed end-to-end by `sbr_air_duel_phases_then_escorts_retreated_before_aa`, which drives
attacker-fire hit → interceptor casualty → interceptor-return hit → attacker casualty → facility
AA roll → damage, in that order, with the expected board state at each step.

### Code

- `engine/src/action/combat/strategic_bombing.rs` — `begin_raid`, `start_air_duel_attacker_fire`
  (attack value via `escort_intercept_threshold`), `after_defender_intercept_casualties` (defense
  value hardcoded `2`)
- `engine/src/domain/tech/mod.rs` — `escort_intercept_threshold` (base `1`)
- `engine/src/action/combat/casualties/query.rs` — `eligible_casualty_stacks` (SBR steps use the
  `StructureAirspace` layer; `AttackerCasualties` is not AAA-phase-restricted, so bombers and
  escorts are both eligible)
- `engine/tests/strategic_bombing.rs` — `sbr_air_duel_phases_then_escorts_retreated_before_aa`

### Book

#### Reference 1 — p. 14

**Summary:** If the defender commits interceptors, a one-round air battle is fought immediately
before the industrial complex's AAA fires against the bombers: attacking bombers and escorts fire
at attack value 1 (each "1" removes an interceptor), then surviving interceptors fire at defense
value 2 (each "2" or less forces the attacker to remove a casualty).

**Exact quote:**

> If the defender has elected to commit fighter interceptors, an air battle will be fought immediately before the targeted industrial complex fires its antiaircraft shots against the attacking bombers. The air battle, which ends after one round of combat, is resolved in the following way:
>           1. 	Both the attacking bombers and fighter escorts, if any, fire with an attack value of 1.
>                For each “1” rolled, a defending interceptor is immediately removed as a casualty.
>           2. 	The surviving defending interceptors then fire with a defense value of 2.
>                For each result of “2” or less, the attacker chooses a casualty and removes it.

## Optional Rule: after the air duel, surviving escorts retreat without bombing or facing AAA

**Fit:** match

### Engine

Whether or not interceptors were committed, every code path that finishes the interceptor phase
— `begin_raid` (no interceptors present at all), `after_defender_intercept_casualties` (no
interceptors / none survive to return fire), and `after_attacker_intercept_casualties` (after the
attacker removes its air-duel casualty) — moves surviving `BomberEscort` stacks from
`StructureAirspace` to `Retreated` via the same `transfer_stacks_board_layer` call before
proceeding to `facility_aaa_or_complete`. Because escorts are moved out of `StructureAirspace`
before `facility_aaa_or_complete` runs, and `roll_facility_aaa`/`roll_bombing_damage` only ever
look at `StrategicBomber`-tagged units in that layer, escorts are mechanically excluded from both
the bombing-raid damage roll and the facility AAA fire — matching "they don't participate in the
actual bombing raid [and] are not subject to antiaircraft fire." They remain on the board (in
`Retreated`, flattening to `Default` at combat-phase end, landing them at the raided territory)
rather than being removed, matching "remain in the territory until the Noncombat Move phase";
`flag_on_no_interceptors_still_withdraws_escorts_before_aa` confirms both the no-interceptor case
and that the escort survives and ends up co-located with the bomber at the raid territory
post-flatten.

### Code

- `engine/src/action/combat/strategic_bombing.rs` — escort → `BoardLayer::Retreated` transfers in
  `begin_raid`, `after_defender_intercept_casualties`, `after_attacker_intercept_casualties` (all
  three paths, before `facility_aaa_or_complete`)
- `engine/src/action/combat/roll.rs` — `roll_facility_aaa`/`roll_bombing_damage` only read
  `StrategicBomber`-tagged units
- `engine/tests/strategic_bombing.rs` — `flag_on_no_interceptors_still_withdraws_escorts_before_aa`,
  `sbr_air_duel_phases_then_escorts_retreated_before_aa`

### Book

#### Reference 1 — p. 14

**Summary:** After the air battle (or if there were no interceptors), surviving escorts are
considered retreated: they don't bomb, aren't subject to AAA fire, and stay in the territory until
Noncombat Move; surviving bombers then carry out the raid.

**Exact quote:**

> After the air battle is complete, or if there were no defending fighter interceptors, surviving fighter escorts are considered to be retreated. They don’t participate in the actual bombing raid, are not subject to antiaircraft fire, and will remain in the territory until the Noncombat Move phase. Any surviving attacking bombers carry out the bombing raid as described above.

## Optional Rule: escorting/intercepting fighters cannot fight elsewhere that turn, including a same-territory land battle

**Fit:** match

### Engine

An escort or interceptor's move destination is the `StructureAirspace` overlay layer, which
removes the unit's stack from the `Default` layer at that territory for the remainder of Combat
Move / Conduct Combat. Since any simultaneous land (general combat / amphibious) battle in that
same territory fights against `Default`/`Beaches`-layer stacks only (`fighting_stacks_at`,
`eligible_casualty_stacks`'s `layers` selection for non-SBR battles), a fighter that is in
`StructureAirspace` (interceptor, pre-flatten) or `Retreated` (escort, post-air-duel, pre-flatten)
is invisible to that other battle's combatant pool — it structurally cannot be drawn into the land
battle happening in the same territory, matching "including a battle in the territory in which the
bombing raid is occurring." Because escort/interceptor stacks are consumed from `Default` the
moment they commit to the raid (via the same `take_unit`/move-application mechanism as any other
Combat Move order), they are equally unavailable to any *other*-territory battle for the rest of
the turn.

### Code

- `engine/src/domain/stack/board_placements.rs` — `BoardLayer::StructureAirspace` /
  `BoardLayer::Retreated` are distinct from `Default`/`Beaches`
- `engine/src/domain/stack/board_placements.rs` — `fighting_stacks_at` (non-SBR battles use
  `Default` ∪ `Beaches` only)
- `engine/src/action/combat/casualties/query.rs` — `eligible_casualty_stacks` `layers` split
  (`StructureAirspace` for SBR; `Default`/`Beaches` otherwise)
- `engine/src/action/movement/strategic_bombing.rs` — `validate_for_commit_interceptors` (`take_unit`
  removes the committing stack from `Default`)

### Book

#### Reference 1 — p. 14

**Summary:** Fighters that escorted or intercepted cannot fight in any other battle that turn,
including a land battle happening in the same territory as the raid.

**Exact quote:**

> Fighters participating as either an escort or an interceptor cannot participate in other battles during that turn, including a battle in the territory in which the bombing raid is occurring.

## Optional Rule: a captured interceptor's home gives it the one-space stranded landing before the active player's noncombat moves

**Fit:** match

### Engine

This is handled by the engine's general stranded-aircraft landing mechanism, not by an
SBR-specific rule. Once surviving interceptors flatten from `StructureAirspace` back into
`Default` at the territory where they intercepted (their original home territory, since
interceptors never leave that territory) at combat-phase end, they are ordinary `Default`-layer
air units for stranded-landing purposes. `stranded_aircraft_owners` already generically covers
"fighter interceptors whose original territory is now under enemy control" per its own doc
comment; if that territory was captured (by land combat concluded in the same Conduct Combat
phase, before Noncombat Move), `aircraft_can_safely_land_here` returns false (owner's alliance no
longer controls it), making the defending power's turn enter `TurnPhase::StrandedAircraftLanding
{ power }` — which the phase machinery places before the active (attacking) power's own
`NoncombatMove`, since every non-active power needing a stranded landing is processed ahead of the
active power's turn continuing. `validate_stranded_move_order` then allows exactly one space of
travel (`fuel.saturating_sub(distance_travelled)` reachability check, `remaining` gated to the
unit's single-hop fuel budget via `stranded_landing_reachable_from`) to a friendly territory or
carrier, and `destroy_unlanded_stranded_aircraft` removes any that find no landing space.

### Code

- `engine/src/action/movement/stranded.rs` — `stranded_aircraft_owners` (doc comment explicitly
  names "fighter interceptors whose home was captured while they were aloft" as a covered case),
  `aircraft_can_safely_land_here`, `validate_stranded_move_order`, `destroy_unlanded_stranded_aircraft`
- `engine/src/domain/phase.rs` / `engine/src/domain/state/mod.rs` — `TurnPhase::StrandedAircraftLanding { power }`
- `engine/src/domain/stack/board_placements.rs` — overlay flatten returns surviving interceptors to
  `Default` at their home territory when combat ends

### Book

#### Reference 1 — p. 14

**Summary:** Defending air units must return to their original territory; if it has been
captured, the fighters may move one space to a friendly territory or carrier, done in Noncombat
Move before the active player's own noncombat moves — with no landing space, they are lost.

**Exact quote:**

> Defending air units must return to their original territory. If that territory is captured, the fighters can move one space to land in a friendly territory or on a friendly aircraft carrier. This movement occurs during the Noncombat Move phase, before the acting player makes any noncombat movements. If no such landing space is available, the fighters are lost.

---

## Notes

- **Scope boundary.** This file owns page 14 only (Strategic Bombing Raids, base + Optional
  escort/interceptor rule). Unit-profile text for Bombers (p. 25), Fighters (p. 25–26),
  Antiaircraft Artillery (p. 24), and Industrial Complexes (p. 23) is cross-referenced only where
  it restates or clarifies a page-14 rule (AAA-excluded-from-SBR, the 2× IPC cap, the repair cost);
  the full unit-profile audits for those pages belong to other agents' slices. Likewise, Purchase
  Units / Mobilization phase mechanics (the 1 IPC per chip repair cost, deploy-capacity reduction
  from unrepaired damage) are only verified here to the extent that SBR correctly produces the
  `damage` value that phase consumes — the repair mechanic's own correctness is that agent's file.
- **Escort/interceptor is a genuinely complete optional sub-system**, not a stub or a gap: the
  engine implements the air-duel attack/defense values, casualty-selection eligibility, the
  retreated-escort status, the cross-turn combat-exclusion, and the stranded-interceptor landing,
  all gated behind `rules.options.sbr_escorts_interceptors` (default `off` in the shipped `1942`
  profile, matching the book's "Optional Rule" framing). No gap was found in this area; all
  fit verdicts above are `match`.
- **Dice-mode and tech extensions** (`DiceMode::LowLuck`, Radar raising the facility-AAA threshold,
  Jet Fighters raising the air-duel attacker threshold, Heavy Bombers keeping the higher of two
  damage-roll faces) are optional-rule/tech additions layered on top of the base page-14 text; they
  don't contradict anything quoted above and are out of this audit's scope (Research/Tech rules
  live on other pages owned by other agents).
- Quotes are from a `pdftotext` extract of the printed 1942 2e rulebook
  (`/tmp/aa1942.txt` / `rulebook_pages/page_14.txt` at generation time). Two-column layouts may
  leave minor OCR artifacts (e.g. stray page-number digits mid-sentence); wording is otherwise
  verbatim.
- All code references were verified by direct reading of
  `engine/src/action/combat/strategic_bombing.rs`, `engine/src/action/movement/strategic_bombing.rs`,
  `engine/src/action/combat/roll.rs`, `engine/src/domain/structure/mod.rs`,
  `engine/src/action/transition.rs`, `engine/src/action/movement/stranded.rs`, and the relevant
  `config/` files, plus a live run of `cargo test -p axis-engine --test strategic_bombing
  --features test-support` (all 11 tests passing) at the stated engine baseline.
