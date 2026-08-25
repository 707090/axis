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
    for stack in stacks {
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
    for stack in stacks {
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
    for stack in stacks {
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

    for stack in stacks {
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
    power: PowerId,
    unit_type: UnitTypeId,
) -> u16 {
    stacks
        .iter()
        .filter(|s| s.power() == power && s.unit_type() == unit_type)
        .map(|s| participating_count(battle, s))
        .sum()
}

/// Validate and confirm defender casualties can be assigned to attacker hits.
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
        let have = participating_by_key(battle, stacks, *power, *unit_type);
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
    let slots = expand_attacker_casualties(casualties);
    if slots.len() as u16 != hits.total() {
        return Err(NextPhaseError::BadCasualties);
    }

    let mut needed: BTreeMap<UnitTypeId, u16> = BTreeMap::new();
    for &(unit_type, count) in casualties {
        *needed.entry(unit_type).or_insert(0) += count;
    }
    for (unit_type, need) in &needed {
        let have = participating_by_key(battle, stacks, attacker_power, *unit_type);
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
    for stack in stacks {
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
