use std::collections::BTreeSet;

use crate::domain::api::openapi_gen::HitConstraint;
use crate::domain::catalog::Resolve;
use crate::domain::catalog::{PowerId, Unit, UnitId};
use crate::domain::combat::CombatError;
use crate::domain::combat::{BattleSide, CombatHits};
use crate::domain::rules::Rules;
use crate::domain::stack::{UnitStack, enemy_has_suppressor};

pub(super) fn lookup_firer<'a>(rules: &'a Rules, stacks: &'a [UnitStack], unit_id: UnitId) -> Option<&'a Unit> {
    stacks.iter().find(|s| s.unit == unit_id).map(|s| s.unit.resolve(&rules))
}

fn constraint_assign_priority(constraint: HitConstraint) -> u8 {
    match constraint {
        HitConstraint::Air | HitConstraint::Sea => 0,
        HitConstraint::Any => 1,
    }
}

pub(super) fn expand_hits_by_priority(rules: &Rules, hits: &CombatHits, stacks: &[UnitStack]) -> Vec<(UnitId, HitConstraint)> {
    let mut remaining_hits: Vec<(UnitId, HitConstraint)> = Vec::new();
    for (&unit_id, &count) in &hits.by_unit {
        let constraint = lookup_firer(rules, stacks, unit_id).map(|u| u.hit_constraint).unwrap_or(HitConstraint::Any);
        for _ in 0..count {
            remaining_hits.push((unit_id, constraint));
        }
    }
    remaining_hits.sort_by_key(|&(_, c)| constraint_assign_priority(c));
    remaining_hits
}

pub(super) fn hit_can_apply(
    rules: &Rules,
    constraint: HitConstraint,
    firer_id: UnitId,
    target: UnitId,
    stacks: &[UnitStack],
    attacker: PowerId,
    target_side: BattleSide,
) -> bool {
    let target_unit = target.resolve(&rules);
    if !constraint.can_hit(target_unit) {
        return false;
    }
    let enemy_has = enemy_has_suppressor(stacks, attacker, target_side);
    // Immunity has no `requires_tech` in current catalogs; empty owned keeps the gate inert.
    !target_unit.active_immunity_blocks(firer_id, |tag| enemy_has(rules, tag), &BTreeSet::new())
}

/// Assign hits to casualty slots. Leftover hits are allowed only when no remaining eligible unit
/// could absorb them. Every casualty slot must receive a hit.
pub(super) fn assign_hits_allowing_overkill(
    rules: &Rules,
    hits: &CombatHits,
    stacks: &[UnitStack],
    attacker: PowerId,
    target_side: BattleSide,
    slots: &[UnitId],
    remaining_eligible: &[UnitId],
) -> Result<(), CombatError> {
    let mut remaining_slots: Vec<UnitId> = slots.to_vec();
    let mut unassigned_hits: Vec<(UnitId, HitConstraint)> = Vec::new();

    for (firer_id, constraint) in expand_hits_by_priority(rules, hits, stacks) {
        let idx = remaining_slots.iter().position(|&unit| hit_can_apply(rules, constraint, firer_id, unit, stacks, attacker, target_side));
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
        if remaining_eligible.iter().any(|&unit| hit_can_apply(rules, constraint, firer_id, unit, stacks, attacker, target_side)) {
            return Err(CombatError::BadCasualties);
        }
    }

    Ok(())
}
