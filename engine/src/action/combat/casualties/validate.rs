use crate::domain::api::openapi_gen::{UnitAbilityTag, UnitDomain};
use crate::domain::catalog::Resolve;
use crate::domain::catalog::{Catalogs, PowerId, UnitId};
use crate::domain::combat::CombatError;
use crate::domain::combat::{BattleSide, CombatHits};
use crate::domain::stack::{BoardLayer, LayeredUnitStacks, UnitStack, UnitStacks};

use super::hits::assign_hits_allowing_overkill;
use super::query::eligible_casualties;

/// Take a casualty intent from `eligible`.
///
/// - Exact identity match → 1 hit per ship (damage undamaged, destroy damaged, or normal kill).
/// - Destroy intent (`sustain_damage: true`) with no damaged match → 2 hits per ship against undamaged.
fn take_casualty_intent(catalogs: &Catalogs, eligible: &mut UnitStacks, casualty: &UnitStack) -> Result<(UnitStack, u16), CombatError> {
    match eligible.take_unit(casualty) {
        Ok(taken) => Ok((taken, 1)),
        Err(_) if casualty.abilities(catalogs).sustain_damage() == Some(true) => {
            let mut undamaged = casualty.clone();
            if let Some(damaged) = undamaged.abilities_mut(catalogs).sustain_damage_mut() {
                *damaged = false;
            }
            let taken = eligible.take_unit(&undamaged).map_err(|_| CombatError::BadCasualties)?;
            Ok((taken, 2))
        }
        Err(_) => Err(CombatError::BadCasualties),
    }
}

/// Apply casualty intent to an eligible pool, leaving damaged ships when the intent was damage-only.
///
/// Returns hit slots (one [`UnitId`] per hit cost) for assignment / overkill checks.
fn consume_casualty_intent(catalogs: &Catalogs, eligible: &mut UnitStacks, casualty: &UnitStack) -> Result<Vec<UnitId>, CombatError> {
    let (mut taken, cost_per) = take_casualty_intent(catalogs, eligible, casualty)?;
    let mut slots = Vec::with_capacity(taken.count as usize * cost_per as usize);
    for _ in 0..taken.count {
        for _ in 0..cost_per {
            slots.push(taken.unit);
        }
    }
    // Damaged ships remain on the board and can still absorb further hits this phase.
    if casualty.abilities(catalogs).sustain_damage() == Some(false) {
        if let Some(damaged) = taken.abilities_mut(catalogs).sustain_damage_mut() {
            *damaged = true;
        }
        eligible.merge(taken);
    }
    Ok(slots)
}

fn expand_absorb_slots(catalogs: &Catalogs, stacks: &UnitStacks) -> Vec<UnitId> {
    stacks
        .iter()
        .flat_map(|stack| {
            // Hits one ship in this stack can still absorb (undamaged sustain = 2).
            let per = match stack.abilities(catalogs).sustain_damage() {
                Some(false) => 2,
                _ => 1,
            };
            std::iter::repeat_n(stack.unit, stack.count as usize * per)
        })
        .collect()
}

/// Last-casualty units may not be removed while other eligible units remain.
///
/// Damaging a sustain unit leaves it on the board (damaged), so it still blocks transport casualties.
fn validate_last_casualties_last(catalogs: &Catalogs, eligible: &[UnitStack], casualties: &[UnitStack]) -> Result<(), CombatError> {
    if !casualties.iter().any(|stack| stack.unit.resolve(&catalogs).has_ability(UnitAbilityTag::LastCasualty)) {
        return Ok(());
    }

    let mut remaining = UnitStacks::from_vec(eligible.to_vec());
    for stack in casualties {
        consume_casualty_intent(catalogs, &mut remaining, stack)?;
    }

    if remaining.iter().any(|stack| !stack.unit.resolve(&catalogs).has_ability(UnitAbilityTag::LastCasualty)) {
        return Err(CombatError::TransportBeforeWarship);
    }
    Ok(())
}

/// Validate casualties for `side` against hits scored on that side.
pub fn validate_casualties(
    catalogs: &Catalogs,
    stacks: &[UnitStack],
    attacker: PowerId,
    hits: &CombatHits,
    casualties: &LayeredUnitStacks,
    side: BattleSide,
    restrict_domain: Option<UnitDomain>,
) -> Result<(), CombatError> {
    // Retreated-layer units (submerged subs, retreated air) can never be taken as casualties
    if casualties.get(&BoardLayer::Retreated).is_some() {
        return Err(CombatError::BadCasualties);
    }

    let flat = casualties.flattened();
    let eligible_stacks: Vec<_> = eligible_casualties(catalogs, stacks, side.relative_to(attacker))
        .iter()
        .filter(|stack| restrict_domain.is_none_or(|domain| stack.unit.resolve(&catalogs).domain == domain))
        .cloned()
        .collect();
    let mut eligible = UnitStacks::from_vec(eligible_stacks);
    let mut slots = Vec::new();
    for stack in flat.iter() {
        slots.extend(consume_casualty_intent(catalogs, &mut eligible, stack)?);
    }

    let remaining = expand_absorb_slots(catalogs, &eligible);
    assign_hits_allowing_overkill(catalogs, hits, stacks, attacker, side, &slots, &remaining)
}

/// AAA casualty selection: only air units may be taken (phase-enforced, not firer hit_constraint).
pub fn validate_aaa_casualties(
    catalogs: &Catalogs,
    stacks: &[UnitStack],
    attacker: PowerId,
    hits: &CombatHits,
    casualties: &LayeredUnitStacks,
) -> Result<(), CombatError> {
    if casualties.flattened().iter().any(|stack| stack.unit.resolve(&catalogs).domain != UnitDomain::Air) {
        return Err(CombatError::BadCasualties);
    }
    validate_casualties(catalogs, stacks, attacker, hits, casualties, BattleSide::Attacker, Some(UnitDomain::Air))
}

/// Validate casualties for `side` against the given hits (first-strike, general combat).
pub fn validate(
    catalogs: &Catalogs,
    stacks: &[UnitStack],
    attacker: PowerId,
    hits: &CombatHits,
    casualties: &LayeredUnitStacks,
    side: BattleSide,
) -> Result<(), CombatError> {
    let flat = casualties.flattened();
    validate_casualties(catalogs, stacks, attacker, hits, casualties, side, None)?;
    let eligible: Vec<_> = eligible_casualties(catalogs, stacks, side.relative_to(attacker)).iter().cloned().collect();
    validate_last_casualties_last(catalogs, &eligible, &flat)
}

/// Validate AAA-phase attacker casualties (air units only).
pub fn validate_aaa(
    catalogs: &Catalogs,
    stacks: &[UnitStack],
    current_power: PowerId,
    hits: &CombatHits,
    casualties: &LayeredUnitStacks,
) -> Result<(), CombatError> {
    let flat = casualties.flattened();
    validate_aaa_casualties(catalogs, stacks, current_power, hits, casualties)?;
    let eligible: Vec<_> = eligible_casualties(catalogs, stacks, BattleSide::attacking(current_power))
        .iter()
        .filter(|stack| stack.unit.resolve(&catalogs).domain == UnitDomain::Air)
        .cloned()
        .collect();
    validate_last_casualties_last(catalogs, &eligible, &flat)
}
