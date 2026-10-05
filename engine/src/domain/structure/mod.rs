use std::collections::BTreeMap;
use std::fmt;

use educe::Educe;

use super::board::BoardTopology;
use super::catalog::{CatalogResolved, Catalogs, StructureDef, StructureId, TerritoryDef, TerritoryId};
use super::purchases::StructureRepairs;
use super::ruleset::ValidateError;
use crate::action::MobilizationError;
use crate::domain::api::openapi_gen::{TerritoryKind, StructureAbility, StructurePlacement};
use crate::domain::state::GameState;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructureStack<'a> {
    pub structure: StructureDef<'a>,
    pub damage: u16,
}

impl StructureStack<'_> {
    pub fn is_bombing_target(&self) -> bool {
        self.structure.abilities.iter().any(|ability| matches!(ability, StructureAbility::StructureAbilityBombingTarget(_)))
    }

    /// Maximum accumulated damage a bombing target structure may hold. None if the structure is not a bombing target.
    pub fn bombing_damage_cap(&self, territory_ipc: u16) -> Option<u16> {
        self.structure.bombing_target_max_damage(territory_ipc)
    }
    
    pub fn mobilize_capacity(self, territory_ipc: u16) -> Option<u16> {
        // Max units mobilizable at this IC: territory IPC minus bombing damage (0 if damage exceeds IPC).
        self.structure.mobilize_max_capacity(territory_ipc).map(|cap| cap.saturating_sub(self.damage))
    }

    /// Apply raid hits to structure damage, ignoring excess above the cap.
    pub fn apply_bombing_damage(&mut self, hits: u16, cap: u16) {
        if hits == 0 {
            return;
        }
        let room = cap.saturating_sub(self.damage);
        self.damage = self.damage.saturating_add(hits.min(room));
    }

}

impl<'a> CatalogResolved<'a> for StructureStack<'a> {
    type Input = StructurePlacement;
    type Output = StructureStack<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, placement: &StructurePlacement) -> Result<StructureStack<'a>, ValidateError> {
        Ok(StructureStack {
            structure: StructureDef::from_wire(&catalogs, &StructureId::new(placement.structure))?,
            damage: placement.damage,
        })
    }

    fn to_wire(_catalogs: &Catalogs<'_>, placement: &StructureStack<'_>) -> StructurePlacement {
        StructurePlacement {
            structure: placement.structure.id.get(),
            damage: placement.damage,
        }
    }
}

pub struct StructureStacks<'a>(pub Vec<StructureStack<'a>>);

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StructurePlacementReason {
    NotLand,
    InsufficientIpc,
    AlreadyHasStructure,
    NotControlled,
    NotControlledSinceTurnStart,
}

impl StructurePlacementReason {
    fn as_str(self) -> &'static str {
        match self {
            Self::NotLand => "structures can only be placed on land territories",
            Self::InsufficientIpc => "territory IPC must be at least 1",
            Self::AlreadyHasStructure => "territory already has a structure",
            Self::NotControlled => "territory is not controlled by the active power",
            Self::NotControlledSinceTurnStart => "territory was not controlled by the active power since turn start",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StructureRepairReason {
    NoStructure,
    StructureMismatch,
    NoDamage,
    OverRepair,
    NotControlled,
}

impl fmt::Display for StructureRepairReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoStructure => "no structure at territory",
            Self::StructureMismatch => "structure id does not match placement",
            Self::NoDamage => "repair amount must be greater than zero",
            Self::OverRepair => "repair exceeds current damage",
            Self::NotControlled => "territory is not controlled by the active power",
        })
    }
}

/// Industrial complex eligible for the current power to mobilize from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MobilizationSite<'a> {
    pub territory: TerritoryDef<'a>,
    pub placement: StructureStack<'a>,
    pub capacity: u16,
    pub can_mobilize_sea: bool,
}

impl<'a> MobilizationSite<'a> {

    /// Whether units from this factory territory can be placed into an adjacent sea zone.
    fn site_can_mobilize_sea(board: &BoardTopology<'_>, factory_territory: TerritoryDef<'_>) -> bool {
        board.neighbors(factory_territory.id).iter().any(|neighbor| neighbor.kind == TerritoryKind::Sea)
    }

    /// Resolve a single factory into a mobilize site, or the same errors action validation uses.
    pub fn at_location(
        state: &GameState<'a>,
        board: &BoardTopology<'_>,
        territory: TerritoryDef<'a>,
    ) -> Result<MobilizationSite<'a>, MobilizationError> {
        let Some(placement) = state.structure_at(territory.id) else {
            return Err(MobilizationError::NoMobilizeStructure(territory.id));
        };
        let Some(capacity) = placement.mobilize_capacity(territory.ipc_value) else {
            return Err(MobilizationError::NoMobilizeStructure(territory.id));
        };
        if !state.is_territory_owned_by(territory.id, state.current_power()) {
            return Err(MobilizationError::UnownedPlacement(territory.id));
        }
        if !state.turn_history.controlled_at_turn_start(territory.id, state.current_power()) {
            return Err(MobilizationError::NotControlledSinceTurnStart(territory.id));
        }
        Ok(MobilizationSite {
            territory,
            placement,
            capacity,
            can_mobilize_sea: Self::site_can_mobilize_sea(board, territory),
        })
    }

    /// All factories the current power may mobilize from (shared by action validation and WASM queries).
    pub fn all_mobilization_sites(state: &GameState<'a>, board: &BoardTopology<'_>) -> Vec<MobilizationSite<'a>> {
        state.structures.iter().filter_map(|(territory, _)| Self::at_location(state, board, *territory).ok()).collect()
    }

}

/// Aggregate deploy caps for purchase validation: total unit slots and sea-only slots.
///
/// Capacity uses the same sites as mobilize. Damage is reduced by repairs in the current
/// purchase order so buy+repair combos that are legal at mobilize are accepted at purchase.
pub fn purchase_deploy_caps(state: &GameState<'_>, board: &BoardTopology<'_>, repairs: &StructureRepairs<'_>) -> (u16, u16) {
    let mut total = 0u16;
    let mut sea = 0u16;
    for site in MobilizationSite::all_mobilization_sites(state, board) {
        let repair = repairs
            .iter()
            .find_map(|(&(territory, structure), &points)| (territory.id == site.territory.id && structure.id == site.placement.structure.id).then_some(points))
            .unwrap_or(0);
        let adjusted = StructureStack {
            structure: site.placement.structure,
            damage: site.placement.damage.saturating_sub(repair),
        };
        // TODO: unwrap code smell
        let capacity = adjusted.mobilize_capacity(site.territory.ipc_value).unwrap_or(0);
        total = total.saturating_add(capacity);
        if site.can_mobilize_sea {
            sea = sea.saturating_add(capacity);
        }
    }
    (total, sea)
}

pub fn validate_new_ic_placement<'a>(
    state: &GameState<'a>,
    structures: &PlacedStructures<'a>,
    territory: TerritoryDef<'a>,
) -> Result<(), MobilizationError> {
    if territory.kind != TerritoryKind::Land {
        return Err(MobilizationError::InvalidStructurePlacement {
            territory: territory.id,
            reason: StructurePlacementReason::NotLand.as_str().to_string(),
        });
    }
    if territory.ipc_value < 1 {
        return Err(MobilizationError::InvalidStructurePlacement {
            territory: territory.id,
            reason: StructurePlacementReason::InsufficientIpc.as_str().to_string(),
        });
    }
    if structures.get(&territory.id).is_some() {
        return Err(MobilizationError::InvalidStructurePlacement {
            territory: territory.id,
            reason: StructurePlacementReason::AlreadyHasStructure.as_str().to_string(),
        });
    }
    if !state.is_territory_owned_by(territory.id, state.current_power()) {
        return Err(MobilizationError::InvalidStructurePlacement {
            territory: territory.id,
            reason: StructurePlacementReason::NotControlled.as_str().to_string(),
        });
    }
    if !state.turn_history.controlled_at_turn_start(territory.id, state.current_power()) {
        return Err(MobilizationError::InvalidStructurePlacement {
            territory: territory.id,
            reason: StructurePlacementReason::NotControlledSinceTurnStart.as_str().to_string(),
        });
    }
    Ok(())
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Educe)]
#[educe(Deref, DerefMut)]
// TODO(docs/backlog/later_editions/multiple-structures-per-territory.md): one structure per territory is 1942-only.
pub struct PlacedStructures<'a>(#[educe(Deref, DerefMut)] BTreeMap<TerritoryDef<'a>, StructureStack<'a>>);

impl<'a> PlacedStructures<'a> {
    pub fn new() -> Self {
        Self(BTreeMap::new())
    }
}

impl<'a> CatalogResolved<'a> for PlacedStructures<'a> {
    type Input = BTreeMap<TerritoryId, StructurePlacement>;
    type Output = PlacedStructures<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, placements: &BTreeMap<TerritoryId, StructurePlacement>) -> Result<PlacedStructures<'a>, ValidateError> {
        let mut placed = PlacedStructures::new();
        for (territory_id, placement) in placements {
            let territory = TerritoryDef::expect_from_wire(&catalogs, &(*territory_id));
            let resolved = StructureStack::from_wire(&catalogs, placement)?;
            placed.insert(territory, resolved);
        }
        Ok(placed)
    }

    fn to_wire(catalogs: &Catalogs<'_>, placed: &PlacedStructures<'_>) -> BTreeMap<TerritoryId, StructurePlacement> {
        placed.iter().map(|(territory, placement)| (territory.id, StructureStack::to_wire(&catalogs, placement))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::test::{UNIT_INFANTRY, alliances_axis, powers_red};
    use crate::domain::catalog::{Catalogs, StructureId, TerritoryId, UnitId};
    use crate::domain::structure::test::industrial_complex;
    use std::collections::BTreeMap;

    #[test]
    fn bombing_damage_respects_cap() {
        let alliances = alliances_axis();
        let powers = powers_red();
        let units = BTreeMap::from([(UnitId::new(0), UNIT_INFANTRY.clone())]);
        let territories = BTreeMap::from([(TerritoryId::new(0), Territory::land(3, 0u16))]);
        let structures = BTreeMap::from([(StructureId::new(0), industrial_complex())]);
        let catalogs = Catalogs::from_maps(&alliances, &powers, &units, &territories, &structures, Catalogs::empty_techs()).expect("cap-test catalogs");
        let ic = StructureDef::expect_from_wire(&catalogs, &(StructureId::new(0)));
        let mut placement = StructureStack { structure: ic, damage: 0 };
        let cap = placement.bombing_damage_cap(3).expect("IC supports bombing");
        assert_eq!(cap, 6);
        placement.apply_bombing_damage(5, cap);
        assert_eq!(placement.damage, 5);
        placement.apply_bombing_damage(3, cap);
        assert_eq!(placement.damage, 6);
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;
