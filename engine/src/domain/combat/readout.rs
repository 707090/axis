//! Battle readout data for the play UI: support roll segments, active abilities, and current-batch dice slots.

use std::collections::BTreeSet;

use super::{aaa_opening_fire_dice, support_roll_segments};
use crate::domain::active_battle::ActiveBattle;
use crate::domain::api::openapi_gen::{UnitAbility, UnitAbilityTag};
use crate::domain::catalog::Resolve;
use crate::domain::catalog::{Power, PowerId, TechId, UnitId};
use crate::domain::combat::BattleKind;
use crate::domain::phase::{CombatStep, TurnPhase};
use crate::domain::rules::Board;
use crate::domain::rules::Rules;
use crate::domain::stack::{ActiveAbilityPred, BattleSide, BoardPlacements, UnitPred, UnitStack, UnitStackSlice};
use crate::domain::state::GameState;
use crate::domain::tech::{effective_stats, owned_techs};
use crate::domain::turn_history::TurnHistory;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CombatRollSegment {
    pub count: u16,
    pub bonus: u16,
    pub threshold: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CombatRollGroup {
    pub stack: UnitStack,
    pub side: BattleSide,
    pub segments: Vec<CombatRollSegment>,
    pub active_abilities: Vec<UnitAbilityTag>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CombatDiceSlot {
    pub side: BattleSide,
    pub power: PowerId,
    pub unit: Option<UnitId>,
    pub threshold: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CombatRollPreview {
    pub groups: Vec<CombatRollGroup>,
    pub bombard: Vec<CombatRollGroup>,
    pub dice_slots: Vec<CombatDiceSlot>,
    pub facility_aa: bool,
}

fn empty_preview() -> CombatRollPreview {
    CombatRollPreview {
        groups: Vec::new(),
        bombard: Vec::new(),
        dice_slots: Vec::new(),
        facility_aa: false,
    }
}

fn active_ability_tags(rules: &Rules, stacks: &[UnitStack], attacker: PowerId, stack: &UnitStack) -> Vec<UnitAbilityTag> {
    rules
        .expect_unit(stack.unit)
        .abilities
        .iter()
        .filter_map(UnitAbility::tag)
        .filter(|&tag| ActiveAbilityPred::new(stacks, attacker, tag).matches(rules, stack))
        .collect()
}

fn segments_for_stack(rules: &Rules, stack: &UnitStack, side: BattleSide, support: &[(u16, u16)], owned: &BTreeSet<TechId>) -> Vec<CombatRollSegment> {
    let unit = stack.unit.resolve(&rules);
    let stats = effective_stats(unit, owned);
    let base = match side {
        BattleSide::Attacker => stats.attack,
        BattleSide::Defender => stats.defense,
    };
    let mut segments = Vec::new();
    let mut rolled = 0u16;
    for &(count, bonus) in support {
        segments.push(CombatRollSegment {
            count,
            bonus,
            threshold: base.saturating_add(bonus),
        });
        rolled = rolled.saturating_add(count);
    }
    let unsupported = stack.count.saturating_sub(rolled);
    if unsupported > 0 {
        segments.push(CombatRollSegment {
            count: unsupported,
            bonus: 0,
            threshold: base,
        });
    }
    segments
}

fn flatten_dice(groups: &[CombatRollGroup], include: impl Fn(&CombatRollGroup) -> bool) -> Vec<CombatDiceSlot> {
    let mut slots = Vec::new();
    for group in groups {
        if !include(group) {
            continue;
        }
        for segment in &group.segments {
            // Match `roll_hits`: threshold 0 draws no dice (transports, etc.), so these must not
            // consume faces from the published batch seed or the UI mis-attributes later rolls.
            if segment.threshold == 0 {
                continue;
            }
            for _ in 0..segment.count {
                slots.push(CombatDiceSlot {
                    side: group.side,
                    power: group.stack.power,
                    unit: Some(group.stack.unit),
                    threshold: segment.threshold,
                });
            }
        }
    }
    slots
}

fn fired_bombard_groups(
    rules: &Rules,
    battle: &ActiveBattle,
    turn_history: &TurnHistory,
    placements: &BoardPlacements,
    board: &Board,
    stacks: &[UnitStack],
    attacker: PowerId,
) -> Vec<CombatRollGroup> {
    if battle.kind != BattleKind::Amphibious || battle.amphibious_target.is_some() {
        return Vec::new();
    }
    let land = battle.territory;
    let mut groups = Vec::new();
    for sea in board.neighbors(land).iter().copied().filter(|&sea| turn_history.combat_unloaded_between(sea, land)) {
        for stack in placements.stacks_in(sea) {
            if stack.bombarded(rules) != Ok(true) {
                continue;
            }
            let Some(attack) = stack.unit.resolve(&rules).bombard_attack() else {
                continue;
            };
            groups.push(CombatRollGroup {
                stack: stack.clone(),
                side: BattleSide::Attacker,
                segments: vec![CombatRollSegment {
                    count: stack.count,
                    bonus: 0,
                    threshold: attack,
                }],
                active_abilities: active_ability_tags(rules, stacks, attacker, stack),
            });
        }
    }
    groups
}

fn dice_slots_for_phase(
    rules: &Rules,
    state: &GameState,
    stacks: &[UnitStack],
    attacker: Power,
    groups: &[CombatRollGroup],
    bombard: &[CombatRollGroup],
) -> Vec<CombatDiceSlot> {
    match state.phase {
        TurnPhase::Combat {
            step: CombatStep::BombardCasualties,
        } => flatten_dice(bombard, |_| true),
        TurnPhase::StrategicBombing {
            step: crate::domain::phase::SbrRaidStep::FacilityAaaCasualties,
        } => {
            let bombers = stacks.filter_units(rules, attacker & UnitAbilityTag::StrategicBomber).count_units();
            let power = state.active_battle.as_ref().map(|battle| battle.defender_actor).unwrap_or(attacker.id);
            let owned = owned_techs(&state.techs, power);
            let threshold = rules
                .iter_units()
                .filter(|unit| unit.has_ability(UnitAbilityTag::AntiAircraft))
                .map(|unit| effective_stats(unit, owned).aaa_fire)
                .max()
                .unwrap_or(0);
            (0..bombers)
                .map(|_| CombatDiceSlot {
                    side: BattleSide::Defender,
                    power,
                    unit: None,
                    threshold,
                })
                .collect()
        }
        TurnPhase::Combat {
            step: CombatStep::AaaCasualties,
        } => aaa_opening_fire_dice(rules, stacks, attacker)
            .into_iter()
            .map(|stack| {
                let unit = stack.unit.resolve(rules);
                CombatDiceSlot {
                    side: BattleSide::Defender,
                    power: stack.power,
                    unit: Some(stack.unit),
                    threshold: effective_stats(unit, owned_techs(&state.techs, stack.power)).aaa_fire,
                }
            })
            .collect(),
        TurnPhase::Combat {
            step: CombatStep::Casualties { firststrike: true, .. },
        } => flatten_dice(groups, |group| group.active_abilities.contains(&UnitAbilityTag::FirstStrike)),
        TurnPhase::Combat {
            step: CombatStep::Casualties { firststrike: false, .. } | CombatStep::AttackerDecision,
        } => flatten_dice(groups, |group| !group.active_abilities.contains(&UnitAbilityTag::FirstStrike)),
        _ => Vec::new(),
    }
}

/// Support-expanded roll groups, selected bombard firers, and dice slots for the current batch.
pub fn combat_roll_preview(state: &GameState) -> CombatRollPreview {
    let Ok(stacks) = state.active_battle_stacks_owned() else {
        return empty_preview();
    };
    let Some(battle) = state.active_battle.as_ref() else {
        return empty_preview();
    };
    let attacker = state.current_power();
    let rules = &state.rules;
    let mut groups = Vec::new();
    for side in [BattleSide::Attacker, BattleSide::Defender] {
        let side_stacks: Vec<&UnitStack> = stacks.filter_units(rules, side.relative_to(attacker.id)).collect();
        let support = support_roll_segments(rules, &side_stacks, &stacks, attacker.id, side, &state.techs);
        for (idx, stack) in side_stacks.iter().enumerate() {
            let owned = owned_techs(&state.techs, stack.power);
            groups.push(CombatRollGroup {
                stack: (*stack).clone(),
                side,
                segments: segments_for_stack(rules, stack, side, &support[idx], owned),
                active_abilities: active_ability_tags(rules, &stacks, attacker.id, stack),
            });
        }
    }
    let bombard = fired_bombard_groups(rules, battle, &state.turn_history, &state.board, &state.rules.board, &stacks, attacker.id);
    let dice_slots = dice_slots_for_phase(rules, state, &stacks, attacker, &groups, &bombard);
    let facility_aa = battle.kind == BattleKind::StrategicBombing && state.structure_at(battle.territory).is_some();
    CombatRollPreview {
        groups,
        bombard,
        dice_slots,
        facility_aa,
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::rules::test::GameConfigBuilder;

    use super::*;
    use crate::domain::active_battle::ActiveBattle;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::test::{
        BLUE, HOME_A, RED, UNIT_AAA, UNIT_ARTILLERY, UNIT_BATTLESHIP, UNIT_BOMBER, UNIT_DESTROYER, UNIT_FIGHTER, UNIT_INFANTRY, UNIT_SUBMARINE, UNIT_TRANSPORT,
        alliances_axis_allies, powers_red_blue,
    };
    use crate::domain::catalog::{PowerId, UnitId};
    use crate::domain::combat::BattleKind;
    use crate::domain::phase::SbrRaidStep;
    use crate::domain::stack::{ActiveAbilityPred, BattleSide, BoardLayer, UnitPred, UnitStack, enemy_has_suppressor};
    use crate::domain::structure::test::industrial_complex;
    use crate::domain::tech::ids;
    use std::collections::{BTreeMap, BTreeSet};

    fn support_config() -> GameConfig {
        GameConfigBuilder::new("readout-support")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_INFANTRY, &UNIT_ARTILLERY])
            .catalog_territories(vec![Territory::land(2, BLUE)])
            .expect_build("readout-support")
    }

    fn sea_asw_config() -> GameConfig {
        GameConfigBuilder::new("readout-asw")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_DESTROYER, &UNIT_SUBMARINE])
            .catalog_territories(vec![Territory::sea()])
            .expect_build("readout-asw")
    }

    #[test]
    fn preview_assigns_artillery_support_segments() {
        let game_config = support_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let land = HOME_A.resolve(&rules).clone();
        let red = *RED.resolve(&rules);
        let blue = *BLUE.resolve(&rules);
        let infantry = UnitId::new(0).resolve(&rules);
        let artillery = UnitId::new(1).resolve(&rules);
        state.board.add_stack(&rules, land, UnitStack::new(red, infantry.clone(), 3)).unwrap();
        state.board.add_stack(&rules, land, UnitStack::new(red, artillery.clone(), 1)).unwrap();
        state.board.add_stack(&rules, land, UnitStack::new(blue, infantry.clone(), 1)).unwrap();
        state.phase = TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false,
            },
        };
        state.active_battle = Some(ActiveBattle::new(land.id, BattleKind::Regular, blue.id, None));

        let preview = combat_roll_preview(&state);
        let inf = preview.groups.iter().find(|group| group.stack.unit.get() == 0 && group.side == BattleSide::Attacker).unwrap();
        assert_eq!(
            inf.segments,
            vec![
                CombatRollSegment {
                    count: 1,
                    bonus: 1,
                    threshold: 2
                },
                CombatRollSegment {
                    count: 2,
                    bonus: 0,
                    threshold: 1
                },
            ]
        );
        let art = preview.groups.iter().find(|group| group.stack.unit.get() == 1).unwrap();
        assert_eq!(
            art.segments,
            vec![CombatRollSegment {
                count: 1,
                bonus: 0,
                threshold: 2
            }]
        );
        assert!(!preview.dice_slots.is_empty());
    }

    #[test]
    fn first_strike_suppressed_by_enemy_asw() {
        let game_config = sea_asw_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let sea = crate::domain::catalog::TerritoryId::new(0).resolve(&rules).clone();
        let red = *RED.resolve(&rules);
        let blue = *BLUE.resolve(&rules);
        let destroyer = UnitId::new(0).resolve(&rules);
        let sub = UnitId::new(1).resolve(&rules);
        state.board.add_stack(&rules, sea, UnitStack::new(red, destroyer.clone(), 1)).unwrap();
        state.board.add_stack(&rules, sea, UnitStack::new(blue, sub.clone(), 1)).unwrap();
        state.phase = TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false,
            },
        };
        state.active_battle = Some(ActiveBattle::new(sea.id, BattleKind::Regular, blue.id, None));

        let stacks = state.active_battle_stacks_owned().unwrap();
        let sub_stack = stacks.iter().find(|stack| stack.unit.get() == 1).unwrap();
        assert!(!ActiveAbilityPred::new(&stacks, red.id, UnitAbilityTag::FirstStrike).matches(&rules, sub_stack));
        assert!(enemy_has_suppressor(&stacks, red.id, BattleSide::Defender)(
            &rules,
            UnitAbilityTag::AntiSubmarine
        ));

        let preview = combat_roll_preview(&state);
        let sub_group = preview.groups.iter().find(|group| group.stack.unit.get() == 1).unwrap();
        assert!(!sub_group.active_abilities.contains(&UnitAbilityTag::FirstStrike));
    }

    #[test]
    fn empty_preview_without_active_battle() {
        let game_config = support_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let preview = combat_roll_preview(&state);
        assert!(preview.groups.is_empty());
        assert!(preview.dice_slots.is_empty());
    }

    #[test]
    fn radar_raises_aaa_dice_slot_threshold_for_firer() {
        let game_config = GameConfigBuilder::new("readout-radar-aaa")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_FIGHTER, &UNIT_AAA])
            .catalog_territories(vec![Territory::land(3, RED), Territory::land(2, BLUE)])
            .expect_build("readout-radar-aaa");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let land = HOME_A.resolve(&rules).clone();
        let red = *RED.resolve(&rules);
        let blue = *BLUE.resolve(&rules);
        let fighter = UnitId::new(0).resolve(&rules);
        let aaa = UnitId::new(1).resolve(&rules);
        state.board.add_stack(&rules, land, UnitStack::new(red, fighter.clone(), 1)).unwrap();
        state.board.add_stack(&rules, land, UnitStack::new(blue, aaa.clone(), 1)).unwrap();
        state.phase = TurnPhase::Combat {
            step: CombatStep::AaaCasualties,
        };
        state.active_battle = Some(ActiveBattle::new(land.id, BattleKind::Regular, blue.id, None));
        state.techs = BTreeMap::from([(blue.id, BTreeSet::from([ids::RADAR]))]);

        let preview = combat_roll_preview(&state);
        assert!(
            preview.dice_slots.iter().any(|slot| slot.unit == Some(aaa.id) && slot.threshold == 2),
            "Radar on the AAA firer should preview threshold 2: {:?}",
            preview.dice_slots
        );

        state.techs.clear();
        let preview = combat_roll_preview(&state);
        assert!(
            preview.dice_slots.iter().any(|slot| slot.unit == Some(aaa.id) && slot.threshold == 1),
            "without Radar AAA preview stays at threshold 1: {:?}",
            preview.dice_slots
        );
    }

    #[test]
    fn radar_raises_facility_aaa_dice_slot_threshold_for_defender() {
        use crate::domain::catalog::test::UNIT_AAA;

        let game_config = GameConfigBuilder::new("readout-radar-facility")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_BOMBER, &UNIT_AAA])
            .catalog_territories(vec![Territory::land(3, RED), Territory::land(2, BLUE)])
            .catalog_structures(vec![industrial_complex()])
            .structure_placements([(1u16, 0u16)])
            .expect_build("readout-radar-facility");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let land = crate::domain::catalog::TerritoryId::new(1).resolve(&rules).clone();
        let red = *RED.resolve(&rules);
        let blue = *BLUE.resolve(&rules);
        let bomber = UnitId::new(0).resolve(&rules);
        state.board.add_stack_to_layer(&rules, BoardLayer::StructureAirspace, land.clone(), UnitStack::new(red, bomber.clone(), 1)).unwrap();
        state.phase = TurnPhase::StrategicBombing {
            step: SbrRaidStep::FacilityAaaCasualties,
        };
        state.active_battle = Some(ActiveBattle::new(land.id, BattleKind::StrategicBombing, blue.id, None));
        state.techs = BTreeMap::from([(blue.id, BTreeSet::from([ids::RADAR]))]);

        let preview = combat_roll_preview(&state);
        assert_eq!(
            preview.dice_slots,
            vec![CombatDiceSlot {
                side: BattleSide::Defender,
                power: blue.id,
                unit: None,
                threshold: 2,
            }],
            "Radar on the facility defender should preview threshold 2"
        );
    }

    #[test]
    fn zero_attack_transport_does_not_consume_a_dice_slot() {
        let game_config = GameConfigBuilder::new("readout-transport")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_TRANSPORT, &UNIT_BATTLESHIP, &UNIT_DESTROYER])
            .catalog_territories(vec![Territory::sea()])
            .expect_build("readout-transport");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let sea = crate::domain::catalog::TerritoryId::new(0).resolve(&rules).clone();
        let red = *RED.resolve(&rules);
        let blue = *BLUE.resolve(&rules);
        let transport = UnitId::new(0).resolve(&rules);
        let battleship = UnitId::new(1).resolve(&rules);
        let destroyer = UnitId::new(2).resolve(&rules);
        state.board.add_stack(&rules, sea, UnitStack::new(red, transport.clone(), 1)).unwrap();
        state.board.add_stack(&rules, sea, UnitStack::new(red, battleship.clone(), 1)).unwrap();
        state.board.add_stack(&rules, sea, UnitStack::new(blue, destroyer.clone(), 1)).unwrap();
        state.phase = TurnPhase::Combat {
            step: CombatStep::AttackerDecision,
        };
        state.active_battle = Some(ActiveBattle::new(sea.id, BattleKind::Regular, blue.id, None));

        let preview = combat_roll_preview(&state);
        assert!(
            preview.groups.iter().any(|group| group.stack.unit.get() == 0 && group.segments.iter().any(|seg| seg.threshold == 0)),
            "transport still appears in roll groups at attack 0"
        );
        assert_eq!(
            preview.dice_slots,
            vec![
                CombatDiceSlot {
                    side: BattleSide::Attacker,
                    power: red.id,
                    unit: Some(battleship.id),
                    threshold: 4,
                },
                CombatDiceSlot {
                    side: BattleSide::Defender,
                    power: blue.id,
                    unit: Some(destroyer.id),
                    threshold: 2,
                },
            ],
            "only units that actually draw dice get slots, in roll order"
        );
    }
}
