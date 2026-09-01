mod error;

use std::collections::BTreeMap;

use crate::domain::catalog::TerritoryDef;
use crate::domain::purchases::{Purchases, StructureTakeError};
use crate::domain::stack::PlacedUnitStacks;
use crate::domain::state::GameState;
use crate::domain::structure::{PlacedStructures, StructurePlacement, has_mobilize_ability, mobilize_capacity, validate_new_ic_placement};

use super::error::NextPhaseError;

pub use error::MobilizationError;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MobilizationAction<'a> {
    pub placements: PlacedUnitStacks<'a>,
    pub structure_placements: BTreeMap<TerritoryDef<'a>, StructurePlacement<'a>>,
}

impl<'a> MobilizationAction<'a> {
    pub fn new(placements: impl Into<PlacedUnitStacks<'a>>, structure_placements: BTreeMap<TerritoryDef<'a>, StructurePlacement<'a>>) -> Self {
        Self {
            placements: placements.into(),
            structure_placements,
        }
    }
}

fn map_placement_err(err: NextPhaseError) -> MobilizationError {
    match err {
        NextPhaseError::DomainMismatch { unit, territory } => MobilizationError::DomainMismatch { unit, territory },
        NextPhaseError::UnownedPlacement(territory) => MobilizationError::UnownedPlacement(territory),
        other => panic!("unexpected placement error: {other:?}"),
    }
}

fn map_structure_placement_err(err: NextPhaseError) -> MobilizationError {
    match err {
        NextPhaseError::InvalidStructurePlacement { territory, reason } => MobilizationError::InvalidStructurePlacement { territory, reason },
        other => panic!("unexpected structure placement error: {other:?}"),
    }
}

fn plan_unit_placements<'a>(state: &GameState<'a>, action: &MobilizationAction<'a>) -> Result<PlacedUnitStacks<'a>, MobilizationError> {
    if state.pending_purchases.units.is_empty() && action.placements.is_empty() {
        return Ok(PlacedUnitStacks::new());
    }

    // Per-territory eligibility: IC present, mobilize-capable, and owned by active power.
    let mut units_per_territory: BTreeMap<TerritoryDef<'a>, u16> = BTreeMap::new();
    for (territory, stacks) in action.placements.iter() {
        let Some(placement) = state.structure_at(territory.id) else {
            return Err(MobilizationError::NoMobilizeStructure(territory.id));
        };
        if !has_mobilize_ability(placement.structure) {
            return Err(MobilizationError::NoMobilizeStructure(territory.id));
        }
        match state.owner(territory.id) {
            Some(owner) if owner.id == state.current_power().id => {}
            _ => return Err(MobilizationError::UnownedPlacement(territory.id)),
        }
        // TODO(docs/backlog/game-history-for-logic.md): require IC controlled since turn start
        // TODO(docs/backlog/structure-sea-zone-mobilization.md): adjacent sea zones

        let unit_count = stacks.iter().try_fold(0u16, |acc, stack| acc.checked_add(stack.count).ok_or(MobilizationError::UnitCountOverflow))?;
        let count = units_per_territory.entry(territory).or_insert(0);
        *count = count.checked_add(unit_count).ok_or(MobilizationError::UnitCountOverflow)?;
    }

    // Aggregate unit count per territory must fit within IC production cap.
    for (territory, count) in &units_per_territory {
        let Some(placement) = state.structure_at(territory.id) else {
            return Err(MobilizationError::NoMobilizeStructure(territory.id));
        };
        let cap = mobilize_capacity(placement, territory.ipc_value);
        if *count > cap {
            return Err(MobilizationError::ExceedsMobilizeCapacity {
                territory: territory.id,
                count: *count,
                cap,
            });
        }
    }

    // Match each requested stack against pending purchases and validate placement rules.
    let mut remaining = state.pending_purchases.units.clone();
    let mut planned = PlacedUnitStacks::new();
    for (territory, stacks) in action.placements.iter() {
        let owner = state.owner(territory.id);
        for stack in stacks.iter() {
            let taken = remaining.take(stack).map_err(|_| MobilizationError::PurchaseMismatch)?;
            planned.place(territory, owner, taken).map_err(map_placement_err)?;
        }
    }
    // Every pending unit purchase must be placed exactly once.
    if !remaining.is_empty() {
        return Err(MobilizationError::PurchaseMismatch);
    }
    Ok(planned)
}

fn plan_structure_placements<'a>(state: &GameState<'a>, action: &MobilizationAction<'a>) -> Result<PlacedStructures<'a>, MobilizationError> {
    if state.pending_purchases.structures.is_empty() && action.structure_placements.is_empty() {
        return Ok(PlacedStructures::new());
    }

    // Match each IC placement against pending structure orders and board rules.
    let mut remaining = state.pending_purchases.structures.clone();
    let mut planned = PlacedStructures::new();
    for (territory, placement) in action.structure_placements.iter() {
        remaining.take(placement.structure, 1).map_err(|StructureTakeError| MobilizationError::StructurePurchaseMismatch)?;
        validate_new_ic_placement(&state.structures, state.owner(territory.id), *territory, state.current_power()).map_err(map_structure_placement_err)?;
        if state.structures.get(territory.id).is_some() || planned.get(territory.id).is_some() {
            return Err(MobilizationError::InvalidStructurePlacement {
                territory: territory.id,
                reason: "duplicate structure placement for territory".to_string(),
            });
        }
        planned.insert(
            *territory,
            StructurePlacement {
                structure: placement.structure,
                damage: 0,
            },
        );
    }
    // Every pending structure purchase must be placed exactly once.
    if !remaining.is_empty() {
        return Err(MobilizationError::StructurePurchaseMismatch);
    }
    Ok(planned)
}

/// Spend pending purchases by placing units and structures on the board.
///
/// Mobilization is atomic: the action is fully validated against the current
/// state before any board mutation. Planning clones pending purchase orders and
/// resolves placements into scratch collections; commit merges those results
/// into [`GameState`] only when both unit and structure plans succeed.
///
/// Unit planning checks, per destination territory:
/// - an industrial complex with mobilize ability exists
/// - the active power controls the territory
/// - total units placed do not exceed IC capacity (IPC minus bombing damage)
/// - every placed stack can be taken from pending unit purchases (exact match, no leftovers)
/// - domain and ownership rules for each stack
///
/// Structure planning checks, per placement:
/// - the structure exists in pending structure purchases (exact match, no leftovers)
/// - the territory is eligible for a new IC (land, IPC, control, no existing IC)
/// - at most one new structure per territory in this action
pub fn apply<'a>(state: &mut GameState<'a>, action: MobilizationAction<'a>) -> Result<(), MobilizationError> {
    // Plan without mutating the board: resolve purchases into scratch placements.
    let unit_placements = plan_unit_placements(state, &action)?;
    let structure_placements = plan_structure_placements(state, &action)?;

    // Commit planned stacks and structures onto the live board.
    for (territory, stacks) in unit_placements {
        for stack in stacks {
            state.add_stack(territory, stack).map_err(map_placement_err)?;
        }
    }
    for (territory, placement) in structure_placements.iter() {
        state.structures.insert(territory, placement);
    }

    // Pending orders are consumed only after a successful commit.
    state.pending_purchases = Purchases::new();
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::action::{MobilizationError, NextPhaseError, TurnPhase};
    use crate::domain::api::convert::{unit_stacks_single, wire_stack_new};
    use crate::domain::catalog::TerritoryId;
    use crate::domain::loaded::LoadedRuleset;
    use crate::domain::state::GameState;
    use crate::test_support::ids::*;
    use crate::test_support::{empty_combat_move, empty_noncombat_move, mobilization, purchase_stack};

    #[test]
    fn mobilization_rejects_stacks_not_in_pending() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.play_wire(catalogs, ruleset, &purchase_stack(RED, INFANTRY, 1)).unwrap();
        state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();
        state.play_wire(catalogs, ruleset, &empty_noncombat_move()).unwrap();

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(EASTLAND),
                    unit_stacks_single(wire_stack_new(BLUE, INFANTRY, 1)),
                )])),
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::Mobilization(MobilizationError::PurchaseMismatch));
    }

    #[test]
    fn mobilization_rejects_exceeding_production_cap() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.play_wire(catalogs, ruleset, &purchase_stack(RED, INFANTRY, 4)).unwrap();
        state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();
        state.play_wire(catalogs, ruleset, &empty_noncombat_move()).unwrap();
        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(EASTLAND),
                    unit_stacks_single(wire_stack_new(RED, INFANTRY, 4)),
                )])),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::Mobilization(MobilizationError::ExceedsMobilizeCapacity {
                territory: TerritoryId::new(EASTLAND),
                count: 4,
                cap: 3,
            })
        );
    }

    #[test]
    fn mobilization_respects_damage_reduced_unit_cap() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let eastland = catalogs.territory_at(TerritoryId::new(EASTLAND));
        state.structures.get_mut(eastland.id).expect("IC on Eastland").damage = 2;

        state.play_wire(catalogs, ruleset, &purchase_stack(RED, INFANTRY, 2)).unwrap();
        state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();
        state.play_wire(catalogs, ruleset, &empty_noncombat_move()).unwrap();
        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(EASTLAND),
                    unit_stacks_single(wire_stack_new(RED, INFANTRY, 2)),
                )])),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::Mobilization(MobilizationError::ExceedsMobilizeCapacity {
                territory: TerritoryId::new(EASTLAND),
                count: 2,
                cap: 1,
            })
        );
    }
}
