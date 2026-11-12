//! Play-trace helpers for combat roll batches (`RollBatch` / `HitsStored`).

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::api::openapi_gen::DiceMode;
use crate::domain::catalog::{Power, PowerId, Resolve, TechId};
use crate::domain::combat::{BattleSide, CombatHits, aaa_opening_fire_dice, support_roll_segments};
use crate::domain::rules::Rules;
use crate::domain::stack::{UnitStack, UnitStackSlice};
use crate::domain::tech::{effective_stats, owned_techs};
use crate::random::{RollSeed, dice_from_seed};
use crate::trace::{self, TraceDiceSlot};

pub(crate) fn emit_batch(purpose: &str, seed: RollSeed, mode: &DiceMode, slots: Vec<TraceDiceSlot>, attacker: &CombatHits, defender: &CombatHits) {
    emit_slots(purpose, seed, mode, slots);
    trace::emit_hits_stored(purpose, attacker, defender);
}

/// Emit [`crate::trace::PlayEvent::RollBatch`] only (caller emits hits).
pub(crate) fn emit_slots(purpose: &str, seed: RollSeed, mode: &DiceMode, slots: Vec<TraceDiceSlot>) {
    let faces = match mode {
        DiceMode::Normal => dice_from_seed(seed, u16::try_from(slots.len()).unwrap_or(u16::MAX)),
        DiceMode::LowLuck => Vec::new(),
    };
    trace::emit_roll_batch(purpose, seed.to_hex(), faces, slots);
}

/// Trace helper for homogeneous SBR / air-duel batches: emits [`crate::trace::PlayEvent::RollBatch`] only.
pub(crate) fn emit_simple(purpose: &str, seed: RollSeed, mode: &DiceMode, dice: u16, threshold: u16, power: u16, unit: Option<u16>) {
    let slots = if threshold == 0 {
        Vec::new()
    } else {
        (0..dice)
            .map(|_| TraceDiceSlot {
                side: "neutral".into(),
                power,
                unit: unit.unwrap_or(u16::MAX),
                threshold,
            })
            .collect()
    };
    emit_slots(purpose, seed, mode, slots);
}

pub(crate) fn aaa_slots(rules: &Rules, battle_stacks: &[UnitStack], attacker: Power, techs: &BTreeMap<PowerId, BTreeSet<TechId>>) -> Vec<TraceDiceSlot> {
    aaa_opening_fire_dice(rules, battle_stacks, attacker)
        .into_iter()
        .map(|stack| {
            let unit = stack.unit.resolve(rules);
            let threshold = effective_stats(unit, owned_techs(techs, stack.power)).aaa_fire;
            TraceDiceSlot {
                side: "defender".into(),
                power: stack.power.get(),
                unit: stack.unit.get(),
                threshold,
            }
        })
        .filter(|slot| slot.threshold > 0)
        .collect()
}

pub(crate) fn bombard_slots(ships: &[(UnitStack, u16)]) -> Vec<TraceDiceSlot> {
    let mut slots = Vec::new();
    for (stack, threshold) in ships {
        if *threshold == 0 {
            continue;
        }
        for _ in 0..stack.count {
            slots.push(TraceDiceSlot {
                side: "attacker".into(),
                power: stack.power.get(),
                unit: stack.unit.get(),
                threshold: *threshold,
            });
        }
    }
    slots
}

pub(crate) fn side_slots(
    rules: &Rules,
    battle_stacks: &[UnitStack],
    attacker: PowerId,
    side: BattleSide,
    techs: &BTreeMap<PowerId, BTreeSet<TechId>>,
) -> Vec<TraceDiceSlot> {
    let side_stacks: Vec<&UnitStack> = battle_stacks.filter_units(rules, side.relative_to(attacker)).collect();
    let segments = support_roll_segments(rules, &side_stacks, battle_stacks, attacker, side, techs);
    let mut slots = Vec::new();
    for (stack_idx, stack) in side_stacks.iter().enumerate() {
        let unit = stack.unit.resolve(&rules);
        let owned = owned_techs(techs, stack.power);
        let stats = effective_stats(unit, owned);
        let base = match side {
            BattleSide::Attacker => stats.attack,
            BattleSide::Defender => stats.defense,
        };
        let mut rolled = 0u16;
        for &(count, bonus) in &segments[stack_idx] {
            let threshold = base.saturating_add(bonus);
            if threshold > 0 {
                for _ in 0..count {
                    slots.push(TraceDiceSlot {
                        side: trace::battle_side_name(side).into(),
                        power: stack.power.get(),
                        unit: stack.unit.get(),
                        threshold,
                    });
                }
            }
            rolled = rolled.saturating_add(count);
        }
        let unsupported = stack.count.saturating_sub(rolled);
        if unsupported > 0 && base > 0 {
            for _ in 0..unsupported {
                slots.push(TraceDiceSlot {
                    side: trace::battle_side_name(side).into(),
                    power: stack.power.get(),
                    unit: stack.unit.get(),
                    threshold: base,
                });
            }
        }
    }
    slots
}

#[cfg(test)]
mod tests {
    use super::super::roll_and_store_hits;
    use crate::domain::active_battle::ActiveBattle;
    use crate::domain::api::openapi_gen::{DiceMode, Territory};
    use crate::domain::catalog::Resolve;
    use crate::domain::catalog::UnitId;
    use crate::domain::catalog::test::{UNIT_BATTLESHIP, UNIT_DESTROYER, UNIT_TRANSPORT, alliances_axis_allies, powers_red_blue};
    use crate::domain::catalog::{PowerId, TerritoryId};
    use crate::domain::combat::BattleKind;
    use crate::domain::rules::test::GameConfigBuilder;
    use crate::domain::stack::UnitStack;
    use crate::random::test::TestGameRng;
    use crate::trace::{self, PlayEvent};
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    const RED: PowerId = PowerId(0);
    const BLUE: PowerId = PowerId(1);

    /// Transport (attack 0) must not appear in `roll_batch.slots`; faces length matches slots.
    #[test]
    fn roll_batch_omits_zero_attack_transport_slots() {
        let game_config = GameConfigBuilder::new("trace-transport-slots")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_TRANSPORT, &UNIT_BATTLESHIP, &UNIT_DESTROYER])
            .catalog_territories(vec![Territory::sea()])
            .expect_build("trace-transport-slots");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let red = *RED.resolve(&rules);
        let blue = *BLUE.resolve(&rules);
        let transport = UnitId(0).resolve(&rules);
        let battleship = UnitId(1).resolve(&rules);
        let destroyer = UnitId(2).resolve(&rules);
        let stacks = vec![
            UnitStack::new(red, transport.clone(), 1),
            UnitStack::new(red, battleship.clone(), 1),
            UnitStack::new(blue, destroyer.clone(), 1),
        ];
        let mut battle = ActiveBattle::new(TerritoryId(0), BattleKind::Regular, blue.id, None);
        let captured = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&captured);
        let _guard = trace::install_guarded(move |event| log.lock().unwrap().push(event));
        let mut rng = TestGameRng::new();

        roll_and_store_hits(&rules, &mut battle, &stacks, red.id, &mut rng, &DiceMode::Normal, &BTreeMap::new(), "general");

        let events = captured.lock().unwrap().clone();
        let batch = events
            .iter()
            .find_map(|event| match event {
                PlayEvent::RollBatch { purpose, faces, slots, .. } if purpose == "general" => Some((faces.clone(), slots.clone())),
                _ => None,
            })
            .expect("general roll_batch emitted");
        assert!(
            batch.1.iter().all(|slot| slot.unit != transport.id.get()),
            "transport must not consume a dice slot: {:?}",
            batch.1
        );
        assert_eq!(batch.0.len(), batch.1.len(), "faces length must match slots");
        assert_eq!(batch.1.len(), 2, "battleship + destroyer only");
    }
}
