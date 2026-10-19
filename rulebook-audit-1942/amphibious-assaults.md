# Amphibious assault sequence in 1942 Second Edition

Durable write-up of the amphibious-assault *sequence* audit (the ordered Conduct Combat steps, bombardment
mechanics, the forced-round rule, and the air-unit sea/land split). The *territory-status* angle of amphibious
assaults — when the invading sea zone is friendly vs. hostile, the four combat-move destination exceptions, and
the ignored-subs-need-a-warship rule — was already surveyed in a sibling document and is cross-referenced by name
rather than re-derived here (see **Notes**).

| | |
| --- | --- |
| Edition | Axis & Allies 1942 Second Edition (printed rulebook) |
| Engine baseline | `32892a5059a35f858b861f07dcecad43ebce79ad` (re-verified after rebasing onto `origin/master`; was `cc2cd119d39f64ac4d2f8183834d8b6da5efc429`) |
| Rules | 5 (all match — see Notes for a post-fix re-verification) |
| Book references | 11 |

Each rule has:

- **Fit** — `match`, `partial`, or `mismatch` against the printed rulebook.
- **Engine** — how `axis-engine` implements it.
- **Code** — indexed paths / symbols.
- **Book** — for each printed reference: a short **Summary** (paraphrase) plus an **Exact quote** (verbatim from the rulebook text extract; whitespace normalized from PDF extraction).

## Contents

- [The amphibious sequence is Sea Combat, then Bombardment, then Land Combat](#the-amphibious-sequence-is-sea-combat-then-bombardment-then-land-combat)
- [Bombardment: one ship per unloaded land unit, no return fire, casualties still defend round one](#bombardment-one-ship-per-unloaded-land-unit-no-return-fire-casualties-still-defend-round-one)
- [Land units from a single transport land in one hostile territory](#land-units-from-a-single-transport-land-in-one-hostile-territory)
- [A beaten sea battle still forces one round of land combat for the survivors](#a-beaten-sea-battle-still-forces-one-round-of-land-combat-for-the-survivors)
- [Air units split between the sea battle and the coastal attack, and can't switch](#air-units-split-between-the-sea-battle-and-the-coastal-attack-and-cant-switch)

## The amphibious sequence is Sea Combat, then Bombardment, then Land Combat

**Fit:** match

### Engine

Selecting an amphibious `PendingBattle` (keyed by the invaded land, not the sea) auto-chains the whole sequence
rather than requiring a separate `ResolveCombat` per step. It opens the next unresolved invading sea zone first
(`next_contested_invading_sea`); a sea zone held only by enemy submarines and/or transports is optional (the
attacker may ignore it or fight it — see the territory-status doc's "Amphibious assaults go into hostile land"
grouping for the ignore/hostile distinction itself), while a sea zone with defending surface warships is always
contested and must be fought. Once every invading sea zone is clear of defenders (or was never contested), the
land step opens — pausing first on `Combat { SelectBombardment }` if an unfought unloading sea still has eligible
battleships/cruisers, otherwise going straight to AAA defense / round 1. If the attacker chose to fight ignorable
submarines/transports in step 1, that sea zone is marked `has_combat_concluded`, which skips bombardment
entirely, matching the book's "counts as a combat and prevents bombardment" rule.

### Code

- `engine/src/domain/pending_battle.rs` — `pending_battles` exposes one `PendingBattle` per invaded land; a sea
  zone that is invading a land is subsumed into that land's entry (`is_amphibious_assault_sea_zone`)
- `engine/src/domain/state/mod.rs` — `invading_sea_zones`, `next_contested_invading_sea`, `next_amphibious_step`
  (the step-selection logic: next contested invading sea, else the land battle if still contested or trivial,
  else `None`)
- `engine/src/action/transition.rs` — `attempt_resolve_combat` (opens the next step; pauses on
  `SelectBombardment` only for the land step, via `combat::bombard::land_needs_bombardment_select`), `end_battle`
  (auto-chains into `attempt_resolve_combat(land, Amphibious)` via `battle.amphibious_target` regardless of how
  the sea battle ended — elimination or retreat)
- `engine/src/action/combat/bombard.rs` — `land_needs_bombardment_select` requires
  `!turn_history.has_combat_concluded(sea)`, so fighting ignorable subs/transports (a real `Regular` sea battle
  that records `record_concluded_combat`) disqualifies that sea from bombardment
- `engine/tests/amphibious_auto_chain.rs` — `sea_battle_auto_chains_into_land_battle_without_a_second_action`,
  `two_invading_sea_zones_auto_chain_before_the_land_battle`, `bombard_fires_after_the_auto_chained_sea_battle`,
  `bombard_fires_immediately_when_no_sea_combat_is_needed`
- `engine/tests/transport_amphibious.rs` — `combat_amphibious_unload_classifies_contested_sea_battle`

### Book

#### Reference 1 — p. 15

**Summary:** The amphibious assault sequence has three numbered steps: Sea Combat, Battleship & Cruiser
Bombardment, Land Combat.

**Exact quote:**

> Amphibious Assault Sequence 1. Sea combat 2. Battleship & cruiser bombardment 3. Land combat

#### Reference 2 — p. 15

**Summary:** Step 1: sea combat is mandatory if defending surface warships are present; if only defending
submarines and/or transports are present, the attacker may ignore them or fight them. If sea combat occurs, all
attacking and defending sea and air units present must participate, resolved by the General Combat rules, then
the sequence goes to Land Combat (bombardment is skipped). If no sea combat occurs, go to Bombardment.

**Exact quote:**

> Step 1. Sea Combat: If there are defending surface warships, sea combat occurs. If there are only defending submarines and/or transports, the attacker can choose to ignore those units or conduct sea combat. If sea combat occurs, all attacking and defending sea and air units present must participate in the battle. Conduct the sea combat using the rules for General Combat (see page 16), then go to step 3 (land combat). If no sea combat occurs, go to step 2 (bombardment).

#### Reference 3 — p. 15

**Summary:** Step 3: land combat can only happen if there was no sea battle, or the sea zone was cleared of all
defending enemy units except transports and submarines that submerged during the sea battle.

**Exact quote:**

> Step 3. Land Combat: Land combat can only take place if there was no sea battle or the sea zone has been cleared of all defending enemy units except transports and submarines that submerged during the sea battle.

## Bombardment: one ship per unloaded land unit, no return fire, casualties still defend round one

**Fit:** match

### Engine

Step 2 bombardment is only reachable when the unloading sea had no sea battle (`has_combat_concluded(sea)` is
false). Eligible firers are the current power's own bombard-capable ships (battleship, cruiser) present in an
invading sea; the number of ships that may fire into a given coastal territory is capped by the number of land
units unloaded there this turn (`combat_unload_count(sea, land)`), and the cap/selection is tracked per
(sea, land) pair so one sea's ships can be split across multiple assaulted territories without exceeding any
single territory's cap. Ships that travelled into an uncontested assault sea under the "will support the
assault" movement exception (`is_uncontested_bombard_travel`) are required to be selected up to that cap
(`min_arrived`/`BombardBelowMinArrived`) rather than left idle — enforcing that a ship using that movement
exception must actually fire to justify ending Combat Move in an otherwise-ordinary friendly/uncontested sea.
Battleship and cruiser bombard-attack values are configured as 4 and 3 respectively in the 1942 base component,
matching the book's die thresholds exactly. Bombardment rolls only attacker hits — there is no return fire
against the bombarding ships, and selected casualties are *staged* rather than removed immediately: they stay
live participants (can still be chosen as defenders, can still contribute dice if applicable) until the land
battle's first round of fire resolves, then they're actually removed — matching "these casualties will be able
to defend during the land combat step before they are eliminated."

### Code

- `engine/src/action/combat/bombard.rs` — `bombard_selection_options`, `validate_selection` (per-sea
  `unload_cap`/`min_arrived`, `BombardOverCap`/`BombardBelowMinArrived`), `eligible_ships_in_sea`,
  `remaining_other_unload_cap` (ships shared/split across multiple assaulted territories)
- `engine/src/action/movement/combat.rs` — `is_uncontested_bombard_travel`,
  `validate_bombarding_ships_arriving_above_unloaded_land_units` (arrival-time cap check, mirrored at Combat
  Move time, not just at `SelectBombardment`)
- `engine/src/action/combat/roll.rs` — `roll_bombard` (attacker-only hits; no defender roll)
- `engine/src/domain/combat/mod.rs` — `roll_bombard` (one die per ship at its configured `bombard_attack`
  threshold)
- `config/components/1942/base.json` — battleship (`"ability": "Bombard", "attack": 4`, plus `SustainDamage`),
  cruiser (`"ability": "Bombard", "attack": 3`)
- `engine/src/action/combat/casualties/apply.rs` — `stage_casualties` (bombard casualties stay on the board,
  live, until) `resolve_staged_casualties` (called from `execute_general_combat` only *after* round 1's hits are
  rolled, and again as a safety net in `end_battle`)
- `engine/tests/amphibious_bombardment.rs` — `bombard_casualty_stays_on_board_until_round_one_resolves`,
  `bombard_cap_limits_firing_ships_to_unloaded_land_units`, `bombard_cap_is_per_sea_zone_not_shared_across_zones`,
  `no_bombard_capable_ship_skips_bombard_phase`
- `engine/src/action/combat/bombard.rs` tests — `omitting_an_arrived_ship_is_rejected`, `over_cap_selection_is_rejected`, `two_lands_share_arrived_ships_and_fired_ships_are_ineligible`

### Book

#### Reference 1 — p. 15

**Summary:** If there was no combat in the unloading sea zone, accompanying battleships and cruisers there may
make a one-time bombardment of one coastal territory being attacked. The number of ships that may bombard is
capped at one ship per land unit being unloaded from transports into that territory. If several territories are
assaulted from one sea zone with multiple eligible ships, each ship supports only one assault, but the attacker
may split the ships among the assaults so long as no single assault's ship count exceeds its seaborne land-unit
count. Choosing to fight ignorable enemy transports/submarines in step 1 counts as a combat and prevents
bombardment.

**Exact quote:**

> Step 2. Battleship & Cruiser Bombardment: If there was NOT a combat in the sea zone from which you are offloading units from transports, any accompanying battleships and cruisers in that sea zone can conduct a one-time bombardment of one coastal territory or island group being attacked. The number of ships that can make bombardment attacks is limited to one ship per land unit being offloaded from the transports into that coastal territory. If more than one territory or island group is being assaulted from a sea zone and there are multiple battleships and/or cruisers, each ship may support only one assault. However, the ships' bombardment may be split in any way that the attacker chooses, so long as the number of ships supporting each assault doesn't exceed the number of seaborne land units in that assault. Choosing to destroy enemy transports or attacking enemy submarines in step 1 (above) counts as a combat and prevents the battleship and cruiser bombardment from taking place.

#### Reference 2 — p. 15

**Summary:** Roll one die per bombarding battleship or cruiser. Battleships hit on a 4 or less, cruisers hit on
a 3 or less. Each hit moves a defending unit behind the casualty strip; that unit can still defend during land
combat before it's actually removed.

**Exact quote:**

> Roll one die for each battleship and cruiser that can conduct bombardment. Battleships hit on a die roll of "4" or less, and cruisers hit on a "3" or less. For each hit, the defender will move a defending unit behind the casualty strip. These casualties will be able to defend during the land combat step before they are eliminated.

## Land units from a single transport land in one hostile territory

**Fit:** match

### Engine

A single `UnitMove` path (one carrier's movement, with its loaded cargo) may contain only one `Unload` step, and
that step unloads every current-power cargo stack aboard at once to the one destination territory named by that
step — there is no way to split one transport's cargo between two territories in a single move. This is enforced
both structurally (one `Unload` action per path) and at validation time.

### Code

- `engine/src/action/movement/load.rs` — `validate_only_one_unload_per_path`, `apply_unload_step` (unloads the
  carrier's *entire* current-power hold to the single named `land_to` in one call)
- `engine/tests/transport_amphibious.rs` — `rejects_multiple_unload_steps` (two `Unload` steps on one path is
  rejected with `MovementError::MultipleUnloadSteps`)

### Book

#### Reference 1 — p. 15

**Summary:** Land units offloading from one transport may only be offloaded into a single hostile territory.

**Exact quote:**

> Attacking land units can come from transports (seaborne), and they can come from neighboring territories that are adjacent to the attacked territory. Any land units offloading from a single transport can only be offloaded into a single hostile territory.

## A beaten sea battle still forces one round of land combat for the survivors

**Fit:** match

### Engine

Regardless of how the invading sea battle ends — the attacker is wiped out, the defender is wiped out, or the
attacker retreats — `end_battle` always chains into `attempt_resolve_combat(land, Amphibious)` next. Since no
retreat decision is ever offered before a battle's first round of fire, any land battle that is still contested
(because overland land units and/or air units designated for the assault are present) necessarily fights at
least one round before the attacker could retreat — matching the book's "must still conduct one round... before
they can retreat." If the attacker has no land or air units left at all once the sea step concludes, there is no
contested land battle to open and the assault simply ends, matching "If the attacker does not have any attacking
land or air units left, the amphibious assault is over."

**Fixed since this finding was first written up.** The book's first triggering condition — "if no land units
(carried as cargo) survived the sea combat" — describes cargo that rides the transport through the sea battle
and is lost if the transport is sunk ("Any land units aboard a transport are considered cargo until they
offload... destroyed if the transport is destroyed", p. 13). This finding previously described that condition
as unreachable, because `Unload` placed cargo onto the land territory's `Beaches` layer immediately at Combat
Move time, before the sea battle was ever fought — so a sunk transport's cargo survived regardless ("premature
beaching"). That's fixed: cargo now stays aboard its carrier (recorded via `TurnHistory`'s combat-unload edges,
not placed on the board) until `materialize_amphibious_unloads_for_land` moves it onto `Beaches`, which only
happens once the land's invading sea(s) are no longer contested — immediately if no sea battle was ever needed,
or right after the last invading sea battle concludes. A carrier sunk in that battle is simply not found on the
board when materialization runs, so its cargo never comes ashore — destroyed with the transport, matching p. 13
exactly. `pending_battle.rs`'s `land_step_is_trivial` was extended with `was_amphibious_assault_target` so a
still-pending amphibious target with no on-board presence yet (because its cargo is deferred) is still correctly
recognized as contested rather than mistaken for undefended. Confirmed by running the fix's own dedicated test,
`beach_cargo_stays_aboard_until_the_invading_sea_battle_resolves` (`engine/tests/transport_amphibious.rs`), which
explicitly cites this audit finding in its own comment.

### Code

- `engine/src/action/transition.rs` — `end_battle` (`if let Some(land) = battle.amphibious_target { ...
  attempt_resolve_combat(land, BattleKind::Amphibious, ...) }`, run unconditionally on battle end);
  `execute_general_combat` (`if !self.side_has_units_in_active_battle(BattleSide::Attacker) || ... { return
  self.end_battle(...) }` — ends the assault once the attacker has no units left); calls
  `movement::load::materialize_amphibious_unloads_for_land` once a land's invading seas clear
- `engine/src/action/movement/load.rs` — `materialize_amphibious_unloads_for_land` (takes cargo off a carrier
  still on the board and places it on `Beaches`; a sunk carrier simply isn't found); `apply_unload_step` now
  takes an explicit `into_layer: BoardLayer` rather than branching on `TurnPhase`, and is only called for
  Noncombat Move unloads — Combat Move leaves cargo aboard
- `engine/src/domain/stack/unit_stacks.rs` — `UnitStacks::take_unit` (matches the exact recorded cargo by
  power/unit/count, ignoring the `moved` flag, so it still finds a carrier whose stack was touched by opening
  the sea battle)
- `engine/src/domain/pending_battle.rs` — `land_step_is_trivial` now also checks
  `was_amphibious_assault_target` so a land target with deferred (not-yet-materialized) cargo still reads as
  contested
- `engine/src/domain/state/mod.rs` — `was_amphibious_assault_target`
- Test: `engine/tests/transport_amphibious.rs` — `beach_cargo_stays_aboard_until_the_invading_sea_battle_resolves`

### Book

#### Reference 1 — p. 13

**Summary:** Land units aboard a transport are cargo until they offload; cargo cannot fight in sea combat and
is destroyed if the transport carrying it is destroyed.

**Exact quote:**

> Any land units aboard a transport are considered cargo until they offload. Cargo cannot take part in sea combat and is destroyed if the transport is destroyed.

#### Reference 2 — p. 15

**Summary:** If no cargo land units survived the sea combat, or the attacking sea units withdrew from it, any
other units designated for the land attack — including air units — must still fight one round of land combat
before retreating.

**Exact quote:**

> If no land units (carried as cargo) survived the sea combat, or if the attacking sea units withdrew from the sea combat, then any other units that were designated to participate in the land attack (including air units) must still conduct one round of land combat in a regular attack on the intended hostile territory before they can retreat.

#### Reference 3 — p. 15

**Summary:** If the attacker has no attacking land or air units left, the amphibious assault ends.

**Exact quote:**

> If the attacker does not have any attacking land or air units left, the amphibious assault is over.

## Air units split between the sea battle and the coastal attack, and can't switch

**Fit:** match

### Engine

An attacking air unit's own Combat Move destination — the invading sea zone, or the coastal land territory — is
its declaration of which half of the amphibious assault it joins; the engine has no separate "assignment" flag
because the destination itself is the commitment. Since a unit cannot move twice within the same Combat Move,
and Noncombat Move never re-enters combat, the assignment is structurally unchangeable after Combat Move
resolves. Each sub-battle's participants are read from the stacks physically present in that battle's own
territory (`active_battle.territory` — the sea zone for step 1, the land for step 3), so a sea-assigned air unit
cannot be pulled into the land round and vice versa. Attacking air units in either part of the assault retreat
by the normal attacker-retreat rules of whichever sub-battle they're in (Condition B); if there is a retreat and
overland units are also present, air and overland retreat together (`validate_retreat`/`legal_retreat_destinations`
filter land/sea attackers separately from air, but gate a land/sea retreat on air also being able to retreat, and
vice versa — `nonair`/`air_to_retreat` in `decision.rs`). All aircraft remain wherever the assault left them and
land only in the subsequent Noncombat Move phase. A defending air unit based in the coastal territory is only
ever a participant in that territory's own land-battle stacks; it is never present as a defender in the separate
sea-zone battle, so it cannot fight there.

### Code

- `engine/src/action/combat/decision.rs` — `validate_retreat`/`validate_retreat_location`
  (land/sea attackers retreat to an adjacent territory they came through; `air_to_retreat` is gated so it
  retreats alongside `nonair_to_retreat` when both are present), `legal_retreat_destinations`
- `engine/src/domain/active_battle.rs` — `ActiveBattle::territory` scopes a battle's participants to one
  territory (the sea for step 1, the land for step 3); defending air based in the land territory is never in the
  sea battle's stack set
- `engine/src/action/movement/path.rs` — ordinary Combat Move destination validation for air (no amphibious-
  specific carve-out needed: the destination is the sea zone or the land territory, not both)

### Book

#### Reference 1 — p. 12

**Summary:** If an amphibious assault involves a sea combat, participating air units must move to either the
sea zone or the land territory, and will only take part in whichever part of the assault they moved to.

**Exact quote:**

> If an amphibious assault involves a sea combat, any air units participating in the assault must move to either the sea zone or the land territory. They will then participate only in the part of the assault to which they have moved.

#### Reference 2 — p. 16

**Summary:** Each attacking air unit fights in either the sea battle or the coastal-territory attack, never
both; the attacker must declare which air units go to which part and cannot change the assignment afterward. At
the end of the assault, all aircraft stay in place and land during Noncombat Move. Defending air in the
territory can only fight there, not in the sea combat.

**Exact quote:**

> Air Units: Each attacking air unit can participate in the sea battle or the attack on the coastal territory; it cannot do both. The attacking player must declare which air units are involved in each part of the attack and cannot change their assignments later. At the end of the amphibious assault, all aircraft remain in place; they will land during the Noncombat Move phase. Air units defending in a territory can only fight in that territory. They cannot participate in the sea combat.

#### Reference 3 — p. 15

**Summary:** Attacking air units, whether in the sea combat or the coastal-territory attack, retreat under the
normal attacker-retreat rules. If there is a retreat, air units and any overland units retreat together.

**Exact quote:**

> Attacking air units, whether involved in the sea combat or the attack on the coastal territory, can retreat according to the attacker retreat rules (Condition B—Attacker Retreats, pg. 18). If there is a retreat, air units and overland units (if any) must retreat at the same time. Air units will land during the Noncombat Move phase.

---

## Notes

- **Scope boundary with the territory-status audit.** The territory-status survey's grouping **"Amphibious
  assaults go into hostile land; the sea may start hostile"** (pp. 12, 13, 15, 30) already covers, and is the
  canonical source for:
  - the sea zone's friendly/hostile status at the start and end of the assault, and the rule that a hostile sea
    must become friendly through sea combat before the assault can proceed;
  - the four exceptions letting a Combat Move end in a non-hostile space (including "sea units that will be
    participating in an amphibious assault from an uncontested sea zone");
  - that a transport which loaded in Combat Move must offload to hostile land as part of the assault, or retreat
    during the sea-combat step, while attempting to do so;
  - the rule that a transport may not offload for an assault into a sea zone with ignored enemy submarines
    unless at least one of the attacker's own warships is also present there at the end of Combat Move (scope
    item 8 above). Re-checking this from the sequencing angle found nothing further to add: the check is a
    Combat Move-time validation (`validate_amphibious_ignored_sub_warship` in
    `engine/src/action/movement/combat.rs`), not something re-evaluated at any later point in the Conduct Combat
    sequence, so there is no separate "sequence" rule here beyond what that document already states.

  This document deliberately does not re-quote or re-score that grouping; it is cross-referenced by name per the
  assignment brief.

- **Genuine finding, not a duplicate:** the "cargo is destroyed if the transport is destroyed" rule (p. 13,
  quoted above) and its consequence for the "no land units survived the sea combat" trigger (p. 15) are *not*
  covered by the territory-status document (which quotes p. 13 only up to the ignored-submarines-need-a-warship
  sentence, stopping short of the cargo sentence that follows it). This document is the only place in the
  parallelized audit that evaluates it.

- Quotes are from a `pdftotext` extract of the printed 1942 2e rulebook (`/tmp/aa1942.txt` / per-page files under
  `rulebook_pages/` at generation time). Two-column layouts may leave minor extraction artifacts; wording is
  otherwise verbatim.
- Verification used `cargo test -p axis-engine --features test-support` against the existing amphibious test
  suites, plus one throwaway integration test (written, run, and deleted during this audit; its temporary
  `engine/Cargo.toml` `[[test]]` registration was also reverted) that unloaded cargo onto a defended beach and
  then destroyed the carrying transport in the ensuing sea battle, confirming the cargo-survival finding above
  empirically.
- **Re-verification (post-fix):** this file's original "partial" finding (cargo surviving a sunk transport,
  the "premature beaching" bug) is now `match`, after rebasing onto `origin/master` picked up `d58de65` ("Fix
  premature beaching: defer amphibious cargo unload until the invading sea battle resolves"). Confirmed by
  running the fix's own dedicated test (`cargo test -p axis-engine --test transport_amphibious
  beach_cargo_stays_aboard_until_the_invading_sea_battle_resolves`), whose own source comment names this audit
  finding directly.
