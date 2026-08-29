use std::collections::BTreeMap;

use super::catalog::{Catalogs, PowerDef, StructureDef, StructureId, TerritoryDef, TerritoryId};
use super::purchases::{Purchases, StructureOrder, StructureOrders, StructureRepairs};
use super::ruleset::ValidateError;
use crate::action::error::NextPhaseError;
use crate::domain::api::openapi_gen::TerritoryKind;
use crate::domain::api::openapi_gen::{self, StructureCap};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructurePlacement<'a> {
    pub structure: StructureDef<'a>,
    pub damage: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StructurePlacementReason {
    NotLand,
    InsufficientIpc,
    AlreadyHasStructure,
    NotControlled,
}

impl StructurePlacementReason {
    fn as_str(self) -> &'static str {
        match self {
            Self::NotLand => "structures can only be placed on land territories",
            Self::InsufficientIpc => "territory IPC must be at least 1",
            Self::AlreadyHasStructure => "territory already has a structure",
            Self::NotControlled => "territory is not controlled by the active power",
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

impl StructureRepairReason {
    fn as_str(self) -> &'static str {
        match self {
            Self::NoStructure => "no structure at territory",
            Self::StructureMismatch => "structure id does not match placement",
            Self::NoDamage => "repair amount must be greater than zero",
            Self::OverRepair => "repair exceeds current damage",
            Self::NotControlled => "territory is not controlled by the active power",
        }
    }
}

pub fn has_bombing_target(placement: StructurePlacement<'_>) -> bool {
    placement.structure.abilities.iter().any(|ability| {
        matches!(
            ability,
            openapi_gen::StructureAbility::StructureAbilityBombingTarget(_)
        )
    })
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
    structure.abilities.iter().any(|ability| {
        matches!(
            ability,
            openapi_gen::StructureAbility::StructureAbilityMobilize(_)
        )
    })
}

pub fn mobilize_capacity(placement: StructurePlacement<'_>, territory_ipc: u16) -> u16 {
    // Max units mobilizable at this IC: territory IPC minus bombing damage (0 if damage exceeds IPC).
    let base = placement
        .structure
        .abilities
        .iter()
        .find_map(|ability| match ability {
            openapi_gen::StructureAbility::StructureAbilityMobilize(mobilize) => {
                Some(match mobilize.cap {
                    openapi_gen::StructureCap::TerritoryIpc => territory_ipc,
                    openapi_gen::StructureCap::DoubleTerritoryIpc => {
                        territory_ipc.saturating_mul(2)
                    }
                })
            }
            _ => None,
        })
        .unwrap_or(0);
    base.saturating_sub(placement.damage)
}

pub fn validate_new_ic_placement<'a>(
    structures: &PlacedStructures<'a>,
    control_owner: Option<PowerDef<'a>>,
    territory: TerritoryDef<'a>,
    current_power: PowerDef<'a>,
) -> Result<(), NextPhaseError> {
    if territory.kind != TerritoryKind::Land {
        return Err(NextPhaseError::InvalidStructurePlacement {
            territory: territory.id,
            reason: StructurePlacementReason::NotLand.as_str().to_string(),
        });
    }
    if territory.ipc_value < 1 {
        return Err(NextPhaseError::InvalidStructurePlacement {
            territory: territory.id,
            reason: StructurePlacementReason::InsufficientIpc
                .as_str()
                .to_string(),
        });
    }
    if structures.get(territory.id).is_some() {
        return Err(NextPhaseError::InvalidStructurePlacement {
            territory: territory.id,
            reason: StructurePlacementReason::AlreadyHasStructure
                .as_str()
                .to_string(),
        });
    }
    match control_owner {
        Some(owner) if owner.id == current_power.id => {}
        _ => {
            return Err(NextPhaseError::InvalidStructurePlacement {
                territory: territory.id,
                reason: StructurePlacementReason::NotControlled.as_str().to_string(),
            });
        }
    }
    // TODO(docs/backlog/game-history-for-logic.md): require control since turn start
    Ok(())
}

pub fn validate_structure_repair<'a>(
    structures: &PlacedStructures<'a>,
    control_owner: Option<PowerDef<'a>>,
    territory: TerritoryDef<'a>,
    structure: StructureDef<'a>,
    repair: u16,
    current_power: PowerDef<'a>,
) -> Result<(), NextPhaseError> {
    if repair == 0 {
        return Err(NextPhaseError::InvalidStructureRepair {
            territory: territory.id,
            structure: structure.id,
            reason: StructureRepairReason::NoDamage.as_str().to_string(),
        });
    }
    let Some(placement) = structures.get(territory.id) else {
        return Err(NextPhaseError::InvalidStructureRepair {
            territory: territory.id,
            structure: structure.id,
            reason: StructureRepairReason::NoStructure.as_str().to_string(),
        });
    };
    if placement.structure != structure {
        return Err(NextPhaseError::InvalidStructureRepair {
            territory: territory.id,
            structure: structure.id,
            reason: StructureRepairReason::StructureMismatch
                .as_str()
                .to_string(),
        });
    }
    if repair > placement.damage {
        return Err(NextPhaseError::InvalidStructureRepair {
            territory: territory.id,
            structure: structure.id,
            reason: StructureRepairReason::OverRepair.as_str().to_string(),
        });
    }
    match control_owner {
        Some(owner) if owner.id == current_power.id => {}
        _ => {
            return Err(NextPhaseError::InvalidStructureRepair {
                territory: territory.id,
                structure: structure.id,
                reason: StructureRepairReason::NotControlled.as_str().to_string(),
            });
        }
    }
    // TODO(docs/backlog/game-history-for-logic.md): require control since turn start
    Ok(())
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
// TODO(docs/backlog/later_editions/multiple-structures-per-territory.md): one structure per territory is 1942-only.
pub struct PlacedStructures<'a>(BTreeMap<TerritoryDef<'a>, StructurePlacement<'a>>);

impl<'a> PlacedStructures<'a> {
    pub fn new() -> Self {
        Self(BTreeMap::new())
    }

    pub fn insert(&mut self, territory: TerritoryDef<'a>, placement: StructurePlacement<'a>) {
        self.0.insert(territory, placement);
    }

    pub fn get(&self, territory: TerritoryId) -> Option<StructurePlacement<'a>> {
        self.0.get(&territory).copied()
    }

    pub fn get_mut(&mut self, territory: TerritoryId) -> Option<&mut StructurePlacement<'a>> {
        self.0.get_mut(&territory)
    }

    pub fn iter(
        &self,
    ) -> impl DoubleEndedIterator<Item = (TerritoryDef<'a>, StructurePlacement<'a>)> + '_ {
        self.0
            .iter()
            .map(|(territory, placement)| (*territory, *placement))
    }
}

impl Catalogs {
    pub fn resolve_structure_placement<'b>(
        &'b self,
        placement: &openapi_gen::StructurePlacement,
    ) -> Result<StructurePlacement<'b>, ValidateError> {
        Ok(StructurePlacement {
            structure: self.structure(StructureId::new(placement.structure))?,
            damage: placement.damage,
        })
    }

    pub fn resolve_placed_structures<'b>(
        &'b self,
        placements: &BTreeMap<TerritoryId, openapi_gen::StructurePlacement>,
    ) -> Result<PlacedStructures<'b>, ValidateError> {
        let mut placed = PlacedStructures::new();
        for (territory_id, placement) in placements {
            let territory = self.territory_at(*territory_id);
            let resolved = self.resolve_structure_placement(placement)?;
            placed.insert(territory, resolved);
        }
        Ok(placed)
    }

    pub fn structure_placement_to_wire(
        &self,
        placement: &StructurePlacement<'_>,
    ) -> openapi_gen::StructurePlacement {
        openapi_gen::StructurePlacement {
            structure: placement.structure.id.get(),
            damage: placement.damage,
        }
    }

    pub fn placed_structures_to_wire(
        &self,
        placed: &PlacedStructures<'_>,
    ) -> openapi_gen::GameStateStructures {
        let mut additional_properties = BTreeMap::new();
        for (territory, placement) in placed.iter() {
            additional_properties.insert(
                territory.id.get().to_string(),
                self.structure_placement_to_wire(&placement),
            );
        }
        openapi_gen::GameStateStructures {
            additional_properties,
        }
    }

    pub fn resolve_structure_orders<'b>(
        &'b self,
        orders: &[openapi_gen::StructureOrder],
    ) -> Result<StructureOrders<'b>, ValidateError> {
        let mut resolved = Vec::with_capacity(orders.len());
        for order in orders {
            resolved.push(StructureOrder {
                structure: self.structure(StructureId::new(order.structure))?,
                count: order.count,
            });
        }
        Ok(StructureOrders::from_vec(resolved))
    }

    pub fn resolve_structure_repairs<'b>(
        &'b self,
        repairs: &openapi_gen::StructureRepairs,
    ) -> Result<StructureRepairs<'b>, ValidateError> {
        let mut map = BTreeMap::new();
        for (key, repair) in &repairs.additional_properties {
            let (territory_id, structure_id) = parse_structure_repair_key(key)?;
            let territory = self.territory(territory_id)?;
            let structure = self.structure(structure_id)?;
            map.insert((territory, structure), *repair);
        }
        Ok(StructureRepairs::from_map(map))
    }

    pub fn resolve_purchases<'b>(
        &'b self,
        purchases: &openapi_gen::Purchases,
    ) -> Result<Purchases<'b>, ValidateError> {
        Ok(Purchases {
            units: self.resolve_stacks(purchases.units.as_ref())?,
            structures: self.resolve_structure_orders(&purchases.structures)?,
            repairs: self.resolve_structure_repairs(&purchases.repairs)?,
        })
    }

    pub fn structure_orders_to_wire(
        &self,
        orders: &StructureOrders<'_>,
    ) -> openapi_gen::StructureOrders {
        orders
            .iter()
            .map(|order| openapi_gen::StructureOrder {
                structure: order.structure.id.get(),
                count: order.count,
            })
            .collect()
    }

    pub fn structure_repairs_to_wire(
        &self,
        repairs: &StructureRepairs<'_>,
    ) -> openapi_gen::StructureRepairs {
        let mut additional_properties = BTreeMap::new();
        for ((territory, structure), repair) in repairs.iter() {
            additional_properties.insert(
                format!("{}:{}", territory.id.get(), structure.id.get()),
                repair,
            );
        }
        openapi_gen::StructureRepairs {
            additional_properties,
        }
    }

    pub fn purchases_to_wire(&self, purchases: &Purchases<'_>) -> openapi_gen::Purchases {
        openapi_gen::Purchases {
            units: Box::new(self.stacks_ids(&purchases.units)),
            structures: self.structure_orders_to_wire(&purchases.structures),
            repairs: self.structure_repairs_to_wire(&purchases.repairs),
        }
    }
}

fn parse_structure_repair_key(key: &str) -> Result<(TerritoryId, StructureId), ValidateError> {
    let (territory, structure) = key
        .split_once(':')
        .ok_or_else(|| ValidateError::InvalidStructureRepairKey(key.to_string()))?;
    let territory_id = territory
        .parse::<u16>()
        .map(TerritoryId::new)
        .map_err(|_| ValidateError::InvalidStructureRepairKey(key.to_string()))?;
    let structure_id = structure
        .parse::<u16>()
        .map(StructureId::new)
        .map_err(|_| ValidateError::InvalidStructureRepairKey(key.to_string()))?;
    Ok((territory_id, structure_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::{
        Alliance, CombatStats, HitConstraint, Power, Territory, Unit, UnitDomain,
    };
    use crate::domain::catalog::{Catalogs, StructureId};
    use crate::test_support::industrial_complex;

    #[test]
    fn bombing_damage_respects_cap() {
        let catalogs = Catalogs::from_parts(
            vec![Alliance::new("A")],
            vec![Power::new("P", 0u16, 20)],
            vec![Unit::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 1, 3),
                HitConstraint::Any,
                [],
            )],
            vec![Territory::land("T", 3, 0u16)],
            vec![industrial_complex()],
        )
        .expect("cap-test catalogs");
        let ic = catalogs.structure_at(StructureId::new(0));
        let mut placement = StructurePlacement {
            structure: ic,
            damage: 0,
        };
        let cap = bombing_damage_cap(placement, 3);
        assert_eq!(cap, 6);
        apply_bombing_damage(&mut placement, 5, cap);
        assert_eq!(placement.damage, 5);
        apply_bombing_damage(&mut placement, 3, cap);
        assert_eq!(placement.damage, 6);
    }
}
