use std::collections::BTreeMap;

use crate::ids::{PowerId, TerritoryId, UnitId};
use crate::power::Power;
use crate::ruleset::Ruleset;
use crate::setup::{UnitStack, UnitStacks};
use crate::turn::NextPhaseError;
use crate::unit::{HitConstraint, UnitAbility, Unit, UnitDomain};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CombatHits {
    pub by_firer: BTreeMap<UnitId, u16>,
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
pub struct ActiveBattle<'a> {
    pub territory: TerritoryId,
    pub round: u16,
    pub attacker_hits: CombatHits,
    pub defender_hits: CombatHits,
    /// Units temporarily removed from the territory while submerged.
    pub submerged: UnitStacks<'a>,
}

impl<'a> ActiveBattle<'a> {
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

pub fn can_hit(firer: &Unit, target: &Unit, firer_side_has_asw: bool) -> bool {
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

pub fn side_has_asw<'a>(
    stacks: &[UnitStack<'a>],
    is_attacker_side: bool,
    attacker: &Power,
) -> bool {
    for stack in stacks {
        let on_attacker = std::ptr::eq(stack.power(), attacker);
        if on_attacker != is_attacker_side {
            continue;
        }
        if stack.unit().abilities.contains(&UnitAbility::AntiSubmarine) {
            return true;
        }
    }
    false
}

pub fn enemy_has_asw<'a>(
    stacks: &[UnitStack<'a>],
    for_attacker_side: bool,
    attacker: &Power,
) -> bool {
    side_has_asw(stacks, !for_attacker_side, attacker)
}

/// Eligible submersible counts for the attacker, keyed by unit type.
pub fn eligible_attacker_submerge<'a>(
    ruleset: &Ruleset,
    stacks: &[UnitStack<'a>],
    attacker: &Power,
) -> Result<BTreeMap<UnitId, u16>, NextPhaseError> {
    if enemy_has_asw(stacks, true, attacker) {
        return Ok(BTreeMap::new());
    }
    let mut out = BTreeMap::new();
    for stack in stacks {
        if !std::ptr::eq(stack.power(), attacker) {
            continue;
        }
        if !stack.unit().abilities.contains(&UnitAbility::Submersible) {
            continue;
        }
        let count = stack.count();
        *out.entry(ruleset.unit_id(stack.unit())).or_insert(0) += count;
    }
    Ok(out)
}

/// Eligible submersible counts for defending powers, keyed by (power, unit type).
pub fn eligible_defender_submerge<'a>(
    ruleset: &Ruleset,
    stacks: &[UnitStack<'a>],
    attacker: &Power,
) -> Result<BTreeMap<(PowerId, UnitId), u16>, NextPhaseError> {
    if enemy_has_asw(stacks, false, attacker) {
        return Ok(BTreeMap::new());
    }
    let mut out = BTreeMap::new();
    for stack in stacks {
        if std::ptr::eq(stack.power(), attacker) {
            continue;
        }
        if stack.power().alliance == attacker.alliance {
            continue;
        }
        if !stack.unit().abilities.contains(&UnitAbility::Submersible) {
            continue;
        }
        let count = stack.count();
        *out
            .entry((ruleset.power_id(stack.power()), ruleset.unit_id(stack.unit())))
            .or_insert(0) += count;
    }
    Ok(out)
}

fn rolls_in_first_strike(unit: &Unit) -> bool {
    unit.abilities.contains(&UnitAbility::FirstStrike)
}

fn rolls_in_general(unit: &Unit) -> bool {
    !unit.abilities.contains(&UnitAbility::FirstStrike)
        && !unit.abilities.contains(&UnitAbility::AntiAircraft)
}

fn is_aaa(unit: &Unit) -> bool {
    unit.abilities.contains(&UnitAbility::AntiAircraft)
}

/// Stacks whose unit types roll during the first-strike phase.
pub fn first_strike_stacks<'a>(stacks: &[UnitStack<'a>]) -> UnitStacks<'a> {
    let mut out = UnitStacks::new();
    for stack in stacks {
        if rolls_in_first_strike(stack.unit()) {
            out.push(stack.clone());
        }
    }
    out
}

/// Stacks whose unit types roll during general combat (excludes FirstStrike and AAA).
pub fn general_combat_stacks<'a>(stacks: &[UnitStack<'a>]) -> UnitStacks<'a> {
    let mut out = UnitStacks::new();
    for stack in stacks {
        if rolls_in_general(stack.unit()) {
            out.push(stack.clone());
        }
    }
    out
}

/// True when defending AAA can fire: round 1, AAA present, and attacking air present.
pub fn aaa_can_fire<'a>(
    stacks: &[UnitStack<'a>],
    attacker: &Power,
    round: u16,
) -> bool {
    if round != 1 {
        return false;
    }
    count_defender_aaa(stacks, attacker) > 0 && count_attacking_air(stacks, attacker) > 0
}

fn count_attacking_air<'a>(stacks: &[UnitStack<'a>], attacker: &Power) -> u16 {
    let mut total = 0u16;
    for stack in stacks {
        if !std::ptr::eq(stack.power(), attacker) {
            continue;
        }
        if stack.unit().domain == UnitDomain::Air {
            total = total.saturating_add(stack.count());
        }
    }
    total
}

fn count_defender_aaa<'a>(stacks: &[UnitStack<'a>], attacker: &Power) -> u16 {
    let mut total = 0u16;
    for stack in stacks {
        if std::ptr::eq(stack.power(), attacker) {
            continue;
        }
        if stack.power().alliance == attacker.alliance {
            continue;
        }
        if is_aaa(stack.unit()) {
            total = total.saturating_add(stack.count());
        }
    }
    total
}

/// AAA opening fire: each gun rolls up to 3 dice, total dice capped by attacking air.
///
/// Hits are recorded as defender hits (against the attacker) and must be assigned to air units.
pub fn roll_aaa<'a>(
    ruleset: &Ruleset,
    stacks: &[UnitStack<'a>],
    seed: &mut u64,
    attacker: &Power,
) -> CombatHits {
    let mut air_budget = count_attacking_air(stacks, attacker);
    let mut hits = CombatHits::default();

    for stack in stacks {
        if std::ptr::eq(stack.power(), attacker) {
            continue;
        }
        if stack.power().alliance == attacker.alliance {
            continue;
        }
        if !is_aaa(stack.unit()) {
            continue;
        }
        let threshold = stack.unit().stats.defense;
        for _ in 0..stack.count() {
            if air_budget == 0 {
                break;
            }
            let dice = (3u16).min(air_budget);
            air_budget -= dice;
            for _ in 0..dice {
                if roll_d6(seed) <= threshold {
                    add_hit(&mut hits, ruleset.unit_id(stack.unit()));
                }
            }
        }
        if air_budget == 0 {
            break;
        }
    }
    hits
}

fn add_hit(hits: &mut CombatHits, unit: UnitId) {
    *hits.by_firer.entry(unit).or_insert(0) += 1;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BattleSide {
    Attacker,
    Defender,
}

pub fn roll_side<'a>(
    ruleset: &Ruleset,
    stacks: &[UnitStack<'a>],
    seed: &mut u64,
    attacker: &Power,
    side: BattleSide,
) -> CombatHits {
    let mut hits = CombatHits::default();

    for stack in stacks {
        let on_attacker = std::ptr::eq(stack.power(), attacker);
        if side == BattleSide::Attacker {
            if !on_attacker {
                continue;
            }
        } else {
            if on_attacker {
                continue;
            }
            if stack.power().alliance == attacker.alliance {
                continue;
            }
        }

        let unit = stack.unit();
        let count = stack.count();
        let threshold = match side {
            BattleSide::Attacker => unit.stats.attack,
            BattleSide::Defender => unit.stats.defense,
        };
        let unit_id = ruleset.unit_id(unit);
        for _ in 0..count {
            if roll_d6(seed) <= threshold {
                add_hit(&mut hits, unit_id);
            }
        }
    }
    hits
}

fn expand_defender_casualties<'a>(
    ruleset: &Ruleset,
    casualties: &[UnitStack<'a>],
) -> Vec<(PowerId, UnitId)> {
    let mut slots = Vec::new();
    for stack in casualties {
        let power = ruleset.power_id(stack.power());
        let unit = ruleset.unit_id(stack.unit());
        for _ in 0..stack.count() {
            slots.push((power, unit));
        }
    }
    slots
}

fn expand_attacker_casualties<'a>(
    ruleset: &Ruleset,
    casualties: &[UnitStack<'a>],
) -> Vec<UnitId> {
    let mut slots = Vec::new();
    for stack in casualties {
        let unit = ruleset.unit_id(stack.unit());
        for _ in 0..stack.count() {
            slots.push(unit);
        }
    }
    slots
}

fn count_by_key<'a>(stacks: &[UnitStack<'a>], power: &Power, unit: &Unit) -> u16 {
    stacks
        .iter()
        .filter(|s| std::ptr::eq(s.power(), power) && std::ptr::eq(s.unit(), unit))
        .map(|s| s.count())
        .sum()
}

/// Validate and confirm defender casualties can be assigned to attacker hits.
pub fn validate_defender_casualties<'a>(
    ruleset: &Ruleset,
    stacks: &[UnitStack<'a>],
    attacker: &Power,
    hits: &CombatHits,
    casualties: &[UnitStack<'a>],
) -> Result<(), NextPhaseError> {
    let slots = expand_defender_casualties(ruleset, casualties);
    if slots.len() as u16 != hits.total() {
        return Err(NextPhaseError::BadCasualties);
    }

    let mut needed: BTreeMap<(PowerId, UnitId), u16> = BTreeMap::new();
    for stack in casualties {
        *needed
            .entry((ruleset.power_id(stack.power()), ruleset.unit_id(stack.unit())))
            .or_insert(0) += stack.count();
    }
    for ((power_id, unit_id), need) in &needed {
        let power = ruleset.power(*power_id).map_err(catalog_err)?;
        let unit = ruleset.unit(*unit_id).map_err(catalog_err)?;
        let have = count_by_key(stacks, power, unit);
        if *need > have {
            return Err(NextPhaseError::BadCasualties);
        }
        if std::ptr::eq(power, attacker) {
            return Err(NextPhaseError::BadCasualties);
        }
        if power.alliance == attacker.alliance {
            return Err(NextPhaseError::BadCasualties);
        }
    }

    let firer_has_asw = side_has_asw(stacks, true, attacker);
    assign_hits_to_defender_slots(ruleset, hits, &slots, firer_has_asw)
}

pub fn validate_attacker_casualties<'a>(
    ruleset: &Ruleset,
    stacks: &[UnitStack<'a>],
    attacker: &Power,
    hits: &CombatHits,
    casualties: &[UnitStack<'a>],
) -> Result<(), NextPhaseError> {
    let slots = expand_attacker_casualties(ruleset, casualties);
    if slots.len() as u16 != hits.total() {
        return Err(NextPhaseError::BadCasualties);
    }

    let mut needed: BTreeMap<UnitId, u16> = BTreeMap::new();
    for stack in casualties {
        if !std::ptr::eq(stack.power(), attacker) {
            return Err(NextPhaseError::BadCasualties);
        }
        *needed.entry(ruleset.unit_id(stack.unit())).or_insert(0) += stack.count();
    }
    for (unit_id, need) in &needed {
        let unit = ruleset.unit(*unit_id).map_err(catalog_err)?;
        let have = count_by_key(stacks, attacker, unit);
        if *need > have {
            return Err(NextPhaseError::BadCasualties);
        }
    }

    let firer_has_asw = side_has_asw(stacks, false, attacker);
    assign_hits_to_attacker_slots(ruleset, hits, &slots, firer_has_asw)
}

fn catalog_err(err: crate::ruleset::ValidateError) -> NextPhaseError {
    match err {
        crate::ruleset::ValidateError::UnknownPower(id) => NextPhaseError::UnknownPower(id),
        crate::ruleset::ValidateError::UnknownUnit(id) => NextPhaseError::UnknownUnit(id),
        crate::ruleset::ValidateError::UnknownTerritory(id) => NextPhaseError::UnknownTerritory(id),
        other => unreachable!("unexpected catalog lookup error: {other}"),
    }
}

fn assign_hits_to_defender_slots(
    ruleset: &Ruleset,
    hits: &CombatHits,
    slots: &[(PowerId, UnitId)],
    firer_has_asw: bool,
) -> Result<(), NextPhaseError> {
    let mut remaining_hits: Vec<UnitId> = Vec::new();
    for (&firer, &count) in &hits.by_firer {
        for _ in 0..count {
            remaining_hits.push(firer);
        }
    }
    remaining_hits.sort_by_key(|&firer| {
        let unit = ruleset.unit(firer).ok();
        match unit.map(|u| u.hit_constraint) {
            Some(HitConstraint::Air) | Some(HitConstraint::Sea) => 0u8,
            Some(HitConstraint::NonSubmersible) => 1,
            _ => 2,
        }
    });

    let mut remaining_slots: Vec<(PowerId, UnitId)> = slots.to_vec();
    for firer_id in remaining_hits {
        let firer = ruleset.unit(firer_id).map_err(catalog_err)?;
        let idx = remaining_slots.iter().position(|&(_, target_id)| {
            ruleset
                .unit(target_id)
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
    slots: &[UnitId],
    firer_has_asw: bool,
) -> Result<(), NextPhaseError> {
    let mut remaining_hits: Vec<UnitId> = Vec::new();
    for (&firer, &count) in &hits.by_firer {
        for _ in 0..count {
            remaining_hits.push(firer);
        }
    }
    remaining_hits.sort_by_key(|&firer| {
        let unit = ruleset.unit(firer).ok();
        match unit.map(|u| u.hit_constraint) {
            Some(HitConstraint::Air) | Some(HitConstraint::Sea) => 0u8,
            Some(HitConstraint::NonSubmersible) => 1,
            _ => 2,
        }
    });

    let mut remaining_slots: Vec<UnitId> = slots.to_vec();
    for firer_id in remaining_hits {
        let firer = ruleset.unit(firer_id).map_err(catalog_err)?;
        let idx = remaining_slots.iter().position(|&target_id| {
            ruleset
                .unit(target_id)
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

pub fn validate_attacker_submerge<'a>(
    ruleset: &Ruleset,
    eligible: &BTreeMap<UnitId, u16>,
    selection: &[UnitStack<'a>],
    attacker: &Power,
) -> Result<(), NextPhaseError> {
    let mut requested: BTreeMap<UnitId, u16> = BTreeMap::new();
    for stack in selection {
        if !std::ptr::eq(stack.power(), attacker) {
            return Err(NextPhaseError::InvalidSubmerge);
        }
        *requested.entry(ruleset.unit_id(stack.unit())).or_insert(0) += stack.count();
    }
    for (unit, count) in &requested {
        let have = eligible.get(unit).copied().unwrap_or(0);
        if *count > have {
            return Err(NextPhaseError::InvalidSubmerge);
        }
    }
    Ok(())
}

pub fn validate_defender_submerge<'a>(
    ruleset: &Ruleset,
    eligible: &BTreeMap<(PowerId, UnitId), u16>,
    selection: &[UnitStack<'a>],
) -> Result<(), NextPhaseError> {
    let mut requested: BTreeMap<(PowerId, UnitId), u16> = BTreeMap::new();
    for stack in selection {
        *requested
            .entry((ruleset.power_id(stack.power()), ruleset.unit_id(stack.unit())))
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

pub fn side_has_participating<'a>(
    stacks: &[UnitStack<'a>],
    attackers: bool,
    attacker: &Power,
) -> bool {
    for stack in stacks {
        let on_attacker = std::ptr::eq(stack.power(), attacker);
        if attackers {
            if !on_attacker {
                continue;
            }
        } else {
            if on_attacker {
                continue;
            }
            if stack.power().alliance == attacker.alliance {
                continue;
            }
        }
        return true;
    }
    false
}
