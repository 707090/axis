use std::collections::BTreeMap;

use crate::catalog::{Catalogs, StructureDef, TerritoryDef};
use crate::catalog::{StructureId, TerritoryId};
use crate::openapi_gen;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructurePlacement<'a> {
    pub structure: StructureDef<'a>,
    pub damage: u16,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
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
    ) -> Result<StructurePlacement<'b>, crate::ruleset::ValidateError> {
        Ok(StructurePlacement {
            structure: self.structure(StructureId::new(placement.structure))?,
            damage: placement.damage,
        })
    }

    pub fn resolve_placed_structures<'b>(
        &'b self,
        placements: &BTreeMap<TerritoryId, openapi_gen::StructurePlacement>,
    ) -> Result<PlacedStructures<'b>, crate::ruleset::ValidateError> {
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
}
