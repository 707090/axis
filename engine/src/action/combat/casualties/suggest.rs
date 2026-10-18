//! Suggested casualty assignment: cheapest eligible units first (IPC cost ascending).
//!
//! LastCasualty units are only suggested after every other absorb slot is taken.
//! A future defense-value profile can replace the cost key without changing the ABI.

use crate::domain::api::openapi_gen::{HitConstraint, UnitAbilityTag, UnitDomain};
use crate::domain::catalog::{PowerId, Resolve, UnitId};
use crate::domain::combat::{BattleKind, BattleSide};
use crate::domain::phase::{CombatStep, SbrRaidStep, TurnPhase};
use crate::domain::rules::Rules;
use crate::domain::stack::{BoardLayer, LayeredUnitStacks, UnitStack, UnitStacks};
use crate::domain::state::GameState;

use super::hits::{expand_hits_by_priority, hit_can_apply, lookup_firer};
use super::query::{eligible_casualties, required_casualty_selection};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SlotKind {
    /// Normal kill, or remove an already-damaged sustain ship.
    Kill,
    /// First hit on an undamaged sustain ship (leaves it damaged).
    Damage,
    /// Second hit on an undamaged sustain ship (destroy intent).
    Destroy,
}

#[derive(Clone, Debug)]
struct Candidate {
    layer: BoardLayer,
    /// Board identity for this absorb slot (`count` is always 1).
    stack: UnitStack,
    ship_index: u16,
    kind: SlotKind,
    cost: u16,
    last_casualty: bool,
}

/// Suggested casualty stacks for the current required assignment (empty when none).
///
/// Picks cheapest IPC-cost absorb slots first, constrained hits before `Any`, and defers
/// [`UnitAbilityTag::LastCasualty`] until no other absorb slots remain.
pub fn suggested_casualties(state: &GameState) -> LayeredUnitStacks {
    let Some(battle) = state.active_battle.as_ref() else {
        return LayeredUnitStacks::new();
    };
    let Some(required) = required_casualty_selection(state.phase, battle) else {
        return LayeredUnitStacks::new();
    };
    let Ok(battle_stacks) = state.active_battle_stacks_owned() else {
        return LayeredUnitStacks::new();
    };
    let attacker = state.current_power;
    let aaa_phase = matches!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::AaaCasualties
        } | TurnPhase::StrategicBombing {
            step: SbrRaidStep::FacilityAaaCasualties
        }
    );

    let layers = if battle.kind == BattleKind::StrategicBombing {
        &[BoardLayer::StructureAirspace][..]
    } else {
        &[BoardLayer::Default, BoardLayer::Beaches][..]
    };

    let mut candidates = Vec::new();
    for &layer in layers {
        let layer_stacks = state.board.stacks_in_layer(layer, battle.territory);
        let eligible = eligible_casualties(&state.rules, layer_stacks, required.side.relative_to(attacker));
        for stack in eligible.iter() {
            if aaa_phase && stack.unit.resolve(&state.rules).domain != UnitDomain::Air {
                continue;
            }
            let can_absorb = required.hits.by_unit.keys().any(|&firer_id| {
                let constraint = lookup_firer(&state.rules, &battle_stacks, firer_id).map(|u| u.hit_constraint).unwrap_or(HitConstraint::Any);
                hit_can_apply(&state.rules, constraint, firer_id, stack.unit, &battle_stacks, attacker, required.side)
            });
            if !can_absorb {
                continue;
            }
            push_candidates(&state.rules, &mut candidates, layer, stack);
        }
    }

    if candidates.is_empty() {
        return LayeredUnitStacks::new();
    }

    let hits = expand_hits_by_priority(&state.rules, &required.hits, &battle_stacks);
    let chosen = assign_cheapest(&state.rules, &battle_stacks, attacker, required.side, &hits, candidates);
    encode_casualties(&state.rules, &chosen)
}

fn one_ship(stack: &UnitStack) -> UnitStack {
    let mut out = stack.clone();
    out.count = 1;
    out
}

fn push_candidates(rules: &Rules, out: &mut Vec<Candidate>, layer: BoardLayer, stack: &UnitStack) {
    let unit = stack.unit.resolve(rules);
    let cost = unit.stats.cost;
    let last_casualty = unit.has_ability(UnitAbilityTag::LastCasualty);
    match stack.sustain_damage(rules) {
        Ok(false) => {
            for ship_index in 0..stack.count {
                out.push(Candidate {
                    layer,
                    stack: one_ship(stack),
                    ship_index,
                    kind: SlotKind::Damage,
                    cost,
                    last_casualty,
                });
                out.push(Candidate {
                    layer,
                    stack: one_ship(stack),
                    ship_index,
                    kind: SlotKind::Destroy,
                    cost,
                    last_casualty,
                });
            }
        }
        _ => {
            for ship_index in 0..stack.count {
                out.push(Candidate {
                    layer,
                    stack: one_ship(stack),
                    ship_index,
                    kind: SlotKind::Kill,
                    cost,
                    last_casualty,
                });
            }
        }
    }
}

fn slot_order(kind: SlotKind) -> u8 {
    match kind {
        SlotKind::Damage => 0,
        SlotKind::Kill => 1,
        SlotKind::Destroy => 2,
    }
}

fn same_ship(left: &Candidate, right: &Candidate) -> bool {
    left.layer == right.layer && left.stack.power == right.stack.power && left.stack.unit == right.stack.unit && left.ship_index == right.ship_index
}

fn assign_cheapest(
    rules: &Rules,
    battle_stacks: &[UnitStack],
    attacker: PowerId,
    target_side: BattleSide,
    hits: &[(UnitId, HitConstraint)],
    mut candidates: Vec<Candidate>,
) -> Vec<Candidate> {
    let mut chosen = Vec::with_capacity(hits.len());
    for &(firer_id, constraint) in hits {
        let any_non_last =
            candidates.iter().any(|c| !c.last_casualty && hit_can_apply(rules, constraint, firer_id, c.stack.unit, battle_stacks, attacker, target_side));
        let best = candidates
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                if c.last_casualty && any_non_last {
                    return false;
                }
                // Destroy only after this ship's damage slot is already taken (1 hit each).
                if c.kind == SlotKind::Destroy {
                    let damage_taken = chosen.iter().any(|taken: &Candidate| taken.kind == SlotKind::Damage && same_ship(taken, c));
                    if !damage_taken {
                        return false;
                    }
                }
                hit_can_apply(rules, constraint, firer_id, c.stack.unit, battle_stacks, attacker, target_side)
            })
            .min_by_key(|(_, c)| (c.cost, slot_order(c.kind), c.stack.unit.get(), c.stack.power.get(), c.ship_index, c.layer as u8))
            .map(|(i, _)| i);
        let Some(i) = best else {
            continue;
        };
        chosen.push(candidates.swap_remove(i));
    }
    chosen
}

fn encode_casualties(rules: &Rules, chosen: &[Candidate]) -> LayeredUnitStacks {
    let mut destroy_keys = std::collections::BTreeSet::new();
    for c in chosen {
        if c.kind == SlotKind::Destroy {
            destroy_keys.insert((c.layer, c.stack.power, c.stack.unit, c.ship_index));
        }
    }

    let mut out = LayeredUnitStacks::new();
    for c in chosen {
        match c.kind {
            SlotKind::Destroy => {
                let mut intent = one_ship(&c.stack);
                let _ = intent.set_sustain_damage(rules, true);
                merge_into(&mut out, c.layer, intent);
            }
            SlotKind::Damage => {
                if destroy_keys.contains(&(c.layer, c.stack.power, c.stack.unit, c.ship_index)) {
                    continue;
                }
                merge_into(&mut out, c.layer, one_ship(&c.stack));
            }
            SlotKind::Kill => merge_into(&mut out, c.layer, one_ship(&c.stack)),
        }
    }
    out
}

fn merge_into(out: &mut LayeredUnitStacks, layer: BoardLayer, stack: UnitStack) {
    out.entry(layer).or_insert_with(UnitStacks::new).merge(stack);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::combat::casualties::validate;
    use crate::domain::active_battle::ActiveBattle;
    use crate::domain::api::openapi_gen::UnitAbilityTag;
    use crate::domain::catalog::test::{BLUE, RED, UNIT_DESTROYER, UNIT_INFANTRY, UNIT_TANK, UNIT_TRANSPORT, alliances_axis_allies, powers_red_blue};
    use crate::domain::catalog::{PowerId, TerritoryId, UnitId};
    use crate::domain::combat::{BattleKind, BattleSide, CombatHits};
    use crate::domain::phase::{CombatStep, TurnPhase};
    use crate::domain::rules::test::GameConfigBuilder;
    use crate::domain::stack::UnitStack;
    use crate::domain::state::GameState;

    fn hits_from(unit: u16, count: u16) -> CombatHits {
        let mut hits = CombatHits::default();
        hits.by_unit.insert(UnitId::new(unit), count);
        hits
    }

    fn land_config() -> crate::domain::api::openapi_gen::GameConfig {
        GameConfigBuilder::new("suggest-land")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_INFANTRY, &UNIT_TANK])
            .land(2, RED)
            .expect_build("suggest land")
    }

    fn sea_config() -> crate::domain::api::openapi_gen::GameConfig {
        GameConfigBuilder::new("suggest-sea")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_DESTROYER, &UNIT_TRANSPORT])
            .catalog_territories(vec![crate::domain::api::openapi_gen::Territory::sea()])
            .expect_build("suggest sea")
    }

    fn defender_state(
        rules: std::sync::Arc<crate::domain::rules::Rules>,
        game_config: &crate::domain::api::openapi_gen::GameConfig,
        stacks: Vec<UnitStack>,
        hits: CombatHits,
        defender: PowerId,
    ) -> GameState {
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let territory = TerritoryId::new(0).resolve(&rules).clone();
        for stack in stacks {
            state.board.add_stack(&rules, territory.clone(), stack).unwrap();
        }
        state.phase = TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false,
            },
        };
        let mut battle = ActiveBattle::new(territory.id, BattleKind::Regular, defender, None);
        battle.attacker_hits = hits;
        state.active_battle = Some(battle);
        state.current_power = PowerId::new(RED);
        state
    }

    #[test]
    fn suggests_cheapest_units_first() {
        let game_config = land_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let red = *PowerId::new(RED).resolve(&rules);
        let blue = *PowerId::new(BLUE).resolve(&rules);
        let infantry = UnitId::new(0).resolve(&rules);
        let tank = UnitId::new(1).resolve(&rules);
        assert!(infantry.stats.cost < tank.stats.cost);

        let stacks = vec![
            UnitStack::new(red, infantry.clone(), 1),
            UnitStack::new(blue, infantry.clone(), 2),
            UnitStack::new(blue, tank.clone(), 2),
        ];
        let state = defender_state(rules.clone(), &game_config, stacks, hits_from(0, 2), blue.id);
        let suggested = suggested_casualties(&state);
        let flat = suggested.flattened();
        assert_eq!(flat.iter().map(|s| s.count).sum::<u16>(), 2);
        assert!(flat.iter().all(|s| s.unit == UnitId::new(0)));
        validate(
            &rules,
            state.board.stacks_in(TerritoryId::new(0)),
            PowerId::new(RED),
            &hits_from(0, 2),
            &suggested,
            BattleSide::Defender,
        )
        .unwrap();
    }

    #[test]
    fn defers_last_casualty_until_warships_gone() {
        let game_config = sea_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let red = *PowerId::new(RED).resolve(&rules);
        let blue = *PowerId::new(BLUE).resolve(&rules);
        let destroyer = UnitId::new(0).resolve(&rules);
        let transport = UnitId::new(1).resolve(&rules);
        assert!(transport.has_ability(UnitAbilityTag::LastCasualty));

        let stacks = vec![
            UnitStack::new(red, destroyer.clone(), 1),
            UnitStack::new(blue, destroyer.clone(), 1),
            UnitStack::new(blue, transport.clone(), 1),
        ];
        let state = defender_state(rules.clone(), &game_config, stacks, hits_from(0, 1), blue.id);
        let suggested = suggested_casualties(&state);
        let flat = suggested.flattened();
        assert_eq!(flat.iter().map(|s| s.count).sum::<u16>(), 1);
        assert_eq!(flat.iter().next().unwrap().unit, UnitId::new(0));
        validate(
            &rules,
            state.board.stacks_in(TerritoryId::new(0)),
            PowerId::new(RED),
            &hits_from(0, 1),
            &suggested,
            BattleSide::Defender,
        )
        .unwrap();
    }

    #[test]
    fn suggests_transport_after_warship_slots_exhausted() {
        let game_config = sea_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let red = *PowerId::new(RED).resolve(&rules);
        let blue = *PowerId::new(BLUE).resolve(&rules);
        let destroyer = UnitId::new(0).resolve(&rules);
        let transport = UnitId::new(1).resolve(&rules);

        let stacks = vec![
            UnitStack::new(red, destroyer.clone(), 1),
            UnitStack::new(blue, destroyer.clone(), 1),
            UnitStack::new(blue, transport.clone(), 1),
        ];
        let state = defender_state(rules.clone(), &game_config, stacks, hits_from(0, 2), blue.id);
        let suggested = suggested_casualties(&state);
        let flat = suggested.flattened();
        assert_eq!(flat.iter().map(|s| s.count).sum::<u16>(), 2);
        assert!(flat.iter().any(|s| s.unit == UnitId::new(1)));
        assert!(flat.iter().any(|s| s.unit == UnitId::new(0)));
        validate(
            &rules,
            state.board.stacks_in(TerritoryId::new(0)),
            PowerId::new(RED),
            &hits_from(0, 2),
            &suggested,
            BattleSide::Defender,
        )
        .unwrap();
    }
}
