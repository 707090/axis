//! End-to-end coverage for amphibious assault sequencing: a `PendingBattle` is keyed by the
//! invaded land, and selecting it auto-chains through every invading sea zone (and shore
//! bombardment, if committed) straight into the land battle — no second, separate
//! `ResolveCombat` action required at any step.
//!
//! Every unit here uses an attack of 6 (a guaranteed hit on a d6) and a defense of 0 (never
//! hits back), so every battle resolves in exactly one round: the defending side takes exactly
//! one `SelectDefenderCasualties` action and the battle then ends on its own (the attacker never
//! takes a hit, so press/retreat is never offered). This keeps the tests focused on *sequencing*
//! rather than combat-roll mechanics, which `combat_flow.rs` and `amphibious_bombardment.rs`
//! already cover.

use axis_engine::action::{BattleKind, PendingBattle, TurnPhase};
use axis_engine::domain::api::convert::{unit_stacks_single, wire_load, wire_move_with_actions, wire_stack_carrier, wire_stack_new, wire_unload};
use axis_engine::domain::api::openapi_gen::{
    Alliance, CargoLayout, CargoSlot, CombatStats, HitConstraint, Power, Territory, TerritoryKind, Unit, UnitAbility, UnitAbilityTag, UnitDomain, UnitFilter,
    UnitFilterInclude,
};
use axis_engine::domain::catalog::{Catalogs, TerritoryId};
use axis_engine::domain::loaded::LoadedRuleset;
use axis_engine::domain::ruleset::Ruleset;
use axis_engine::domain::state::GameState;
use axis_engine::test_support::ids::{ALLIES, AXIS, BLUE, RED};
use axis_engine::test_support::{bombard_commitment, combat_move, combat_move_with_bombard, resolve_combat_kind, select_defender_casualties};

const INFANTRY: u16 = 0;
const TRANSPORT: u16 = 1;
const DESTROYER: u16 = 2;
const BATTLESHIP: u16 = 3;

fn catalog_units() -> Vec<Unit> {
    vec![
        Unit::new("Infantry", UnitDomain::Land, CombatStats::new(6, 0, 1, 3), HitConstraint::Any, []),
        Unit::new(
            "Transport",
            UnitDomain::Sea,
            CombatStats::new(0, 0, 2, 7),
            HitConstraint::Any,
            [
                UnitAbility::named(UnitAbilityTag::MoveLoading),
                UnitAbility::named(UnitAbilityTag::Passive),
                UnitAbility::cargo([CargoLayout {
                    slots: vec![CargoSlot {
                        min: 0,
                        max: 2,
                        filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY] }),
                    }],
                }]),
            ],
        ),
        Unit::new("Destroyer", UnitDomain::Sea, CombatStats::new(6, 0, 2, 8), HitConstraint::Any, []),
        Unit::new(
            "Battleship",
            UnitDomain::Sea,
            CombatStats::new(6, 0, 2, 20),
            HitConstraint::Any,
            [UnitAbility::bombard(6)],
        ),
    ]
}

fn build(
    name: &str,
    territories: Vec<Territory>,
    edges: Vec<(u16, u16)>,
    stacks: Vec<(u16, axis_engine::domain::api::openapi_gen::UnitStack)>,
) -> LoadedRuleset {
    LoadedRuleset::from_parts(
        name,
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        catalog_units(),
        territories,
        vec![],
        edges,
        stacks,
        Vec::<(u16, u16)>::new(),
    )
    .expect("test ruleset")
}

/// Answers exactly one `CombatDefenderCasualties` prompt (this deterministic ruleset's attacker
/// is always guaranteed a hit and its defender never hits back, so a battle needs exactly one of
/// these before it ends on its own — the attacker never takes a hit, so press/retreat is never
/// offered). Left as a single step, not a loop, so callers can observe each auto-chained hop in
/// between — a chained sea-to-sea or sea-to-land transition reaches `CombatDefenderCasualties`
/// again immediately, within the very call that answers the previous one.
fn answer_defender_casualties<'a>(state: &mut GameState<'a>, catalogs: &'a Catalogs, ruleset: &'a Ruleset) {
    assert_eq!(state.phase, TurnPhase::CombatDefenderCasualties, "expected a defender-casualties prompt");
    let battle = state.active_battle.as_ref().expect("defender casualties phase implies an active battle");
    let hits = battle.attacker_hits.total();
    let territory = battle.territory.id;
    let defender_unit = if battle.territory.kind == TerritoryKind::Sea { DESTROYER } else { INFANTRY };
    let available =
        state.board.stacks_in(territory).iter().filter(|s| s.power.id.get() == BLUE && s.unit.id.get() == defender_unit).map(|s| s.count).sum::<u16>();
    state
        .play_wire(
            catalogs,
            ruleset,
            &select_defender_casualties(unit_stacks_single(wire_stack_new(BLUE, defender_unit, hits.min(available)))),
        )
        .unwrap();
}

/// Red Shore -> Channel (sea, Blue destroyer defends) -> Blue Beach (land, Blue infantry
/// defends): the minimal single sea zone, single land amphibious assault.
fn single_channel_ruleset() -> LoadedRuleset {
    build(
        "amphibious-auto-chain-basic",
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel"),
            Territory::land("Blue Beach", 1, BLUE),
        ],
        vec![(0, 1), (1, 2)],
        vec![
            (0, wire_stack_new(RED, INFANTRY, 2)),
            (1, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (1, wire_stack_new(RED, DESTROYER, 1)),
            (1, wire_stack_new(BLUE, DESTROYER, 1)),
            (2, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
    )
}

#[test]
fn sea_battle_auto_chains_into_land_battle_without_a_second_action() {
    let loaded = single_channel_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_unload(2u16)],
                wire_stack_carrier(RED, TRANSPORT, Vec::new()),
            )]),
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert_eq!(
        pending,
        vec![PendingBattle::new(2u16, BattleKind::Amphibious)],
        "the assault is one pending battle keyed by the invaded land, not the sea zone"
    );

    state.play_wire(catalogs, ruleset, &resolve_combat_kind(2u16, BattleKind::Amphibious)).unwrap();
    assert_eq!(
        state.active_battle.as_ref().unwrap().territory.id,
        TerritoryId::new(1),
        "opens the Channel sea battle first"
    );
    assert_eq!(state.phase, TurnPhase::CombatDefenderCasualties);

    // Answering Channel's defender casualties auto-chains straight into the land battle — no
    // second `ResolveCombat` was issued.
    answer_defender_casualties(&mut state, catalogs, ruleset);

    let battle = state.active_battle.as_ref().expect("auto-chained straight into the land battle");
    assert_eq!(battle.territory.id, TerritoryId::new(2));
    assert_eq!(battle.kind, BattleKind::Regular);
    assert_eq!(battle.amphibious_target.map(|t| t.id), Some(TerritoryId::new(2)));
    assert_eq!(
        state.phase,
        TurnPhase::CombatDefenderCasualties,
        "no bombard commitment here, straight to round 1"
    );

    answer_defender_casualties(&mut state, catalogs, ruleset);

    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(
        state.owner(TerritoryId::new(2)).unwrap().id.get(),
        RED,
        "attacker captures the now-undefended land"
    );
}

#[test]
fn two_invading_sea_zones_auto_chain_before_the_land_battle() {
    let loaded = build(
        "amphibious-auto-chain-two-seas",
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel A"),
            Territory::sea("Channel B"),
            Territory::land("Blue Beach", 1, BLUE),
        ],
        vec![(0, 1), (0, 2), (1, 3), (2, 3)],
        vec![
            (0, wire_stack_new(RED, INFANTRY, 4)),
            (1, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (1, wire_stack_new(RED, DESTROYER, 1)),
            (1, wire_stack_new(BLUE, DESTROYER, 1)),
            (2, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (2, wire_stack_new(RED, DESTROYER, 1)),
            (2, wire_stack_new(BLUE, DESTROYER, 1)),
            (3, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
    );
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move(vec![
                wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_unload(3u16)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
                wire_move_with_actions(
                    2u16,
                    [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_unload(3u16)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
            ]),
        )
        .unwrap();

    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(3u16, BattleKind::Amphibious)],
        "both invading sea zones are subsumed into the single land-keyed pending battle"
    );

    state.play_wire(catalogs, ruleset, &resolve_combat_kind(3u16, BattleKind::Amphibious)).unwrap();
    let first_sea = state.active_battle.as_ref().unwrap().territory.id;
    assert_eq!(first_sea, TerritoryId::new(1), "lowest territory id resolves first (TODO: player choice)");

    // Answering Channel A's defender casualties auto-chains straight into Channel B, not back to
    // `CombatSelectBattle`.
    answer_defender_casualties(&mut state, catalogs, ruleset);
    let second_battle = state.active_battle.as_ref().expect("auto-chained into Channel B");
    assert_eq!(second_battle.territory.id, TerritoryId::new(2));
    assert_eq!(second_battle.kind, BattleKind::Amphibious);

    // Both sea zones clear — now auto-chained into the land battle itself.
    answer_defender_casualties(&mut state, catalogs, ruleset);
    let land_battle = state.active_battle.as_ref().expect("auto-chained into the land battle");
    assert_eq!(land_battle.territory.id, TerritoryId::new(3));
    assert_eq!(land_battle.kind, BattleKind::Regular);

    answer_defender_casualties(&mut state, catalogs, ruleset);
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
}

#[test]
fn unrelated_amphibious_assault_blocks_auto_chain_until_resolved() {
    let loaded = build(
        "amphibious-auto-chain-guard",
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel A"),
            Territory::land("Blue Beach A", 1, BLUE),
            Territory::sea("Channel B"),
            Territory::land("Blue Beach B", 1, BLUE),
        ],
        vec![(0, 1), (1, 2), (0, 3), (3, 4)],
        vec![
            (0, wire_stack_new(RED, INFANTRY, 4)),
            (1, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (1, wire_stack_new(RED, DESTROYER, 1)),
            (1, wire_stack_new(BLUE, DESTROYER, 1)),
            (2, wire_stack_new(BLUE, INFANTRY, 1)),
            (3, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (3, wire_stack_new(RED, DESTROYER, 1)),
            (3, wire_stack_new(BLUE, DESTROYER, 1)),
            (4, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
    );
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move(vec![
                wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_unload(2u16)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
                wire_move_with_actions(
                    3u16,
                    [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_unload(4u16)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
            ]),
        )
        .unwrap();

    // Resolve assault A's sea battle only.
    state.play_wire(catalogs, ruleset, &resolve_combat_kind(2u16, BattleKind::Amphibious)).unwrap();
    assert_eq!(state.active_battle.as_ref().unwrap().territory.id, TerritoryId::new(1));
    answer_defender_casualties(&mut state, catalogs, ruleset);

    // Assault B's sea zone is still pending (`Amphibious`), so assault A's now-eligible land
    // battle must NOT auto-open — global battle order still blocks it.
    assert!(
        state.active_battle.is_none(),
        "must not auto-chain into land A while an unrelated amphibious sea battle is still pending"
    );
    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    let pending = state.pending_battles(&ruleset.board);
    assert!(
        pending.contains(&PendingBattle::new(2u16, BattleKind::Regular)),
        "land A is eligible in principle"
    );
    assert!(
        pending.contains(&PendingBattle::new(4u16, BattleKind::Amphibious)),
        "assault B is still pending"
    );
    assert!(
        !axis_engine::action::resolvable_battles(&pending).contains(&PendingBattle::new(2u16, BattleKind::Regular)),
        "but not yet resolvable while assault B's Amphibious battle is pending"
    );

    // Resolve assault B's sea battle — its own land battle auto-chains in, but land A (a
    // different assault) does not, even though it's now unblocked too.
    state.play_wire(catalogs, ruleset, &resolve_combat_kind(4u16, BattleKind::Amphibious)).unwrap();
    answer_defender_casualties(&mut state, catalogs, ruleset);
    let battle = state.active_battle.as_ref().expect("auto-chained into land B");
    assert_eq!(battle.territory.id, TerritoryId::new(4));
    assert_eq!(battle.kind, BattleKind::Regular);

    // Land A is now independently resolvable, but wasn't auto-opened by assault B's chain.
    answer_defender_casualties(&mut state, catalogs, ruleset);
    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::CombatSelectBattle, "land A's battle still needs its own pick");
    state.play_wire(catalogs, ruleset, &resolve_combat_kind(2u16, BattleKind::Regular)).unwrap();
    answer_defender_casualties(&mut state, catalogs, ruleset);
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
}

#[test]
fn shared_sea_zone_auto_continues_only_the_selected_lands_assault() {
    let mut two_transports = wire_stack_carrier(RED, TRANSPORT, Vec::new());
    two_transports.count = 2;
    let loaded = build(
        "amphibious-auto-chain-shared-sea",
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel"),
            Territory::land("Blue Beach A", 1, BLUE),
            Territory::land("Blue Beach B", 1, BLUE),
        ],
        vec![(0, 1), (1, 2), (1, 3)],
        vec![
            (0, wire_stack_new(RED, INFANTRY, 4)),
            (1, two_transports),
            (1, wire_stack_new(RED, DESTROYER, 1)),
            (1, wire_stack_new(BLUE, DESTROYER, 1)),
            (2, wire_stack_new(BLUE, INFANTRY, 1)),
            (3, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
    );
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move(vec![
                wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_unload(2u16)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
                wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_unload(3u16)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
            ]),
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert!(pending.contains(&PendingBattle::new(2u16, BattleKind::Amphibious)));
    assert!(pending.contains(&PendingBattle::new(3u16, BattleKind::Amphibious)));

    // Pick land A; this opens the (shared) Channel battle.
    state.play_wire(catalogs, ruleset, &resolve_combat_kind(2u16, BattleKind::Amphibious)).unwrap();
    assert_eq!(state.active_battle.as_ref().unwrap().territory.id, TerritoryId::new(1));
    answer_defender_casualties(&mut state, catalogs, ruleset);

    // Land A auto-continues into its own land battle...
    let battle = state.active_battle.as_ref().expect("auto-chained into land A");
    assert_eq!(battle.territory.id, TerritoryId::new(2));
    assert_eq!(battle.kind, BattleKind::Regular);

    // ...but land B, whose only invading sea zone also just cleared, was not auto-opened — it's
    // a separate assault the player didn't pick.
    let pending_after = state.pending_battles(&ruleset.board);
    assert!(
        pending_after.contains(&PendingBattle::new(3u16, BattleKind::Regular)),
        "land B is independently resolvable now"
    );

    answer_defender_casualties(&mut state, catalogs, ruleset);
    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::CombatSelectBattle, "land B still needs its own explicit pick");
}

/// Blue Beach invaded from two sea zones: Channel (contested — must be fought) and Home Sea
/// (uncontested, but also unloaded troops so a bombard commitment against it is valid). The
/// committed Battleship sits in Home Sea, which never hosts a battle, so it stays bombard-eligible.
fn bombard_via_chain_ruleset() -> LoadedRuleset {
    build(
        "amphibious-auto-chain-bombard",
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel"),
            Territory::sea("Home Sea"),
            Territory::land("Blue Beach", 1, BLUE),
        ],
        vec![(0, 1), (1, 3), (0, 2), (2, 3)],
        vec![
            (0, wire_stack_new(RED, INFANTRY, 4)),
            (1, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (1, wire_stack_new(RED, DESTROYER, 1)),
            (1, wire_stack_new(BLUE, DESTROYER, 1)),
            (2, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (2, wire_stack_new(RED, BATTLESHIP, 1)),
            (3, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
    )
}

#[test]
fn bombard_fires_after_the_auto_chained_sea_battle() {
    let loaded = bombard_via_chain_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move_with_bombard(
                vec![
                    wire_move_with_actions(
                        1u16,
                        [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_unload(3u16)],
                        wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                    ),
                    wire_move_with_actions(
                        2u16,
                        [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_unload(3u16)],
                        wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                    ),
                ],
                vec![bombard_commitment(2u16, 3u16, RED, BATTLESHIP, 1)],
            ),
        )
        .unwrap();

    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(3u16, BattleKind::Amphibious)],
        "Home Sea is uncontested so only Channel gates the assault"
    );

    state.play_wire(catalogs, ruleset, &resolve_combat_kind(3u16, BattleKind::Amphibious)).unwrap();
    assert_eq!(
        state.active_battle.as_ref().unwrap().territory.id,
        TerritoryId::new(1),
        "Channel is the only contested invading sea zone"
    );

    answer_defender_casualties(&mut state, catalogs, ruleset);

    // Auto-chained straight into the land battle, and bombard fired in sequence there.
    let battle = state.active_battle.as_ref().expect("auto-chained into the land battle");
    assert_eq!(battle.territory.id, TerritoryId::new(3));
    assert_eq!(battle.kind, BattleKind::Regular);
    assert_eq!(
        state.phase,
        TurnPhase::CombatBombardCasualties,
        "the committed battleship in the untouched Home Sea still bombards"
    );
}

#[test]
fn bombard_fires_immediately_when_no_sea_combat_is_needed() {
    let loaded = build(
        "amphibious-auto-chain-bombard-no-sea-combat",
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Home Sea"),
            Territory::land("Blue Beach", 1, BLUE),
        ],
        vec![(0, 1), (1, 2)],
        vec![
            (0, wire_stack_new(RED, INFANTRY, 2)),
            (1, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (1, wire_stack_new(RED, BATTLESHIP, 1)),
            (2, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
    );
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move_with_bombard(
                vec![wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_unload(2u16)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                )],
                vec![bombard_commitment(1u16, 2u16, RED, BATTLESHIP, 1)],
            ),
        )
        .unwrap();

    // No defenders at all in Home Sea, so the land shows up as `Regular` from the very start —
    // the same `attempt_resolve_combat` path as every other step, just with zero hops first.
    assert_eq!(state.pending_battles(&ruleset.board), vec![PendingBattle::new(2u16, BattleKind::Regular)]);

    state.play_wire(catalogs, ruleset, &resolve_combat_kind(2u16, BattleKind::Regular)).unwrap();
    let battle = state.active_battle.as_ref().unwrap();
    assert_eq!(battle.territory.id, TerritoryId::new(2));
    assert_eq!(battle.amphibious_target.map(|t| t.id), Some(TerritoryId::new(2)));
    assert_eq!(
        state.phase,
        TurnPhase::CombatBombardCasualties,
        "bombard fires on the very first action, no chain needed"
    );
}
