use crate::domain::catalog::Resolve;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub mod error;
pub mod readout;

use super::catalog::{Catalogs, Power, PowerId, TechId, UnitId};
use super::stack::{UnitStack, UnitStackSlice, enemy_has_suppressor};
use super::tech::{aaa_threshold, attack_roll_policy, effective_attack, effective_defense, owned_techs};
use crate::domain::api::openapi_gen::{UnitAbilityTag, UnitDomain};

use crate::domain::api::openapi_gen::DiceMode;
use crate::random::{GameRng, roll_hits, roll_hits_with_policy};

pub use super::stack::{BattleSide, BattleSidePred, with_active_first_strike, with_active_submersible};
pub use error::CombatError;
pub use readout::{CombatDiceSlot, CombatRollGroup, CombatRollPreview, CombatRollSegment, combat_roll_preview};

/// Combat resolve priority is variant declaration order (derived [`Ord`]): strategic bombing,
/// then amphibious, then regular.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize, o2o::o2o)]
#[map(crate::domain::api::openapi_gen::BattleKind)]
pub enum BattleKind {
    StrategicBombing,
    Amphibious,
    Regular,
}

impl fmt::Display for BattleKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::StrategicBombing => "strategic bombing raids",
            Self::Amphibious => "amphibious assaults",
            Self::Regular => "regular battles",
        })
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CombatHits {
    /// Hits keyed by firer unit id.
    pub by_unit: BTreeMap<UnitId, u16>,
}

impl CombatHits {
    pub fn total(&self) -> u16 {
        self.by_unit.values().copied().sum()
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    pub fn clear(&mut self) {
        self.by_unit.clear();
    }
}

/// Eligible submerge selection for the current attacker/defender submerge phase (Default layer).
///
/// Empty outside submerge phases or when no active battle / no eligible subs.
pub fn eligible_submerge_stacks<'a>(state: &'a crate::domain::state::GameState) -> crate::domain::stack::LayeredUnitStacks {
    use crate::domain::phase::{CombatStep, TurnPhase};
    use crate::domain::stack::BoardLayer;
    use crate::domain::stack::LayeredUnitStacks;

    let TurnPhase::Combat {
        step: CombatStep::Submerge { battleside },
    } = state.phase
    else {
        return LayeredUnitStacks::new();
    };
    let side = battleside.relative_to(state.current_power);
    let Some(battle_stacks) = state.active_battle_stacks() else {
        return LayeredUnitStacks::new();
    };
    LayeredUnitStacks::from_layer(
        BoardLayer::Default,
        battle_stacks.filter_units(&state.catalogs, side & with_active_submersible(battle_stacks, side.attacker())).collect_stacks(),
    )
}

/// AAA opening fire: each gun rolls up to 3 dice, total dice capped by attacking air.
///
/// Hits are recorded per AAA firer unit id as defender hits (against the attacker).
/// AAA casualty phases restrict assignment to air units; do not rely on firer hit_constraint.
/// Each firer stack uses its own power's owned techs for the Radar threshold.
pub fn roll_aaa<'a>(
    catalogs: &Catalogs,
    stacks: &[UnitStack],
    rng: &mut dyn GameRng,
    attacker: Power,
    mode: &DiceMode,
    techs: &BTreeMap<PowerId, BTreeSet<TechId>>,
) -> CombatHits {
    let mut hits = CombatHits::default();
    for stack in aaa_opening_fire_dice(catalogs, stacks, attacker) {
        let threshold = aaa_threshold(owned_techs(techs, stack.power));
        add_unit_hits(&mut hits, stack.unit, roll_hits(rng, 1, threshold, mode));
    }
    hits
}

/// One slot per AAA opening-fire die: each gun up to 3 dice, total capped by attacking air.
pub(crate) fn aaa_opening_fire_dice<'a>(catalogs: &'a Catalogs, stacks: &'a [UnitStack], attacker: Power) -> Vec<&'a UnitStack> {
    let attacking_aircraft: u16 = stacks.filter_units(catalogs, attacker & UnitDomain::Air).count_units();
    let aaa_stacks: Vec<_> = stacks.filter_units(catalogs, !attacker.alliance & UnitAbilityTag::AntiAircraft).collect();
    let mut dice = Vec::new();
    let mut remaining_dice_cap = attacking_aircraft;
    for stack in aaa_stacks {
        for _ in 0..stack.count {
            if remaining_dice_cap == 0 {
                return dice;
            }
            let n = 3u16.min(remaining_dice_cap);
            for _ in 0..n {
                dice.push(stack);
            }
            remaining_dice_cap -= n;
        }
    }
    dice
}

/// Shore bombardment opening fire: each eligible ship rolls one die at its own `Bombard.attack`.
///
/// Hits are recorded per firer unit id as attacker fire against the defender — unlike AAA (fired
/// by the defender), bombard is fired by the attacker's ships, so callers store the result on
/// [`crate::domain::active_battle::ActiveBattle::attacker_hits`] and casualty selection reuses the
/// ordinary defender-casualty path.
pub fn roll_bombard(ships: &[(UnitStack, u16)], rng: &mut dyn GameRng, mode: &DiceMode) -> CombatHits {
    let mut hits = CombatHits::default();
    for (stack, attack_value) in ships {
        add_unit_hits(&mut hits, stack.unit, roll_hits(rng, stack.count, *attack_value, mode));
    }
    hits
}

fn add_unit_hits(hits: &mut CombatHits, unit: UnitId, count: u16) {
    if count == 0 {
        return;
    }
    *hits.by_unit.entry(unit).or_insert(0) += count;
}

pub fn roll_side<'a>(
    catalogs: &Catalogs,
    stacks: &[UnitStack],
    rng: &mut dyn GameRng,
    attacker: PowerId,
    side: BattleSide,
    mode: &DiceMode,
    techs: &BTreeMap<PowerId, BTreeSet<TechId>>,
) -> CombatHits {
    let mut hits = CombatHits::default();
    let side_stacks: Vec<&UnitStack> = stacks.filter_units(catalogs, side.relative_to(attacker)).collect();
    let roll_segments = support_roll_segments(catalogs, &side_stacks, stacks, attacker, side);

    for (stack_idx, stack) in side_stacks.iter().enumerate() {
        let unit = stack.unit.resolve(&catalogs);
        let owned = owned_techs(techs, stack.power);
        let base = match side {
            BattleSide::Attacker => effective_attack(unit, owned),
            BattleSide::Defender => effective_defense(unit, owned),
        };
        let policy = attack_roll_policy(unit, side, owned);
        let mut rolled = 0u16;
        for &(count, bonus) in &roll_segments[stack_idx] {
            add_unit_hits(
                &mut hits,
                stack.unit,
                roll_hits_with_policy(rng, count, base.saturating_add(bonus), mode, policy),
            );
            rolled = rolled.saturating_add(count);
        }
        let unsupported = stack.count.saturating_sub(rolled);
        add_unit_hits(&mut hits, stack.unit, roll_hits_with_policy(rng, unsupported, base, mode, policy));
    }
    hits
}

/// Per side-stack index: `(count, bonus)` segments assigned by active Support abilities.
///
/// Supporters are processed in unit-id then side-stack order. Each physical unit on a
/// target stack is claimed at most once; later supporters fill remaining unclaimed units.
/// Target order is also by unit id — not bonus-maximizing. See
/// `docs/backlog/backend/support-assignment-priority.md` for multi-Support preference.
pub(crate) fn support_roll_segments<'a>(
    catalogs: &Catalogs,
    side_stacks: &[&UnitStack],
    all_stacks: &[UnitStack],
    attacker: PowerId,
    side: BattleSide,
) -> Vec<Vec<(u16, u16)>> {
    use crate::domain::api::openapi_gen::{UnitAbilityBase, UnitAbilitySupportStat};
    use crate::domain::stack::unit_matches_filter;

    let want_stat = match side {
        BattleSide::Attacker => UnitAbilitySupportStat::Attack,
        BattleSide::Defender => UnitAbilitySupportStat::Defense,
    };
    let enemy_has = enemy_has_suppressor(all_stacks, attacker, side);
    let mut segments: Vec<Vec<(u16, u16)>> = vec![Vec::new(); side_stacks.len()];
    let mut claimed: Vec<u16> = vec![0; side_stacks.len()];

    let mut supporters: Vec<(UnitId, usize, u16, &crate::domain::api::openapi_gen::UnitAbilitySupport)> = Vec::new();
    for (idx, stack) in side_stacks.iter().enumerate() {
        for entry in &stack.unit.resolve(&catalogs).abilities {
            let UnitAbilityBase::UnitAbilitySupport(support) = entry.base() else {
                continue;
            };
            if support.stat != want_stat || !entry.is_active(|tag| enemy_has(catalogs, tag)) {
                continue;
            }
            supporters.push((stack.unit, idx, stack.count, support));
        }
    }
    supporters.sort_by_key(|(unit_id, idx, _, _)| (*unit_id, *idx));

    for (_, _, count, support) in supporters {
        let mut capacity = count.saturating_mul(support.capacity_per_supporter);
        if capacity == 0 {
            continue;
        }
        let mut targets: Vec<usize> = (0..side_stacks.len()).filter(|&i| unit_matches_filter(side_stacks[i].unit, &support.targets)).collect();
        targets.sort_by_key(|&i| (side_stacks[i].unit, i));

        for i in targets {
            if capacity == 0 {
                break;
            }
            let available = side_stacks[i].count.saturating_sub(claimed[i]);
            if available == 0 {
                continue;
            }
            let take = available.min(capacity);
            segments[i].push((take, support.bonus));
            claimed[i] = claimed[i].saturating_add(take);
            capacity -= take;
        }
    }

    segments
}

#[cfg(test)]
mod tests {
    use crate::domain::ruleset::test::GameConfigBuilder;

    use super::*;
    use crate::action::combat::casualties::{validate, validate_aaa};
    use crate::domain::api::openapi_gen::DiceMode;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::{CargoLayout, CargoSlot, UnitFilter, UnitFilterInclude};
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory, Unit, UnitAbility, UnitAbilityTag};
    use crate::domain::catalog::test::{
        UNIT_AAA, UNIT_ARTILLERY, UNIT_BATTLESHIP, UNIT_BOMBER, UNIT_DESTROYER, UNIT_FIGHTER, UNIT_INFANTRY, UNIT_SUBMARINE, UNIT_TRANSPORT, alliances_axis,
        alliances_axis_allies, powers_red, powers_red_blue,
    };
    use crate::domain::catalog::{PowerId, UnitId};
    use crate::domain::stack::{UnitPred, UnitStacks};
    use crate::domain::tech::ids;
    use crate::random::test::TestGameRng;

    const RED: u16 = 0;
    const BLUE: u16 = 1;
    const DESTROYER: u16 = 0;
    const TRANSPORT: u16 = 1;
    const NAV_TRANSPORT: u16 = 0;
    const NAV_CARRIER: u16 = 1;

    fn carrier_unit() -> Unit {
        Unit::new(
            UnitDomain::Sea,
            CombatStats::new(1, 2, 2, 14),
            HitConstraint::Any,
            [UnitAbility::cargo([CargoLayout {
                slots: vec![CargoSlot {
                    min: 0,
                    max: 2,
                    filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![2] }),
                }],
            }])],
        )
    }

    fn sea_battle_config() -> GameConfig {
        GameConfigBuilder::new("sea")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_DESTROYER, &UNIT_TRANSPORT])
            .catalog_territories(vec![Territory::sea()])
            .expect_build("sea battle ruleset")
    }

    fn mixed_sea_stacks(game_config: &GameConfig, red_destroyers: u16, red_transports: u16, blue_destroyers: u16, blue_transports: u16) -> Vec<UnitStack> {
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let destroyer = UnitId::new(DESTROYER).resolve(&catalogs);
        let transport = UnitId::new(TRANSPORT).resolve(&catalogs);
        let mut stacks = Vec::new();
        if red_destroyers > 0 {
            stacks.push(UnitStack::new(red, destroyer.clone(), red_destroyers));
        }
        if red_transports > 0 {
            stacks.push(UnitStack::new(red, transport.clone(), red_transports));
        }
        if blue_destroyers > 0 {
            stacks.push(UnitStack::new(blue, destroyer.clone(), blue_destroyers));
        }
        if blue_transports > 0 {
            stacks.push(UnitStack::new(blue, transport.clone(), blue_transports));
        }
        stacks
    }

    fn hits_any(count: u16) -> CombatHits {
        let mut hits = CombatHits::default();
        add_unit_hits(&mut hits, UnitId::new(DESTROYER), count);
        hits
    }

    #[test]
    fn last_casualty_excludes_carriers() {
        let game_config = GameConfigBuilder::new("naval")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units(vec![UNIT_TRANSPORT.clone(), carrier_unit(), UNIT_FIGHTER.clone()])
            .catalog_territories(vec![Territory::sea()])
            .expect_build("naval catalog");
        assert!(game_config.try_catalogs().expect("validated").expect_unit(UnitId::new(NAV_TRANSPORT)).clone().has_ability(UnitAbilityTag::LastCasualty));
        assert!(!game_config.try_catalogs().expect("validated").expect_unit(UnitId::new(NAV_CARRIER)).clone().has_ability(UnitAbilityTag::LastCasualty));
    }

    #[test]
    fn rejects_transport_casualty_while_warship_remains() {
        let game_config = sea_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let stacks = mixed_sea_stacks(&game_config, 1, 0, 1, 1);
        let attacker = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let transport = game_config.try_catalogs().expect("validated").expect_unit(UnitId::new(TRANSPORT)).clone();
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, transport.clone(), 1)]),
        );

        let err = validate(&catalogs, &stacks, attacker.id, &hits_any(1), &casualties, BattleSide::Defender).unwrap_err();
        assert_eq!(err, CombatError::TransportBeforeWarship);
    }

    #[test]
    fn accepts_warship_casualty_before_transport() {
        let game_config = sea_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let stacks = mixed_sea_stacks(&game_config, 1, 0, 1, 1);
        let attacker = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let destroyer = game_config.try_catalogs().expect("validated").expect_unit(UnitId::new(DESTROYER)).clone();
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, destroyer.clone(), 1)]),
        );

        validate(&catalogs, &stacks, attacker.id, &hits_any(1), &casualties, BattleSide::Defender).unwrap();
    }

    #[test]
    fn accepts_transport_after_all_warships_lost() {
        let game_config = sea_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let stacks = mixed_sea_stacks(&game_config, 1, 0, 1, 1);
        let attacker = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let destroyer = game_config.try_catalogs().expect("validated").expect_unit(UnitId::new(DESTROYER)).clone();
        let transport = game_config.try_catalogs().expect("validated").expect_unit(UnitId::new(TRANSPORT)).clone();
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, destroyer.clone(), 1), UnitStack::new(blue, transport.clone(), 1)]),
        );

        validate(&catalogs, &stacks, attacker.id, &hits_any(2), &casualties, BattleSide::Defender).unwrap();
    }

    #[test]
    fn rejects_mixed_casualties_when_warship_still_available() {
        let game_config = sea_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let stacks = mixed_sea_stacks(&game_config, 1, 0, 2, 1);
        let attacker = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let destroyer = game_config.try_catalogs().expect("validated").expect_unit(UnitId::new(DESTROYER)).clone();
        let transport = game_config.try_catalogs().expect("validated").expect_unit(UnitId::new(TRANSPORT)).clone();
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, destroyer.clone(), 1), UnitStack::new(blue, transport.clone(), 1)]),
        );

        let err = validate(&catalogs, &stacks, attacker.id, &hits_any(2), &casualties, BattleSide::Defender).unwrap_err();
        assert_eq!(err, CombatError::TransportBeforeWarship);
    }

    #[test]
    fn applies_transport_last_to_attacker_casualties() {
        let game_config = sea_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let stacks = mixed_sea_stacks(&game_config, 1, 1, 1, 0);
        let attacker = *PowerId::new(RED).resolve(&catalogs);
        let red = *PowerId::new(RED).resolve(&catalogs);
        let transport = game_config.try_catalogs().expect("validated").expect_unit(UnitId::new(TRANSPORT)).clone();
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(red, transport.clone(), 1)]),
        );

        let err = validate(&catalogs, &stacks, attacker.id, &hits_any(1), &casualties, BattleSide::Attacker).unwrap_err();
        assert_eq!(err, CombatError::TransportBeforeWarship);
    }

    #[test]
    fn accepts_overkill_when_all_eligible_units_are_taken() {
        let game_config = sea_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let stacks = mixed_sea_stacks(&game_config, 1, 0, 1, 0);
        let attacker = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let destroyer = game_config.try_catalogs().expect("validated").expect_unit(UnitId::new(DESTROYER)).clone();
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, destroyer.clone(), 1)]),
        );

        validate(&catalogs, &stacks, attacker.id, &hits_any(3), &casualties, BattleSide::Defender).unwrap();
    }

    #[test]
    fn rejects_under_assignment_while_hittable_units_remain() {
        let game_config = sea_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let stacks = mixed_sea_stacks(&game_config, 1, 0, 2, 0);
        let attacker = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let destroyer = game_config.try_catalogs().expect("validated").expect_unit(UnitId::new(DESTROYER)).clone();
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, destroyer.clone(), 1)]),
        );

        let err = validate(&catalogs, &stacks, attacker.id, &hits_any(3), &casualties, BattleSide::Defender).unwrap_err();
        assert_eq!(err, CombatError::BadCasualties);
    }

    #[test]
    fn accepts_empty_casualties_when_no_eligible_units_remain() {
        let game_config = sea_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let stacks = mixed_sea_stacks(&game_config, 1, 0, 0, 0);
        let attacker = *PowerId::new(RED).resolve(&catalogs);

        validate(
            &catalogs,
            &stacks,
            attacker.id,
            &hits_any(2),
            &crate::domain::LayeredUnitStacks::new(),
            BattleSide::Defender,
        )
        .unwrap();
    }

    #[test]
    fn air_hits_do_not_force_land_casualties() {
        let game_config = GameConfigBuilder::new("air")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_INFANTRY, &UNIT_FIGHTER])
            .catalog_territories(vec![Territory::land(2, BLUE)])
            .expect_build("air ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let infantry = UnitId::new(0).resolve(&catalogs);
        let fighter = UnitId::new(1).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, fighter.clone(), 1), UnitStack::new(blue, infantry.clone(), 2)];
        let mut hits = CombatHits::default();
        add_unit_hits(&mut hits, UnitId::new(0), 3);
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(red, fighter.clone(), 1)]),
        );

        validate_aaa(&catalogs, &stacks, red.id, &hits, &casualties).unwrap();
    }

    const SUB: u16 = 1;
    const FIGHTER: u16 = 2;
    const STRIKE_BOAT: u16 = 3;

    fn submarine_unit() -> Unit {
        Unit::new(
            UnitDomain::Sea,
            CombatStats::new(2, 1, 2, 6),
            HitConstraint::Any,
            [
                UnitAbility::named(UnitAbilityTag::Submersible).suppressed(UnitAbilityTag::AntiSubmarine),
                UnitAbility::named(UnitAbilityTag::FirstStrike).suppressed(UnitAbilityTag::AntiSubmarine),
                UnitAbility::named(UnitAbilityTag::Passive),
                UnitAbility::immunity(UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![FIGHTER] })).suppressed(UnitAbilityTag::AntiSubmarine),
                UnitAbility::named(UnitAbilityTag::SubnauticalMovement).suppressed(UnitAbilityTag::AntiSubmarine),
            ],
        )
    }

    fn strike_boat_unit() -> Unit {
        Unit::new(
            UnitDomain::Sea,
            CombatStats::new(2, 2, 2, 8),
            HitConstraint::Any,
            [UnitAbility::named(UnitAbilityTag::FirstStrike)],
        )
    }

    fn asw_battle_config() -> GameConfig {
        GameConfigBuilder::new("asw")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![UNIT_DESTROYER.clone(), submarine_unit(), UNIT_FIGHTER.clone(), strike_boat_unit()])
            .catalog_territories(vec![Territory::sea()])
            .expect_build("asw battle ruleset")
    }

    #[test]
    fn active_submersible_without_enemy_asw() {
        let game_config = asw_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let sub = UnitId::new(SUB).resolve(&catalogs);
        let fighter = UnitId::new(FIGHTER).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, fighter.clone(), 1), UnitStack::new(blue, sub.clone(), 1)];

        assert!(with_active_submersible(&stacks, red.id).matches(&catalogs, &stacks[1]));
    }

    #[test]
    fn active_submersible_blocked_by_enemy_asw() {
        let game_config = asw_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let destroyer = UnitId::new(DESTROYER).resolve(&catalogs);
        let sub = UnitId::new(SUB).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, destroyer.clone(), 1), UnitStack::new(blue, sub.clone(), 1)];

        assert!(!with_active_submersible(&stacks, red.id).matches(&catalogs, &stacks[1]));
    }

    #[test]
    fn suppressed_first_strike_excluded_from_first_strike_filter() {
        let game_config = asw_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let destroyer = UnitId::new(DESTROYER).resolve(&catalogs);
        let sub = UnitId::new(SUB).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, destroyer.clone(), 1), UnitStack::new(blue, sub.clone(), 1)];

        assert!(!with_active_first_strike(&stacks, red.id).matches(&catalogs, &stacks[1]));
        assert!((!with_active_first_strike(&stacks, red.id)).matches(&catalogs, &stacks[1]));
    }

    #[test]
    fn active_first_strike_without_enemy_asw() {
        let game_config = asw_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let fighter = UnitId::new(FIGHTER).resolve(&catalogs);
        let sub = UnitId::new(SUB).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, fighter.clone(), 1), UnitStack::new(blue, sub.clone(), 1)];

        assert!(with_active_first_strike(&stacks, red.id).matches(&catalogs, &stacks[1]));
        assert!(!(!with_active_first_strike(&stacks, red.id)).matches(&catalogs, &stacks[1]));
    }

    #[test]
    fn ungated_first_strike_unaffected_by_enemy_asw() {
        let game_config = asw_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let destroyer = UnitId::new(DESTROYER).resolve(&catalogs);
        let strike = UnitId::new(STRIKE_BOAT).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, destroyer.clone(), 1), UnitStack::new(blue, strike.clone(), 1)];

        assert!(with_active_first_strike(&stacks, red.id).matches(&catalogs, &stacks[1]));
        assert!(!(!with_active_first_strike(&stacks, red.id)).matches(&catalogs, &stacks[1]));
    }

    #[test]
    fn air_hits_blocked_by_sub_immunity_without_asw() {
        let game_config = asw_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let fighter = UnitId::new(FIGHTER).resolve(&catalogs);
        let sub = UnitId::new(SUB).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, fighter.clone(), 1), UnitStack::new(blue, sub.clone(), 1)];
        let mut hits = CombatHits::default();
        add_unit_hits(&mut hits, UnitId::new(FIGHTER), 1);
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, sub.clone(), 1)]),
        );

        assert_eq!(
            validate(&catalogs, &stacks, red.id, &hits, &casualties, BattleSide::Defender).unwrap_err(),
            CombatError::BadCasualties
        );
        validate(
            &catalogs,
            &stacks,
            red.id,
            &hits,
            &crate::domain::LayeredUnitStacks::new(),
            BattleSide::Defender,
        )
        .unwrap();
    }

    #[test]
    fn air_hits_assign_to_sub_when_enemy_asw_present() {
        let game_config = asw_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let destroyer = UnitId::new(DESTROYER).resolve(&catalogs);
        let fighter = UnitId::new(FIGHTER).resolve(&catalogs);
        let sub = UnitId::new(SUB).resolve(&catalogs);
        let stacks = vec![
            UnitStack::new(red, destroyer.clone(), 1),
            UnitStack::new(red, fighter.clone(), 1),
            UnitStack::new(blue, sub.clone(), 1),
        ];
        let mut hits = CombatHits::default();
        add_unit_hits(&mut hits, UnitId::new(FIGHTER), 1);
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, sub.clone(), 1)]),
        );

        validate(&catalogs, &stacks, red.id, &hits, &casualties, BattleSide::Defender).unwrap();
    }

    #[test]
    fn surface_hits_assign_to_sub_without_asw() {
        let game_config = asw_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let strike = UnitId::new(STRIKE_BOAT).resolve(&catalogs);
        let sub = UnitId::new(SUB).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, strike.clone(), 1), UnitStack::new(blue, sub.clone(), 1)];
        let mut hits = CombatHits::default();
        add_unit_hits(&mut hits, UnitId::new(STRIKE_BOAT), 1);
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, sub.clone(), 1)]),
        );

        validate(&catalogs, &stacks, red.id, &hits, &casualties, BattleSide::Defender).unwrap();
    }

    const INFANTRY: u16 = 0;
    const ARTILLERY: u16 = 1;

    fn support_battle_config() -> GameConfig {
        GameConfigBuilder::new("support")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_INFANTRY, &UNIT_ARTILLERY])
            .catalog_territories(vec![Territory::land(2, BLUE)])
            .expect_build("support battle ruleset")
    }

    #[test]
    fn artillery_supports_one_infantry_on_attack() {
        let game_config = support_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let infantry = UnitId::new(INFANTRY).resolve(&catalogs);
        let artillery = UnitId::new(ARTILLERY).resolve(&catalogs);
        let stacks = vec![
            UnitStack::new(red, infantry.clone(), 3),
            UnitStack::new(red, artillery.clone(), 1),
            UnitStack::new(blue, infantry.clone(), 1),
        ];
        let side: Vec<_> = stacks.filter_units(&catalogs, BattleSide::attacking(red.id)).collect();
        let segments = support_roll_segments(&catalogs, &side, &stacks, red.id, BattleSide::Attacker);

        assert_eq!(segments[0], vec![(1, 1)]);
        assert!(segments[1].is_empty());
    }

    #[test]
    fn support_does_not_apply_on_defense() {
        let game_config = support_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let infantry = UnitId::new(INFANTRY).resolve(&catalogs);
        let artillery = UnitId::new(ARTILLERY).resolve(&catalogs);
        let stacks = vec![
            UnitStack::new(red, infantry.clone(), 1),
            UnitStack::new(blue, infantry.clone(), 3),
            UnitStack::new(blue, artillery.clone(), 1),
        ];
        let side: Vec<_> = stacks.filter_units(&catalogs, BattleSide::defending(red.id)).collect();
        let segments = support_roll_segments(&catalogs, &side, &stacks, red.id, BattleSide::Defender);

        assert!(segments.iter().all(|seg| seg.is_empty()));
    }

    #[test]
    fn two_artillery_support_two_infantry() {
        let game_config = support_battle_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let infantry = UnitId::new(INFANTRY).resolve(&catalogs);
        let artillery = UnitId::new(ARTILLERY).resolve(&catalogs);
        let stacks = vec![
            UnitStack::new(red, infantry.clone(), 5),
            UnitStack::new(red, artillery.clone(), 2),
            UnitStack::new(blue, infantry.clone(), 1),
        ];
        let side: Vec<_> = stacks.filter_units(&catalogs, BattleSide::attacking(red.id)).collect();
        let segments = support_roll_segments(&catalogs, &side, &stacks, red.id, BattleSide::Attacker);

        assert_eq!(segments[0], vec![(2, 1)]);
        assert!(segments[1].is_empty());
    }

    #[test]
    fn artillery_declares_support_ability() {
        let game_config = support_battle_config();
        let artillery = game_config.try_catalogs().expect("validated").expect_unit(UnitId::new(ARTILLERY)).clone();
        assert!(artillery.has_ability(UnitAbility::support(
            crate::domain::api::openapi_gen::UnitAbilitySupportStat::Attack,
            1,
            1,
            UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY] }),
        )));
    }

    fn sustain_sea_config() -> GameConfig {
        GameConfigBuilder::new("sustain-sea")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_BATTLESHIP, &UNIT_DESTROYER])
            .catalog_territories(vec![Territory::sea()])
            .expect_build("sustain sea ruleset")
    }

    #[test]
    fn damage_intent_accepts_one_hit_on_undamaged_battleship() {
        let game_config = sustain_sea_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let battleship = UnitId::new(0).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, battleship.clone(), 1), UnitStack::new(blue, battleship.clone(), 1)];
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, battleship.clone(), 1)]),
        );
        validate(&catalogs, &stacks, red.id, &hits_any(1), &casualties, BattleSide::Defender).unwrap();
    }

    #[test]
    fn damage_intent_rejects_when_second_hit_still_absorbable() {
        let game_config = sustain_sea_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let battleship = UnitId::new(0).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, battleship.clone(), 1), UnitStack::new(blue, battleship.clone(), 1)];
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, battleship.clone(), 1)]),
        );
        let err = validate(&catalogs, &stacks, red.id, &hits_any(2), &casualties, BattleSide::Defender).unwrap_err();
        assert_eq!(err, CombatError::BadCasualties);
    }

    #[test]
    fn destroy_undamaged_intent_costs_two_hits() {
        let game_config = sustain_sea_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let battleship = UnitId::new(0).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, battleship.clone(), 1), UnitStack::new(blue, battleship.clone(), 1)];
        let mut damaged_battleship = UnitStack::new(blue, battleship.clone(), 1);
        *damaged_battleship.abilities_mut(&catalogs).sustain_damage_mut().expect("battleship sustains damage") = true;
        let casualties =
            crate::domain::LayeredUnitStacks::from_layer(crate::domain::stack::BoardLayer::Default, UnitStacks::from_vec(vec![damaged_battleship]));
        validate(&catalogs, &stacks, red.id, &hits_any(2), &casualties, BattleSide::Defender).unwrap();
    }

    #[test]
    fn destroy_damaged_battleship_costs_one_hit() {
        let game_config = sustain_sea_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let battleship = UnitId::new(0).resolve(&catalogs);
        let mut damaged_battleship = UnitStack::new(blue, battleship.clone(), 1);
        *damaged_battleship.abilities_mut(&catalogs).sustain_damage_mut().expect("battleship sustains damage") = true;
        let stacks = vec![UnitStack::new(red, battleship.clone(), 1), damaged_battleship.clone()];
        let casualties =
            crate::domain::LayeredUnitStacks::from_layer(crate::domain::stack::BoardLayer::Default, UnitStacks::from_vec(vec![damaged_battleship]));
        validate(&catalogs, &stacks, red.id, &hits_any(1), &casualties, BattleSide::Defender).unwrap();
    }

    #[test]
    fn undamaged_battleship_absorb_capacity_is_two() {
        let game_config = sustain_sea_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let battleship = UnitId::new(0).resolve(&catalogs);
        let undamaged = UnitStack::new(blue, battleship.clone(), 1);
        let mut damaged = undamaged.clone();
        *damaged.abilities_mut(&catalogs).sustain_damage_mut().expect("battleship sustains damage") = true;
        assert_eq!(
            match undamaged.abilities(&catalogs).sustain_damage() {
                Some(false) => 2,
                _ => 1,
            },
            2
        );
        assert_eq!(
            match damaged.abilities(&catalogs).sustain_damage() {
                Some(false) => 2,
                _ => 1,
            },
            1
        );
    }

    #[test]
    fn apply_casualty_damages_then_destroys_battleship() {
        use crate::domain::active_battle::ActiveBattle;
        use crate::domain::catalog::TerritoryId;
        use crate::domain::combat::BattleKind;
        use crate::domain::stack::BoardLayer;
        use crate::domain::stack::LayeredUnitStacks;
        use crate::domain::state::GameState;

        let game_config = sustain_sea_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let mut state = GameState::from_game_config(&catalogs, &game_config.ruleset());
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let battleship = UnitId::new(0).resolve(&catalogs);
        let sea = TerritoryId::new(0).resolve(&catalogs).clone();

        state.board.add_stack(&catalogs, sea, UnitStack::new(red, battleship.clone(), 1)).unwrap();
        state.board.add_stack(&catalogs, sea, UnitStack::new(blue, battleship.clone(), 1)).unwrap();
        let mut battle = ActiveBattle::new(sea.id, BattleKind::Regular, blue.id, None);
        battle.attacker_hits = hits_any(1);
        state.active_battle = Some(battle);

        let damage = LayeredUnitStacks::from_layer(BoardLayer::Default, UnitStacks::single(UnitStack::new(blue, battleship.clone(), 1)));
        let damage = crate::action::combat::ValidatedCasualties::new(damage);
        let stacks = state.active_battle_stacks_owned().unwrap();
        let current = state.current_power;
        {
            let battle = state.active_battle.as_mut().unwrap();
            crate::action::combat::casualties::apply(&state.catalogs, &mut state.board, battle, current, &stacks, &damage, BattleSide::Defender).unwrap();
        }

        let after_damage: Vec<_> = state.board.stacks_in(sea.id).iter().filter(|s| s.power == blue.id).cloned().collect();
        assert_eq!(after_damage.len(), 1);
        assert_eq!(after_damage[0].abilities(&catalogs).sustain_damage(), Some(true));
        assert_eq!(after_damage[0].count, 1);

        state.active_battle.as_mut().unwrap().attacker_hits = hits_any(1);
        let mut damaged_battleship = UnitStack::new(blue, battleship.clone(), 1);
        *damaged_battleship.abilities_mut(&catalogs).sustain_damage_mut().expect("battleship sustains damage") = true;
        let destroy = LayeredUnitStacks::from_layer(BoardLayer::Default, UnitStacks::single(damaged_battleship));
        let destroy = crate::action::combat::ValidatedCasualties::new(destroy);
        let stacks = state.active_battle_stacks_owned().unwrap();
        let current = state.current_power;
        {
            let battle = state.active_battle.as_mut().unwrap();
            crate::action::combat::casualties::apply(&state.catalogs, &mut state.board, battle, current, &stacks, &destroy, BattleSide::Defender).unwrap();
        }

        assert!(!state.board.stacks_in(sea.id).iter().any(|s| s.power == blue.id));
    }

    #[test]
    fn jets_raise_fighter_attack_threshold_in_roll_side() {
        let game_config = GameConfigBuilder::new("tech-jets")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_FIGHTER, &UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(3, RED), Territory::land(2, BLUE)])
            .expect_build("tech jets ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let fighter = UnitId::new(0).resolve(&catalogs);
        let infantry = UnitId::new(1).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, fighter.clone(), 1), UnitStack::new(blue, infantry.clone(), 1)];
        let techs = BTreeMap::from([(red.id, BTreeSet::from([ids::JET_FIGHTERS]))]);
        let mut rng = TestGameRng::new();
        rng.begin_batch();
        // Face 4: Jets raise attack to 4 (hit); base fighter attack 3 misses.
        rng.constant(4);
        assert_eq!(
            roll_side(&catalogs, &stacks, &mut rng, red.id, BattleSide::Attacker, &DiceMode::Normal, &techs).total(),
            1
        );
        rng.constant(4);
        assert_eq!(
            roll_side(&catalogs, &stacks, &mut rng, red.id, BattleSide::Attacker, &DiceMode::Normal, &BTreeMap::new()).total(),
            0
        );
    }

    #[test]
    fn super_subs_raise_submersible_attack_threshold_in_roll_side() {
        let game_config = GameConfigBuilder::new("tech-subs")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_SUBMARINE, &UNIT_DESTROYER])
            .catalog_territories(vec![Territory::sea()])
            .expect_build("tech subs ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let sub = UnitId::new(0).resolve(&catalogs);
        let destroyer = UnitId::new(1).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, sub.clone(), 1), UnitStack::new(blue, destroyer.clone(), 1)];
        let techs = BTreeMap::from([(red.id, BTreeSet::from([ids::SUPER_SUBMARINES]))]);
        let mut rng = TestGameRng::new();
        rng.begin_batch();
        // Face 3: Super Subs raise attack to 3 (hit); base sub attack 2 misses.
        rng.constant(3);
        assert_eq!(
            roll_side(&catalogs, &stacks, &mut rng, red.id, BattleSide::Attacker, &DiceMode::Normal, &techs).total(),
            1
        );
        rng.constant(3);
        assert_eq!(
            roll_side(&catalogs, &stacks, &mut rng, red.id, BattleSide::Attacker, &DiceMode::Normal, &BTreeMap::new()).total(),
            0
        );
    }

    #[test]
    fn heavy_bombers_best_of_two_hits_when_worse_die_would_miss() {
        let game_config = GameConfigBuilder::new("tech-hb")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_BOMBER, &UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(3, RED), Territory::land(2, BLUE)])
            .expect_build("tech heavy bombers ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let bomber = UnitId::new(0).resolve(&catalogs);
        let infantry = UnitId::new(1).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, bomber.clone(), 1), UnitStack::new(blue, infantry.clone(), 1)];
        let techs = BTreeMap::from([(red.id, BTreeSet::from([ids::HEAVY_BOMBERS]))]);
        let mut rng = TestGameRng::new();
        rng.begin_batch();
        // Bomber attack 4. Faces 5 then 3 → min 3 hits; a single die of 5 would miss.
        rng.force_rolls_cycling([5, 3]);
        assert_eq!(
            roll_side(&catalogs, &stacks, &mut rng, red.id, BattleSide::Attacker, &DiceMode::Normal, &techs).total(),
            1
        );
        rng.force_rolls_cycling([5, 3]);
        assert_eq!(
            roll_side(&catalogs, &stacks, &mut rng, red.id, BattleSide::Attacker, &DiceMode::Normal, &BTreeMap::new()).total(),
            0
        );
    }

    #[test]
    fn radar_raises_ground_aaa_threshold_for_firer_power() {
        let game_config = GameConfigBuilder::new("tech-radar-aaa")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_FIGHTER, &UNIT_AAA])
            .catalog_territories(vec![Territory::land(3, RED), Territory::land(2, BLUE)])
            .expect_build("tech radar aaa ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let fighter = UnitId::new(0).resolve(&catalogs);
        let aaa = UnitId::new(1).resolve(&catalogs);
        let stacks = vec![UnitStack::new(red, fighter.clone(), 1), UnitStack::new(blue, aaa.clone(), 1)];
        let defender_radar = BTreeMap::from([(blue.id, BTreeSet::from([ids::RADAR]))]);
        let attacker_radar = BTreeMap::from([(red.id, BTreeSet::from([ids::RADAR]))]);
        let mut rng = TestGameRng::new();
        rng.begin_batch();

        // Face 2: Radar on the AAA owner hits; without Radar (or only on the attacker) it misses.
        rng.constant(2);
        assert_eq!(roll_aaa(&catalogs, &stacks, &mut rng, red, &DiceMode::Normal, &defender_radar).total(), 1);
        rng.constant(2);
        assert_eq!(roll_aaa(&catalogs, &stacks, &mut rng, red, &DiceMode::Normal, &BTreeMap::new()).total(), 0);
        rng.constant(2);
        assert_eq!(roll_aaa(&catalogs, &stacks, &mut rng, red, &DiceMode::Normal, &attacker_radar).total(), 0);
        // Face 1 still hits without Radar.
        rng.constant(1);
        assert_eq!(roll_aaa(&catalogs, &stacks, &mut rng, red, &DiceMode::Normal, &BTreeMap::new()).total(), 1);
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;
