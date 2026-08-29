use std::collections::BTreeMap;

use crate::domain::purchases::StructureTakeError;
use crate::domain::stack::PlacedUnitStacks;
use crate::domain::state::GameState;
use crate::domain::structure::{
    PlacedStructures, StructurePlacement, has_mobilize_ability, mobilize_capacity,
    validate_new_ic_placement,
};

use super::error::NextPhaseError;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MobilizationAction<'a> {
    pub placements: PlacedUnitStacks<'a>,
    pub structure_placements:
        BTreeMap<crate::domain::catalog::TerritoryDef<'a>, StructurePlacement<'a>>,
}

impl<'a> MobilizationAction<'a> {
    pub fn new(
        placements: impl Into<PlacedUnitStacks<'a>>,
        structure_placements: BTreeMap<
            crate::domain::catalog::TerritoryDef<'a>,
            StructurePlacement<'a>,
        >,
    ) -> Self {
        Self {
            placements: placements.into(),
            structure_placements,
        }
    }
}

fn validate_unit_mobilization<'a>(
    state: &GameState<'a>,
    action: &MobilizationAction<'a>,
) -> Result<(), NextPhaseError> {
    let mut count_by_territory: BTreeMap<_, u16> = BTreeMap::new();
    for (territory, stacks) in action.placements.iter() {
        let Some(placement) = state.structure_at(territory.id) else {
            return Err(NextPhaseError::NoMobilizeStructure(territory.id));
        };
        if !has_mobilize_ability(placement.structure) {
            return Err(NextPhaseError::NoMobilizeStructure(territory.id));
        }
        match state.owner(territory.id) {
            Some(owner) if owner.id == state.current_power.id => {}
            _ => return Err(NextPhaseError::UnownedPlacement(territory.id)),
        }
        // TODO(docs/backlog/game-history-for-logic.md): require IC controlled since turn start
        // TODO(docs/backlog/structure-sea-zone-mobilization.md): adjacent sea zones

        let unit_count = stacks.iter().try_fold(0u16, |acc, stack| {
            acc.checked_add(stack.count())
                .ok_or(NextPhaseError::UnitCountOverflow)
        })?;
        let entry = count_by_territory.entry(territory.id).or_insert(0);
        *entry = entry
            .checked_add(unit_count)
            .ok_or(NextPhaseError::UnitCountOverflow)?;
    }

    for (territory_id, count) in count_by_territory {
        let territory = action
            .placements
            .iter()
            .find_map(|(territory, _)| (territory.id == territory_id).then_some(territory))
            .ok_or(NextPhaseError::UnknownTerritory(territory_id))?;
        let Some(placement) = state.structure_at(territory_id) else {
            return Err(NextPhaseError::NoMobilizeStructure(territory_id));
        };
        let cap = mobilize_capacity(placement, territory.ipc_value);
        if count > cap {
            return Err(NextPhaseError::ExceedsMobilizeCapacity {
                territory: territory_id,
                count,
                cap,
            });
        }
    }
    Ok(())
}

/// Take every placement stack from a clone of pending purchases, checking
/// ownership/domain rules for each destination. Fails if any take misses or
/// purchases remain unplaced.
fn take_unit_placements<'a>(
    state: &GameState<'a>,
    action: &MobilizationAction<'a>,
) -> Result<PlacedUnitStacks<'a>, NextPhaseError> {
    let mut remaining = state.pending_purchases.units.clone();
    let mut placed = PlacedUnitStacks::new();
    for (territory, stacks) in action.placements.iter() {
        let owner = state.owner(territory.id);
        for stack in stacks.iter() {
            let taken = remaining
                .take(stack)
                .map_err(|_| NextPhaseError::PurchaseMismatch)?;
            placed.place(territory, owner, taken)?;
        }
    }
    if !remaining.is_empty() {
        return Err(NextPhaseError::PurchaseMismatch);
    }
    Ok(placed)
}

fn take_structure_placements<'a>(
    state: &GameState<'a>,
    action: &MobilizationAction<'a>,
) -> Result<PlacedStructures<'a>, NextPhaseError> {
    let mut remaining = state.pending_purchases.structures.clone();
    let mut placed = PlacedStructures::new();
    for (territory, placement) in &action.structure_placements {
        remaining
            .take(placement.structure, 1)
            .map_err(|StructureTakeError| NextPhaseError::StructurePurchaseMismatch)?;
        validate_new_ic_placement(
            &state.structures,
            state.owner(territory.id),
            *territory,
            state.current_power,
        )?;
        if placed.get(territory.id).is_some() {
            return Err(NextPhaseError::InvalidStructurePlacement {
                territory: territory.id,
                reason: "duplicate structure placement for territory".to_string(),
            });
        }
        placed.insert(
            *territory,
            StructurePlacement {
                structure: placement.structure,
                damage: 0,
            },
        );
    }
    if !remaining.is_empty() {
        return Err(NextPhaseError::StructurePurchaseMismatch);
    }
    Ok(placed)
}

/// Validate and place units and structures, clear pending purchases.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    action: MobilizationAction<'a>,
) -> Result<(), NextPhaseError> {
    if !state.pending_purchases.units.is_empty() || !action.placements.is_empty() {
        validate_unit_mobilization(state, &action)?;
        let placements = take_unit_placements(state, &action)?;
        for (territory, stacks) in placements {
            for stack in stacks {
                state.add_stack(territory, stack);
            }
        }
    } else if !action.placements.is_empty() {
        return Err(NextPhaseError::PurchaseMismatch);
    }

    if !state.pending_purchases.structures.is_empty() || !action.structure_placements.is_empty() {
        let structure_placements = take_structure_placements(state, &action)?;
        for (territory, placement) in structure_placements.iter() {
            state.structures.insert(territory, placement);
        }
    } else if !action.structure_placements.is_empty() {
        return Err(NextPhaseError::StructurePurchaseMismatch);
    }

    state.pending_purchases = crate::domain::purchases::Purchases::new();
    Ok(())
}
