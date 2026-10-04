use std::collections::BTreeMap;
use std::fmt;

use educe::Educe;

use super::board::BoardTopology;
use super::catalog::{CatalogResolved, Catalogs, StructureDef, StructureId, TerritoryDef, TerritoryId};
use super::purchases::StructureRepairs;
use super::ruleset::ValidateError;
use crate::action::MobilizationError;
use crate::domain::api::openapi_gen::TerritoryKind;
use crate::domain::api::openapi_gen::{self, StructureCap};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructurePlacement<'a> {
    pub structure: StructureDef<'a>,
    pub damage: u16,
}

impl<'a> CatalogResolved<'a> for StructurePlacement<'a> {
    type Input = openapi_gen::StructurePlacement;
    type Output = StructurePlacement<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, placement: &openapi_gen::StructurePlacement) -> Result<StructurePlacement<'a>, ValidateError> {
        Ok(StructurePlacement {
            structure: StructureDef::from_wire(&catalogs, &StructureId::new(placement.structure))?,
            damage: placement.damage,
        })
    }

    fn to_wire(_catalogs: &Catalogs<'_>, placement: &StructurePlacement<'_>) -> openapi_gen::StructurePlacement {
        openapi_gen::StructurePlacement {
            structure: placement.structure.id.get(),
            damage: placement.damage,
        }
    }
}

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

pub fn has_bombing_target(placement: StructurePlacement<'_>) -> bool {
    placement.structure.abilities.iter().any(|ability| matches!(ability, openapi_gen::StructureAbility::StructureAbilityBombingTarget(_)))
}

/// Maximum accumulated damage a bombing target structure may hold.
pub fn bombing_damage_cap(placement: StructurePlacement<'_>, territory_ipc: u16) -> u16 {
    bombing_target_max_damage(placement.structure).cap_for_territory(territory_ipc)
}

/// Apply raid hits to structure damage, ignoring excess above the cap.
pub fn apply_bombing_damage(placement: &mut StructurePlacement<'_>, hits: u16, cap: u16) {
    if hits == 0 {
        return;
    }
    let room = cap.saturating_sub(placement.damage);
    placement.damage = placement.damage.saturating_add(hits.min(room));
}

struct BombingTargetMaxDamage(StructureCap);

impl BombingTargetMaxDamage {
    fn cap_for_territory(self, territory_ipc: u16) -> u16 {
        match self.0 {
            StructureCap::TerritoryIpc => territory_ipc,
            StructureCap::DoubleTerritoryIpc => territory_ipc.saturating_mul(2),
        }
    }
}

fn bombing_target_max_damage(structure: StructureDef<'_>) -> BombingTargetMaxDamage {
    for ability in structure.abilities {
        if let openapi_gen::StructureAbility::StructureAbilityBombingTarget(target) = ability {
            return BombingTargetMaxDamage(target.max_damage);
        }
    }
    BombingTargetMaxDamage(StructureCap::TerritoryIpc)
}

pub fn has_mobilize_ability(structure: StructureDef<'_>) -> bool {
    structure.abilities.iter().any(|ability| matches!(ability, openapi_gen::StructureAbility::StructureAbilityMobilize(_)))
}

pub fn mobilize_capacity(placement: StructurePlacement<'_>, territory_ipc: u16) -> u16 {
    // Max units mobilizable at this IC: territory IPC minus bombing damage (0 if damage exceeds IPC).
    let base = placement
        .structure
        .abilities
        .iter()
        .find_map(|ability| match ability {
            openapi_gen::StructureAbility::StructureAbilityMobilize(mobilize) => Some(match mobilize.cap {
                openapi_gen::StructureCap::TerritoryIpc => territory_ipc,
                openapi_gen::StructureCap::DoubleTerritoryIpc => territory_ipc.saturating_mul(2),
            }),
            _ => None,
        })
        .unwrap_or(0);
    base.saturating_sub(placement.damage)
}

/// Industrial complex eligible for the current power to mobilize from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MobilizationSite<'a> {
    pub territory: TerritoryDef<'a>,
    pub placement: StructurePlacement<'a>,
    pub capacity: u16,
    pub can_mobilize_sea: bool,
}

/// Resolve a single factory into a mobilize site, or the same errors action validation uses.
pub fn mobilization_site<'a>(
    state: &crate::domain::state::GameState<'a>,
    territory: TerritoryDef<'a>,
    board: &BoardTopology<'_>,
) -> Result<MobilizationSite<'a>, MobilizationError> {
    let Some(placement) = state.structure_at(territory.id) else {
        return Err(MobilizationError::NoMobilizeStructure(territory.id));
    };
    if !has_mobilize_ability(placement.structure) {
        return Err(MobilizationError::NoMobilizeStructure(territory.id));
    }
    if !state.is_territory_owned_by(territory.id, state.current_power()) {
        return Err(MobilizationError::UnownedPlacement(territory.id));
    }
    if !state.turn_history.controlled_at_turn_start(territory.id, state.current_power()) {
        return Err(MobilizationError::NotControlledSinceTurnStart(territory.id));
    }
    Ok(MobilizationSite {
        territory,
        placement,
        capacity: mobilize_capacity(placement, territory.ipc_value),
        can_mobilize_sea: site_can_mobilize_sea(board, territory),
    })
}

/// All factories the current power may mobilize from (shared by action validation and WASM queries).
pub fn mobilization_sites<'a>(state: &crate::domain::state::GameState<'a>, board: &BoardTopology<'_>) -> Vec<MobilizationSite<'a>> {
    state.structures.iter().filter_map(|(territory, _)| mobilization_site(state, *territory, board).ok()).collect()
}

/// Whether units from this factory territory can be placed into an adjacent sea zone.
pub fn site_can_mobilize_sea(board: &BoardTopology<'_>, factory: TerritoryDef<'_>) -> bool {
    board.neighbors(factory.id).iter().any(|neighbor| neighbor.kind == TerritoryKind::Sea)
}

/// Aggregate deploy caps for purchase validation: total unit slots and sea-only slots.
///
/// Capacity uses the same sites as mobilize. Damage is reduced by repairs in the current
/// purchase order so buy+repair combos that are legal at mobilize are accepted at purchase.
pub fn purchase_deploy_caps(state: &crate::domain::state::GameState<'_>, board: &BoardTopology<'_>, repairs: &StructureRepairs<'_>) -> (u16, u16) {
    let mut total = 0u16;
    let mut sea = 0u16;
    for site in mobilization_sites(state, board) {
        let repair = repairs
            .iter()
            .find_map(|(&(territory, structure), &points)| (territory.id == site.territory.id && structure.id == site.placement.structure.id).then_some(points))
            .unwrap_or(0);
        let adjusted = StructurePlacement {
            structure: site.placement.structure,
            damage: site.placement.damage.saturating_sub(repair),
        };
        let capacity = mobilize_capacity(adjusted, site.territory.ipc_value);
        total = total.saturating_add(capacity);
        if site.can_mobilize_sea {
            sea = sea.saturating_add(capacity);
        }
    }
    (total, sea)
}

pub fn validate_new_ic_placement<'a>(
    state: &crate::domain::state::GameState<'a>,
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
pub struct PlacedStructures<'a>(#[educe(Deref, DerefMut)] BTreeMap<TerritoryDef<'a>, StructurePlacement<'a>>);

impl<'a> PlacedStructures<'a> {
    pub fn new() -> Self {
        Self(BTreeMap::new())
    }
}

impl<'a> CatalogResolved<'a> for PlacedStructures<'a> {
    type Input = BTreeMap<TerritoryId, openapi_gen::StructurePlacement>;
    type Output = PlacedStructures<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, placements: &BTreeMap<TerritoryId, openapi_gen::StructurePlacement>) -> Result<PlacedStructures<'a>, ValidateError> {
        let mut placed = PlacedStructures::new();
        for (territory_id, placement) in placements {
            let territory = TerritoryDef::expect_from_wire(&catalogs, &(*territory_id));
            let resolved = StructurePlacement::from_wire(&catalogs, placement)?;
            placed.insert(territory, resolved);
        }
        Ok(placed)
    }

    fn to_wire(catalogs: &Catalogs<'_>, placed: &PlacedStructures<'_>) -> BTreeMap<TerritoryId, openapi_gen::StructurePlacement> {
        placed.iter().map(|(territory, placement)| (territory.id, StructurePlacement::to_wire(&catalogs, placement))).collect()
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
        let mut placement = StructurePlacement { structure: ic, damage: 0 };
        let cap = bombing_damage_cap(placement, 3);
        assert_eq!(cap, 6);
        apply_bombing_damage(&mut placement, 5, cap);
        assert_eq!(placement.damage, 5);
        apply_bombing_damage(&mut placement, 3, cap);
        assert_eq!(placement.damage, 6);
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;
