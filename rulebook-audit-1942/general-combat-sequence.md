# General Combat sequence mechanics in 1942 Second Edition

Rules-compliance audit of `axis-engine` against the printed 1942 Second Edition rulebook,
scoped to **pages 16, 17, and 18 in full** (Phase 3 / Conduct Combat, step 3: General Combat —
the battle-strip placement, submarine surprise strike, attacker/defender fire, hit-allocation
constraints, press-attack-or-retreat gating, and conclude-combat capture/production steps).
Follows the quote-by-quote, grouped-by-rule-identity format of the prior territory-status,
strategic-bombing-raids, and victory-conditions-economy audits.

| | |
| --- | --- |
| Edition | Axis & Allies 1942 Second Edition (printed rulebook) |
| Engine baseline | `cc2cd119d39f64ac4d2f8183834d8b6da5efc429` |
| Scope | Pages 16–18 (General Combat Sequence, steps 1–7) |
| Rules | 10 (9 match, 1 partial, on that baseline) |
| Book references | 24 (pp. 16–18) |

Each rule has:

- **Fit** — `match` / `partial` / `missing`, as the prior audits' convention uses.
- **Engine** — how `axis-engine` implements it.
- **Code** — indexed paths / symbols.
- **Book** — for each printed reference: a short **Summary** (paraphrase) plus an **Exact quote**
  (verbatim from the rulebook text extract; whitespace normalized from PDF extraction).

Two rule groupings that overlap this scope are owned by the prior **territory-status-1942**
audit and are not re-derived here — see [Notes](#notes) for the cross-reference.

## Contents

- [The General Combat Sequence is a fixed, numbered step order](#the-general-combat-sequence-is-a-fixed-numbered-step-order)
- [Multiple contested spaces resolve one at a time, attacker's choice of order, no reinforcements](#multiple-contested-spaces-resolve-one-at-a-time-attackers-choice-of-order-no-reinforcements)
- [Industrial complexes, AAA, and transports are never on the battle strip](#industrial-complexes-aaa-and-transports-are-never-on-the-battle-strip)
- [Cargo doesn't roll, can't be a casualty, and dies with its ship](#cargo-doesnt-roll-cant-be-a-casualty-and-dies-with-its-ship)
- [A co-present ally's units are not placed on the battle strip](#a-co-present-allys-units-are-not-placed-on-the-battle-strip)
- [Submarine surprise strike: asymmetric thresholds, decide-before-rolling, repeats each round](#submarine-surprise-strike-asymmetric-thresholds-decide-before-rolling-repeats-each-round)
- [Hit allocation: simultaneous per-value rolling and "as many hits as possible"](#hit-allocation-simultaneous-per-value-rolling-and-as-many-hits-as-possible)
- [Defenseless Transports: an unrolled auto-destroy shortcut](#defenseless-transports-an-unrolled-auto-destroy-shortcut)
- [Press attack or retreat: combat continues until one side is wiped out or the attacker retreats](#press-attack-or-retreat-combat-continues-until-one-side-is-wiped-out-or-the-attacker-retreats)
- [Conclude combat: production adjusts, IC transfers but can't mobilize until next turn, damage persists](#conclude-combat-production-adjusts-ic-transfers-but-cant-mobilize-until-next-turn-damage-persists)

## The General Combat Sequence is a fixed, numbered step order

**Fit:** match

### Engine

`CombatStep` is a closed enum whose variants are exactly the rulebook's numbered steps (minus
step 1, which has no discrete action — see the next section — and minus step 7, which is
`end_battle` rather than a `CombatStep` the player acts in): `SelectBombardment` /
`BombardCasualties` (amphibious-only, outside this page range), `AaaCasualties`, `Submerge{side}`
(step 2), `Casualties{side, firststrike}` (steps 3–5, with `firststrike` distinguishing the
submarine-surprise-strike casualty pass from the general-combat one), and `AttackerDecision`
(step 6). The `GameState::next_phase` state machine in `action/transition.rs` walks these in
exactly the book's order every round: `determine_attacker_submersibles` → `Submerge{Attacker}` →
`determine_defender_submersibles` → `Submerge{Defender}` → `execute_first_strike` (step 2's
dice) → `Casualties{Defender, firststrike:true}` → `Casualties{Attacker, firststrike:true}` →
`execute_general_combat` (steps 3–4's dice, rolled together) → `Casualties{Defender,
firststrike:false}` (step 5) → `Casualties{Attacker, firststrike:false}` → `AttackerDecision`
(step 6) → loop back to `determine_attacker_submersibles` on Press, or `end_battle` (step 7) on
Retreat-with-no-units-left or a wipeout. Every transition is a plain Rust match with no
alternate path, so the step order cannot be skipped or reordered by a malformed action — an
action is only valid when `PhaseAction::valid_for(self.phase)` accepts it for the current step.

Step 1 ("Place units along the battle strip") has no dedicated action or `CombatStep` variant: in
the digital engine, units are already positioned on the board (`BoardPlacements`) by the time
Conduct Combat starts, and "being on the battle strip" is realized as a `BattleSidePred`
classification (attacker/defender relative to the alliance in combat) applied when rolling dice
or selecting casualties, not as a separate placement step. The rulebook's two carve-outs for step
1 — AAA/transports beside the strip with no combat value, and cargo not rolling/not a casualty
target — are realized the same way (see below) rather than as a placement UI step.

### Code

- `engine/src/domain/phase.rs` — `CombatStep` enum (`SelectBombardment`, `BombardCasualties`,
  `AaaCasualties`, `Submerge { battleside }`, `Casualties { battleside, firststrike }`,
  `AttackerDecision`)
- `engine/src/action/transition.rs` — `attempt_aaa_defense` → `begin_combat_round` →
  `determine_attacker_submersibles` → `determine_defender_submersibles` → `execute_first_strike`
  → `enter_attacker_first_strike_casualties` → `execute_general_combat` →
  `enter_attacker_casualties_or_order` → `enter_attacker_order_or_end` → `attempt_attacker_combat_decision`
  → `end_battle`
- `engine/src/domain/state/mod.rs` — `active_battle_stacks_owned` (`fighting_stacks_at`: Default ∪
  Beaches layers at the battle territory — the live "battle strip" the rest of combat reads)
- `engine/tests/combat_flow.rs` — `resolve_combat_enters_attacker_decision_when_no_first_strike`,
  `aaa_fires_immediately_on_resolve_and_requires_air_casualties`

### Book

#### Reference 1 — p. 16

**Summary:** General Combat is resolved by following a fixed, numbered sequence: place units on
the battle strip; submarine surprise strike or submerge; attacking units fire; defending units
fire; remove defender's casualties; press attack or retreat; conclude combat.

**Exact quote:**

> General Combat Sequence
>      1.   Place units along the battle strip
>      2.      Submarine surprise strike or submerge
>      		        (sea battles only)
>      3.   Attacking units fire
>      4.   Defending units fire
>      5.   Remove defender’s casualties
>      6.   Press attack or retreat
>      7.   Conclude combat

#### Reference 2 — p. 16

**Summary:** Combat is resolved by following the General Combat sequence.

**Exact quote:**

> Combat is resolved by following the General Combat sequence.

#### Reference 3 — p. 16

**Summary:** The battle strip has two labeled sides; place all attacking and defending land, sea,
and/or air units aligned with the column matching their attack or defense value. A unit scores a
hit by rolling its column's value or less.

**Exact quote:**

> Step 1. Place Units Along the Battle Strip
> The battle strip has two sides, labeled “Attacker” and “Defender.” Place all of the attacking and defending land, sea, and/or air
> units from the battle onto their respective sides aligned with the number columns that contain those units’ names and silhouettes.
> Industrial complexes don’t participate in general combat, as they may only be attacked and damaged by strategic bombing
> raids. The number in a unit’s column identifies that unit’s attack or defense value. An attacking or defending unit must roll its
> column’s attack or defense value number or less in order to score a hit.

## Multiple contested spaces resolve one at a time, attacker's choice of order, no reinforcements

**Fit:** match

### Engine

`GameState::pending_battles()` lists every contested territory for the current power, ordered
first by `BattleKind` (`StrategicBombing` < `Amphibious` < `Regular`, enforced by
`validate_battle_order`/`CombatError::MustResolveFirst`) and then only by territory id for
tie-breaking within a kind — `resolvable_battles()` returns *all* pending battles of the current
lowest kind, so when several territories of the same kind are contested the attacker is free to
pick any one of them via `ResolveCombat { territory, kind }`; nothing forces a particular
territory-id order within a kind. Only one `ActiveBattle` exists on `GameState` at a time
(`Option<ActiveBattle>`), and a territory is not removed from `pending_battles()` until
`end_battle` fully resolves it (casualties applied, capture resolved) and sets `active_battle` back
to `None` — so each space is "resolved separately and completely" before the next can be opened;
there is no way to interleave two battles' rounds. "No new units can enter as reinforcements"
falls out of ordinary phase gating: `CombatMove` is only a legal action while `self.phase ==
TurnPhase::CombatMove`, and by the time any battle opens the state machine has already moved past
that phase into `CombatSelectBattle`/`Combat`, so no action exists that could add units to a
territory mid-battle.

### Code

- `engine/src/domain/pending_battle.rs` — `pending_battles`, `resolvable_battles`,
  `validate_battle_order` (kind-ordering only; territory choice within a kind is free)
- `engine/src/domain/active_battle.rs` — `ActiveBattle::validate`/`create` (single `active_battle`
  slot; `debug_assert!` that regular/sea battles are never auto-chained)
- `engine/src/action/transition.rs` — `end_battle` → `after_pending_resolved` (only re-enters
  `CombatSelectBattle` once the current battle is fully drained)
- `engine/src/action/mod.rs` / `PhaseAction::valid_for` — `CombatMove` is rejected outside
  `TurnPhase::CombatMove`

### Book

#### Reference 1 — p. 16

**Summary:** Resolve combat in each space with your units that also has enemy units or is
enemy-controlled, by the General Combat sequence. All spaces are considered to resolve "at the
same time", but each is actually resolved separately and completely before moving to the next.
The attacker decides the order.

**Exact quote:**

> In this step, you resolve combat in each space that contains your units and
> either contains enemy units or is enemy-controlled. Combat is resolved by
> following the General Combat sequence. Combat in each space takes place at
> the same time, but each affected territory or sea zone is resolved separately
> and completely before resolving combat in the next contested space.
> The attacker decides the order of spaces in which each combat occurs.

#### Reference 2 — p. 16

**Summary:** No new units can enter as reinforcements once combat has begun in a space. Attacker
and defender in a space are considered to fire simultaneously, though dice are rolled in sequence
(attacker, then defender) for convenience.

**Exact quote:**

> No new units can enter as reinforcements once combat has begun. Attacking
> and defending units in each space are considered to fire at the same time,
> but for ease of play you roll dice in sequence: attacker first, then defender.

## Industrial complexes, AAA, and transports are never on the battle strip

**Fit:** match

### Engine

Industrial complexes are modeled as `StructureStack`s in `GameState.structures`, a map entirely
separate from `BoardPlacements`' `UnitStack`s — they are structurally incapable of appearing in
`fighting_stacks_at`, so they can never be rolled against or chosen as a casualty in General
Combat; only the dedicated strategic-bombing code path (`action/combat/strategic_bombing.rs`,
out of this page range) can damage one. Antiaircraft artillery and transports are ordinary
`UnitStack`s with catalog combat stats `attack: 0, defense: 0` (`UNIT_AAA`/unit id `0` and the
1942 transport, unit id `11`, in `config/components/1942/base.json`) — `roll_hits_with_policy`
short-circuits to `0` hits whenever `threshold == 0`, so these units are never actually rolled in
steps 3/4 (realizing "no combat value" exactly, not merely a value that never happens to hit).
They remain fully present in `fighting_stacks_at`, so `eligible_casualties` still offers them as
casualty targets once no other eligible unit remains (see the hit-allocation section) — matching
"still participants in the battle and may be taken as casualties" even though they never fire.

### Code

- `engine/src/domain/structure/mod.rs` — `StructureStack`, `GameState.structures: BTreeMap<TerritoryId, StructureStack>` (disjoint from `BoardPlacements`)
- `config/components/1942/base.json` — AAA (`"defense": 0`) and transport (unit `11`, `"attack": 0, "defense": 0`) stats
- `engine/src/random/mod.rs` — `roll_hits_with_policy`: `if dice == 0 || threshold == 0 { return 0; }`
- `engine/src/action/combat/casualties/query.rs` — `eligible_casualties` (keeps 0-value units eligible as casualty targets)

### Book

#### Reference 1 — p. 16

**Summary:** Industrial complexes don't participate in general combat; they can only be attacked
and damaged by strategic bombing raids.

**Exact quote:**

> Industrial complexes don’t participate in general combat, as they may only be attacked and damaged by strategic bombing
> raids.

#### Reference 2 — p. 16

**Summary:** AAA and transports have no combat value and are not represented on the battle strip.
Place them beside the strip; they are still participants and may be taken as casualties.

**Exact quote:**

> Antiaircraft artillery units and transports have no combat value and are not represented on the battle strip. Place these units
> beside the battle strip, as they are still participants in the battle and may be taken as casualties.

## Cargo doesn't roll, can't be a casualty, and dies with its ship

**Fit:** match

### Engine

Cargo (land units, or guest fighters on a carrier) is not a separate `UnitStack` placed at the
battle territory at all — it is held inside the carrying ship's own `AbilityState::cargo` field
(a nested `UnitStacks` hold on that one `UnitStack`). Because `fighting_stacks_at` only returns
the territory's top-level stacks, cargo is structurally absent from every roll
(`roll_side`/`roll_aaa`) and every casualty query (`eligible_casualties`) — there is no
code path that could select it as a target, matching "cargo does not roll for hits, nor can it be
chosen as a casualty" without a dedicated exclusion rule being needed. When the carrying ship is
destroyed, `apply_casualty_in_active_battle_at_layer` removes the whole `UnitStack` (cargo field
included) from the board in one step, so the cargo is destroyed together with its ship by
construction, not by a separate "kill the cargo too" step. (Defending carrier fighters are
launched free onto the sea layer before combat opens — `air_carrier::launch_defender_aircraft_from_carriers`
— so a destroyed carrier never needs to eject air cargo; that launch is itself a byproduct of
"guest fighters cannot fight from aboard a defending carrier".)

### Code

- `engine/src/domain/stack/unit_stack.rs` — `AbilityState.cargo: Option<Box<UnitStacks>>` (nested hold, not a sibling stack)
- `engine/src/domain/state/mod.rs` — `fighting_stacks_at`/`active_battle_stacks_owned` (top-level stacks only)
- `engine/src/action/combat/casualties/apply.rs` — `apply_casualty_in_active_battle_at_layer` (removes the whole stack, cargo included)
- `engine/src/action/movement/air_carrier.rs` — `launch_defender_aircraft_from_carriers`

### Book

#### Reference 1 — p. 16

**Summary:** In a sea battle, place cargo (own or an ally's) beside the carrying transport or on
the carrying carrier. Cargo does not roll for hits and cannot be chosen as a casualty; it is lost
with its ship if that ship is destroyed.

**Exact quote:**

> In a sea battle, place any cargo (whether your own units or an ally’s) beside the transport ship or on the aircraft carrier (guest fighters)
> that is carrying it. Cargo does not roll for hits, nor can it be chosen as a casualty. It is lost with the ship carrying it if that ship is destroyed.

## A co-present ally's units are not placed on the battle strip

**Fit:** match

### Engine

`BattleSidePred::matches` for `BattleSide::Defender` is `!attacker.alliance.matches(stack)` —
i.e. "defender" means "not the attacker's alliance", and `BattleSide::Attacker` means "exactly the
attacker's own `PowerId`". A stack belonging to a third power on the attacker's own alliance
therefore matches *neither* predicate: it is not the attacker (wrong `PowerId`) and not the
defender (same alliance). Such stacks stay physically present in `fighting_stacks_at` (same
territory, same layer) but are invisible to every battle-side filter used for rolling
(`roll_side`), casualty eligibility (`eligible_casualties`), and the press/retreat unit count
(`side_has_units_in_active_battle`) — realizing "not placed along the battle strip... remain out
of play for this combat sequence" as a classification rather than a removal. This is the same
mechanism the prior territory-status audit's "Friendly powers share spaces and do not attack each
other" grouping documents for the general multinational-forces rule; this entry's scope is
specifically that the mechanism also keeps a co-present ally off the battle strip of an
attacker's own sea fight, per this page's placement step.

### Code

- `engine/src/domain/stack/unit_predicate.rs` — `BattleSidePred::matches` (`Defender` = `!attacker.alliance.matches(stack)`; `Attacker` = exact `PowerId` match)
- `engine/src/domain/state/mod.rs` — `fighting_stacks_at` (returns all stacks at the territory, ally included; filtering happens downstream)

### Book

#### Reference 1 — p. 16

**Summary:** If you are attacking in a sea zone that already contains friendly units, your ally's
units are not placed along the battle strip and remain out of the combat sequence.

**Exact quote:**

> If you are attacking in a sea zone that already contained friendly units, your ally’s units are not placed along the battle strip,
> but remain out of play for this combat sequence.

## Submarine surprise strike: asymmetric thresholds, decide-before-rolling, repeats each round

**Fit:** match

### Engine

Step 2 is modeled as two sequential `CombatStep::Submerge { battleside }` pauses — Attacker then
Defender — reached via `determine_attacker_submersibles`/`determine_defender_submersibles`, each
of which only enters the pause when that side actually has an *active* Submersible unit present
(`with_active_submersible`, gated off by an enemy `AntiSubmarine` tag — the destroyer). A
`Move` action during a `Submerge` step (validated by `combat::submerge::validate_for_submerge`)
relocates the chosen subs (all, some, or none) to the `BoardLayer::Retreated` overlay in the same
territory; anything left on `BoardLayer::Default` is still a live participant. Both submerge
decisions (attacker, then defender) are made and applied before `execute_first_strike` rolls a
single die: `attempt_submerge` for the attacker side calls `determine_defender_submersibles` next
(no rolling), and only the defender's submerge resolution calls `execute_first_strike` — so no
dice are rolled until both sides have committed, matching "decisions... must be made before any
dice are rolled by either side. The attacking player decides first."

`execute_first_strike` rolls `with_active_first_strike` stacks for **both** `BattleSide::Attacker`
and `BattleSide::Defender` in one `roll_and_store_hits` call/RNG batch, using `roll_side`'s
ordinary `effective_attack`/`effective_defense` lookup — there is no hardcoded "2 or less" /
"1 only" split anywhere in the combat code. The asymmetry is purely a catalog-data fact: the
1942 Submarine (`config/components/1942/base.json` unit id `6`) has `"attack": 2, "defense": 1`,
so an attacking sub hits on a roll of 1–2 and a defending sub hits only on a roll of 1 — exactly
the book's stated asymmetry, verified directly from the shipped config rather than inferred.
Rolling both sides together (rather than literally sequentially, as the book's prose describes
for manual play) is the same design the engine uses for steps 3–4 and is faithful to "fire at the
same time" (Reference 2 under "Multiple contested spaces" above): since hits are computed from
the pre-casualty stack list before either side's casualties are chosen, a defending sub marked as
a casualty from the attacker's strike has already "returned fire" in the same roll, matching the
book's requirement that defending subs chosen as casualties from the attacker's fire still get to
fire before removal.

Submerged subs move to `BoardLayer::Retreated`, which `active_battle_stacks_owned`
(`fighting_stacks_at` = Default ∪ Beaches only) never reads — so a submerged sub cannot be rolled
against and, independently, `validate_casualties` hard-rejects any casualty selection that names a
`BoardLayer::Retreated` stack (`CombatError::BadCasualties`) and `eligible_casualty_stacks` never
lists one — three independent layers of enforcement for "submerged submarines cannot be chosen as
a casualty". The step is re-entered every round via `AttackOrder::Press` →
`combat::decision::begin_next_round` → `determine_attacker_submersibles`, so it genuinely repeats
"during each round of combat" rather than only once per battle, and it is skipped whenever the
enemy has an active destroyer (`with_active_submersible`/`with_active_first_strike` are both
gated by the same `AntiSubmarine`-tag suppression) — in that case the sub rolls in `execute_general_combat`
alongside everyone else, matching "submarines fire in step 3 or 4 rather than step 2." Hits a
surviving-but-damaged unit absorbs during this step (e.g. a Battleship's `SustainDamage` flip from
undamaged to damaged) are stored on the live board `UnitStack`, not on any per-round scratch
state, so they persist across rounds exactly as "remain in effect until the end of the combat"
requires — the same storage that lets strategic-bombing/SBR damage persist across turns (see the
conclude-combat section below).

### Code

- `engine/src/domain/phase.rs` — `CombatStep::Submerge { battleside }`
- `engine/src/action/transition.rs` — `determine_attacker_submersibles`, `determine_defender_submersibles`, `attempt_submerge`, `execute_first_strike`
- `engine/src/action/combat/submerge.rs` — `validate_for_submerge` (same-territory, `BoardLayer::Retreated` destination, subset of eligible subs)
- `engine/src/domain/combat/mod.rs` — `eligible_submerge_stacks`, `roll_side` (generic attack/defense lookup, no hardcoded thresholds)
- `engine/src/domain/stack/unit_predicate.rs` — `with_active_submersible`, `with_active_first_strike` (both suppressed by enemy `AntiSubmarine`)
- `config/components/1942/base.json` — Submarine (unit `6`): `"attack": 2, "defense": 1`, abilities `Submersible`/`FirstStrike`/`SubnauticalMovement` all `suppressed_by: "AntiSubmarine"`
- `engine/src/action/combat/casualties/validate.rs` — `validate_casualties` rejects any `BoardLayer::Retreated` casualty selection
- `engine/src/action/combat/casualties/query.rs` — `eligible_casualty_stacks` (Default/Beaches layers only)
- `engine/src/action/combat/submerge.rs` (inline `#[cfg(test)]` module) — `submerge_moves_units_to_retreated_layer_and_restores_them`, `rejects_submerge_move_to_non_retreated_layer`

### Book

#### Reference 1 — p. 16

**Summary:** This step is specific to attacking and defending submarines, resolved before all
other units fire (steps 3–5). Either side may submerge all, some, or none of its submarines — but
if the opponent has a destroyer in the battle, that side's submarines cannot submerge or strike
and fire normally in steps 3/4 instead. Submerge decisions must be made before any dice are
rolled, attacker deciding first.

**Exact quote:**

> This step is specific to attacking and defending submarines. Before all other units fire and resolve casualties (steps 3–5),
> both attacking and defending submarines can choose to either make a Surprise Strike die roll or submerge. A player may choose
> to submerge all, some, or none of his or her submarines. However, if your opponent has a destroyer in the battle, your attacking
> or defending submarines cannot submerge or make a Surprise Strike and combat proceeds normally with your submarines firing
> along with your other units in step 3 or 4.
>
> Attacking or defending submarines that choose to submerge are immediately removed from the battle strip and returned to the
> game board in the contested sea zone, removing them from the remaining battle sequences.
>
> Note: Decisions on whether attacking and defending submarines will fire or submerge must be made before any dice are rolled
> by either side. The attacking player decides first.

#### Reference 2 — p. 16

**Summary:** Each attacking submarine rolls one die; a roll of 2 or less is a hit, and the
defender assigns one sea-unit casualty per hit (submarines can't hit air units).

**Exact quote:**

> Each attacking submarine conducting a Surprise Strike rolls one die. Attacking submarines that roll a “2” or less score a hit.
> After the attacking player has rolled for all attacking submarines, the defender chooses one sea unit (submarines cannot hit air
> units) for each hit scored and moves it behind the casualty strip.

#### Reference 3 — p. 17

**Summary:** Then each defending submarine rolls one die; only a roll of exactly 1 is a hit, and
the attacker assigns one casualty per hit. Transports can only be a casualty if no other eligible
unit exists. A submerged submarine cannot be chosen as a casualty — it was already removed from
the battle.

**Exact quote:**

> Then each defending submarine conducting a Surprise Strike rolls one die. Defending submarines that roll a “1” score a hit.
> After the defending player has rolled for all defending submarines, the attacker chooses one sea unit for each hit scored and
> removes it from play.
> Note: In both cases, attacking or defending, transports can only be chosen as a casualty if there are no other eligible units.
> Submerged submarines cannot be chosen as a casualty since they have been removed from the battle.

#### Reference 4 — p. 17

**Summary:** Once both sides' surprise-strike submarines have fired, the resulting casualties are
removed and this step is over for the round. The step repeats every round that there are
submarines present and no opposing destroyer. Hits that only damage (rather than destroy) a unit
persist until the end of combat.

**Exact quote:**

> Once all attacking and defending submarines that conducted a Surprise Strike have fired, the casualties they have generated
> are removed from the game and this step is over for this round of combat. As long as there are attacking and/or defending
> submarines and no opposing destroyers, this step is repeated during each round of combat. Any hits made during this step that
> do not destroy units (such as battleships) remain in effect until the end of the combat.

## Hit allocation: simultaneous per-value rolling and "as many hits as possible"

**Fit:** match

### Engine

Steps 3 and 4 are rolled together, not sequentially, by `execute_general_combat`: one
`roll_and_store_hits` call rolls every non-first-strike attacker stack and every non-first-strike
defender stack from the *same* pre-casualty battle-stack snapshot, inside one RNG batch
(documented on `roll_and_store_hits`: "Both sides fire inside one batch: the defender's return
fire is simultaneous, so it must not be separately predictable from the attacker's"). Within
`roll_side`, each `UnitStack` rolls `stack.count` dice at its `effective_attack`/`effective_defense`
value via `roll_hits_with_policy` — this realizes "roll for units with the same value at the same
time" (the physical act of grouping same-valued dice is a manual-play convenience; mathematically
rolling per-stack within one batch produces an identical hit distribution, so no separate
grouping-by-value step is needed for correctness).

The book's "as many hits as possible must be assigned" constraint — illustrated by a cruiser
(unconstrained) and two submarines (sea-only) scoring three hits against a destroyer, a carrier,
and a fighter, where the submarine hits *must* go to the ships so the cruiser's hit is forced onto
the fighter — is implemented generically in `casualties/hits.rs`. `assign_hits_allowing_overkill`
is a validator, not a solver: it checks that the casualties the acting player chose admit *some*
valid hit→slot assignment, and that no scored hit is left over while a unit that hit could still
apply to exists among the *remaining* (un-chosen) eligible units. The matching itself
(`expand_hits_by_priority`) processes the narrower-constrained hits (firer `HitConstraint::Air`/
`::Sea`, e.g. submarines) before the unconstrained ones (`HitConstraint::Any`, e.g. a cruiser),
greedily claiming the first open valid slot for each. Because `Any` is a strict superset of what
`Air`/`Sea` can hit, resolving the narrowest hits first and the broadest last is provably optimal
for this kind of nested-constraint bipartite matching — it reproduces the book's own cruiser/
submarine example exactly (the two sea-only submarine hits claim the ships first, leaving only the
fighter for the cruiser's any-target hit) without the book's example needing to be special-cased.
`hit_can_apply` additionally folds in unit-level `Immunity` (not just the coarse
`HitConstraint`): the 1942 Submarine (unit `6`) carries an `Immunity` ability naming the fighter
and bomber unit ids, `suppressed_by: AntiSubmarine` — so air hits cannot be assigned to a
submarine unless the air unit's own side has an active destroyer in the battle, matching "hits
from air units cannot be assigned to submarines unless there is a destroyer that is friendly to
the air units in the battle" with the *fighter/bomber* side having `HitConstraint::Any` (air units
are not constrained away from subs by their own firer rule — the restriction is modeled as the
submarine's target-side immunity, which is the correct place to put it since it is the sub's
ability, not the air unit's, that is suppressed by an enemy destroyer). Transport-last-resort is a
separate, independent check (`validate_last_casualties_last`): the 1942 Transport (unit `11`,
cost 7) is the only unit in the catalog with the `LastCasualty` tag, and any casualty selection
naming a `LastCasualty` unit while a non-`LastCasualty` unit remains eligible is rejected with
`CombatError::TransportBeforeWarship` — directly matching "transports can only be chosen as a
casualty if there are no other eligible units", independent of whichever hit happened to be the
one assigned to it.

### Code

- `engine/src/domain/combat/mod.rs` — `roll_side`, `roll_and_store_hits` (doc comment on simultaneity)
- `engine/src/action/combat/casualties/hits.rs` — `expand_hits_by_priority` (narrow-constraint-first ordering), `hit_can_apply` (constraint + `Immunity`), `assign_hits_allowing_overkill`
- `engine/src/action/combat/casualties/validate.rs` — `validate_casualties`, `validate_last_casualties_last` (`CombatError::TransportBeforeWarship`)
- `engine/src/domain/api/impls/mod.rs` — `HitConstraint::can_hit` (`Any` / `Air` / `Sea`)
- `config/components/1942/base.json` — Submarine (unit `6`) `Immunity` ability (targets `[4, 5]` = fighter/bomber, `suppressed_by: AntiSubmarine`); fighter/bomber (units `4`/`5`) `"hit_constraint": "Any"`; Transport (unit `11`) `LastCasualty` ability (sole holder in the catalog)
- `engine/src/domain/combat/mod.rs` tests — `rejects_transport_casualty_while_warship_remains`, `accepts_transport_after_all_warships_lost`, `rejects_mixed_casualties_when_warship_still_available`, `air_hits_blocked_by_sub_immunity_without_asw`, `air_hits_assign_to_sub_when_enemy_asw_present`, `surface_hits_assign_to_sub_without_asw`, `accepts_overkill_when_all_eligible_units_are_taken`, `rejects_under_assignment_while_hittable_units_remain`

### Book

#### Reference 1 — p. 17

**Summary:** Attacking units roll together by attack value; a hit forces the defender to pick a
casualty. As many hits as possible must be assigned — illustrated by a cruiser and two submarines
scoring three hits where the submarine hits must go to the ships and the cruiser's hit is forced
onto the fighter, since a submarine hit cannot be "spent" on an air unit.

**Exact quote:**

> Step 3. Attacking Units Fire (Land and Sea Battles)
> Roll one die for each attacking unit with an attack value that did not fire or submerge in step 2. Roll for units with the same
> attack value at the same time. For example, roll all units with an attack value of “3” at the same time. An attacking unit scores
> a hit if you roll its attack value or less. After the attacking player has rolled for all attacking units, the defender chooses one
> unit for each hit scored and moves it behind the casualty strip. All units behind the casualty strip will return fire in step 4.
>
> As many hits as possible must be assigned. For instance, if a cruiser and two submarines attack a destroyer and a carrier with a
> fighter and score three hits, the defender must assign the cruiser hit to the fighter and the submarine hits to the ships. The defender
> may not assign the cruiser hit to a ship, because the submarines cannot hit the fighter and one submarine hit would be lost.

#### Reference 2 — p. 17

**Summary:** Defending units (including those already marked as casualties from step 3) roll
together by defense value; same "as many hits as possible" constraint applies to the attacker's
casualty choices, illustrated by the mirrored destroyer/fighter example.

**Exact quote:**

> Step 4. Defending Units Fire (Land and Sea Battles)
> Defending units roll one die for each unit with a defense value, including units that have been moved behind the casualty strip,
> that did not fire or submerge in step 2. Roll for units with the same defense value at the same time. A defending unit scores a
> hit if you roll its defense value or less.
> After the defending player has rolled for each defending unit with a
> defense value, the attacker chooses one unit for each hit scored and removes
> it from play.
>
> As many hits as possible must be assigned. For instance, if a cruiser and a
> submarine are defending against a destroyer and a fighter and the defender scores
> two hits, the attacker must assign the submarine hit to the destroyer and the cruiser
> hit to the fighter. The attacker may not assign the cruiser hit to the destroyer, as the
> submarine cannot hit the fighter and its hit would be lost.

#### Reference 3 — p. 17

**Summary:** Submarines that fired in step 2 can't fire again in steps 3/4 that same round; if an
enemy destroyer is present they fire in step 3/4 instead of step 2. Air units' hits cannot be
assigned to submarines unless a friendly destroyer is present; hits can only go to transports if
no other eligible unit exists.

**Exact quote:**

> Specific to Sea Battles: In both steps 3 and 4, submarines that fired in step 2
> cannot fire again during the same combat round. If there is an enemy destroyer
> in the battle, submarines fire in step 3 or 4 rather than step 2. Remember that in
> sea battles hits from air units cannot be assigned to submarines unless there is a
> destroyer that is friendly to the air units in the battle, and hits can only be assigned
> to transports if there are no other eligible units.

#### Reference 4 — p. 17

**Summary:** Remove the defender's step-3/4 casualties from play. Afterward, reevaluate any unit
ability that depended on a now-removed unit (e.g. artillery support, or an enemy destroyer's
suppression of submarine abilities) — those changes take effect starting next round.

**Exact quote:**

> Step 5. Remove Defender’s Casualties (Land and Sea Battles)
> Remove the defender’s units that are behind the casualty strip from play.
> Note: After casualties are removed, it may be necessary to reevaluate certain units’
> capabilities that depend upon the presence or absence of other units.
> For example, infantry units may no longer be supported by artillery units,
> or submarines may no longer have their abilities canceled by enemy destroyers
> that have been removed. These changes will take effect in the following
> combat round.

## Defenseless Transports: an unrolled auto-destroy shortcut

**Fit:** partial

### Engine

The engine implements only the *pre-battle* half of this sidebar rule, not the *mid-combat* half.
`PendingBattle::is_trivial_transport_only_sea` checks, before any `ActiveBattle` is even created,
whether a contested sea zone's defenders are transports-only while the attacker has at least one
non-transport unit present; if so, `resolve_trivial_transport_sea` removes all those transports
(and, by construction, their cargo — see the cargo section above) with no dice rolled and no
`ActiveBattle`/battle-strip ever opened. This correctly covers the simplest reading of the rule
("the defender has only transports remaining") when that condition is already true the instant
combat would begin.

It does **not** cover the rule's actual trigger condition, which is evaluated *during* an
already-open battle, after some rounds have reduced the defender to transports-only (or produced
the mutual-standoff variant). I verified this empirically: constructing a sea battle with an
attacking destroyer against a defending destroyer + transport, forcing the attacker's destroyer to
hit and the defender's destroyer to miss in round 1, and selecting the destroyer as the (only
legal, per `LastCasualty`) step-5 casualty, the resulting `TurnPhase` is `Combat {
CombatStep::AttackerDecision }` — the ordinary press/retreat step — not a battle conclusion with
the transport auto-destroyed. `enter_attacker_order_or_end` (the function that decides whether to
end a battle or ask for a press/retreat order) only checks whether each side has *any* units left
(`side_has_units_in_active_battle`); it has no check for "the only defenders left are
`LastCasualty` units and the attacker still has a live non-`LastCasualty` unit", nor for the
broader "the only units left on both sides literally cannot hit each other" variant from the
sidebar's second example. Mid-combat, a transport-only defender is instead whittled down by
ordinary step-3/4 rolling in subsequent rounds (its `attack`/`defense: 0` means it never fires back
and `roll_hits_with_policy` never scores a hit for or against it, so the *end state* is
eventually identical — all transports die — but only after the attacker explicitly presses
through however many additional rounds it takes to roll enough hits, rather than the rulebook's
"you don't have to continue rolling dice" immediate shortcut). The sidebar's second example (a
defender left with only submarines and transports against an attacker left with only air units,
where air and submarines cannot hit each other) is likewise not special-cased; it resolves to the
same outcome only because the transports are not immune to air fire and so are still killed by
ordinary rolling, after which the position becomes a genuine attacker-must-choose-to-retreat
stalemate — which is consistent with the rules' intent (nothing forces the attacker to retreat,
the shortcut's purpose is purely to speed up manual board-game play) but is reached without ever
exercising the sidebar's named mechanic.

This does not change battle outcomes (same units die, same side wins), but it is a genuine gap
against the explicit, named "Defenseless Transports" rule text for the in-combat case, as opposed
to the pre-battle case the engine does implement.

### Code

- `engine/src/domain/pending_battle.rs` — `is_trivial_transport_only_sea` (pre-battle check only)
- `engine/src/action/combat/trivial.rs` — `resolve_trivial_transport_sea` (pre-battle auto-sink)
- `engine/src/action/transition.rs` — `enter_attacker_order_or_end` (no mid-battle defenseless-transport or mutual-standoff check)
- `engine/tests/trivial_pending_battles.rs` — `transport_only_sea_auto_sinks_transports_and_cargo` (covers the implemented pre-battle case only)
- Verified empirically in-session with a scratch integration test (destroyer-vs-destroyer+transport, forced round-1 rolls); the phase after the destroyer casualty is `Combat { CombatStep::AttackerDecision }`, not a concluded battle — scratch file removed after verification, not part of this deliverable

### Book

#### Reference 1 — p. 17

**Summary:** Sidebar: in a sea battle, if the defender has only transports remaining and the
attacker still has units capable of attacking, the transports are all destroyed immediately along
with their cargo, without rolling further dice. This also applies if the only remaining units on
both sides simply cannot hit each other (e.g. defending submarines and transports against an
attacker left with only air units) — the transports are still defenseless and destroyed. An
attacker's own transports are not usually considered defenseless since they can typically retreat;
destroying defenseless transports this way still counts as combat for bombardment purposes.

**Exact quote:**

> Defenseless Transports
> In a sea battle, if the defender has
> only transports remaining and the
> attacker still has units capable of
> attacking, the defending transports
> are all destroyed, along with their
> cargo. You don’t have to continue
> rolling dice until all the transports
> receive hits. This will speed
> up combats.
> This also occurs if the only combat
> units remaining can’t hit each other.
> For example, if the defender has
> only transports and submarines
> remaining, and the attacker has only
> air units remaining, the air units and
> submarines can’t hit each other, so
> the transports are defenseless. At
> this point, defenseless transports are
> all destroyed, along with their cargo.
> Attacking transports are not usually
> considered defenseless, since
> they generally have the option of
> retreating. If they can’t retreat, they
> are treated the same as defending
> transports.
> Destroying defenseless transports
> in this way still counts as combat
> for the purpose of offshore
> bombardment and similar rules.

## Press attack or retreat: combat continues until one side is wiped out or the attacker retreats

**Fit:** match

### Engine

`enter_attacker_order_or_end` is reached after every casualty step and is the sole gate deciding
whether combat ends automatically or the attacker must choose `AttackOrder::Press` or
`AttackOrder::Retreat`: it checks `side_has_units_in_active_battle` for both `Attacker` and
`Defender`, and only asks for a decision while *both* sides still have at least one unit present —
exactly "once all units... on one or both sides have been destroyed, combat ends" realized as "if
either side is now empty, skip straight to `end_battle`." A side that still has units when the
other is wiped out keeps its units on the board at the contested territory by construction (only
casualties are ever removed; survivors are simply never touched), matching "that power wins the
combat... return those units to the contested space." `AttackOrder::Press` clears both hit
buckets (`begin_next_round`) and loops back into `determine_attacker_submersibles`, re-running
steps 2–5 — `Retreat` is attacker-only (`validate` rejects it unless the acting side is the
attacker, since `AttackOrder` only has meaning on the attacker's `attempt_attacker_combat_decision`
path) and moves all Default-layer land/sea attackers together to one adjacent space the retreat
validator confirms was an actual attack source/through-path (air instead takes a one-space retreat
onto the `Retreated` overlay, completed in Noncombat Move) — matching "all such units must retreat
together to the same territory... regardless of where they came from" and "attacking seaborne
units cannot retreat" (only `active_battle_default_attacker_stacks`, i.e. units that moved
overland, are eligible; beached amphibious attackers on `BoardLayer::Beaches` are excluded). The
"both sides have only transports remaining" sub-case of Condition A needs no special code: with
only `LastCasualty`/0-value units left on both sides, `AttackOrder::Press` is still a legal order
(it has no unit-capability precondition) and simply loops a combat round that produces no hits, so
the attacker's transports can "remain… or retreat per Condition B" exactly as worded, driven by
the same generic press/retreat mechanism.

### Code

- `engine/src/action/transition.rs` — `enter_attacker_order_or_end`, `attempt_attacker_combat_decision`
- `engine/src/action/combat/decision.rs` — `validate` (retreat is attacker-only; land/sea-vs-air split), `legal_retreat_destinations`, `retreat_attackers`, `begin_next_round`
- `engine/src/domain/state/mod.rs` — `side_has_units_in_active_battle`, `active_battle_default_attacker_stacks`
- `engine/tests/combat_flow.rs` — `retreat_moves_attackers_to_adjacent_territory`, `retreat_leaves_air_in_battle_territory`, `air_only_retreat_in_place_without_destination`, `land_retreat_rejects_omitted_destination`, `wiped_defenders_skip_press_retreat_after_attacker_casualties`

### Book

#### Reference 1 — p. 18

**Summary:** Combat rounds continue unless one of two conditions occurs, in order: (A) one or
both sides lose every unit that can fire or retreat; (B) the attacker retreats. Under Condition A,
whichever side still has units remaining on the battle strip wins and returns those units to the
contested space; in a sea battle where both sides have only transports left, the attacker's
transports may remain or retreat per Condition B.

**Exact quote:**

> Step 6. Press Attack or Retreat
> Combat rounds (steps 2–5) continue unless one of the following two conditions occurs (in this order):
>
> Condition A—Attacker and/or Defender Loses All Units
> Once all units that can either fire at a valid target or retreat on one or both sides have been destroyed, the combat ends.
>
> If a power has combat units remaining along the battle strip, that power wins the combat. Players who have units remaining
> along the battle strip return those units to the contested space on the game board.
>
> In a sea battle, if both sides have only transports remaining, the attacker’s transports can remain in the contested sea zone or
> retreat per the rules in Condition B below, if possible.

#### Reference 2 — p. 18

**Summary:** Under Condition B, only the attacker may retreat, moving all its attacking land and
sea units together to one adjacent friendly space at least one of them moved from or through; for
sea units that space must have been friendly at the start of the turn. Retreating air units stay
in place temporarily and complete their retreat in Noncombat Move.

**Exact quote:**

> Condition B—Attacker Retreats
> The attacker (never the defender)
> can retreat during this step. Move all
> attacking land and sea units in that
> combat that are along the battle strip
> to a single adjacent friendly space
> from or through which at least one
> of the original attacking land or sea
> units moved. In the case of sea units,
> that space must have been friendly at
> the start of the turn (if no such space
> exists, retreat is not possible). All
> such units must retreat together to the
> same territory or sea zone, regardless
> of where they came from.
>
> Retreating air units remain in the
> contested space temporarily. They
> complete their retreat movement during
> the Noncombat Move phase using the
> same rules as an air unit involved in a
> successful battle.

## Conclude combat: production adjusts, IC transfers but can't mobilize until next turn, damage persists

**Fit:** match

### Engine

Capture itself (requiring a surviving attacking land unit, sea units never capturing) is the prior
territory-status audit's "Only surviving land units capture a hostile territory" grouping — not
re-derived here. This entry covers the three mechanical consequences of a capture that are new to
this page: "national production" is not a stored, separately-incremented value anywhere in the
engine — `collect_income` sums the `ipc_value` of every territory currently in the power's
`control` map fresh each turn. `capture_territory` (step 7, called from both `end_battle` and the
trivial-battle fast path) only ever mutates the `control: BTreeMap<TerritoryId, PowerId>` entry
for the captured territory; because income is *derived* from `control` rather than cached, the
capturer's production increases by the territory's value and the loser's decreases by the same
amount as an automatic consequence of the ownership change, with no separate adjustment step
needed (or possible to get out of sync). An industrial complex at the captured territory is a
`StructureStack` keyed by `TerritoryId` in `self.structures`, entirely independent of the
`control` map — capturing the territory changes who the `mobilization_site` ownership check
reads as the territory's controller, but `mobilization_site` separately requires the mobilizing
power to have controlled that territory *since the start of the current turn*
(`alliance_controlled_at_turn_start`-style check), so a complex captured this turn cannot be used
to mobilize until the capturer's own next turn — and because `self.structures` (and its `damage`
field specifically) is never touched by `capture_territory`, any pre-existing bombing damage on
the complex is carried over unchanged across the ownership transfer and persists until repaired,
exactly as the rule requires.

### Code

- `engine/src/action/combat/decision.rs` — `capture_territory` (mutates `control`/`ipc` only, never touches `structures`)
- `engine/src/domain/state/mod.rs` — `collect_income` (derives income fresh from `control` each turn; no stored "production level")
- `engine/src/domain/structure/mod.rs` — `StructureStack { damage, .. }`, `mobilization_site` (current-power ownership *and* controlled-since-turn-start check)
- `engine/src/action/transition.rs` — `end_battle` (capture call site, land battles only); `resolve_trivial_land` (trivial-battle capture call site)

### Book

#### Reference 1 — p. 18

**Summary:** Winning as the attacker with a surviving land unit captures the territory; otherwise
it stays with the defender (and stays with the defender if both sides were wiped out). Sea units
never capture. Capturing adjusts both sides' national production levels by the territory's value.

**Exact quote:**

> Step 7. Conclude Combat
> If you win a combat as the attacker in
> a territory and you have one or more
> surviving land units there, you take control of it. Otherwise, it remains in the defender’s control. (If all units on both sides were
> destroyed, the territory remains in the defender’s control.) Sea units can’t take control of a territory; they must stay at sea.
>
> If you have captured the territory. place your control marker on the territory and adjust the national production levels. Your national
> production increases by the value of the captured territory; the loser’s production decreases by the same amount.

#### Reference 2 — p. 18

**Summary:** A captured industrial complex belongs to the capturing side; it cannot be used to
mobilize new units until the capturer's next turn. Any damage already on the complex carries over
and remains until repaired.

**Exact quote:**

> An industrial complex located in the captured territory now belongs to your side (see “Liberating a Territory”, page 19). If you
> capture an industrial complex, you cannot mobilize new units there until your next turn. Any damage previously inflicted on
> an industrial complex remains in place until it is repaired.

---

## Notes

- **Scope.** This audit covers pages 16–18 in full — the General Combat Sequence itself (steps
  1–7) — as assigned. The material at the very top of `page_16.txt` (the tail end of "Amphibious
  Assaults: Air Units", concerning an attacking air unit choosing between the sea battle or the
  coastal-territory battle but not both) is a continuation of the Amphibious Assaults section from
  page 15, not General Combat, and is left to whichever audit owns the amphibious-assault pages.
  Shore bombardment (`SelectBombardment`/`BombardCasualties`), AAA opening fire
  (`AaaCasualties`), and strategic bombing raids are cross-referenced only where they touch the
  General Combat step sequencing (e.g. "Industrial complexes... only attacked by SBR"); their own
  detailed mechanics are documented elsewhere (strategic-bombing-raids.md for SBR; the amphibious
  and territory-status audits for bombardment and sea-zone status).
- **Deferred groupings.** Two rule groupings that textually overlap pages 16/18 are owned by the
  prior `territory-status-1942` audit and are deliberately **not** re-derived in this document —
  they are cross-referenced by name only:
  - "Attackers retreat to one friendly space they came through" (retreat destination legality —
    adjacency, attack-source, and the sea-zone-friendly-at-turn-start rule). This audit's
    [Press attack or retreat](#press-attack-or-retreat-combat-continues-until-one-side-is-wiped-out-or-the-attacker-retreats)
    section covers the *gating conditions* for when press/retreat is even offered and what happens
    to survivors, which is new content for this page range; it relies on, but does not restate,
    `legal_retreat_destinations`/`validate_retreat_location`'s destination-legality rules.
  - "Only surviving land units capture a hostile territory" (the capture precondition itself —
    land-unit-required, sea-units-never-capture, AAA-in-captured-territory-destroyed-not-captured).
    This audit's [Conclude combat](#conclude-combat-production-adjusts-ic-transfers-but-cant-mobilize-until-next-turn-damage-persists)
    section covers only the *consequences* of a capture (production adjustment, IC transfer timing,
    damage persistence) that are new content on page 18, not the capture precondition itself.
- **The one partial finding.** The "Defenseless Transports" sidebar (p. 17) is only half-implemented:
  the pre-battle "transport-only sea, attacker has a warship" shortcut
  (`is_trivial_transport_only_sea`/`resolve_trivial_transport_sea`) is real and tested, but the
  mid-combat trigger — a defender reduced to transports-only (or a mutual-standoff) partway
  through an already-open battle — has no corresponding check anywhere in the press/retreat
  machinery (`enter_attacker_order_or_end`). I verified this with a scratch integration test
  (deleted after verification, not part of this deliverable) rather than relying on static reading
  alone. Final battle outcomes are unaffected (the same units die either way, since 0-attack/
  0-defense units never score or take a hit through ordinary rolling), but the named shortcut
  itself — "you don't have to continue rolling dice" — is not exercised mid-battle, and the
  attacker is made to explicitly `Press` through however many additional rounds it takes for
  ordinary dice to finish off the transports, rather than the instant resolution the rulebook
  describes. This looks like a reasonable follow-up ticket (generalize
  `is_trivial_transport_only_sea`'s predicate into a round-boundary check in
  `enter_attacker_order_or_end`, covering both the plain "defender has only `LastCasualty` units
  left" case and the broader "no unit on either side can hit any unit on the other" case) rather
  than a game-balance bug, since no outcome actually changes.
