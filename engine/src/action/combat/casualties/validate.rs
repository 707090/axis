use crate::domain::api::openapi_gen::{UnitAbilityTag, UnitDomain};
use crate::domain::catalog::{PowerDef, UnitDef};
use crate::domain::combat::CombatError;
use crate::domain::combat::{BattleSide, CombatHits};
use crate::domain::stack::{BoardLayer, LayeredUnitStacks, UnitStack, UnitStacks};

use super::hits::assign_hits_allowing_overkill;
use super::query::eligible_casualties;

/// Take a casualty intent from `eligible`.
///
/// - Exact identity match → 1 hit per ship (damage undamaged, destroy damaged, or normal kill).
/// - Destroy intent (`sustain_damage: true`) with no damaged match → 2 hits per ship against undamaged.
fn take_casualty_intent<'a>(eligible: &mut UnitStacks<'a>, casualty: &UnitStack<'a>) -> Result<(UnitStack<'a>, u16), CombatError> {
    match eligible.take_unit(casualty) {
        Ok(taken) => Ok((taken, 1)),
        Err(_) if casualty.abilities.sustain_damage == Some(true) => {
            let undamaged = casualty.with_sustain_damage(false);
            let taken = eligible.take_unit(&undamaged).map_err(|_| CombatError::BadCasualties)?;
            Ok((taken, 2))
        }
        Err(_) => Err(CombatError::BadCasualties),
    }
}

/// Apply casualty intent to an eligible pool, leaving damaged ships when the intent was damage-only.
///
/// Returns hit slots (one [`UnitDef`] per hit cost) for assignment / overkill checks.
fn consume_casualty_intent<'a>(eligible: &mut UnitStacks<'a>, casualty: &UnitStack<'a>) -> Result<Vec<UnitDef<'a>>, CombatError> {
    let (taken, cost_per) = take_casualty_intent(eligible, casualty)?;
    let mut slots = Vec::with_capacity(taken.count as usize * cost_per as usize);
    for _ in 0..taken.count {
        for _ in 0..cost_per {
            slots.push(taken.unit);
        }
    }
    // Damaged ships remain on the board and can still absorb further hits this phase.
    if casualty.is_sustain_damage_intent() {
        eligible.merge(taken.with_sustain_damage(true));
    }
    Ok(slots)
}

fn expand_absorb_slots<'a>(stacks: &UnitStacks<'a>) -> Vec<UnitDef<'a>> {
    stacks
        .iter()
        .flat_map(|stack| {
            let per = stack.absorb_capacity() as usize;
            std::iter::repeat_n(stack.unit, stack.count as usize * per)
        })
        .collect()
}

/// Last-casualty units may not be removed while other eligible units remain.
///
/// Damaging a sustain unit leaves it on the board (damaged), so it still blocks transport casualties.
fn validate_last_casualties_last<'a>(eligible: &[UnitStack<'a>], casualties: &[UnitStack<'a>]) -> Result<(), CombatError> {
    if !casualties.iter().any(|stack| stack.unit.has_ability(UnitAbilityTag::LastCasualty)) {
        return Ok(());
    }

    let mut remaining = UnitStacks::from_vec(eligible.to_vec());
    for stack in casualties {
        consume_casualty_intent(&mut remaining, stack)?;
    }

    if remaining.iter().any(|stack| !stack.unit.has_ability(UnitAbilityTag::LastCasualty)) {
        return Err(CombatError::TransportBeforeWarship);
    }
    Ok(())
}

/// Validate casualties for `side` against hits scored on that side.
pub fn validate_casualties<'a>(
    stacks: &[UnitStack<'a>],
    attacker: PowerDef<'a>,
    hits: &CombatHits,
    casualties: &LayeredUnitStacks<'a>,
    side: BattleSide,
    restrict_domain: Option<UnitDomain>,
) -> Result<(), CombatError> {
    // Retreated-layer units (submerged subs, retreated air) can never be taken as casualties
    if casualties.get(&BoardLayer::Retreated).is_some() {
        return Err(CombatError::BadCasualties);
    }

    let flat = casualties.flattened();
    let eligible_stacks: Vec<_> = eligible_casualties(stacks, side.relative_to(attacker))
        .iter()
        .filter(|stack| restrict_domain.is_none_or(|domain| stack.unit.domain == domain))
        .cloned()
        .collect();
    let mut eligible = UnitStacks::from_vec(eligible_stacks);
    let mut slots = Vec::new();
    for stack in flat.iter() {
        slots.extend(consume_casualty_intent(&mut eligible, stack)?);
    }

    let remaining = expand_absorb_slots(&eligible);
    assign_hits_allowing_overkill(hits, stacks, attacker, side, &slots, &remaining)
}

/// AAA casualty selection: only air units may be taken (phase-enforced, not firer hit_constraint).
pub fn validate_aaa_casualties<'a>(
    stacks: &[UnitStack<'a>],
    attacker: PowerDef<'a>,
    hits: &CombatHits,
    casualties: &LayeredUnitStacks<'a>,
) -> Result<(), CombatError> {
    if casualties.flattened().iter().any(|stack| stack.unit.domain != UnitDomain::Air) {
        return Err(CombatError::BadCasualties);
    }
    validate_casualties(stacks, attacker, hits, casualties, BattleSide::Attacker, Some(UnitDomain::Air))
}

/// Validate casualties for `side` against the given hits (first-strike, general combat).
pub fn validate(
    stacks: &[UnitStack<'_>],
    attacker: PowerDef<'_>,
    hits: &CombatHits,
    casualties: &LayeredUnitStacks<'_>,
    side: BattleSide,
) -> Result<(), CombatError> {
    let flat = casualties.flattened();
    validate_casualties(stacks, attacker, hits, casualties, side, None)?;
    let eligible: Vec<_> = eligible_casualties(stacks, side.relative_to(attacker)).iter().cloned().collect();
    validate_last_casualties_last(&eligible, &flat)
}

/// Validate AAA-phase attacker casualties (air units only).
pub fn validate_aaa(stacks: &[UnitStack<'_>], current_power: PowerDef<'_>, hits: &CombatHits, casualties: &LayeredUnitStacks<'_>) -> Result<(), CombatError> {
    let flat = casualties.flattened();
    validate_aaa_casualties(stacks, current_power, hits, casualties)?;
    let eligible: Vec<_> =
        eligible_casualties(stacks, BattleSide::attacking(current_power)).iter().filter(|stack| stack.unit.domain == UnitDomain::Air).cloned().collect();
    validate_last_casualties_last(&eligible, &flat)
}
