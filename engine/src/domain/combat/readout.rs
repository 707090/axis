//! Battle readout data for the play UI: support roll segments, active abilities, and current-batch dice slots.

use super::{aaa_opening_fire_dice, support_roll_segments};
use crate::domain::active_battle::ActiveBattle;
use crate::domain::api::openapi_gen::{UnitAbility, UnitAbilityTag};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{PowerDef, PowerId, UnitId};
use crate::domain::combat::BattleKind;
use crate::domain::phase::{CombatStep, TurnPhase};
use crate::domain::stack::{ActiveAbilityPred, BattleSide, BoardPlacements, UnitPred, UnitStack, UnitStackSlice};
use crate::domain::state::GameState;
use crate::domain::turn_history::TurnHistory;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CombatRollSegment {
    pub count: u16,
    pub bonus: u16,
    pub threshold: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CombatRollGroup<'a> {
    pub stack: UnitStack<'a>,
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
pub struct CombatRollPreview<'a> {
    pub groups: Vec<CombatRollGroup<'a>>,
    pub bombard: Vec<CombatRollGroup<'a>>,
    pub dice_slots: Vec<CombatDiceSlot>,
    pub facility_aa: bool,
}

fn empty_preview<'a>() -> CombatRollPreview<'a> {
    CombatRollPreview {
        groups: Vec::new(),
        bombard: Vec::new(),
        dice_slots: Vec::new(),
        facility_aa: false,
    }
}

fn active_ability_tags(stacks: &[UnitStack<'_>], attacker: PowerDef<'_>, stack: &UnitStack<'_>) -> Vec<UnitAbilityTag> {
    stack.unit.abilities.iter().filter_map(UnitAbility::tag).filter(|&tag| ActiveAbilityPred::new(stacks, attacker, tag).matches(stack)).collect()
}

fn segments_for_stack(stack: &UnitStack<'_>, side: BattleSide, support: &[(u16, u16)]) -> Vec<CombatRollSegment> {
    let base = match side {
        BattleSide::Attacker => stack.unit.stats.attack,
        BattleSide::Defender => stack.unit.stats.defense,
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

fn flatten_dice(groups: &[CombatRollGroup<'_>], include: impl Fn(&CombatRollGroup<'_>) -> bool) -> Vec<CombatDiceSlot> {
    let mut slots = Vec::new();
    for group in groups {
        if !include(group) {
            continue;
        }
        for segment in &group.segments {
            for _ in 0..segment.count {
                slots.push(CombatDiceSlot {
                    side: group.side,
                    power: group.stack.power.id,
                    unit: Some(group.stack.unit.id),
                    threshold: segment.threshold,
                });
            }
        }
    }
    slots
}

fn fired_bombard_groups<'a>(
    battle: &ActiveBattle<'a>,
    turn_history: &TurnHistory<'a>,
    placements: &BoardPlacements<'a>,
    board: &BoardTopology<'a>,
    stacks: &[UnitStack<'a>],
    attacker: PowerDef<'a>,
) -> Vec<CombatRollGroup<'a>> {
    if battle.kind != BattleKind::Amphibious || battle.amphibious_target.is_some() {
        return Vec::new();
    }
    let land = battle.territory;
    let mut groups = Vec::new();
    for sea in board.neighbors(land.id).iter().copied().map(|sea| sea.id).filter(|&sea| turn_history.combat_unloaded_between(sea, land.id)) {
        for stack in placements.stacks_in(sea) {
            if stack.abilities.bombarded != Some(true) {
                continue;
            }
            let Some(attack) = stack.unit.bombard_attack() else {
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
                active_abilities: active_ability_tags(stacks, attacker, stack),
            });
        }
    }
    groups
}

fn dice_slots_for_phase(
    state: &GameState<'_>,
    stacks: &[UnitStack<'_>],
    attacker: PowerDef<'_>,
    groups: &[CombatRollGroup<'_>],
    bombard: &[CombatRollGroup<'_>],
) -> Vec<CombatDiceSlot> {
    match state.phase {
        TurnPhase::Combat {
            step: CombatStep::BombardCasualties,
        } => flatten_dice(bombard, |_| true),
        TurnPhase::StrategicBombing {
            step: crate::domain::phase::SbrRaidStep::FacilityAaaCasualties,
        } => {
            let bombers = stacks.filter_units(attacker & UnitAbilityTag::StrategicBomber).count_units();
            let power = state.active_battle.as_ref().map(|battle| battle.defender_actor.id).unwrap_or(attacker.id);
            (0..bombers)
                .map(|_| CombatDiceSlot {
                    side: BattleSide::Defender,
                    power,
                    unit: None,
                    threshold: 1,
                })
                .collect()
        }
        TurnPhase::Combat {
            step: CombatStep::AaaCasualties,
        } => aaa_opening_fire_dice(stacks, attacker)
            .into_iter()
            .map(|stack| CombatDiceSlot {
                side: BattleSide::Defender,
                power: stack.power.id,
                unit: Some(stack.unit.id),
                threshold: 1,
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
pub fn combat_roll_preview<'a>(state: &'a GameState<'a>, board: &BoardTopology<'a>) -> CombatRollPreview<'a> {
    let Ok(stacks) = state.active_battle_stacks_owned() else {
        return empty_preview();
    };
    let Some(battle) = state.active_battle.as_ref() else {
        return empty_preview();
    };
    let attacker = state.current_power();
    let mut groups = Vec::new();
    for side in [BattleSide::Attacker, BattleSide::Defender] {
        let side_stacks: Vec<&UnitStack<'a>> = stacks.filter_units(side.relative_to(attacker)).collect();
        let support = support_roll_segments(&side_stacks, &stacks, attacker, side);
        for (idx, stack) in side_stacks.iter().enumerate() {
            groups.push(CombatRollGroup {
                stack: (*stack).clone(),
                side,
                segments: segments_for_stack(stack, side, &support[idx]),
                active_abilities: active_ability_tags(&stacks, attacker, stack),
            });
        }
    }
    let bombard = fired_bombard_groups(battle, &state.turn_history, &state.board, board, &stacks, attacker);
    let dice_slots = dice_slots_for_phase(state, &stacks, attacker, &groups, &bombard);
    let facility_aa = battle.kind == BattleKind::StrategicBombing && state.structure_at(battle.territory.id).is_some();
    CombatRollPreview {
        groups,
        bombard,
        dice_slots,
        facility_aa,
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::ruleset::test::GameConfigBuilder;

    use super::*;
    use crate::domain::active_battle::ActiveBattle;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::test::{
        BLUE, HOME_A, RED, UNIT_ARTILLERY, UNIT_DESTROYER, UNIT_INFANTRY, UNIT_SUBMARINE, alliances_axis_allies, powers_red_blue,
    };
    use crate::domain::catalog::{CatalogResolved, PowerId, TerritoryDef, UnitDef, UnitId};
    use crate::domain::combat::BattleKind;
    use crate::domain::stack::{ActiveAbilityPred, BattleSide, UnitPred, UnitStack, enemy_has_suppressor};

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
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        let land = TerritoryDef::expect_from_wire(&catalogs, &(crate::domain::catalog::TerritoryId::new(HOME_A)));
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let infantry = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let artillery = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(1)));
        state.board.add_stack(land, UnitStack::new(red, infantry, 3)).unwrap();
        state.board.add_stack(land, UnitStack::new(red, artillery, 1)).unwrap();
        state.board.add_stack(land, UnitStack::new(blue, infantry, 1)).unwrap();
        state.phase = TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false,
            },
        };
        state.active_battle = Some(ActiveBattle::new(land, BattleKind::Regular, blue, None));

        let preview = combat_roll_preview(&state, &ruleset.board);
        let inf = preview.groups.iter().find(|group| group.stack.unit.id.get() == 0 && group.side == BattleSide::Attacker).unwrap();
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
        let art = preview.groups.iter().find(|group| group.stack.unit.id.get() == 1).unwrap();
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
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        let sea = TerritoryDef::expect_from_wire(&catalogs, &(crate::domain::catalog::TerritoryId::new(0)));
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(1)));
        state.board.add_stack(sea, UnitStack::new(red, destroyer, 1)).unwrap();
        state.board.add_stack(sea, UnitStack::new(blue, sub, 1)).unwrap();
        state.phase = TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false,
            },
        };
        state.active_battle = Some(ActiveBattle::new(sea, BattleKind::Regular, blue, None));

        let stacks = state.active_battle_stacks_owned().unwrap();
        let sub_stack = stacks.iter().find(|stack| stack.unit.id.get() == 1).unwrap();
        assert!(!ActiveAbilityPred::new(&stacks, red, UnitAbilityTag::FirstStrike).matches(sub_stack));
        assert!(enemy_has_suppressor(&stacks, red, BattleSide::Defender)(UnitAbilityTag::AntiSubmarine));

        let preview = combat_roll_preview(&state, &ruleset.board);
        let sub_group = preview.groups.iter().find(|group| group.stack.unit.id.get() == 1).unwrap();
        assert!(!sub_group.active_abilities.contains(&UnitAbilityTag::FirstStrike));
    }

    #[test]
    fn empty_preview_without_active_battle() {
        let game_config = support_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let preview = combat_roll_preview(&state, &ruleset.board);
        assert!(preview.groups.is_empty());
        assert!(preview.dice_slots.is_empty());
    }
}
