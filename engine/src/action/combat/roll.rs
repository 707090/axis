use crate::action::movement::BombardSelection;
use crate::domain::active_battle::ActiveBattle;
use crate::domain::api::openapi_gen::{DiceMode, UnitAbilityTag};
use crate::domain::catalog::Resolve;
use crate::domain::catalog::{Catalogs, Power, PowerId};
use crate::domain::combat::{BattleSide, roll_aaa as combat_roll_aaa, roll_bombard as domain_roll_bombard, roll_side};
#[cfg(feature = "trace")]
use crate::domain::combat::{CombatHits, aaa_opening_fire_dice, support_roll_segments};
use crate::domain::stack::{UnitStack, UnitStackSlice};
use crate::random::{GameRng, roll_hits};
#[cfg(feature = "trace")]
use crate::random::{RollSeed, dice_from_seed};

/// Roll AAA opening fire if eligible. Returns `true` when the attacker must select casualties.
pub fn roll_aaa(catalogs: &Catalogs, battle: &mut ActiveBattle, battle_stacks: &[UnitStack], attacker: Power, rng: &mut dyn GameRng, mode: &DiceMode) -> bool {
    let seed = rng.begin_batch();
    let hits = combat_roll_aaa(catalogs, battle_stacks, rng, attacker, mode);
    let has_hits = !hits.is_empty();
    battle.roll_seed = Some(seed);
    battle.defender_hits = hits;
    #[cfg(feature = "trace")]
    {
        let slots = aaa_trace_slots(catalogs, battle_stacks, attacker);
        emit_batch_trace("aaa", seed, mode, slots, &CombatHits::default(), &battle.defender_hits);
    }
    has_hits
}

/// Roll shore-bombardment opening fire for the attacker's `SelectBombardment` assignment.
/// Returns `true` when the defender must select casualties.
pub fn roll_bombard(catalogs: &Catalogs, battle: &mut ActiveBattle, selections: &[BombardSelection], rng: &mut dyn GameRng, mode: &DiceMode) -> bool {
    let ships: Vec<(UnitStack, u16)> = selections
        .iter()
        .filter_map(|selection| selection.stack.unit.resolve(&catalogs).bombard_attack().map(|attack| (selection.stack.clone(), attack)))
        .collect();
    if ships.is_empty() {
        return false;
    }
    let seed = rng.begin_batch();
    let hits = domain_roll_bombard(&ships, rng, mode);
    let has_hits = !hits.is_empty();
    battle.roll_seed = Some(seed);
    battle.attacker_hits = hits;
    #[cfg(feature = "trace")]
    {
        let slots = bombard_trace_slots(&ships);
        emit_batch_trace("bombard", seed, mode, slots, &battle.attacker_hits, &CombatHits::default());
    }
    has_hits
}

/// Roll attacker and defender hits for the given stacks, storing results on the active battle.
///
/// Caller must pass only the stacks that should fire this roll.
///
/// Both sides fire inside one batch: the defender's return fire is simultaneous, so it must not be
/// separately predictable from the attacker's.
///
/// `purpose` labels the batch for play-trace (`first_strike`, `general`, …).
pub fn roll_and_store_hits(
    catalogs: &Catalogs,
    battle: &mut ActiveBattle,
    battle_stacks: &[UnitStack],
    current_power: PowerId,
    rng: &mut dyn GameRng,
    mode: &DiceMode,
    #[cfg_attr(not(feature = "trace"), allow(unused_variables))] purpose: &'static str,
) {
    let seed = rng.begin_batch();
    let attacker_hits = roll_side(catalogs, battle_stacks, rng, current_power, BattleSide::Attacker, mode);
    let defender_hits = roll_side(catalogs, battle_stacks, rng, current_power, BattleSide::Defender, mode);
    battle.roll_seed = Some(seed);
    battle.attacker_hits = attacker_hits;
    battle.defender_hits = defender_hits;
    #[cfg(feature = "trace")]
    {
        let mut slots = side_trace_slots(catalogs, battle_stacks, current_power, BattleSide::Attacker);
        slots.extend(side_trace_slots(catalogs, battle_stacks, current_power, BattleSide::Defender));
        emit_batch_trace(purpose, seed, mode, slots, &battle.attacker_hits, &battle.defender_hits);
    }
}

fn raiding_bomber_count(catalogs: &Catalogs, stacks: &[UnitStack], attacker: PowerId) -> u16 {
    stacks.filter_units(catalogs, attacker & UnitAbilityTag::StrategicBomber).count_units()
}

/// Industrial-complex AA during a strategic bombing raid: one die per raiding strategic bomber.
/// Ground-stack AAA does not participate.
pub(crate) fn roll_facility_aaa(catalogs: &Catalogs, stacks: &[UnitStack], rng: &mut dyn GameRng, attacker: PowerId, mode: &DiceMode) -> u16 {
    let bombers = raiding_bomber_count(catalogs, stacks, attacker);
    roll_hits(rng, bombers, 1, mode)
}

/// One d6 of industrial damage per surviving raiding strategic bomber.
pub(crate) fn roll_bombing_damage(catalogs: &Catalogs, stacks: &[UnitStack], rng: &mut dyn GameRng, attacker: PowerId) -> u16 {
    let mut hits = 0u16;
    for stack in stacks.filter_units(catalogs, attacker & UnitAbilityTag::StrategicBomber) {
        for _ in 0..stack.count {
            hits = hits.saturating_add(rng.roll_d6() as u16);
        }
    }
    hits
}

#[cfg(feature = "trace")]
fn emit_batch_trace(purpose: &str, seed: RollSeed, mode: &DiceMode, slots: Vec<crate::trace::TraceDiceSlot>, attacker: &CombatHits, defender: &CombatHits) {
    let faces = match mode {
        DiceMode::Normal => dice_from_seed(seed, u16::try_from(slots.len()).unwrap_or(u16::MAX)),
        DiceMode::LowLuck => Vec::new(),
    };
    crate::trace::emit_roll_batch(purpose, seed.to_hex(), faces, slots);
    crate::trace::emit_hits_stored(purpose, attacker, defender);
}

#[cfg(feature = "trace")]
fn aaa_trace_slots(catalogs: &Catalogs, battle_stacks: &[UnitStack], attacker: Power) -> Vec<crate::trace::TraceDiceSlot> {
    aaa_opening_fire_dice(catalogs, battle_stacks, attacker)
        .into_iter()
        .map(|stack| crate::trace::TraceDiceSlot {
            side: "defender".into(),
            power: stack.power.get(),
            unit: stack.unit.get(),
            threshold: 1,
        })
        .collect()
}

#[cfg(feature = "trace")]
fn bombard_trace_slots(ships: &[(UnitStack, u16)]) -> Vec<crate::trace::TraceDiceSlot> {
    let mut slots = Vec::new();
    for (stack, threshold) in ships {
        if *threshold == 0 {
            continue;
        }
        for _ in 0..stack.count {
            slots.push(crate::trace::TraceDiceSlot {
                side: "attacker".into(),
                power: stack.power.get(),
                unit: stack.unit.get(),
                threshold: *threshold,
            });
        }
    }
    slots
}

#[cfg(feature = "trace")]
fn side_trace_slots(catalogs: &Catalogs, battle_stacks: &[UnitStack], attacker: PowerId, side: BattleSide) -> Vec<crate::trace::TraceDiceSlot> {
    let side_stacks: Vec<&UnitStack> = battle_stacks.filter_units(catalogs, side.relative_to(attacker)).collect();
    let segments = support_roll_segments(catalogs, &side_stacks, battle_stacks, attacker, side);
    let mut slots = Vec::new();
    for (stack_idx, stack) in side_stacks.iter().enumerate() {
        let unit = stack.unit.resolve(&catalogs);
        let base = match side {
            BattleSide::Attacker => unit.stats.attack,
            BattleSide::Defender => unit.stats.defense,
        };
        let mut rolled = 0u16;
        for &(count, bonus) in &segments[stack_idx] {
            let threshold = base.saturating_add(bonus);
            if threshold > 0 {
                for _ in 0..count {
                    slots.push(crate::trace::TraceDiceSlot {
                        side: crate::trace::battle_side_name(side).into(),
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
                slots.push(crate::trace::TraceDiceSlot {
                    side: crate::trace::battle_side_name(side).into(),
                    power: stack.power.get(),
                    unit: stack.unit.get(),
                    threshold: base,
                });
            }
        }
    }
    slots
}

/// Trace helper for SBR / air-duel batches: emits [`PlayEvent::RollBatch`] only (caller emits hits).
#[cfg(feature = "trace")]
pub(crate) fn emit_simple_roll_trace(purpose: &str, seed: RollSeed, mode: &DiceMode, dice: u16, threshold: u16, power: u16, unit: Option<u16>) {
    let slots = if threshold == 0 {
        Vec::new()
    } else {
        (0..dice)
            .map(|_| crate::trace::TraceDiceSlot {
                side: "neutral".into(),
                power,
                unit: unit.unwrap_or(u16::MAX),
                threshold,
            })
            .collect()
    };
    let faces = match mode {
        DiceMode::Normal => dice_from_seed(seed, u16::try_from(slots.len()).unwrap_or(u16::MAX)),
        DiceMode::LowLuck => Vec::new(),
    };
    crate::trace::emit_roll_batch(purpose, seed.to_hex(), faces, slots);
}

#[cfg(test)]
mod tests {
    use crate::domain::ruleset::test::GameConfigBuilder;

    use super::*;
    use crate::domain::api::convert::test::wire_stack_new;
    use crate::domain::api::openapi_gen::DiceMode;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::UnitId;
    use crate::domain::catalog::test::{HIT, MISS, UNIT_BOMBER, alliances_axis_allies, powers_red_blue};
    use crate::domain::stack::UnitStack;
    use crate::domain::structure::test::industrial_complex;
    use crate::random::test::TestGameRng;

    const RED: u16 = 0;
    const BLUE: u16 = 1;
    const BOMBER: u16 = 0;
    const HOME_A: u16 = 0;
    const HOME_B: u16 = 1;

    fn bomber_stack(game_config: &GameConfig, count: u16) -> UnitStack {
        let catalogs = game_config.try_catalogs().expect("validated");
        UnitStack::new(
            *crate::domain::catalog::PowerId::new(RED).resolve(&catalogs),
            UnitId::new(BOMBER).resolve(&catalogs).clone(),
            count,
        )
    }

    fn sbr_config() -> GameConfig {
        GameConfigBuilder::new("sbr-rolls")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_BOMBER])
            .catalog_territories(vec![Territory::land(3, RED), Territory::land(2, BLUE)])
            .catalog_structures(vec![industrial_complex()])
            .edges([(HOME_A, HOME_B)])
            .stacks([(HOME_A, wire_stack_new(RED, BOMBER, 1))])
            .structure_placements([(HOME_B, 0u16)])
            .expect_build("sbr-rolls ruleset")
    }

    #[test]
    fn facility_aaa_rolls_one_die_per_bomber() {
        let game_config = sbr_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let stacks = vec![bomber_stack(&game_config, 5)];
        let attacker = crate::domain::catalog::PowerId::new(RED);
        let mut rng = TestGameRng::new();
        rng.begin_batch();

        rng.constant(HIT);
        assert_eq!(roll_facility_aaa(&catalogs, &stacks, &mut rng, attacker, &DiceMode::Normal), 5);
        rng.constant(MISS);
        assert_eq!(roll_facility_aaa(&catalogs, &stacks, &mut rng, attacker, &DiceMode::Normal), 0);
    }

    #[test]
    fn bombing_damage_sums_one_die_per_bomber() {
        let game_config = sbr_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let stacks = vec![bomber_stack(&game_config, 3)];
        let attacker = crate::domain::catalog::PowerId::new(RED);
        let mut rng = TestGameRng::new();
        rng.begin_batch();

        rng.constant(MISS);
        assert_eq!(roll_bombing_damage(&catalogs, &stacks, &mut rng, attacker), 18);
        rng.constant(HIT);
        assert_eq!(roll_bombing_damage(&catalogs, &stacks, &mut rng, attacker), 3);
    }

    /// Transport (attack 0) must not appear in `roll_batch.slots`; faces length matches slots.
    #[cfg(feature = "trace")]
    #[test]
    fn roll_batch_omits_zero_attack_transport_slots() {
        use crate::domain::active_battle::ActiveBattle;
        use crate::domain::catalog::PowerId;
        use crate::domain::catalog::test::{UNIT_BATTLESHIP, UNIT_DESTROYER, UNIT_TRANSPORT};
        use crate::domain::combat::BattleKind;
        use crate::trace::{self, PlayEvent};
        use std::sync::{Arc, Mutex};

        let game_config = GameConfigBuilder::new("trace-transport-slots")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_TRANSPORT, &UNIT_BATTLESHIP, &UNIT_DESTROYER])
            .catalog_territories(vec![Territory::sea()])
            .expect_build("trace-transport-slots");
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let transport = UnitId::new(0).resolve(&catalogs);
        let battleship = UnitId::new(1).resolve(&catalogs);
        let destroyer = UnitId::new(2).resolve(&catalogs);
        let stacks = vec![
            UnitStack::new(red, transport.clone(), 1),
            UnitStack::new(red, battleship.clone(), 1),
            UnitStack::new(blue, destroyer.clone(), 1),
        ];
        let mut battle = ActiveBattle::new(crate::domain::catalog::TerritoryId::new(0), BattleKind::Regular, blue.id, None);
        let captured = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&captured);
        let _guard = trace::install_guarded(move |event| log.lock().unwrap().push(event));
        let mut rng = TestGameRng::new();

        roll_and_store_hits(&catalogs, &mut battle, &stacks, red.id, &mut rng, &DiceMode::Normal, "general");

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
