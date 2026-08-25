use std::collections::BTreeMap;

use crate::ids::{PowerId, TerritoryId, UnitTypeId};
use crate::ruleset::{Ruleset, ValidateError};
use crate::setup::UnitStack;
use crate::turn::NextPhaseError;
use crate::unit::{HitConstraint, UnitAbility, UnitDomain, UnitType};

fn catalog_err(err: ValidateError) -> NextPhaseError {
    match err {
        ValidateError::UnknownPower(id) => NextPhaseError::UnknownPower(id),
        ValidateError::UnknownUnitType(id) => NextPhaseError::UnknownUnitType(id),
        ValidateError::UnknownTerritory(id) => NextPhaseError::UnknownTerritory(id),
        other => unreachable!("unexpected catalog lookup error: {other}"),
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CombatHits {
    pub by_firer: BTreeMap<UnitTypeId, u16>,
}

impl CombatHits {
    pub fn total(&self) -> u16 {
        self.by_firer.values().copied().sum()
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    pub fn clear(&mut self) {
        self.by_firer.clear();
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveBattle {
    pub territory: TerritoryId,
    pub round: u16,
    pub attacker_hits: CombatHits,
    pub defender_hits: CombatHits,
    pub submerged: BTreeMap<(PowerId, UnitTypeId), u16>,
}

impl ActiveBattle {
    pub fn new(territory: TerritoryId) -> Self {
        Self {
            territory,
            round: 1,
            attacker_hits: CombatHits::default(),
            defender_hits: CombatHits::default(),
            submerged: BTreeMap::new(),
        }
    }

    pub fn submerged_count(&self, power: PowerId, unit_type: UnitTypeId) -> u16 {
        self.submerged
            .get(&(power, unit_type))
            .copied()
            .unwrap_or(0)
    }
}

/// Deterministic LCG; advances `seed` and returns the next u32.
pub fn next_u32(seed: &mut u64) -> u32 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1);
    (*seed >> 32) as u32
}

pub fn roll_d6(seed: &mut u64) -> u8 {
    (next_u32(seed) % 6) as u8 + 1
}

pub fn can_hit(firer: &UnitType, target: &UnitType, firer_side_has_asw: bool) -> bool {
    let constraint = if firer_side_has_asw && firer.hit_constraint == HitConstraint::NonSubmersible
    {
        HitConstraint::Any
    } else {
        firer.hit_constraint
    };
    match constraint {
        HitConstraint::Any => true,
        HitConstraint::Air => target.domain == UnitDomain::Air,
        HitConstraint::Sea => target.domain == UnitDomain::Sea,
        HitConstraint::NonSubmersible => !target.abilities.contains(&UnitAbility::Submersible),
    }
}

pub fn participating_count(
    battle: &ActiveBattle,
    stack: &UnitStack,
) -> u16 {
    let submerged = battle.submerged_count(stack.power(), stack.unit_type());
    stack.count().saturating_sub(submerged)
}

pub fn side_has_asw(
    ruleset: &Ruleset,
    battle: &ActiveBattle,
    stacks: &[UnitStack],
    is_attacker_side: bool,
    attacker_power: PowerId,
) -> Result<bool, NextPhaseError> {
    for stack in stacks.iter().filter(|s| s.territory() == battle.territory) {
        let on_attacker = stack.power() == attacker_power;
        if on_attacker != is_attacker_side {
            continue;
        }
        if participating_count(battle, stack) == 0 {
            continue;
        }
        let unit = ruleset.unit_type(stack.unit_type()).map_err(catalog_err)?;
        if unit.abilities.contains(&UnitAbility::AntiSubmarine) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn enemy_has_asw(
    ruleset: &Ruleset,
    battle: &ActiveBattle,
    stacks: &[UnitStack],
    for_attacker_side: bool,
    attacker_power: PowerId,
) -> Result<bool, NextPhaseError> {
    side_has_asw(ruleset, battle, stacks, !for_attacker_side, attacker_power)
}

/// Eligible submersible counts for the attacker (`current_power`), keyed by unit type.
pub fn eligible_attacker_submerge(
    ruleset: &Ruleset,
    battle: &ActiveBattle,
    stacks: &[UnitStack],
    attacker_power: PowerId,
) -> Result<BTreeMap<UnitTypeId, u16>, NextPhaseError> {
    if enemy_has_asw(ruleset, battle, stacks, true, attacker_power)? {
        return Ok(BTreeMap::new());
    }
    let mut out = BTreeMap::new();
    for stack in stacks.iter().filter(|s| s.territory() == battle.territory) {
        if stack.power() != attacker_power {
            continue;
        }
        let unit = ruleset.unit_type(stack.unit_type()).map_err(catalog_err)?;
        if !unit.abilities.contains(&UnitAbility::Submersible) {
            continue;
        }
        let count = participating_count(battle, stack);
        if count > 0 {
            *out.entry(stack.unit_type()).or_insert(0) += count;
        }
    }
    Ok(out)
}

/// Eligible submersible counts for defending powers, keyed by (power, unit type).
pub fn eligible_defender_submerge(
    ruleset: &Ruleset,
    battle: &ActiveBattle,
    stacks: &[UnitStack],
    attacker_power: PowerId,
) -> Result<BTreeMap<(PowerId, UnitTypeId), u16>, NextPhaseError> {
    if enemy_has_asw(ruleset, battle, stacks, false, attacker_power)? {
        return Ok(BTreeMap::new());
    }
    let attacker = ruleset.power(attacker_power).map_err(catalog_err)?;
    let mut out = BTreeMap::new();
    for stack in stacks.iter().filter(|s| s.territory() == battle.territory) {
        if stack.power() == attacker_power {
            continue;
        }
        let other = ruleset.power(stack.power()).map_err(catalog_err)?;
        if other.alliance == attacker.alliance {
            continue;
        }
        let unit = ruleset.unit_type(stack.unit_type()).map_err(catalog_err)?;
        if !unit.abilities.contains(&UnitAbility::Submersible) {
            continue;
        }
        let count = participating_count(battle, stack);
        if count > 0 {
            *out.entry((stack.power(), stack.unit_type())).or_insert(0) += count;
        }
    }
    Ok(out)
}

fn rolls_in_first_strike(unit: &UnitType, round: u16) -> bool {
    if !unit.abilities.contains(&UnitAbility::FirstStrike) {
        return false;
    }
    if unit.abilities.contains(&UnitAbility::AntiAircraft) && round != 1 {
        return false;
    }
    true
}

fn rolls_in_general(unit: &UnitType) -> bool {
    !unit.abilities.contains(&UnitAbility::FirstStrike)
}

fn add_hit(hits: &mut CombatHits, unit_type: UnitTypeId) {
    *hits.by_firer.entry(unit_type).or_insert(0) += 1;
}

pub fn roll_side(
    ruleset: &Ruleset,
    battle: &ActiveBattle,
    stacks: &[UnitStack],
    seed: &mut u64,
    attacker_power: PowerId,
    roll_attackers: bool,
    first_strike: bool,
) -> Result<CombatHits, NextPhaseError> {
    let mut hits = CombatHits::default();
    let attacker = ruleset.power(attacker_power).map_err(catalog_err)?;

    for stack in stacks.iter().filter(|s| s.territory() == battle.territory) {
        let on_attacker = stack.power() == attacker_power;
        if roll_attackers {
            if !on_attacker {
                continue;
            }
        } else {
            if on_attacker {
                continue;
            }
            let other = ruleset.power(stack.power()).map_err(catalog_err)?;
            if other.alliance == attacker.alliance {
                continue;
            }
        }

        let unit = ruleset.unit_type(stack.unit_type()).map_err(catalog_err)?;
        let eligible = if first_strike {
            rolls_in_first_strike(unit, battle.round)
        } else {
            rolls_in_general(unit)
        };
        if !eligible {
            continue;
        }

        let count = participating_count(battle, stack);
        let threshold = if roll_attackers {
            unit.stats.attack
        } else {
            unit.stats.defense
        };
        for _ in 0..count {
            if roll_d6(seed) <= threshold {
                add_hit(&mut hits, stack.unit_type());
            }
        }
    }
    Ok(hits)
}

/// Expand casualty selections into individual (power, unit_type) slots.
fn expand_defender_casualties(
    casualties: &[(PowerId, UnitTypeId, u16)],
) -> Vec<(PowerId, UnitTypeId)> {
    let mut slots = Vec::new();
    for &(power, unit_type, count) in casualties {
        for _ in 0..count {
            slots.push((power, unit_type));
        }
    }
    slots
}

fn expand_attacker_casualties(casualties: &[(UnitTypeId, u16)]) -> Vec<UnitTypeId> {
    let mut slots = Vec::new();
    for &(unit_type, count) in casualties {
        for _ in 0..count {
            slots.push(unit_type);
        }
    }
    slots
}

fn participating_by_key(
    battle: &ActiveBattle,
    stacks: &[UnitStack],
    territory: TerritoryId,
    power: PowerId,
    unit_type: UnitTypeId,
) -> u16 {
    stacks
        .iter()
        .filter(|s| {
            s.territory() == territory && s.power() == power && s.unit_type() == unit_type
        })
        .map(|s| participating_count(battle, s))
        .sum()
}

/// Validate and confirm defender casualties can be assigned to attacker hits.
///
/// TODO: units with `UnitAbility::Transport` must be selected as casualties only after all
/// other eligible non-transport units on that side are gone (transports are last available).
pub fn validate_defender_casualties(
    ruleset: &Ruleset,
    battle: &ActiveBattle,
    stacks: &[UnitStack],
    attacker_power: PowerId,
    hits: &CombatHits,
    casualties: &[(PowerId, UnitTypeId, u16)],
) -> Result<(), NextPhaseError> {
    let slots = expand_defender_casualties(casualties);
    if slots.len() as u16 != hits.total() {
        return Err(NextPhaseError::BadCasualties);
    }

    // Availability check
    let mut needed: BTreeMap<(PowerId, UnitTypeId), u16> = BTreeMap::new();
    for &(power, unit_type, count) in casualties {
        *needed.entry((power, unit_type)).or_insert(0) += count;
    }
    for ((power, unit_type), need) in &needed {
        let have =
            participating_by_key(battle, stacks, battle.territory, *power, *unit_type);
        if *need > have {
            return Err(NextPhaseError::BadCasualties);
        }
        // Must be a defending (hostile) stack
        if *power == attacker_power {
            return Err(NextPhaseError::BadCasualties);
        }
        let attacker = ruleset.power(attacker_power).map_err(catalog_err)?;
        let other = ruleset.power(*power).map_err(catalog_err)?;
        if other.alliance == attacker.alliance {
            return Err(NextPhaseError::BadCasualties);
        }
    }

    let firer_has_asw = side_has_asw(ruleset, battle, stacks, true, attacker_power)?;
    assign_hits_to_defender_slots(ruleset, hits, &slots, firer_has_asw)
}

pub fn validate_attacker_casualties(
    ruleset: &Ruleset,
    battle: &ActiveBattle,
    stacks: &[UnitStack],
    attacker_power: PowerId,
    hits: &CombatHits,
    casualties: &[(UnitTypeId, u16)],
) -> Result<(), NextPhaseError> {
    // TODO: same transport-last rule as defender casualties (see validate_defender_casualties).
    let slots = expand_attacker_casualties(casualties);
    if slots.len() as u16 != hits.total() {
        return Err(NextPhaseError::BadCasualties);
    }

    let mut needed: BTreeMap<UnitTypeId, u16> = BTreeMap::new();
    for &(unit_type, count) in casualties {
        *needed.entry(unit_type).or_insert(0) += count;
    }
    for (unit_type, need) in &needed {
        let have =
            participating_by_key(battle, stacks, battle.territory, attacker_power, *unit_type);
        if *need > have {
            return Err(NextPhaseError::BadCasualties);
        }
    }

    let firer_has_asw = side_has_asw(ruleset, battle, stacks, false, attacker_power)?;
    assign_hits_to_attacker_slots(ruleset, hits, &slots, firer_has_asw)
}

fn assign_hits_to_defender_slots(
    ruleset: &Ruleset,
    hits: &CombatHits,
    slots: &[(PowerId, UnitTypeId)],
    firer_has_asw: bool,
) -> Result<(), NextPhaseError> {
    // Greedy: most constrained firers first
    let mut remaining_hits: Vec<UnitTypeId> = Vec::new();
    for (&firer, &count) in &hits.by_firer {
        for _ in 0..count {
            remaining_hits.push(firer);
        }
    }
    remaining_hits.sort_by_key(|&firer| {
        let unit = ruleset.unit_type(firer).ok();
        match unit.map(|u| u.hit_constraint) {
            Some(HitConstraint::Air) | Some(HitConstraint::Sea) => 0u8,
            Some(HitConstraint::NonSubmersible) => 1,
            _ => 2,
        }
    });

    let mut remaining_slots: Vec<(PowerId, UnitTypeId)> = slots.to_vec();
    for firer_id in remaining_hits {
        let firer = ruleset.unit_type(firer_id).map_err(catalog_err)?;
        let idx = remaining_slots.iter().position(|&(_, target_id)| {
            ruleset
                .unit_type(target_id)
                .map(|target| can_hit(firer, target, firer_has_asw))
                .unwrap_or(false)
        });
        match idx {
            Some(i) => {
                remaining_slots.swap_remove(i);
            }
            None => return Err(NextPhaseError::BadCasualties),
        }
    }
    Ok(())
}

fn assign_hits_to_attacker_slots(
    ruleset: &Ruleset,
    hits: &CombatHits,
    slots: &[UnitTypeId],
    firer_has_asw: bool,
) -> Result<(), NextPhaseError> {
    let mut remaining_hits: Vec<UnitTypeId> = Vec::new();
    for (&firer, &count) in &hits.by_firer {
        for _ in 0..count {
            remaining_hits.push(firer);
        }
    }
    remaining_hits.sort_by_key(|&firer| {
        let unit = ruleset.unit_type(firer).ok();
        match unit.map(|u| u.hit_constraint) {
            Some(HitConstraint::Air) | Some(HitConstraint::Sea) => 0u8,
            Some(HitConstraint::NonSubmersible) => 1,
            _ => 2,
        }
    });

    let mut remaining_slots: Vec<UnitTypeId> = slots.to_vec();
    for firer_id in remaining_hits {
        let firer = ruleset.unit_type(firer_id).map_err(catalog_err)?;
        let idx = remaining_slots.iter().position(|&target_id| {
            ruleset
                .unit_type(target_id)
                .map(|target| can_hit(firer, target, firer_has_asw))
                .unwrap_or(false)
        });
        match idx {
            Some(i) => {
                remaining_slots.swap_remove(i);
            }
            None => return Err(NextPhaseError::BadCasualties),
        }
    }
    Ok(())
}

pub fn validate_attacker_submerge(
    eligible: &BTreeMap<UnitTypeId, u16>,
    selection: &[(UnitTypeId, u16)],
) -> Result<(), NextPhaseError> {
    let mut requested: BTreeMap<UnitTypeId, u16> = BTreeMap::new();
    for &(unit_type, count) in selection {
        *requested.entry(unit_type).or_insert(0) += count;
    }
    for (unit_type, count) in &requested {
        let have = eligible.get(unit_type).copied().unwrap_or(0);
        if *count > have {
            return Err(NextPhaseError::InvalidSubmerge);
        }
    }
    Ok(())
}

pub fn validate_defender_submerge(
    eligible: &BTreeMap<(PowerId, UnitTypeId), u16>,
    selection: &[(PowerId, UnitTypeId, u16)],
) -> Result<(), NextPhaseError> {
    let mut requested: BTreeMap<(PowerId, UnitTypeId), u16> = BTreeMap::new();
    for &(power, unit_type, count) in selection {
        *requested.entry((power, unit_type)).or_insert(0) += count;
    }
    for (key, count) in &requested {
        let have = eligible.get(key).copied().unwrap_or(0);
        if *count > have {
            return Err(NextPhaseError::InvalidSubmerge);
        }
    }
    Ok(())
}

pub fn side_has_participating(
    ruleset: &Ruleset,
    battle: &ActiveBattle,
    stacks: &[UnitStack],
    attackers: bool,
    attacker_power: PowerId,
) -> Result<bool, NextPhaseError> {
    let attacker = ruleset.power(attacker_power).map_err(catalog_err)?;
    for stack in stacks.iter().filter(|s| s.territory() == battle.territory) {
        let on_attacker = stack.power() == attacker_power;
        if attackers {
            if !on_attacker {
                continue;
            }
        } else {
            if on_attacker {
                continue;
            }
            let other = ruleset.power(stack.power()).map_err(catalog_err)?;
            if other.alliance == attacker.alliance {
                continue;
            }
        }
        if participating_count(battle, stack) > 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::{Alliance, Power};
    use crate::ruleset::Ruleset;
    use crate::setup::UnitStack;
    use crate::territory::Territory;
    use crate::unit::{CombatStats, HitConstraint, UnitAbility, UnitDomain, UnitType};

    const AXIS: u16 = 0;
    const ALLIES: u16 = 1;
    const RED: u16 = 0;
    const BLUE: u16 = 1;
    const GREEN: u16 = 2;
    const SUB: u16 = 0;
    const DESTROYER: u16 = 1;
    const FIGHTER: u16 = 2;
    const AAA: u16 = 3;
    const INF: u16 = 4;
    const SEA: u16 = 0;
    const LAND: u16 = 1;

    fn naval_ruleset() -> Ruleset {
        Ruleset::from_catalogs(
            "naval",
            vec![
                Alliance::new("Axis"),
                Alliance::new("Allies"),
            ],
            vec![
                Power::new("Red", AXIS, 20),
                Power::new("Blue", ALLIES, 20),
                Power::new("Green", ALLIES, 20),
            ],
            vec![
                UnitType::new(
                    "Sub",
                    UnitDomain::Sea,
                    CombatStats::new(2, 1, 2, 6),
                    HitConstraint::Sea,
                    [UnitAbility::Submersible, UnitAbility::FirstStrike],
                ),
                UnitType::new(
                    "Destroyer",
                    UnitDomain::Sea,
                    CombatStats::new(2, 2, 2, 8),
                    HitConstraint::Any,
                    [UnitAbility::AntiSubmarine],
                ),
                UnitType::new(
                    "Fighter",
                    UnitDomain::Air,
                    CombatStats::new(3, 4, 4, 10),
                    HitConstraint::NonSubmersible,
                    [],
                ),
                UnitType::new(
                    "AAA",
                    UnitDomain::Land,
                    CombatStats::new(0, 1, 1, 5),
                    HitConstraint::Air,
                    [UnitAbility::FirstStrike, UnitAbility::AntiAircraft],
                ),
                UnitType::new(
                    "Infantry",
                    UnitDomain::Land,
                    CombatStats::new(1, 2, 1, 3),
                    HitConstraint::Any,
                    [],
                ),
            ],
            vec![Territory::sea("Ocean"), Territory::land("Shore", 2, BLUE)],
            vec![(SEA, LAND)],
            vec![],
        )
        .expect("naval ruleset")
    }

    #[test]
    fn can_hit_respects_constraints_and_asw_override() {
        let ruleset = naval_ruleset();
        let sub = ruleset.unit_type(UnitTypeId::new(SUB)).unwrap();
        let dd = ruleset.unit_type(UnitTypeId::new(DESTROYER)).unwrap();
        let fighter = ruleset.unit_type(UnitTypeId::new(FIGHTER)).unwrap();
        let aaa = ruleset.unit_type(UnitTypeId::new(AAA)).unwrap();
        let inf = ruleset.unit_type(UnitTypeId::new(INF)).unwrap();

        assert!(can_hit(sub, dd, false));
        assert!(!can_hit(sub, fighter, false));
        assert!(can_hit(aaa, fighter, false));
        assert!(!can_hit(aaa, inf, false));
        assert!(!can_hit(fighter, sub, false));
        assert!(can_hit(fighter, sub, true));
        assert!(can_hit(fighter, dd, false));
    }

    #[test]
    fn eligible_submerge_blocked_by_enemy_asw() {
        let ruleset = naval_ruleset();
        let battle = ActiveBattle::new(TerritoryId::new(SEA));
        let stacks = vec![
            UnitStack::new(SEA, RED, SUB, 2),
            UnitStack::new(SEA, BLUE, DESTROYER, 1),
        ];
        let eligible =
            eligible_attacker_submerge(&ruleset, &battle, &stacks, PowerId::new(RED)).unwrap();
        assert!(eligible.is_empty());
    }

    #[test]
    fn eligible_defender_submerge_distinguishes_allied_powers() {
        let ruleset = naval_ruleset();
        let battle = ActiveBattle::new(TerritoryId::new(SEA));
        let stacks = vec![
            UnitStack::new(SEA, RED, DESTROYER, 1), // no ASW wait - destroyer has ASW
        ];
        // With ASW present on attacker, defender cannot submerge.
        let eligible =
            eligible_defender_submerge(&ruleset, &battle, &stacks, PowerId::new(RED)).unwrap();
        assert!(eligible.is_empty());

        let stacks = vec![
            UnitStack::new(SEA, RED, FIGHTER, 1),
            UnitStack::new(SEA, BLUE, SUB, 1),
            UnitStack::new(SEA, GREEN, SUB, 2),
        ];
        let battle = ActiveBattle::new(TerritoryId::new(SEA));
        let eligible =
            eligible_defender_submerge(&ruleset, &battle, &stacks, PowerId::new(RED)).unwrap();
        assert_eq!(eligible.get(&(PowerId::new(BLUE), UnitTypeId::new(SUB))), Some(&1));
        assert_eq!(eligible.get(&(PowerId::new(GREEN), UnitTypeId::new(SUB))), Some(&2));
    }

    #[test]
    fn aaa_rolls_only_on_first_round_first_strike() {
        let ruleset = naval_ruleset();
        let mut battle = ActiveBattle::new(TerritoryId::new(LAND));
        battle.round = 1;
        let stacks = vec![
            UnitStack::new(LAND, RED, FIGHTER, 1),
            UnitStack::new(LAND, BLUE, AAA, 1),
        ];
        let mut seed = 1u64;
        // Force many rolls until we see that AAA can produce hits on round 1.
        let mut saw_hit = false;
        for _ in 0..40 {
            let hits = roll_side(
                &ruleset,
                &battle,
                &stacks,
                &mut seed,
                PowerId::new(RED),
                false,
                true,
            )
            .unwrap();
            if hits.total() > 0 {
                saw_hit = true;
                break;
            }
        }
        assert!(saw_hit, "AAA should be able to score FS hits on round 1");

        battle.round = 2;
        seed = 1;
        for _ in 0..40 {
            let hits = roll_side(
                &ruleset,
                &battle,
                &stacks,
                &mut seed,
                PowerId::new(RED),
                false,
                true,
            )
            .unwrap();
            assert_eq!(hits.total(), 0, "AAA must not fire on round 2");
        }
    }

    #[test]
    fn sea_hit_constraint_rejects_air_casualty() {
        let ruleset = naval_ruleset();
        let battle = ActiveBattle::new(TerritoryId::new(SEA));
        let stacks = vec![
            UnitStack::new(SEA, RED, SUB, 1),
            UnitStack::new(SEA, BLUE, FIGHTER, 1),
            UnitStack::new(SEA, BLUE, DESTROYER, 1),
        ];
        let mut hits = CombatHits::default();
        hits.by_firer.insert(UnitTypeId::new(SUB), 1);
        let err = validate_defender_casualties(
            &ruleset,
            &battle,
            &stacks,
            PowerId::new(RED),
            &hits,
            &[(PowerId::new(BLUE), UnitTypeId::new(FIGHTER), 1)],
        )
        .unwrap_err();
        assert_eq!(err, NextPhaseError::BadCasualties);

        validate_defender_casualties(
            &ruleset,
            &battle,
            &stacks,
            PowerId::new(RED),
            &hits,
            &[(PowerId::new(BLUE), UnitTypeId::new(DESTROYER), 1)],
        )
        .unwrap();
    }
}
