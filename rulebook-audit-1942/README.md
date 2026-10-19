# Axis & Allies 1942 Second Edition — rules-compliance audit

A full, section-by-section audit of `axis-engine` against every rule in the printed
*Axis & Allies: 1942 Second Edition* rulebook (`rulebooks/axis-allies-rules-1942-2nd-edition.pdf`).
Produced by ten parallel passes, each scoped to a contiguous rulebook section, following the
quote-by-quote / grouped-by-rule-identity format established by an earlier survey of the
"territory status" rule family alone. This index ties those ten files together and surfaces every
finding that needs attention in one place.

| | |
| --- | --- |
| Edition | Axis & Allies 1942 Second Edition (printed rulebook) |
| Engine baseline | `32892a5059a35f858b861f07dcecad43ebce79ad` (re-verified after rebasing onto `origin/master`; originally audited at `cc2cd119d39f64ac4d2f8183834d8b6da5efc429`) |
| Rulebook pages covered | 6–30 (front matter, table of contents, and the blank "Notes" page are out of scope — they carry no rules) |
| Files | 10 section audits + this index |
| Rules audited | 108 |
| Book references quoted | 268 (core page citations; a handful of additional brief cross-references into other sections are noted inline but not double-counted) |
| Fit distribution | 101 `match` · 0 `partial` · 2 `gap` · 0 `missing` · 5 `n/a` (no sensible digital analog) |

**Not in scope** (per the audit's instructions): other rulebook editions (1941, Europe 1940, Pacific
1940), frontend/client code, and browser-based testing. Verification was done by reading engine
source, running `cargo test`, and — where static reading left ambiguity — writing throwaway
integration tests under `engine/tests/` (deleted immediately after use; none were left in the repo)
or driving the `axis-cli` scenario tool against a scratch store. No product code was modified by
any audit pass.

## How to read this

Each linked file uses the same structure: a metadata table, a Contents list, then one `##` section
per underlying rule with **Fit** (`match` / `partial` / `gap` / `missing` / `n/a`), **Engine**
(what the code actually does), **Code** (file/symbol references), and **Book** (verbatim quotes
with page numbers). Rules that genuinely span two files (e.g. a unit's base stat block vs. its
special ability, or a status rule vs. the combat mechanic it feeds into) are covered once, by name,
and cross-referenced rather than re-derived — each file's own `## Notes` section says exactly what
it deferred and to where, so nothing in the rulebook was silently skipped between files.

## Section index

| File | Rulebook scope | Rules | Book refs | Fit summary |
| --- | --- | --- | --- | --- |
| [territory-status-and-movement.md](territory-status-and-movement.md) | pp. 8–9, 11–13, 20 (territory/sea-zone status, blitz, loading, submarines, retreats, liberation, canals, plus added movement-sequencing rules) | 22 | 99 | 22 match |
| [victory-conditions-economy.md](victory-conditions-economy.md) | pp. 6–7, 22 (victory cities, combatants, income, Collect Income, capital-capture income block) | 14 | 25 | 10 match · 4 n/a |
| [purchase-and-mobilization.md](purchase-and-mobilization.md) | pp. 10, 21 (Purchase Units, Mobilize New Units) | 11 | 24 | 11 match |
| [strategic-bombing-raids.md](strategic-bombing-raids.md) | p. 14 (SBR base rule + optional escort/interceptor sub-system) | 12 | 14 | 12 match |
| [amphibious-assaults.md](amphibious-assaults.md) | p. 15 + air split on p. 16 (sequence steps, bombardment, forced round) | 5 | 11 | 5 match |
| [general-combat-sequence.md](general-combat-sequence.md) | pp. 16–18 (battle strip, surprise strike, hit allocation, press/retreat, conclude combat) | 10 | 24 | 10 match |
| [multinational-forces-and-liberation.md](multinational-forces-and-liberation.md) | p. 19 (+ pp. 11,13,14,21,23) (shared spaces, liberation, capital capture) | 3 | 17 | 2 match · 1 gap |
| [unit-profiles-land-and-aaa.md](unit-profiles-land-and-aaa.md) | pp. 23–24 (Industrial Complex, Infantry, Artillery, Tanks, AAA) | 10 | 20 | 10 match |
| [unit-profiles-air.md](unit-profiles-air.md) | pp. 25–26 (Fighters, Bombers, movement counting, carrier launch/land) | 8 | 14 | 6 match · 1 gap · 1 n/a |
| [unit-profiles-sea.md](unit-profiles-sea.md) | pp. 27–30 (warship taxonomy, carriers, battleships, cruisers, destroyers, submarines, transports) | 13 | 20 | 13 match |

## Findings that need attention

One implementation defect remains open. Four others, listed further down under "Fixed since this
audit was written," were resolved after the project owner reviewed the original findings. A sixth
finding, covered separately under "Accepted divergences from the rulebook" below, is a deliberate,
reviewed trade-off rather than a defect.

### A carrier isn't required to chase down its own already-landed fighter (`gap`)
**[unit-profiles-air.md § "A carrier must move to meet a fighter that already ended its move in a sea zone, and cannot move farther that turn"](unit-profiles-air.md#a-carrier-must-move-to-meet-a-fighter-that-already-ended-its-move-in-a-sea-zone-and-cannot-move-farther-that-turn)**
The book (p. 26) says a carrier *must* move to a sea zone where one of its own fighters has already
ended its move, if it is able, and then cannot move any farther that turn. No code anywhere checks a
carrier's path against its own power's already-landed fighters — a carrier can sail straight past (or
through) its own stranded fighter with no obligation to stop and no cap on continuing. Re-confirmed
still open after rebasing onto `origin/master` (2026-10-19): no commit in the rebase range touched
carrier movement validation, and a fresh throwaway test reproduces the same `Ok(())` the original
finding found.

## Fixed since this audit was written

Four of the original five implementation defects were resolved by the project owner after reviewing
these findings, and are confirmed fixed as of rebasing this branch onto `origin/master`
(`32892a5059a35f858b861f07dcecad43ebce79ad`) on 2026-10-19. Each file's own `## Notes` section has the
full re-verification detail; this is the summary.

1. **Multi-power-per-side is now enforced.** `1ed94db` ("Enforce same-alliance multi-power seat
   claims in lobby rooms") added `alliance_id` to `RoomSeat` and made `claim_seat` reject a claim that
   would put one player on two different alliances. Confirmed via the fix's own
   `claim_seat_rejects_cross_alliance_powers_for_same_player` test. See
   [victory-conditions-economy.md](victory-conditions-economy.md#up-to-five-players-each-side-gets-one-or-more-multi-power-players-stay-on-one-side).
2. **Amphibious cargo can now be lost to a failed sea battle.** `d58de65` ("Fix premature beaching:
   defer amphibious cargo unload until the invading sea battle resolves") stopped placing cargo on the
   landing territory until the invading sea is no longer contested, so a sunk transport's cargo is
   destroyed with it rather than surviving regardless. Confirmed via the fix's own
   `beach_cargo_stays_aboard_until_the_invading_sea_battle_resolves` test, whose source comment cites
   this audit finding directly. See
   [amphibious-assaults.md](amphibious-assaults.md#a-beaten-sea-battle-still-forces-one-round-of-land-combat-for-the-survivors).
3. **The Defenseless Transports shortcut now runs mid-combat, not just pre-battle.** `eddbea2`
   ("Destroy defenseless units at three points in combat") added a generic `destroy_defenseless_units`
   check at three points in the battle loop — right after AAA's opening fire, right after first-strike
   casualties, and at the round-boundary press/retreat check. Confirmed via the fix's own
   `destroyer_vs_destroyer_and_transport_auto_concludes_after_round_1` test, the exact scenario this
   finding originally reproduced. See
   [general-combat-sequence.md](general-combat-sequence.md#defenseless-transports-an-unrolled-auto-destroy-shortcut).
4. **The AAA auto-destroy conditional is now correct in all four cases.** The same `destroy_defenseless_units`
   mechanism from fix #3 also closes this finding's two broken cases (mixed land+air attack; air-only
   attack that survives AAA's opening fire), since it fires whenever the attacker still has an
   attack-capable unit and every remaining defender has zero defense, regardless of how that state was
   reached. Confirmed the mixed case via the fix's own `mixed_land_air_vs_aaa_only_auto_destroys` test,
   and the air-survives case with a fresh throwaway test against current HEAD. See
   [unit-profiles-land-and-aaa.md](unit-profiles-land-and-aaa.md#aaa-only-defense-is-auto-destroyed-after-firing--unless-the-attack-is-air-only-where-a-survivor-is-required).

## Accepted divergences from the rulebook

Unlike the open finding above, this one is not a defect to fix — it's a deliberate, reviewed choice
to diverge from the printed rule because a faithful implementation is disproportionately complex for
what it buys. It's still tracked here (and `Fit: gap` in its file) so the divergence is visible and
explained, rather than silently reclassified as `match`.

### Multinational defense casualty authority (`gap`, accepted)
**[multinational-forces-and-liberation.md § "Multinational defense: casualty agreement among allied defenders"](multinational-forces-and-liberation.md#multinational-defense-casualty-agreement-among-allied-defenders)**
The book has defenders belonging to different players *mutually* decide casualty assignment, with the
attacker arbitrating disagreement — free-form negotiation a physical game can lean on for what is a
comparatively rare table shape (two different human players sharing one defended battle). A faithful
digital version needs real multi-party protocol (proposals, disagreement detection, an arbitration or
timeout handoff) for that edge case, and the project has decided that complexity isn't worth building.
The engine instead appoints a single power as the sole, cryptographically authorized seat for all
defender-casualty choices, unconditionally.

Accepting the divergence doesn't mean the current stand-in is the right one, though: it picks the
**lowest `PowerId`** among the defending powers — an accident of catalog declaration order, unrelated
to anything about the battle. The audit file works through two more meaningful alternatives and
recommends **most IPC value of defending units committed to that battle** (ties broken by lowest
`PowerId`) as the stronger default: it gives the decision to whichever power has the most at stake and
the least incentive to assign casualties badly for itself, and — unlike giving it to whichever power
owns the territory — it applies the same way to land and sea battles alike, since sea zones have no
owner. That's a recommendation only; it isn't implemented, since changing the tie-break is an engine
code change outside this audit's scope and worth a deliberate decision rather than folding into a docs
pass.

## Lower-priority observation (not a Fit downgrade)

**territory-status-and-movement.md**, Part A re-verification, flags that the amphibious
ignored-submarine warship-escort requirement's primary enforcement moved from a whole-batch check
(`validate_amphibious_ignored_sub_warship`) to a new per-move check (`validate_escort_for_move`); the
old check now survives only as a post-commit `debug_assert!`. The two paths agree in the current test
suite, so this was correctly left as `match`, not downgraded — but a `debug_assert!` compiles out of
release profiles, so if the newer per-move check ever regresses, the old backstop would no longer catch
it silently in production. Worth a second look, not urgent.

## Clean sections

Eight of the ten audits now have **no open findings** — every rule in scope matches the engine
exactly (modulo `n/a` physical-component rules with no digital analog), including some of the most
mechanically dense pages in the book. Four of these became clean only after the fixes in "Fixed
since this audit was written" above; the rest were clean from the original audit:

- **strategic-bombing-raids.md** — all 12 rules match, including the optional escort/interceptor
  sub-system (gated behind `rules.options.sbr_escorts_interceptors`, off by default as the book's
  "Optional Rule" labeling implies).
- **territory-status-and-movement.md** — all 22 rules match (18 re-verified from the earlier survey
  plus 4 newly added movement-sequencing rules), after a full re-verification against commits made
  since that survey's baseline.
- **unit-profiles-sea.md** — all 13 rules match, including confirming the battleship's "Two Hits to
  Destroy" mechanic is genuinely in the 1942 2e text (not assumed from another edition) and correctly
  modeled via a per-`UnitStack` sustain-damage flag.
- **purchase-and-mobilization.md** — all 11 rules match. The book's "return over-purchased units
  for a refund" rule (p. 21) is the physical game's mitigation for a human miscount, not a second
  legal path the rule intends; the engine correctly enforces the underlying "you may only purchase
  what you can mobilize" constraint up front instead of implementing a refund feature. A follow-up
  review also proved (and empirically confirmed) that Purchase's aggregate deploy-cap check is
  mathematically sufficient to guarantee a feasible per-complex split always exists at Mobilization
  — the two-complex scenario originally flagged as a possible gap here was not actually one.
- **victory-conditions-economy.md** — 10 of 14 rules match (4 `n/a`), since fix #1 above closed the
  multi-power-per-side finding.
- **amphibious-assaults.md** — all 5 rules match, since fix #2 above closed the premature-beaching
  finding.
- **general-combat-sequence.md** — all 10 rules match, since fix #3 above closed the
  Defenseless-Transports mid-combat finding.
- **unit-profiles-land-and-aaa.md** — all 10 rules match, since fix #4 above closed the AAA
  auto-destroy finding.
