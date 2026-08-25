use std::collections::BTreeMap;

use crate::ids::{PowerId, TerritoryId, UnitTypeId};
use crate::ruleset::{Ruleset, ValidateError};
use crate::setup::{UnitStack, UnitStacks};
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
    /// Units temporarily removed from the territory while submerged.
    pub submerged: UnitStacks,
}

impl ActiveBattle {
    pub fn new(territory: TerritoryId) -> Self {
        Self {
            territory,
            round: 1,
            attacker_hits: CombatHits::default(),
            defender_hits: CombatHits::default(),
            submerged: UnitStacks::new(),
        }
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

pub fn side_has_asw(
    ruleset: &Ruleset,
    stacks: &[UnitStack],
    is_attacker_side: bool,
    attacker_power: PowerId,
) -> Result<bool, NextPhaseError> {
    for stack in stacks {
        let on_attacker = stack.power() == attacker_power;
        if on_attacker != is_attacker_side {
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
    stacks: &[UnitStack],
    for_attacker_side: bool,
    attacker_power: PowerId,
) -> Result<bool, NextPhaseError> {
    side_has_asw(ruleset, stacks, !for_attacker_side, attacker_power)
}

/// Eligible submersible counts for the attacker (`current_power`), keyed by unit type.
pub fn eligible_attacker_submerge(
    ruleset: &Ruleset,
    stacks: &[UnitStack],
    attacker_power: PowerId,
) -> Result<BTreeMap<UnitTypeId, u16>, NextPhaseError> {
    if enemy_has_asw(ruleset, stacks, true, attacker_power)? {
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
        let count = stack.count();
        *out.entry(stack.unit_type()).or_insert(0) += count;
    }
    Ok(out)
}

/// Eligible submersible counts for defending powers, keyed by (power, unit type).
pub fn eligible_defender_submerge(
    ruleset: &Ruleset,
    stacks: &[UnitStack],
    attacker_power: PowerId,
) -> Result<BTreeMap<(PowerId, UnitTypeId), u16>, NextPhaseError> {
    if enemy_has_asw(ruleset, stacks, false, attacker_power)? {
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
        let count = stack.count();
        *out.entry((stack.power(), stack.unit_type())).or_insert(0) += count;
    }
    Ok(out)
}

fn rolls_in_first_strike(unit: &UnitType) -> bool {
    unit.abilities.contains(&UnitAbility::FirstStrike)
}

fn rolls_in_general(unit: &UnitType) -> bool {
    !unit.abilities.contains(&UnitAbility::FirstStrike)
        && !unit.abilities.contains(&UnitAbility::AntiAircraft)
}

fn is_aaa(unit: &UnitType) -> bool {
    unit.abilities.contains(&UnitAbility::AntiAircraft)
}

/// Stacks whose unit types roll during the first-strike phase.
pub fn first_strike_stacks(
    ruleset: &Ruleset,
    stacks: &[UnitStack],
) -> Result<UnitStacks, NextPhaseError> {
    let mut out = UnitStacks::new();
    for stack in stacks {
        let unit = ruleset.unit_type(stack.unit_type()).map_err(catalog_err)?;
        if rolls_in_first_strike(unit) {
            out.push(stack.clone());
        }
    }
    Ok(out)
}

/// Stacks whose unit types roll during general combat (excludes FirstStrike and AAA).
pub fn general_combat_stacks(
    ruleset: &Ruleset,
    stacks: &[UnitStack],
) -> Result<UnitStacks, NextPhaseError> {
    let mut out = UnitStacks::new();
    for stack in stacks {
        let unit = ruleset.unit_type(stack.unit_type()).map_err(catalog_err)?;
        if rolls_in_general(unit) {
            out.push(stack.clone());
        }
    }
    Ok(out)
}

/// True when defending AAA can fire: round 1, AAA present, and attacking air present.
pub fn aaa_can_fire(
    ruleset: &Ruleset,
    stacks: &[UnitStack],
    attacker_power: PowerId,
    round: u16,
) -> Result<bool, NextPhaseError> {
    if round != 1 {
        return Ok(false);
    }
    Ok(count_defender_aaa(ruleset, stacks, attacker_power)? > 0
        && count_attacking_air(ruleset, stacks, attacker_power)? > 0)
}

fn count_attacking_air(
    ruleset: &Ruleset,
    stacks: &[UnitStack],
    attacker_power: PowerId,
) -> Result<u16, NextPhaseError> {
    let mut total = 0u16;
    for stack in stacks {
        if stack.power() != attacker_power {
            continue;
        }
        let unit = ruleset.unit_type(stack.unit_type()).map_err(catalog_err)?;
        if unit.domain == UnitDomain::Air {
            total = total.saturating_add(stack.count());
        }
    }
    Ok(total)
}

fn count_defender_aaa(
    ruleset: &Ruleset,
    stacks: &[UnitStack],
    attacker_power: PowerId,
) -> Result<u16, NextPhaseError> {
    let attacker = ruleset.power(attacker_power).map_err(catalog_err)?;
    let mut total = 0u16;
    for stack in stacks {
        if stack.power() == attacker_power {
            continue;
        }
        let other = ruleset.power(stack.power()).map_err(catalog_err)?;
        if other.alliance == attacker.alliance {
            continue;
        }
        let unit = ruleset.unit_type(stack.unit_type()).map_err(catalog_err)?;
        if is_aaa(unit) {
            total = total.saturating_add(stack.count());
        }
    }
    Ok(total)
}

/// AAA opening fire: each gun rolls up to 3 dice, total dice capped by attacking air.
///
/// Hits are recorded as defender hits (against the attacker) and must be assigned to air units.
pub fn roll_aaa(
    ruleset: &Ruleset,
    stacks: &[UnitStack],
    seed: &mut u64,
    attacker_power: PowerId,
) -> Result<CombatHits, NextPhaseError> {
    let attacker = ruleset.power(attacker_power).map_err(catalog_err)?;
    let mut air_budget = count_attacking_air(ruleset, stacks, attacker_power)?;
    let mut hits = CombatHits::default();

    for stack in stacks {
        if stack.power() == attacker_power {
            continue;
        }
        let other = ruleset.power(stack.power()).map_err(catalog_err)?;
        if other.alliance == attacker.alliance {
            continue;
        }
        let unit = ruleset.unit_type(stack.unit_type()).map_err(catalog_err)?;
        if !is_aaa(unit) {
            continue;
        }
        let threshold = unit.stats.defense;
        for _ in 0..stack.count() {
            if air_budget == 0 {
                break;
            }
            let dice = (3u16).min(air_budget);
            air_budget -= dice;
            for _ in 0..dice {
                if roll_d6(seed) <= threshold {
                    add_hit(&mut hits, stack.unit_type());
                }
            }
        }
        if air_budget == 0 {
            break;
        }
    }
    Ok(hits)
}

fn add_hit(hits: &mut CombatHits, unit_type: UnitTypeId) {
    *hits.by_firer.entry(unit_type).or_insert(0) += 1;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BattleSide {
    Attacker,
    Defender,
}

pub fn roll_side(
    ruleset: &Ruleset,
    stacks: &[UnitStack],
    seed: &mut u64,
    attacker_power: PowerId,
    side: BattleSide,
) -> Result<CombatHits, NextPhaseError> {
    let mut hits = CombatHits::default();
    let attacker = ruleset.power(attacker_power).map_err(catalog_err)?;

    for stack in stacks {
        let on_attacker = stack.power() == attacker_power;
        if side == BattleSide::Attacker {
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
        let count = stack.count();
        let threshold = match side {
            BattleSide::Attacker => unit.stats.attack,
            BattleSide::Defender => unit.stats.defense,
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
fn expand_defender_casualties(casualties: &[UnitStack]) -> Vec<(PowerId, UnitTypeId)> {
    let mut slots = Vec::new();
    for stack in casualties {
        for _ in 0..stack.count() {
            slots.push((stack.power(), stack.unit_type()));
        }
    }
    slots
}

fn expand_attacker_casualties(casualties: &[UnitStack]) -> Vec<UnitTypeId> {
    let mut slots = Vec::new();
    for stack in casualties {
        for _ in 0..stack.count() {
            slots.push(stack.unit_type());
        }
    }
    slots
}

fn count_by_key(stacks: &[UnitStack], power: PowerId, unit_type: UnitTypeId) -> u16 {
    stacks
        .iter()
        .filter(|s| s.power() == power && s.unit_type() == unit_type)
        .map(|s| s.count())
        .sum()
}

/// Validate and confirm defender casualties can be assigned to attacker hits.
pub fn validate_defender_casualties(
    ruleset: &Ruleset,
    stacks: &[UnitStack],
    attacker_power: PowerId,
    hits: &CombatHits,
    casualties: &[UnitStack],
) -> Result<(), NextPhaseError> {
    let slots = expand_defender_casualties(casualties);
    if slots.len() as u16 != hits.total() {
        return Err(NextPhaseError::BadCasualties);
    }

    // Availability check
    let mut needed: BTreeMap<(PowerId, UnitTypeId), u16> = BTreeMap::new();
    for stack in casualties {
        *needed
            .entry((stack.power(), stack.unit_type()))
            .or_insert(0) += stack.count();
    }
    for ((power, unit_type), need) in &needed {
        let have = count_by_key(stacks, *power, *unit_type);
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

    let firer_has_asw = side_has_asw(ruleset, stacks, true, attacker_power)?;
    assign_hits_to_defender_slots(ruleset, hits, &slots, firer_has_asw)
}

pub fn validate_attacker_casualties(
    ruleset: &Ruleset,
    stacks: &[UnitStack],
    attacker_power: PowerId,
    hits: &CombatHits,
    casualties: &[UnitStack],
) -> Result<(), NextPhaseError> {
    let slots = expand_attacker_casualties(casualties);
    if slots.len() as u16 != hits.total() {
        return Err(NextPhaseError::BadCasualties);
    }

    let mut needed: BTreeMap<UnitTypeId, u16> = BTreeMap::new();
    for stack in casualties {
        if stack.power() != attacker_power {
            return Err(NextPhaseError::BadCasualties);
        }
        *needed.entry(stack.unit_type()).or_insert(0) += stack.count();
    }
    for (unit_type, need) in &needed {
        let have = count_by_key(stacks, attacker_power, *unit_type);
        if *need > have {
            return Err(NextPhaseError::BadCasualties);
        }
    }

    let firer_has_asw = side_has_asw(ruleset, stacks, false, attacker_power)?;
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
    selection: &[UnitStack],
    attacker_power: PowerId,
) -> Result<(), NextPhaseError> {
    let mut requested: BTreeMap<UnitTypeId, u16> = BTreeMap::new();
    for stack in selection {
        if stack.power() != attacker_power {
            return Err(NextPhaseError::InvalidSubmerge);
        }
        *requested.entry(stack.unit_type()).or_insert(0) += stack.count();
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
    selection: &[UnitStack],
) -> Result<(), NextPhaseError> {
    let mut requested: BTreeMap<(PowerId, UnitTypeId), u16> = BTreeMap::new();
    for stack in selection {
        *requested
            .entry((stack.power(), stack.unit_type()))
            .or_insert(0) += stack.count();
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
        return Ok(true);
    }
    Ok(false)
}
