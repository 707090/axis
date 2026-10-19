# Victory Conditions & Economy in 1942 Second Edition

Rules-compliance audit of the printed rulebook against `axis-engine`, scoped to pages 6, 7, and 22
(victory cities / combatants / starting income / national production / Collect Income / capital-capture
income block / no IPC lending).

| | |
| --- | --- |
| Edition | Axis & Allies 1942 Second Edition (printed rulebook) |
| Engine baseline | `32892a5059a35f858b861f07dcecad43ebce79ad` (re-verified after rebasing onto `origin/master`; was `cc2cd119d39f64ac4d2f8183834d8b6da5efc429`) |
| Rules | 14 (10 match, 4 n/a — all findings resolved) |
| Book references | 25 |

Each rule has:

- **Fit** — `match` \| `partial` \| `gap` \| `missing` \| `n/a` (no sensible digital analog).
- **Engine** — how `axis-engine` (and, where the rule is a lobby/server concern, `axis-server`) implements it.
- **Code** — indexed paths / symbols.
- **Book** — for each printed reference: a short **Summary** (paraphrase) plus an **Exact quote** (verbatim from the `pdftotext -layout` extract, whitespace normalized).

## Contents

- [Standard victory: control three more victory cities than you started with](#standard-victory-control-three-more-victory-cities-than-you-started-with)
- [Optional total victory: control all thirteen victory cities](#optional-total-victory-control-all-thirteen-victory-cities)
- [Up to five players, each side gets one or more; multi-power players stay on one side](#up-to-five-players-each-side-gets-one-or-more-multi-power-players-stay-on-one-side)
- [Track each power's income and units separately; operate one power at a time](#track-each-powers-income-and-units-separately-operate-one-power-at-a-time)
- [Setup cards are a physical per-power reference](#setup-cards-are-a-physical-per-power-reference)
- [Per-power starting income table](#per-power-starting-income-table)
- [Plastic chips stand in for stacked units and industrial-complex damage](#plastic-chips-stand-in-for-stacked-units-and-industrial-complex-damage)
- [National control markers mark conquered territory and production level](#national-control-markers-mark-conquered-territory-and-production-level)
- [National production chart: income tracks combined territory IPC values](#national-production-chart-income-tracks-combined-territory-ipc-values)
- [IPCs are the game's currency; each power keeps its own treasury](#ipcs-are-the-games-currency-each-power-keeps-its-own-treasury)
- [Battle strip, casualty strip, and dice](#battle-strip-casualty-strip-and-dice)
- [Collect Income: convert national production level into IPCs](#collect-income-convert-national-production-level-into-ipcs)
- [A captured capital blocks income collection](#a-captured-capital-blocks-income-collection)
- [IPCs cannot be lent or given to another power, even an ally](#ipcs-cannot-be-lent-or-given-to-another-power-even-an-ally)

## Standard victory: control three more victory cities than you started with

**Fit:** match

### Engine

Thirteen land territories carry `TerritoryTrait::VictoryCity`; six are tagged `original_owner` on an
Axis power (Berlin, Paris, Rome, Shanghai, Manila, Tokyo) and seven on an Allied power (Washington,
London, Leningrad, Moscow, Calcutta, Honolulu, San Francisco) — confirmed directly from
`config/components/1942/base.json`. `Rules::victory_cities_to_win` holds the per-alliance threshold as a
flat count rather than a "+3 from the scenario's starting count" formula; for the shipped 1942 profile
that flat count is baked to the correct derived values (9 for Axis, 10 for Allies: 6+3 and 7+3). The
check itself (`GameState::concluding_victor`) tallies VictoryCity territories by the controlling power's
alliance and compares against the threshold, and it is invoked only from `end_turn` when the *next*
power's id wraps to the lowest catalog id (power 0, Soviet Union) — i.e. only once a full round
(Soviet Union → Germany → UK → Japan → United States) has completed, exactly "after the completion of
the U.S. turn." A tie-break (highest count, then lowest alliance id) exists in code but is unreachable
under the shipped 9/10 (and 13/13) thresholds, since 13 total victory cities cannot let both sides clear
their own threshold simultaneously.

### Code

- `config/components/1942/base.json` — `rules.victory_cities_to_win` = `{"0": 9, "1": 10}` (alliance 0 = Axis, 1 = Allies); 13 `VictoryCity`-tagged territories, 6 with Axis `original_owner`, 7 with Allied `original_owner`
- `engine/src/domain/rules/mod.rs` — `Rules::victory_cities_to_win: BTreeMap<AllianceId, u16>` (field def + `parse_victory_cities_to_win`), `Rules::next_power_after` (ascending catalog-id wrap)
- `engine/src/domain/state/mod.rs` — `GameState::concluding_victor` (tally + threshold + tie-break)
- `engine/src/action/transition.rs` — `end_turn` calls `concluding_victor` only when `next.as_usize() == 0`
- `engine/tests/game_over.rs` — `axis_with_nine_wins_under_1942_standard_thresholds`, `allies_with_nine_does_not_win_under_1942_standard_thresholds`, `allies_with_ten_wins_under_1942_standard_thresholds`, `wrap_concludes_for_the_alliance_holding_the_city`, `enough_cities_after_first_power_does_not_conclude_until_wrap`

### Book

#### Reference 1 — p. 6

**Summary:** 13 victory cities exist; Axis starts with 6, Allies with 7. Standard victory is controlling at least 3 more total victory cities than your side started with (9 for Axis, 10 for Allies) at the end of a complete round, after the U.S. turn.

**Exact quote:**

> On the map are thirteen victory cities crucial to the war effort. As the game begins, the Axis controls six of these cities and the Allies control seven of them. The Allies begin the game controlling Washington, London, Leningrad, Moscow, Calcutta, Honolulu, and San Francisco. The Axis powers begin the game controlling Berlin, Paris, Rome, Shanghai, Manila, and Tokyo. The standard victory condition is if your side controls at least three more total victory cities than it started with (9 for the Axis or 10 for the Allies) at the end of a complete round of play (after the completion of the U.S. turn), you win the war.

#### Reference 2 — p. 6

**Summary:** Quick-reference box: standard victory thresholds are 9 (Axis) / 10 (Allies).

**Exact quote:**

> STANDARD VICTORY: 9 for the Axis or 10 for the Allies

#### Reference 3 — p. 22

**Summary:** At the end of the United States player's turn, check whether either side has met the victory-city condition chosen at the start of the game.

**Exact quote:**

> At the end of the United States player’s turn, check to see if either side has won the game based on the victory city conditions you set at the start of the game.

#### Reference 4 — p. 22

**Summary:** Quick-reference table repeats standard (9/10) and optional total (13/13) thresholds.

**Exact quote:**

> Default Condition “Standard Victory” Axis: 9 Allies: 10

#### Reference 5 — p. 19 (cross-reference)

**Summary:** On capturing a victory city, both sides' victory-city totals are updated; if at the end of the round after the U.S. turn your side controls enough to meet the condition chosen at game start, your side wins. Printed on the liberation/capital-capture page; the capture-time bookkeeping itself (adjusting control, adjusting national production level, stealing a conquered capital's unspent IPCs) is in the territory-status/liberation audit's scope, not re-derived here.

**Exact quote:**

> Capturing a Victory City When you capture a territory containing a victory city, adjust the victory city totals for each side (keep track of them on a piece of paper, or other means chosen by your group). If at the end of the round after the U.S. player’s turn your side controls enough victory cities to achieve the victory conditions you decided upon at the start of the game, your side wins.

## Optional total victory: control all thirteen victory cities

**Fit:** match

### Engine

Selecting the `total` choice for the `victory` option slot layers `1942/total_victory.json` over the
base config, overriding `victory_cities_to_win` to `{0: 13, 1: 13}` for both alliances — i.e. you must
hold every victory city on the board (there are exactly 13). No engine code change is needed beyond the
threshold: the same `concluding_victor` end-of-round check applies. The rulebook's "players must agree at
the start which condition applies; if no agreement, standard applies" is a social/pregame contract with a
faithful digital analog: the `1942` profile's `victory` option slot defaults to `"standard"` (the base
9/10 thresholds apply unless the `total` choice is explicitly selected when the game/profile is composed).

### Code

- `config/components/1942/total_victory.json` — `rules.victory_cities_to_win` = `{"0": 13, "1": 13}`
- `config/profiles/1942.json` — `options.victory.default` = `"standard"`, `choices.total.component` = `"1942/total_victory"`

### Book

#### Reference 1 — p. 6

**Summary:** Optional total-victory rule: after the U.S. turn, your side must control all 13 victory cities. Players agree on the win condition at game start; standard applies if no agreement is made.

**Exact quote:**

> If you want to use the total victory condition, then after the completion of the U.S. turn, your side must control all thirteen (13) victory cities. Players must agree at the beginning of the game which victory condition will constitute a win. If no specific agreement is made, then the standard victory condition will apply.

#### Reference 2 — p. 6

**Summary:** Quick-reference box: total victory requires 13.

**Exact quote:**

> TOTAL VICTORY: 13

#### Reference 3 — p. 22

**Summary:** Quick-reference table repeats the total-victory threshold of 13 for both sides.

**Exact quote:**

> Optional Condition “Total Victory” 13 13

## Up to five players, each side gets one or more; multi-power players stay on one side

**Fit:** match

### Engine

The rulebook states two social-contract constraints for seating a game: (1) at least one player per
side, and (2) a player who controls more than one power must keep all of those powers on the same side.
**Fixed** since this finding was first written up: `RoomSeat` now carries an `alliance_id` resolved from
the composed rules, and `claim_seat` (`server/src/lobby/mod.rs`) rejects a claim when the claiming player
already holds a seat on a different alliance (`"claimed powers must share an alliance"`), covering
constraint (2) directly. Constraint (1) falls out of the existing (unrelated) `start_room` check that
every seat must be claimed before a non-hotseat start (`"all seats must be claimed before start"`) — since
every alliance has at least one power in any valid ruleset, requiring every seat filled necessarily fills
every alliance. The client only *offers* the Claim action on seats matching a player's already-claimed
alliance (`client/src/lobby/RoomPage.tsx`), with the server-side check as the actual enforcement.

One named exception, not a gap: hotseat start (`body.hotseat`) assigns every seat to the single host
player, including seats on *every* alliance at once — by design, for one person driving all sides on one
device (akin to a lone player moving every side's pieces around a physical board). That mode is an
explicit, separate feature for local/solo play, not the social-contract seating this rule is about, so it
isn't counted against the `match` verdict here.

### Code

- `server/src/lobby/mod.rs` — `claim_seat`: resolves the claiming player's current alliance (if any) from their existing seats and rejects a cross-alliance claim; `start_room`: rejects starting until every seat is claimed (non-hotseat)
- `server/src/lobby/types.rs` / `openapi/schemas/lobby/RoomSeat.yaml` — `RoomSeat.alliance_id`
- `store/src/lobby/types.rs` — persisted `alliance_id` on the stored seat
- `client/src/lobby/RoomPage.tsx` — only offers Claim on same-alliance seats once a player holds one
- Test: `server/src/lobby/mod.rs` — `claim_seat_rejects_cross_alliance_powers_for_same_player`

### Book

#### Reference 1 — p. 6

**Summary:** One or more players per side. In a five-player game each player controls one power; with fewer players, some control more than one, but a multi-power player's powers must all be on the same side.

**Exact quote:**

> One or more players take the side of the Axis (Germany and Japan), and one or more play the Allies (Soviet Union, United Kingdom, and United States). In a five-player game, each player controls one world power. If fewer people play, some will control more than one power. If a player controls more than one power, those powers must all be on the same side.

## Track each power's income and units separately; operate one power at a time

**Fit:** match

### Engine

Structurally, the engine never asks "which power is this action for" — every `PhaseAction` is applied
implicitly to `GameState::current_power` (or, during a defender-only sub-step such as casualty
assignment, submerge, stranded-aircraft landing, or interceptor commitment, to whichever single power
`GameState::acting_power()` names). There is exactly one legal actor at any instant, and `axis-server`'s
`verify_play_signature` looks up `game.state.acting_power()` and requires the Ed25519 signature of that
power's seat key specifically — so even a client that wanted to act out of turn for a different power it
also controls cannot. Each power's treasury and controlled units are independently tracked: IPCs live in
a `BTreeMap<PowerId, u16>` (one entry per power) and board ownership is per-`PowerId`, never merged across
powers that happen to share a human player.

### Code

- `engine/src/domain/state/mod.rs` — `GameState::current_power`, `GameState::acting_power`, `ipc: BTreeMap<PowerId, u16>`, `ipc_of`/`ipc_mut_of`
- `engine/src/action/transition.rs` — every phase handler reads only `self.current_power()`/`self.acting_power()`, never a caller-supplied power id
- `server/src/lib.rs` — `verify_play_signature` (`game.state.acting_power()` → `entry.seat_keys[...]` → Ed25519 verify)

### Book

#### Reference 1 — p. 6

**Summary:** If you control more than one power, track that power's income and units separately, and you can only conduct operations for one power at a time.

**Exact quote:**

> If you control more than one power, keep track of those powers’ income and units separately. You can conduct operations for only one power at a time.

## Setup cards are a physical per-power reference

**Fit:** n/a

### Engine

A setup card is a printed per-power reference listing starting unit counts/locations. Its digital analog
— the actual starting placement data — is the `setup` key of the composed `GameConfig` (seeded into
`GameState` at `from_game_config`), covered by the territory-status/initial-setup audit, not this one.
The card object itself (a physical component, and the "sea zone + number" placement-reading note) has no
separate engine concern.

### Code

- n/a (physical component; starting placement data itself is out of this file's scope — see `config/components/1942/base.json` `setup` and the initial-setup/`larry_harris` option layer)

### Book

#### Reference 1 — p. 6

**Summary:** Take your power's setup card, which names the power, its unit color/emblem, and lists starting unit numbers and locations.

**Exact quote:**

> Take the setup card for your power. It shows the name of the power, its units’ color, and its emblem. It also lists the starting numbers and locations of your units on the game board.

#### Reference 2 — p. 6

**Summary:** Footnote: lines with "sea zone" and a number indicate the numbered sea zone where those sea units are placed.

**Exact quote:**

> Note: The lines with the words “sea zone” and a number indicate the numbered sea zone space where those sea units are placed.

## Per-power starting income table

**Fit:** match

### Engine

Each of the five catalog powers carries a `starting_ipc` field; the five values in
`config/components/1942/base.json` (`rules.powers[id].starting_ipc`) match the rulebook table exactly, and
the id→name mapping (checked against the `strings.en.catalogs.powers` component) confirms the ids line up
with the correct power names: Soviet Union 24, Germany 41, United Kingdom 31, Japan 30, United States 42.
`GameState::from_game_config` seeds each power's IPC wallet from this field at game start, which is also
the number used as the national production level's starting value (see the next rule).

### Code

- `config/components/1942/base.json` — `rules.powers` (`0`→24, `1`→41, `2`→31, `3`→30, `4`→42) and `strings.en.catalogs.powers` (`0` Soviet Union, `1` Germany, `2` United Kingdom, `3` Japan, `4` United States)
- `engine/src/domain/catalog/defs.rs` — `PowerDef::starting_ipc: u16`
- `engine/src/domain/state/mod.rs` — `GameState::from_game_config` seeds `ipc.insert(power.id, power.starting_ipc)`

### Book

#### Reference 1 — p. 7

**Summary:** Starting income / treasury table: Soviet Union 24, Germany 41, United Kingdom 31, Japan 30, United States 42.

**Exact quote:**

> Power Starting Income Color Soviet Union 24 Maroon Germany 41 Gray United Kingdom 31 Tan Japan 30 Orange United States 42 Green

## Plastic chips stand in for stacked units and industrial-complex damage

**Fit:** n/a

### Engine

Gray/green/red chips are a physical space-saving convention for stacking many units on one space, with no
digital analog needed (a game state simply stores a stack count). The second half of this passage — using
the same chips to mark industrial-complex damage from strategic bombing — does have a real digital
counterpart (a numeric damage value per structure), but that mechanism belongs to the strategic-bombing-
raid audit, not this economy/victory-conditions file, so it is only cross-referenced here.

### Code

- n/a (physical component); industrial-complex damage tracking itself lives under `engine/src/domain/structure/` (out of this file's scope)

### Book

#### Reference 1 — p. 7

**Summary:** Chips save space when stacking units (gray=1, green=3, red=5); the same chips mark industrial-complex damage from strategic bombing, one chip per point of damage.

**Exact quote:**

> Use the chips to save space in overcrowded territories and sea zones. Gray chips represent one combat unit each, green chips represent three units each, and red chips represent five units each. For example, if you wanted to place nine infantry on a space, you would stack up one red chip, one green chip, and one infantry unit on top. The number of stacks is not limited by the number of plastic pieces available. (If you do not have enough pieces to top off all your stacks, simply use any identifying item, such as a piece of paper with the unit type written on it.) These same plastic chips are also used to mark the amount of damage inflicted on industrial complexes that occurs during a strategic bombing raid. One chip is placed under the industrial complex for each point of damage it receives. (See “Strategic Bombing Raids”, page 14.)

## National control markers mark conquered territory and production level

**Fit:** n/a

### Engine

A physical token with two jobs: marking who controls a territory, and marking a power's current position
on the national-production chart. Both jobs have digital equivalents elsewhere rather than one combined
physical object: territory control is `GameState::control: BTreeMap<TerritoryId, PowerId>` (covered by the
territory-status audit), and "the position on the production chart" has no stored equivalent at all —
the engine does not track a running "production level" value; it recomputes income from controlled
territories' IPC values fresh every time Collect Income runs (see the next rule). That recomputation is a
faithful, simpler implementation of the same concept (the chart position and the live territory sum are
always kept in lock-step on paper; the engine just never materializes the intermediate "chart position" at
all), not a missing feature.

### Code

- n/a (physical component); see `engine/src/domain/state/mod.rs` `GameState::control` (territory-status audit) and `GameState::collect_income` (below) for the two digital equivalents

### Book

#### Reference 1 — p. 7

**Summary:** National control markers mark conquered territories and national production levels; take the markers bearing your power's emblem.

**Exact quote:**

> National control markers indicate status in the game. They mark conquered territories and indicate national production levels. Take all of the national control markers that feature the emblem of your power.

## National production chart: income tracks combined territory IPC values

**Fit:** match

### Engine

The "national production chart" is a board widget that tracks a number per power; the rulebook defines
that number as "the combined Industrial Production Credit (IPC) values of each territory a power
controls." The engine implements this literally and without an intermediate stored "level": every time
`GameState::collect_income` runs it sums `territory.ipc_value` over every territory currently owned by
`current_power` in the live `control` map, and adds that sum (plus any optional War Bonds die bonus) to
the power's IPC wallet. `engine/tests/war_bonds.rs::without_war_bonds_income_is_territory_sum_only`
verifies income equals exactly the territory-IPC sum with no War Bonds tech owned. Sea zones and
Neutral/Impassable territories carry no `ipc_value` (checked directly against
`config/components/1942/base.json`: all 65 sea zones and all 16 Neutral/Impassable land territories have
`ipc_value` absent/0), and sea zones are never entered into `control` at all (no sea territory has an
`original_owner`), so they never contribute to income — matching "neutral and impassable territories do
not have income values" and the general rule that only territories have income values, never sea zones.

### Code

- `engine/src/domain/state/mod.rs` — `GameState::collect_income` (sums `territory.resolve(&self.rules).ipc_value` for territories where `owner == self.current_power`)
- `engine/src/domain/catalog/defs.rs` — `TerritoryDef::ipc_value: u16` (defaults to `0` for Sea territories, line 290)
- `config/components/1942/base.json` — `rules.board.territories[*]` (`ipc_value` present only on `Land` entries; absent on all `Sea` entries; `0` on every Neutral/Impassable `Land` entry)
- `engine/tests/war_bonds.rs` — `territory_income` helper, `without_war_bonds_income_is_territory_sum_only`, `war_bonds_adds_forced_die_to_collect_income`

### Book

#### Reference 1 — p. 6

**Summary:** Framing: the more territories you hold, the more weapons you can build — i.e. territorial control funds the war effort (the mechanism is the production chart, detailed on p.7).

**Exact quote:**

> The more territories you hold, the more weapons you can build—and the more powerful those weapons can be.

#### Reference 2 — p. 7

**Summary:** The national production chart tracks each power's national production level (income), based on the combined IPC value of territories controlled. Place your marker at your starting income to set the starting production level; track it separately per power.

**Exact quote:**

> The national production chart on the game board tracks each power’s national production level (income) during the game. The level is based on the combined Industrial Production Credit (IPC) values of each territory a power controls. Place one of your control markers on the number on the chart that matches your power’s starting income (see above). This is the power’s starting national production level. Each player should keep track of his or her power’s production level separately.

#### Reference 3 — p. 8 (cross-reference)

**Summary:** Most territories have an IPC income value from 1 to 12; a few (e.g. Gibraltar) have none. Printed on the territory-status page; the territory-friendly/hostile classification itself is in the territory-status audit's scope.

**Exact quote:**

> Most territories have an income value ranging from 1 to 12. This is the number of IPCs they produce each turn for their controller. A few territories, such as Gibraltar, have no income value.

## IPCs are the game's currency; each power keeps its own treasury

**Fit:** match

### Engine

IPCs are modeled as a plain `u16` per power (`GameState::ipc: BTreeMap<PowerId, u16>`), seeded at game
start from each power's `starting_ipc` and mutated only by that same power's own purchase spend
(`purchase::apply` subtracts from `state.ipc_mut_of(state.current_power)` only — there is no code path
that debits or credits any power other than the current acting power) and its own Collect Income gain.
The "banker tracks on paper" mechanic is purely physical bookkeeping with the engine's wallet map as its
digital equivalent.

### Code

- `engine/src/domain/state/mod.rs` — `ipc: BTreeMap<PowerId, u16>`, `ipc_of`, `ipc_mut_of` (`pub(crate)`, never called with any power but the one currently acting)
- `engine/src/action/purchase/mod.rs` — unit cost debited only from `state.ipc_mut_of(state.current_power)`

### Book

#### Reference 1 — p. 7

**Summary:** IPCs are the game's currency, representing production capacity. Each power starts with as many IPCs in treasury as its starting production level; powers spend IPCs on units and collect more as territory income. A banker (or equivalent) tracks each power's treasury.

**Exact quote:**

> These units are the money of the game, representing capacity for military production. The amounts shown in the chart above represent each power’s beginning national production level. Each power also begins the game with that many IPCs in its treasury to spend on its first turn. During the game, each power will spend IPCs, on new units for example, and collect more IPCs as income from territories that it controls. Have one player act as a banker and track each power’s IPC treasury on a piece of paper, or use another means agreed upon by your group.

## Battle strip, casualty strip, and dice

**Fit:** n/a

### Engine

Pure physical combat-resolution tooling (a card to line up units, dice to roll, a strip to park
casualties). The engine's combat resolution logic (dice rolls, hit assignment, the optional Low Luck dice
mode) is a different subsystem entirely and belongs to a combat-focused audit file, not this
victory-conditions/economy one.

### Code

- n/a (physical component); combat resolution itself lives under `engine/src/action/combat/` and `config/components/1942/low_luck.json` (out of this file's scope)

### Book

#### Reference 1 — p. 7

**Summary:** The battle strip lines up attacking/defending units and combat strengths; combat is resolved with dice; casualties move behind the casualty strip.

**Exact quote:**

> The battle strip is a card with columns that list attacking and defending units and their combat strengths. When combat occurs, the players involved place their units on both sides of the battle strip. Combat is resolved by rolling dice. Casualties are designated by being moved behind the casualty strip.

## Collect Income: convert national production level into IPCs

**Fit:** match

### Engine

The rulebook's Phase 6 is "look up your production level on the chart, then collect that many IPCs from
the bank." The engine has no distinct, player-facing `TurnPhase` for this at all — there is nothing to
decide, so it is folded into the automatic `end_turn` transition that runs immediately after Mobilization:
`GameState::collect_income` computes the sum described in the previous rule and adds it (saturating) to
the current power's wallet, then turn control passes to the next power. This matches the rulebook's own
framing that "you must collect income if you can, but all other parts of the turn sequence are voluntary"
(p.10) — Collect Income is the one phase with no action to submit and no way to opt out, which the engine
expresses by never exposing it as an action-gated phase in the first place.

### Code

- `engine/src/domain/state/mod.rs` — `GameState::collect_income`
- `engine/src/action/transition.rs` — `end_turn` (calls `collect_income` immediately before advancing `current_power` and checking for a round-wrap victory)
- `engine/tests/war_bonds.rs`, `engine/tests/liberation.rs::capital_held_skips_purchase_mobilization_and_income` — exercise the automatic income step

### Book

#### Reference 1 — p. 22

**Summary:** Look up your production level on the chart; collect that many IPCs from the bank into your treasury.

**Exact quote:**

> Phase 6: Collect Income Look up your power’s national production level (indicated by your control marker) on the national production chart. This is the amount of IPC income you have generated. Collect that number of IPCs from the bank by having the banker add it to the total number of IPCs in your power’s treasury.

#### Reference 2 — p. 10 (cross-reference)

**Summary:** Your turn has six phases in a fixed sequence; you must collect income if you can, but every other phase is voluntary. Finishing Collect Income ends your turn.

**Exact quote:**

> Your power’s turn consists of six phases, which take place in a fixed sequence. You must collect income if you can, but all other parts of the turn sequence are voluntary. When you finish the collect income phase, your turn is over. Play then passes to the next power. When every power has completed a turn, if no side has won, begin a new round of play.

## A captured capital blocks income collection

**Fit:** match

### Engine

`GameState::capital_controlled_by_original_owner` finds the `Capital`-trait territory whose
`original_owner` is the given power (there are exactly five, one per power, each also tagged
`VictoryCity`) and reports whether that power currently controls it (vacuously `true` if the power has no
capital territory at all). Turn routing checks this at three points — `begin_turn_state` (skip straight to
Combat Move, bypassing Research/Purchase), `after_noncombat` (skip Mobilization and go straight to
`end_turn`), and `end_turn` itself (skip the `collect_income` call) — so a capital-held power is routed
through exactly the phases the rulebook names (Combat Move, Conduct Combat, Noncombat Move) and never
reaches a point where it could collect income, with a `debug_assert!` inside `collect_income` as a
belt-and-suspenders invariant. `engine/tests/liberation.rs::capital_held_skips_purchase_mobilization_and_income`
directly exercises this: with Germany's capital enemy-held, a full Germany turn leaves Germany's IPC total
unchanged (including with a War Bonds die forced to roll, to confirm the bonus is also suppressed). The
territory-status/liberation audit covers the capture/liberation mechanics themselves (who takes the
territory, when it reverts, the conquered-capital IPC seizure) — only the income-blocking effect is this
file's concern.

### Code

- `engine/src/domain/state/mod.rs` — `GameState::capital_of`, `GameState::capital_controlled_by_original_owner`, `GameState::collect_income` (`debug_assert!`)
- `engine/src/action/transition.rs` — `begin_turn_state`, `after_noncombat`, `end_turn` (all three gate on `capital_controlled_by_original_owner`)
- `config/components/1942/base.json` — 5 territories tagged `["Capital", "VictoryCity"]`, one per power (90→US, 101→Germany, 111→Japan, 135→Soviet Union, 150→UK)
- `engine/tests/liberation.rs` — `capital_held_skips_purchase_mobilization_and_income`

### Book

#### Reference 1 — p. 22

**Summary:** If your capital is under enemy control, you cannot collect income.

**Exact quote:**

> If your capital is under an enemy power’s control, you cannot collect income.

#### Reference 2 — p. 19 (cross-reference)

**Summary:** The original controller of a captured capital still plays, but cannot collect income from territories still held and cannot buy units; only Combat Move, Conduct Combat, and Noncombat Move are played until the capital is liberated. Printed on the liberation page; the capture/liberation mechanics themselves are out of this file's scope.

**Exact quote:**

> The original controller of the captured capital is still in the game but cannot collect income from any territories he or she still controls and cannot buy new units. The player skips all but the Combat Move, Conduct Combat, and Noncombat Move phases until the capital is liberated.

## IPCs cannot be lent or given to another power, even an ally

**Fit:** match

### Engine

There is no IPC-transfer feature anywhere in the engine for this rule to violate: `ipc_mut_of` is a
`pub(crate)` accessor, and the only two call sites that ever mutate a wallet are `collect_income` (credits
`self.current_power`'s own wallet from its own territory income) and `purchase::apply` (debits
`state.current_power`'s own wallet for its own unit purchases). No action type, phase handler, or query
in the codebase takes "give/lend N IPCs to power X" as input, and a grep across `engine/` for
lend/give/transfer-IPC phrasing turns up nothing except the unrelated, already-covered capital-conquest
IPC seizure (`action/combat/decision.rs`, which transfers a *conquered* power's unspent IPCs to the
*conqueror* on capital capture — a different, already-audited mechanic, not a voluntary gift/loan).
The restriction is therefore satisfied by the absence of any mechanism that could break it, which is the
correct outcome for a rule phrased as a prohibition rather than a feature to implement.

### Code

- `engine/src/domain/state/mod.rs` — `ipc_mut_of` is `pub(crate)`; its only two call sites are `collect_income` (own wallet) and (via `purchase::apply`) the power's own purchase spend
- `engine/src/action/purchase/mod.rs` — `*state.ipc_mut_of(state.current_power) -= planned.ipc_cost` (always the acting power's own wallet)
- (not this file's rule, cross-referenced only) `engine/src/action/combat/decision.rs` — conquered-capital unspent-IPC seizure, a different mechanic covered by the liberation/territory-status audit

### Book

#### Reference 1 — p. 22

**Summary:** A power cannot lend or give IPCs to another power, even one on the same side.

**Exact quote:**

> A power cannot lend or give IPCs to another power, even if both powers are on the same side.

---

## Notes

- **Scope.** This file covers rulebook pages 6, 7, and 22 only: victory-city counts and the standard/total
  victory conditions, player/power seating and the "one power at a time" bookkeeping rule, the per-power
  starting income table, the national production chart, IPCs as currency and per-power treasuries, the
  Collect Income phase, the capital-capture income block, and the no-IPC-lending rule.
- **Cross-referencing.** I grepped `/tmp/aa1942.txt` for `victory cit`, `national production`, `starting
  income`, `income value`, `collect income`, `capital`, `IPC`, and `lend` to find repetitions and adjacent
  material outside pages 6/7/22. That turned up: the Order of Play intro on **p.10** ("you must collect
  income if you can, but all other parts of the turn sequence are voluntary"), territory income-value
  ranges on **p.8** ("Most territories have an income value ranging from 1 to 12 … Gibraltar … no income
  value"), and the liberation/capital-capture section on **p.19** ("Capturing a Victory City", the
  capital-held player's phase restrictions, and the conquered-capital IPC seizure). Each is cited above as
  a brief cross-reference under the rule it reinforces, without re-deriving the mechanics that belong to
  another section.
- **Deliberately left to other files.** Territory friendly/hostile/neutral status, canal control, and the
  land-capture mechanics that adjust control and national production level on capture are covered by the
  existing territory-status audit (`territory-status-1942.md`, used as this file's format template),
  whose "Liberating a friendly power's original territory gives it back" rule group already documents the
  capital-capture IPC seizure, the liberation reversion timing, and the capital-held player's phase
  restrictions (p.19/21/23) in depth — this file only cross-references those at the one point
  (p.22's income block) that falls inside its own assigned pages. Strategic-bombing-raid industrial-complex
  damage tracking (p.7's plastic-chip cross-reference) and combat dice resolution (p.7's battle-strip/dice
  cross-reference) belong to a combat/strategic-bombing-focused audit file, inferred but not confirmed by
  filename.
- **Verification method.** All `Fit` verdicts were checked by reading the relevant Rust source
  (`engine/src/domain/state/mod.rs`, `engine/src/domain/rules/mod.rs`, `engine/src/action/transition.rs`,
  `engine/src/action/purchase/mod.rs`, `server/src/lib.rs`, `server/src/lobby/mod.rs`), the composed
  `config/components/1942/{base,total_victory}.json` and `config/profiles/1942.json`, and the existing test
  suites `engine/tests/game_over.rs`, `engine/tests/war_bonds.rs`, and `engine/tests/liberation.rs`. No new
  test files were written or left behind; all investigation was read-only `grep`/`python3 -c` inspection of
  already-committed JSON and Rust source, plus the pre-existing test suite (no new `cargo test` runs were
  needed beyond reading existing assertions, since they already cover every `match` verdict above).
- **Re-verification (post-fix):** this file's original "missing" finding (multi-power-per-side) is now
  `match`, after rebasing onto `origin/master` picked up `1ed94db` ("Enforce same-alliance multi-power seat
  claims in lobby rooms"). Confirmed by running the commit's own
  `claim_seat_rejects_cross_alliance_powers_for_same_player` test (`cargo test -p axis-server --lib`), not
  just by reading the diff.
