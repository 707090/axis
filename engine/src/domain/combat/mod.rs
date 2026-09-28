use std::collections::BTreeMap;
use std::fmt;

pub mod combat_error;
pub mod readout;

use super::catalog::{PowerDef, UnitId};
use super::stack::{UnitStack, UnitStackSlice, enemy_has_suppressor};
use crate::domain::api::openapi_gen::{UnitAbilityTag, UnitDomain};

use crate::domain::api::openapi_gen::DiceMode;
use crate::random::{CombatRng, roll_hits};

pub use super::stack::{BattleSide, BattleSidePred, with_active_first_strike, with_active_submersible};
pub use combat_error::CombatError;
pub use readout::{CombatDiceSlot, CombatRollGroup, CombatRollPreview, CombatRollSegment, combat_roll_preview};

/// Combat resolve priority is variant declaration order (derived [`Ord`]): strategic bombing,
/// then amphibious, then regular.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize)]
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
pub fn eligible_submerge_stacks<'a>(state: &'a crate::domain::state::GameState<'a>) -> crate::domain::stack::LayeredUnitStacks<'a> {
    use crate::domain::phase::TurnPhase;
    use crate::domain::stack::BoardLayer;
    use crate::domain::stack::LayeredUnitStacks;

    let side = match state.phase {
        TurnPhase::CombatAttackerSubmerge => BattleSide::attacking(state.current_power()),
        TurnPhase::CombatDefenderSubmerge => BattleSide::defending(state.current_power()),
        _ => return LayeredUnitStacks::new(),
    };
    let Some(battle_stacks) = state.active_battle_stacks() else {
        return LayeredUnitStacks::new();
    };
    LayeredUnitStacks::from_layer(
        BoardLayer::Default,
        battle_stacks.filter_units(side & with_active_submersible(battle_stacks, side.attacker())).collect_stacks(),
    )
}

/// AAA opening fire: each gun rolls up to 3 dice, total dice capped by attacking air.
///
/// Hits are recorded per AAA firer unit id as defender hits (against the attacker).
/// AAA casualty phases restrict assignment to air units; do not rely on firer hit_constraint.
pub fn roll_aaa<'a>(stacks: &[UnitStack<'a>], rng: &mut dyn CombatRng, attacker: PowerDef<'a>, mode: &DiceMode) -> CombatHits {
    let mut hits = CombatHits::default();
    for stack in aaa_opening_fire_dice(stacks, attacker) {
        add_unit_hits(&mut hits, stack.unit.id, roll_hits(rng, 1, 1, mode));
    }
    hits
}

/// One slot per AAA opening-fire die: each gun up to 3 dice, total capped by attacking air.
pub(crate) fn aaa_opening_fire_dice<'a>(stacks: &'a [UnitStack<'a>], attacker: PowerDef<'a>) -> Vec<&'a UnitStack<'a>> {
    let attacking_aircraft: u16 = stacks.filter_units(attacker & UnitDomain::Air).count_units();
    let aaa_stacks: Vec<_> = stacks.filter_units(!attacker.alliance & UnitAbilityTag::AntiAircraft).collect();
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
pub fn roll_bombard(ships: &[(UnitStack<'_>, u16)], rng: &mut dyn CombatRng, mode: &DiceMode) -> CombatHits {
    let mut hits = CombatHits::default();
    for (stack, attack_value) in ships {
        add_unit_hits(&mut hits, stack.unit.id, roll_hits(rng, stack.count, *attack_value, mode));
    }
    hits
}

fn add_unit_hits(hits: &mut CombatHits, unit: UnitId, count: u16) {
    if count == 0 {
        return;
    }
    *hits.by_unit.entry(unit).or_insert(0) += count;
}

pub fn roll_side<'a>(stacks: &[UnitStack<'a>], rng: &mut dyn CombatRng, attacker: PowerDef<'a>, side: BattleSide, mode: &DiceMode) -> CombatHits {
    let mut hits = CombatHits::default();
    let side_stacks: Vec<&UnitStack<'a>> = stacks.filter_units(side.relative_to(attacker)).collect();
    let roll_segments = support_roll_segments(&side_stacks, stacks, attacker, side);

    for (stack_idx, stack) in side_stacks.iter().enumerate() {
        let unit = stack.unit;
        let base = match side {
            BattleSide::Attacker => unit.stats.attack,
            BattleSide::Defender => unit.stats.defense,
        };
        let mut rolled = 0u16;
        for &(count, bonus) in &roll_segments[stack_idx] {
            add_unit_hits(&mut hits, unit.id, roll_hits(rng, count, base.saturating_add(bonus), mode));
            rolled = rolled.saturating_add(count);
        }
        let unsupported = stack.count.saturating_sub(rolled);
        add_unit_hits(&mut hits, unit.id, roll_hits(rng, unsupported, base, mode));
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
    side_stacks: &[&UnitStack<'a>],
    all_stacks: &[UnitStack<'a>],
    attacker: PowerDef<'a>,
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
        for entry in stack.unit.abilities {
            let UnitAbilityBase::UnitAbilitySupport(support) = entry.base() else {
                continue;
            };
            if support.stat != want_stat || !entry.is_active(&enemy_has) {
                continue;
            }
            supporters.push((stack.unit.id, idx, stack.count, support));
        }
    }
    supporters.sort_by_key(|(unit_id, idx, _, _)| (*unit_id, *idx));

    for (_, _, count, support) in supporters {
        let mut capacity = count.saturating_mul(support.capacity_per_supporter);
        if capacity == 0 {
            continue;
        }
        let mut targets: Vec<usize> = (0..side_stacks.len()).filter(|&i| unit_matches_filter(side_stacks[i].unit.id, &support.targets)).collect();
        targets.sort_by_key(|&i| (side_stacks[i].unit.id, i));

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
    use super::*;
    use crate::action::combat::casualties::{validate, validate_aaa};
    use crate::domain::api::game_config::EngineGameConfig;
    use crate::domain::api::openapi_gen::{CargoLayout, CargoSlot, UnitFilter, UnitFilterInclude};
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory, Unit, UnitAbility, UnitAbilityTag};
    use crate::domain::catalog::catalogs::test::{
        UNIT_ARTILLERY, UNIT_BATTLESHIP, UNIT_DESTROYER, UNIT_FIGHTER, UNIT_INFANTRY, UNIT_TRANSPORT, alliances_axis, alliances_axis_allies, powers_red,
        powers_red_blue,
    };
    use crate::domain::catalog::{CatalogResolved, PowerId, UnitDef, UnitId};
    use crate::domain::stack::{UnitPred, UnitStacks};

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

    fn sea_battle_config() -> EngineGameConfig {
        EngineGameConfig::from_parts(
            "sea",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_DESTROYER.unit.clone(), UNIT_TRANSPORT.unit.clone()],
            vec![Territory::sea()],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("sea battle ruleset")
    }

    fn mixed_sea_stacks(
        game_config: &EngineGameConfig,
        red_destroyers: u16,
        red_transports: u16,
        blue_destroyers: u16,
        blue_transports: u16,
    ) -> Vec<UnitStack<'_>> {
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        let transport = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(TRANSPORT)));
        let mut stacks = Vec::new();
        if red_destroyers > 0 {
            stacks.push(UnitStack::new(red, destroyer, red_destroyers));
        }
        if red_transports > 0 {
            stacks.push(UnitStack::new(red, transport, red_transports));
        }
        if blue_destroyers > 0 {
            stacks.push(UnitStack::new(blue, destroyer, blue_destroyers));
        }
        if blue_transports > 0 {
            stacks.push(UnitStack::new(blue, transport, blue_transports));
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
        let game_config = EngineGameConfig::from_parts(
            "naval",
            alliances_axis(),
            powers_red(),
            vec![UNIT_TRANSPORT.unit.clone(), carrier_unit(), UNIT_FIGHTER.unit.clone()],
            vec![Territory::sea()],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("naval catalog");
        assert!(UnitDef::expect_from_wire(&game_config.catalogs, &(UnitId::new(NAV_TRANSPORT))).has_ability(UnitAbilityTag::LastCasualty));
        assert!(!UnitDef::expect_from_wire(&game_config.catalogs, &(UnitId::new(NAV_CARRIER))).has_ability(UnitAbilityTag::LastCasualty));
    }

    #[test]
    fn rejects_transport_casualty_while_warship_remains() {
        let game_config = sea_battle_config();
        let catalogs = &game_config.catalogs;
        let stacks = mixed_sea_stacks(&game_config, 1, 0, 1, 1);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let transport = UnitDef::expect_from_wire(&game_config.catalogs, &(UnitId::new(TRANSPORT)));
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, transport, 1)]),
        );

        let err = validate(&stacks, attacker, &hits_any(1), &casualties, BattleSide::Defender).unwrap_err();
        assert_eq!(err, CombatError::TransportBeforeWarship);
    }

    #[test]
    fn accepts_warship_casualty_before_transport() {
        let game_config = sea_battle_config();
        let catalogs = &game_config.catalogs;
        let stacks = mixed_sea_stacks(&game_config, 1, 0, 1, 1);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&game_config.catalogs, &(UnitId::new(DESTROYER)));
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, destroyer, 1)]),
        );

        validate(&stacks, attacker, &hits_any(1), &casualties, BattleSide::Defender).unwrap();
    }

    #[test]
    fn accepts_transport_after_all_warships_lost() {
        let game_config = sea_battle_config();
        let catalogs = &game_config.catalogs;
        let stacks = mixed_sea_stacks(&game_config, 1, 0, 1, 1);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&game_config.catalogs, &(UnitId::new(DESTROYER)));
        let transport = UnitDef::expect_from_wire(&game_config.catalogs, &(UnitId::new(TRANSPORT)));
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, destroyer, 1), UnitStack::new(blue, transport, 1)]),
        );

        validate(&stacks, attacker, &hits_any(2), &casualties, BattleSide::Defender).unwrap();
    }

    #[test]
    fn rejects_mixed_casualties_when_warship_still_available() {
        let game_config = sea_battle_config();
        let catalogs = &game_config.catalogs;
        let stacks = mixed_sea_stacks(&game_config, 1, 0, 2, 1);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&game_config.catalogs, &(UnitId::new(DESTROYER)));
        let transport = UnitDef::expect_from_wire(&game_config.catalogs, &(UnitId::new(TRANSPORT)));
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, destroyer, 1), UnitStack::new(blue, transport, 1)]),
        );

        let err = validate(&stacks, attacker, &hits_any(2), &casualties, BattleSide::Defender).unwrap_err();
        assert_eq!(err, CombatError::TransportBeforeWarship);
    }

    #[test]
    fn applies_transport_last_to_attacker_casualties() {
        let game_config = sea_battle_config();
        let catalogs = &game_config.catalogs;
        let stacks = mixed_sea_stacks(&game_config, 1, 1, 1, 0);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let transport = UnitDef::expect_from_wire(&game_config.catalogs, &(UnitId::new(TRANSPORT)));
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(red, transport, 1)]),
        );

        let err = validate(&stacks, attacker, &hits_any(1), &casualties, BattleSide::Attacker).unwrap_err();
        assert_eq!(err, CombatError::TransportBeforeWarship);
    }

    #[test]
    fn accepts_overkill_when_all_eligible_units_are_taken() {
        let game_config = sea_battle_config();
        let catalogs = &game_config.catalogs;
        let stacks = mixed_sea_stacks(&game_config, 1, 0, 1, 0);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&game_config.catalogs, &(UnitId::new(DESTROYER)));
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, destroyer, 1)]),
        );

        validate(&stacks, attacker, &hits_any(3), &casualties, BattleSide::Defender).unwrap();
    }

    #[test]
    fn rejects_under_assignment_while_hittable_units_remain() {
        let game_config = sea_battle_config();
        let catalogs = &game_config.catalogs;
        let stacks = mixed_sea_stacks(&game_config, 1, 0, 2, 0);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&game_config.catalogs, &(UnitId::new(DESTROYER)));
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, destroyer, 1)]),
        );

        let err = validate(&stacks, attacker, &hits_any(3), &casualties, BattleSide::Defender).unwrap_err();
        assert_eq!(err, CombatError::BadCasualties);
    }

    #[test]
    fn accepts_empty_casualties_when_no_eligible_units_remain() {
        let game_config = sea_battle_config();
        let catalogs = &game_config.catalogs;
        let stacks = mixed_sea_stacks(&game_config, 1, 0, 0, 0);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));

        validate(&stacks, attacker, &hits_any(2), &crate::domain::LayeredUnitStacks::new(), BattleSide::Defender).unwrap();
    }

    #[test]
    fn air_hits_do_not_force_land_casualties() {
        let game_config = EngineGameConfig::from_parts(
            "air",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_INFANTRY.unit.clone(), UNIT_FIGHTER.unit.clone()],
            vec![Territory::land(2, BLUE)],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("air ruleset");
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let infantry = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(1)));
        let stacks = vec![UnitStack::new(red, fighter, 1), UnitStack::new(blue, infantry, 2)];
        let mut hits = CombatHits::default();
        add_unit_hits(&mut hits, UnitId::new(0), 3);
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(red, fighter, 1)]),
        );

        validate_aaa(&stacks, red, &hits, &casualties).unwrap();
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

    fn asw_battle_config() -> EngineGameConfig {
        EngineGameConfig::from_parts(
            "asw",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_DESTROYER.unit.clone(), submarine_unit(), UNIT_FIGHTER.unit.clone(), strike_boat_unit()],
            vec![Territory::sea()],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("asw battle ruleset")
    }

    #[test]
    fn active_submersible_without_enemy_asw() {
        let game_config = asw_battle_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(FIGHTER)));
        let stacks = vec![UnitStack::new(red, fighter, 1), UnitStack::new(blue, sub, 1)];

        assert!(with_active_submersible(&stacks, red).matches(&stacks[1]));
    }

    #[test]
    fn active_submersible_blocked_by_enemy_asw() {
        let game_config = asw_battle_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let stacks = vec![UnitStack::new(red, destroyer, 1), UnitStack::new(blue, sub, 1)];

        assert!(!with_active_submersible(&stacks, red).matches(&stacks[1]));
    }

    #[test]
    fn suppressed_first_strike_excluded_from_first_strike_filter() {
        let game_config = asw_battle_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let stacks = vec![UnitStack::new(red, destroyer, 1), UnitStack::new(blue, sub, 1)];

        assert!(!with_active_first_strike(&stacks, red).matches(&stacks[1]));
        assert!((!with_active_first_strike(&stacks, red)).matches(&stacks[1]));
    }

    #[test]
    fn active_first_strike_without_enemy_asw() {
        let game_config = asw_battle_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(FIGHTER)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let stacks = vec![UnitStack::new(red, fighter, 1), UnitStack::new(blue, sub, 1)];

        assert!(with_active_first_strike(&stacks, red).matches(&stacks[1]));
        assert!(!(!with_active_first_strike(&stacks, red)).matches(&stacks[1]));
    }

    #[test]
    fn ungated_first_strike_unaffected_by_enemy_asw() {
        let game_config = asw_battle_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        let strike = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(STRIKE_BOAT)));
        let stacks = vec![UnitStack::new(red, destroyer, 1), UnitStack::new(blue, strike, 1)];

        assert!(with_active_first_strike(&stacks, red).matches(&stacks[1]));
        assert!(!(!with_active_first_strike(&stacks, red)).matches(&stacks[1]));
    }

    #[test]
    fn air_hits_blocked_by_sub_immunity_without_asw() {
        let game_config = asw_battle_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(FIGHTER)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let stacks = vec![UnitStack::new(red, fighter, 1), UnitStack::new(blue, sub, 1)];
        let mut hits = CombatHits::default();
        add_unit_hits(&mut hits, UnitId::new(FIGHTER), 1);
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, sub, 1)]),
        );

        assert_eq!(
            validate(&stacks, red, &hits, &casualties, BattleSide::Defender).unwrap_err(),
            CombatError::BadCasualties
        );
        validate(&stacks, red, &hits, &crate::domain::LayeredUnitStacks::new(), BattleSide::Defender).unwrap();
    }

    #[test]
    fn air_hits_assign_to_sub_when_enemy_asw_present() {
        let game_config = asw_battle_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(FIGHTER)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let stacks = vec![UnitStack::new(red, destroyer, 1), UnitStack::new(red, fighter, 1), UnitStack::new(blue, sub, 1)];
        let mut hits = CombatHits::default();
        add_unit_hits(&mut hits, UnitId::new(FIGHTER), 1);
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, sub, 1)]),
        );

        validate(&stacks, red, &hits, &casualties, BattleSide::Defender).unwrap();
    }

    #[test]
    fn surface_hits_assign_to_sub_without_asw() {
        let game_config = asw_battle_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let strike = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(STRIKE_BOAT)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let stacks = vec![UnitStack::new(red, strike, 1), UnitStack::new(blue, sub, 1)];
        let mut hits = CombatHits::default();
        add_unit_hits(&mut hits, UnitId::new(STRIKE_BOAT), 1);
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, sub, 1)]),
        );

        validate(&stacks, red, &hits, &casualties, BattleSide::Defender).unwrap();
    }

    const INFANTRY: u16 = 0;
    const ARTILLERY: u16 = 1;

    fn support_battle_config() -> EngineGameConfig {
        EngineGameConfig::from_parts(
            "support",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_INFANTRY.unit.clone(), UNIT_ARTILLERY.unit.clone()],
            vec![Territory::land(2, BLUE)],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("support battle ruleset")
    }

    #[test]
    fn artillery_supports_one_infantry_on_attack() {
        let game_config = support_battle_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let infantry = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(INFANTRY)));
        let artillery = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(ARTILLERY)));
        let stacks = vec![
            UnitStack::new(red, infantry, 3),
            UnitStack::new(red, artillery, 1),
            UnitStack::new(blue, infantry, 1),
        ];
        let side: Vec<_> = stacks.filter_units(BattleSide::attacking(red)).collect();
        let segments = support_roll_segments(&side, &stacks, red, BattleSide::Attacker);

        assert_eq!(segments[0], vec![(1, 1)]);
        assert!(segments[1].is_empty());
    }

    #[test]
    fn support_does_not_apply_on_defense() {
        let game_config = support_battle_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let infantry = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(INFANTRY)));
        let artillery = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(ARTILLERY)));
        let stacks = vec![
            UnitStack::new(red, infantry, 1),
            UnitStack::new(blue, infantry, 3),
            UnitStack::new(blue, artillery, 1),
        ];
        let side: Vec<_> = stacks.filter_units(BattleSide::defending(red)).collect();
        let segments = support_roll_segments(&side, &stacks, red, BattleSide::Defender);

        assert!(segments.iter().all(|seg| seg.is_empty()));
    }

    #[test]
    fn two_artillery_support_two_infantry() {
        let game_config = support_battle_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let infantry = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(INFANTRY)));
        let artillery = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(ARTILLERY)));
        let stacks = vec![
            UnitStack::new(red, infantry, 5),
            UnitStack::new(red, artillery, 2),
            UnitStack::new(blue, infantry, 1),
        ];
        let side: Vec<_> = stacks.filter_units(BattleSide::attacking(red)).collect();
        let segments = support_roll_segments(&side, &stacks, red, BattleSide::Attacker);

        assert_eq!(segments[0], vec![(2, 1)]);
        assert!(segments[1].is_empty());
    }

    #[test]
    fn aa_1942_artillery_declares_support() {
        let game_config = crate::domain::api::game_config::EngineGameConfig::from_json_with_strings(
            include_str!("../../../../config/components/1942/base.json"),
            include_str!("../../../../config/strings/aa_1942.en.json"),
        )
        .expect("aa_1942");
        let artillery = UnitDef::expect_from_wire(&game_config.catalogs, &(UnitId::new(1)));
        assert!(artillery.has_ability(UnitAbility::support(
            crate::domain::api::openapi_gen::UnitAbilitySupportStat::Attack,
            1,
            1,
            UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![0] }),
        )));
    }

    fn sustain_sea_config() -> EngineGameConfig {
        EngineGameConfig::from_parts(
            "sustain-sea",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_BATTLESHIP.unit.clone(), UNIT_DESTROYER.unit.clone()],
            vec![Territory::sea()],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("sustain sea ruleset")
    }

    #[test]
    fn damage_intent_accepts_one_hit_on_undamaged_battleship() {
        let game_config = sustain_sea_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let battleship = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let stacks = vec![UnitStack::new(red, battleship, 1), UnitStack::new(blue, battleship, 1)];
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, battleship, 1)]),
        );
        validate(&stacks, red, &hits_any(1), &casualties, BattleSide::Defender).unwrap();
    }

    #[test]
    fn damage_intent_rejects_when_second_hit_still_absorbable() {
        let game_config = sustain_sea_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let battleship = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let stacks = vec![UnitStack::new(red, battleship, 1), UnitStack::new(blue, battleship, 1)];
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, battleship, 1)]),
        );
        let err = validate(&stacks, red, &hits_any(2), &casualties, BattleSide::Defender).unwrap_err();
        assert_eq!(err, CombatError::BadCasualties);
    }

    #[test]
    fn destroy_undamaged_intent_costs_two_hits() {
        let game_config = sustain_sea_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let battleship = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let stacks = vec![UnitStack::new(red, battleship, 1), UnitStack::new(blue, battleship, 1)];
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, battleship, 1).with_sustain_damage(true)]),
        );
        validate(&stacks, red, &hits_any(2), &casualties, BattleSide::Defender).unwrap();
    }

    #[test]
    fn destroy_damaged_battleship_costs_one_hit() {
        let game_config = sustain_sea_config();
        let catalogs = &game_config.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let battleship = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let stacks = vec![
            UnitStack::new(red, battleship, 1),
            UnitStack::new(blue, battleship, 1).with_sustain_damage(true),
        ];
        let casualties = crate::domain::LayeredUnitStacks::from_layer(
            crate::domain::stack::BoardLayer::Default,
            UnitStacks::from_vec(vec![UnitStack::new(blue, battleship, 1).with_sustain_damage(true)]),
        );
        validate(&stacks, red, &hits_any(1), &casualties, BattleSide::Defender).unwrap();
    }

    #[test]
    fn undamaged_battleship_absorb_capacity_is_two() {
        let game_config = sustain_sea_config();
        let catalogs = &game_config.catalogs;
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let battleship = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let undamaged = UnitStack::new(blue, battleship, 1);
        let damaged = undamaged.with_sustain_damage(true);
        assert_eq!(undamaged.absorb_capacity(), 2);
        assert_eq!(damaged.absorb_capacity(), 1);
    }

    #[test]
    fn apply_casualty_damages_then_destroys_battleship() {
        use crate::domain::active_battle::ActiveBattle;
        use crate::domain::catalog::{TerritoryDef, TerritoryId};
        use crate::domain::combat::BattleKind;
        use crate::domain::stack::BoardLayer;
        use crate::domain::stack::LayeredUnitStacks;
        use crate::domain::state::GameState;

        let game_config = sustain_sea_config();
        let catalogs = &game_config.catalogs;
        let mut state = GameState::from_game_config(catalogs, &game_config.ruleset());
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let battleship = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let sea = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(0)));

        state.board.add_stack(sea, UnitStack::new(red, battleship, 1)).unwrap();
        state.board.add_stack(sea, UnitStack::new(blue, battleship, 1)).unwrap();
        let mut battle = ActiveBattle::new(sea, BattleKind::Regular, blue, None);
        battle.attacker_hits = hits_any(1);
        state.active_battle = Some(battle);

        let damage = LayeredUnitStacks::from_layer(BoardLayer::Default, UnitStacks::single(UnitStack::new(blue, battleship, 1)));
        let damage = crate::action::combat::ValidatedCasualties::new(damage);
        let stacks = state.active_battle_stacks_owned().unwrap();
        let current = state.current_power();
        {
            let battle = state.active_battle.as_mut().unwrap();
            crate::action::combat::casualties::apply(&mut state.board, battle, current, &stacks, &damage, BattleSide::Defender).unwrap();
        }

        let after_damage: Vec<_> = state.board.stacks_in(sea.id).iter().filter(|s| s.power.id == blue.id).cloned().collect();
        assert_eq!(after_damage.len(), 1);
        assert_eq!(after_damage[0].abilities.sustain_damage, Some(true));
        assert_eq!(after_damage[0].count, 1);

        state.active_battle.as_mut().unwrap().attacker_hits = hits_any(1);
        let destroy = LayeredUnitStacks::from_layer(
            BoardLayer::Default,
            UnitStacks::single(UnitStack::new(blue, battleship, 1).with_sustain_damage(true)),
        );
        let destroy = crate::action::combat::ValidatedCasualties::new(destroy);
        let stacks = state.active_battle_stacks_owned().unwrap();
        let current = state.current_power();
        {
            let battle = state.active_battle.as_mut().unwrap();
            crate::action::combat::casualties::apply(&mut state.board, battle, current, &stacks, &destroy, BattleSide::Defender).unwrap();
        }

        assert!(!state.board.stacks_in(sea.id).iter().any(|s| s.power.id == blue.id));
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;
