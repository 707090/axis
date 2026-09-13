use crate::action::combat::CombatError;
use crate::domain::api::openapi_gen::HitConstraint;
use crate::domain::catalog::{PowerDef, UnitDef, UnitId};
use crate::domain::combat::{BattleSide, CombatHits};
use crate::domain::stack::{UnitStack, enemy_has_suppressor};

pub(super) fn lookup_firer<'a>(stacks: &'a [UnitStack<'_>], unit_id: UnitId) -> Option<UnitDef<'a>> {
    stacks.iter().find(|s| s.unit.id == unit_id).map(|s| s.unit)
}

fn constraint_assign_priority(constraint: HitConstraint) -> u8 {
    match constraint {
        HitConstraint::Air | HitConstraint::Sea => 0,
        HitConstraint::Any => 1,
    }
}

fn expand_hits_by_priority(hits: &CombatHits, stacks: &[UnitStack<'_>]) -> Vec<(UnitId, HitConstraint)> {
    let mut remaining_hits: Vec<(UnitId, HitConstraint)> = Vec::new();
    for (&unit_id, &count) in &hits.by_unit {
        let constraint = lookup_firer(stacks, unit_id).map(|u| u.hit_constraint).unwrap_or(HitConstraint::Any);
        for _ in 0..count {
            remaining_hits.push((unit_id, constraint));
        }
    }
    remaining_hits.sort_by_key(|&(_, c)| constraint_assign_priority(c));
    remaining_hits
}

pub(super) fn hit_can_apply(
    constraint: HitConstraint,
    firer_id: UnitId,
    target: UnitDef<'_>,
    stacks: &[UnitStack<'_>],
    attacker: PowerDef<'_>,
    target_side: BattleSide,
) -> bool {
    if !constraint.can_hit(target) {
        return false;
    }
    let enemy_has = enemy_has_suppressor(stacks, attacker, target_side);
    !target.active_immunity_blocks(firer_id, &enemy_has)
}

/// Assign hits to casualty slots. Leftover hits are allowed only when no remaining eligible unit
/// could absorb them. Every casualty slot must receive a hit.
pub(super) fn assign_hits_allowing_overkill(
    hits: &CombatHits,
    stacks: &[UnitStack<'_>],
    attacker: PowerDef<'_>,
    target_side: BattleSide,
    slots: &[UnitDef<'_>],
    remaining_eligible: &[UnitDef<'_>],
) -> Result<(), CombatError> {
    let mut remaining_slots: Vec<UnitDef<'_>> = slots.to_vec();
    let mut unassigned_hits: Vec<(UnitId, HitConstraint)> = Vec::new();

    for (firer_id, constraint) in expand_hits_by_priority(hits, stacks) {
        let idx = remaining_slots.iter().position(|&unit| hit_can_apply(constraint, firer_id, unit, stacks, attacker, target_side));
        match idx {
            Some(i) => {
                remaining_slots.swap_remove(i);
            }
            None => unassigned_hits.push((firer_id, constraint)),
        }
    }

    if !remaining_slots.is_empty() {
        return Err(CombatError::BadCasualties);
    }

    for (firer_id, constraint) in unassigned_hits {
        if remaining_eligible.iter().any(|&unit| hit_can_apply(constraint, firer_id, unit, stacks, attacker, target_side)) {
            return Err(CombatError::BadCasualties);
        }
    }

    Ok(())
}
