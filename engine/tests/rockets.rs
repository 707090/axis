//! G40 Rockets tech: PendingBattle::Rockets from operational airbases, SelectRocketTarget damage.

use std::collections::BTreeSet;

use axis_engine::domain::api::convert::test::{decline_rocket_target, empty_combat_move, resolve_combat_kind, select_rocket_target};
use axis_engine::domain::api::openapi_gen::{BombingTargetSource, GameConfig, Territory, TerritoryTrait};
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{StructureId, TerritoryId};
use axis_engine::domain::combat::{BattleKind, CombatError};
use axis_engine::domain::pending_battle::{PendingBattle, validate_battle_order};
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::rules::test::GameConfigBuilder;
use axis_engine::domain::state::GameState;
use axis_engine::domain::structure::test::{airbase, industrial_complex, industrial_complex_with_rockets, rocket_launch_only};
use axis_engine::domain::tech::ids;
use axis_engine::random::test::TestGameRng;

fn rockets_adjacent_config() -> GameConfig {
    GameConfigBuilder::new("rockets-adjacent")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .unit(&UNIT_INFANTRY)
        .two_land_home_ab(RED, BLUE)
        .edge(HOME_A, HOME_B)
        .structure(airbase())
        .structure(industrial_complex_with_rockets())
        .structure_at(HOME_A, 0u16)
        .structure_at(HOME_B, 1u16)
        .expect_build("rockets adjacent")
}

fn grant_rockets(state: &mut GameState) {
    state.techs.insert(RED, BTreeSet::from([ids::ROCKETS]));
}

#[test]
fn pending_rocket_when_tech_operational_airbase_and_in_range_target() {
    let game_config = rockets_adjacent_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatSelectBattle;
    grant_rockets(&mut state);

    assert_eq!(state.pending_battles(), vec![PendingBattle::new(HOME_A, BattleKind::Rockets)]);
    assert_eq!(state.resolvable_battles(), state.pending_battles());
    assert_eq!(state.eligible_rocket_targets(HOME_A).collect::<Vec<_>>(), vec![HOME_B]);
}

#[test]
fn no_pending_without_rockets_tech() {
    let game_config = rockets_adjacent_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatSelectBattle;

    assert!(state.pending_battles().is_empty());
}

#[test]
fn no_pending_from_airbase_conquered_this_turn() {
    // Both lands start Blue: IC on A (hostile target), airbase on B.
    let game_config = GameConfigBuilder::new("rockets-conquered-airbase")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .unit(&UNIT_INFANTRY)
        .catalog_territories(vec![Territory::land(2, BLUE), Territory::land(2, BLUE)])
        .edge(HOME_A, HOME_B)
        .structure(industrial_complex_with_rockets())
        .structure(airbase())
        .structure_at(HOME_A, 0u16)
        .structure_at(HOME_B, 1u16)
        .expect_build("rockets conquered airbase");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    grant_rockets(&mut state);
    state.phase = TurnPhase::CombatSelectBattle;

    // Conquer the airbase territory this turn — current owner Red, but not since turn start.
    state.control.insert(HOME_B, RED);

    assert!(state.owner(HOME_B).map(|p| p.id) == Some(RED));
    assert!(!state.turn_history.controlled_at_turn_start(HOME_B, RED));
    assert!(state.pending_battles().is_empty());
}

#[test]
fn no_pending_when_airbase_damage_at_or_above_half_cap() {
    let game_config = rockets_adjacent_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatSelectBattle;
    grant_rockets(&mut state);

    let mut placement = state.structure_at(HOME_A).expect("airbase");
    let cap = placement.bombing_damage_cap(&rules, 2).expect("cap");
    placement.damage = cap / 2;
    state.structures.insert(HOME_A, placement);

    assert!(state.pending_battles().is_empty());
}

#[test]
fn undamageable_rocket_launch_stays_operational() {
    let game_config = GameConfigBuilder::new("rockets-undamageable")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .unit(&UNIT_INFANTRY)
        .two_land_home_ab(RED, BLUE)
        .edge(HOME_A, HOME_B)
        .structure(rocket_launch_only())
        .structure(industrial_complex_with_rockets())
        .structure_at(HOME_A, 0u16)
        .structure_at(HOME_B, 1u16)
        .expect_build("rockets undamageable");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatSelectBattle;
    grant_rockets(&mut state);

    let placement = state.structure_at(HOME_A).expect("launcher");
    assert_eq!(placement.bombing_damage_cap(&rules, 2), None);
    assert!(placement.is_rocket_operational(&rules, 2));
    assert_eq!(state.pending_battles(), vec![PendingBattle::new(HOME_A, BattleKind::Rockets)]);
}

#[test]
fn no_pending_when_target_lacks_rockets_source() {
    let game_config = GameConfigBuilder::new("rockets-no-source")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .unit(&UNIT_INFANTRY)
        .two_land_home_ab(RED, BLUE)
        .edge(HOME_A, HOME_B)
        .structure(airbase())
        .structure(industrial_complex()) // StrategicBombing only
        .structure_at(HOME_A, 0u16)
        .structure_at(HOME_B, 1u16)
        .expect_build("rockets no source");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatSelectBattle;
    grant_rockets(&mut state);

    assert!(state.pending_battles().is_empty());
    assert!(!state.structure_at(HOME_B).unwrap().is_bombing_target_for_source(&rules, BombingTargetSource::Rockets));
}

#[test]
fn fire_applies_die_damage_and_consumes_airbase() {
    let mut rng = TestGameRng::new();
    let game_config = rockets_adjacent_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatSelectBattle;
    grant_rockets(&mut state);

    state.play_wire(&rules, &resolve_combat_kind(HOME_A, BattleKind::Rockets), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::SelectRocketTarget);
    assert_eq!(state.active_battle.as_ref().unwrap().territory, HOME_A);
    assert_eq!(state.active_battle.as_ref().unwrap().kind, BattleKind::Rockets);

    rng.constant(4);
    state.play_wire(&rules, &select_rocket_target(Some(HOME_B)), &mut rng).unwrap();

    assert!(state.active_battle.is_none());
    assert_eq!(state.structure_at(HOME_B).unwrap().damage, 4);
    assert!(state.turn_history.has_rocket_resolved(HOME_A));
    assert!(state.pending_battles().is_empty());
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
}

#[test]
fn decline_consumes_airbase_without_damage() {
    let mut rng = TestGameRng::new();
    let game_config = rockets_adjacent_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatSelectBattle;
    grant_rockets(&mut state);

    state.play_wire(&rules, &resolve_combat_kind(HOME_A, BattleKind::Rockets), &mut rng).unwrap();
    state.play_wire(&rules, &decline_rocket_target(), &mut rng).unwrap();

    assert_eq!(state.structure_at(HOME_B).unwrap().damage, 0);
    assert!(state.turn_history.has_rocket_resolved(HOME_A));
    assert!(state.pending_battles().is_empty());
}

#[test]
fn rockets_interleave_with_sbr() {
    let pending = vec![
        PendingBattle::new(HOME_B, BattleKind::Regular),
        PendingBattle::new(HOME_A, BattleKind::Rockets),
        PendingBattle::new(HOME_B, BattleKind::StrategicBombing),
    ];
    assert!(validate_battle_order(&pending, &PendingBattle::new(HOME_A, BattleKind::Rockets)).is_ok());
    assert!(validate_battle_order(&pending, &PendingBattle::new(HOME_B, BattleKind::StrategicBombing)).is_ok());
    assert_eq!(
        validate_battle_order(&pending, &PendingBattle::new(HOME_B, BattleKind::Regular)).unwrap_err(),
        CombatError::MustResolveFirst {
            territory: HOME_B,
            kind: BattleKind::Regular,
            required: BattleKind::StrategicBombing,
        }
    );
}

/// Rockets then SBR at a contested IC: SBR end_battle must leave the Regular fight pending.
#[test]
fn rockets_then_sbr_leaves_regular_pending() {
    use axis_engine::domain::api::convert::test::{combat_move_with_sbr, wire_move_new, wire_stack_new};
    use axis_engine::domain::catalog::test::{BOMBER, UNIT_BOMBER};

    let mut rng = TestGameRng::new();
    rng.constant(2);
    let game_config = GameConfigBuilder::new("rockets-then-sbr")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_BOMBER])
        .two_land_home_ab(RED, BLUE)
        .edge(HOME_A, HOME_B)
        .structure(airbase())
        .structure(industrial_complex_with_rockets())
        .structure_at(HOME_A, 0u16)
        .structure_at(HOME_B, 1u16)
        .stacks([
            (HOME_A, wire_stack_new(RED, INFANTRY, 1)),
            (HOME_A, wire_stack_new(RED, BOMBER, 1)),
            (HOME_B, wire_stack_new(BLUE, INFANTRY, 1)),
        ])
        .expect_build("rockets then sbr");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    grant_rockets(&mut state);
    state.phase = TurnPhase::CombatMove;
    let path = [HOME_A, HOME_B];
    state
        .play_wire(
            &rules,
            &combat_move_with_sbr(
                vec![wire_move_new(path, wire_stack_new(RED, INFANTRY, 1))],
                vec![wire_move_new(path, wire_stack_new(RED, BOMBER, 1))],
            ),
            &mut rng,
        )
        .unwrap();

    let pending = state.pending_battles();
    assert!(pending.contains(&PendingBattle::new(HOME_A, BattleKind::Rockets)));
    assert!(pending.contains(&PendingBattle::new(HOME_B, BattleKind::StrategicBombing)));
    assert!(pending.contains(&PendingBattle::new(HOME_B, BattleKind::Regular)));

    state.play_wire(&rules, &resolve_combat_kind(HOME_A, BattleKind::Rockets), &mut rng).unwrap();
    state.play_wire(&rules, &select_rocket_target(Some(HOME_B)), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert!(state.turn_history.has_rocket_resolved(HOME_A));

    state.play_wire(&rules, &resolve_combat_kind(HOME_B, BattleKind::StrategicBombing), &mut rng).unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(state.pending_battles(), vec![PendingBattle::new(HOME_B, BattleKind::Regular)]);
    assert!(state.board.stacks_in_airspace(HOME_B).is_empty());
}

#[test]
fn impassable_blocks_rocket_path() {
    // Red airbase (0) — impassable (1) — Blue IC (2). Edge only via impassable.
    let game_config = GameConfigBuilder::new("rockets-impassable")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .unit(&UNIT_INFANTRY)
        .catalog_territories(vec![
            Territory::land(2, RED),
            Territory::land_neutral(1).with_trait(TerritoryTrait::Impassable).with_trait(TerritoryTrait::Neutral),
            Territory::land(2, BLUE),
        ])
        .edges([(TerritoryId::new(0), TerritoryId::new(1)), (TerritoryId::new(1), TerritoryId::new(2))])
        .structure(airbase())
        .structure(industrial_complex_with_rockets())
        .structure_at(TerritoryId::new(0), StructureId::new(0))
        .structure_at(TerritoryId::new(2), StructureId::new(1))
        .expect_build("rockets impassable");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatSelectBattle;
    grant_rockets(&mut state);

    assert!(state.pending_battles().is_empty());
    assert!(!state.is_eligible_rocket_target(TerritoryId::new(0), TerritoryId::new(2)));
}

#[test]
fn sea_path_allows_rocket_within_range_4() {
    // Red (0) — sea (1) — sea (2) — sea (3) — Blue IC (4): distance 4 via seas.
    let game_config = GameConfigBuilder::new("rockets-sea-range")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .unit(&UNIT_INFANTRY)
        .catalog_territories(vec![
            Territory::land(2, RED),
            Territory::sea(),
            Territory::sea(),
            Territory::sea(),
            Territory::land(2, BLUE),
        ])
        .edges([
            (TerritoryId::new(0), TerritoryId::new(1)),
            (TerritoryId::new(1), TerritoryId::new(2)),
            (TerritoryId::new(2), TerritoryId::new(3)),
            (TerritoryId::new(3), TerritoryId::new(4)),
        ])
        .structure(airbase())
        .structure(industrial_complex_with_rockets())
        .structure_at(TerritoryId::new(0), StructureId::new(0))
        .structure_at(TerritoryId::new(4), StructureId::new(1))
        .expect_build("rockets sea range");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatSelectBattle;
    grant_rockets(&mut state);

    assert_eq!(state.pending_battles(), vec![PendingBattle::new(TerritoryId::new(0), BattleKind::Rockets)]);
    assert!(state.is_eligible_rocket_target(TerritoryId::new(0), TerritoryId::new(4)));
}

#[test]
fn out_of_range_5_hops_not_eligible() {
    let game_config = GameConfigBuilder::new("rockets-oor")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .unit(&UNIT_INFANTRY)
        .catalog_territories(vec![
            Territory::land(2, RED),
            Territory::sea(),
            Territory::sea(),
            Territory::sea(),
            Territory::sea(),
            Territory::land(2, BLUE),
        ])
        .edges([
            (TerritoryId::new(0), TerritoryId::new(1)),
            (TerritoryId::new(1), TerritoryId::new(2)),
            (TerritoryId::new(2), TerritoryId::new(3)),
            (TerritoryId::new(3), TerritoryId::new(4)),
            (TerritoryId::new(4), TerritoryId::new(5)),
        ])
        .structure(airbase())
        .structure(industrial_complex_with_rockets())
        .structure_at(TerritoryId::new(0), StructureId::new(0))
        .structure_at(TerritoryId::new(5), StructureId::new(1))
        .expect_build("rockets oor");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatSelectBattle;
    grant_rockets(&mut state);

    assert!(state.pending_battles().is_empty());
    assert!(!state.is_eligible_rocket_target(TerritoryId::new(0), TerritoryId::new(5)));
}

#[test]
fn empty_combat_move_still_reaches_rockets_select() {
    let mut rng = TestGameRng::new();
    let game_config = rockets_adjacent_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    grant_rockets(&mut state);
    state.phase = TurnPhase::CombatMove;
    state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(state.pending_battles(), vec![PendingBattle::new(HOME_A, BattleKind::Rockets)]);
}
