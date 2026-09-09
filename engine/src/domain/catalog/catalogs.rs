use std::collections::BTreeMap;

use super::defs::{AllianceDef, PowerDef, StructureDef, TerritoryDef, UnitDef};
use super::ids::{AllianceId, PowerId, StructureId, TerritoryId, UnitId};
use super::resolved::CatalogResolved;
use super::validate;
use crate::domain::api::openapi_gen;
use crate::domain::api::openapi_gen::{Alliance, Power, Structure, Territory, Unit};
use crate::domain::ruleset::ValidateError;
use crate::domain::stack::{PlacedUnitStacks, UnitStack, UnitStacks};

#[derive(Clone, Debug, PartialEq)]
pub struct Catalogs {
    pub alliances: Vec<Alliance>,
    pub powers: Vec<Power>,
    pub units: Vec<Unit>,
    pub territories: Vec<Territory>,
    pub structures: Vec<Structure>,
}

impl Catalogs {
    pub fn from_parts(
        alliances: Vec<Alliance>,
        powers: Vec<Power>,
        units: Vec<Unit>,
        territories: Vec<Territory>,
        structures: Vec<Structure>,
    ) -> Result<Self, Vec<ValidateError>> {
        let catalogs = Self {
            alliances,
            powers,
            units,
            territories,
            structures,
        };
        catalogs.validate()?;
        Ok(catalogs)
    }

    pub fn validate(&self) -> Result<(), Vec<ValidateError>> {
        validate::validate(self)
    }

    pub fn iter_alliances(&self) -> impl Iterator<Item = AllianceDef<'_>> {
        self.alliances.iter().enumerate().map(|(index, _)| self.alliance_at(AllianceId::from_index(index)))
    }

    pub fn iter_powers(&self) -> impl Iterator<Item = PowerDef<'_>> {
        self.powers.iter().enumerate().map(|(index, _)| self.power_at(PowerId::from_index(index)))
    }

    pub fn iter_units(&self) -> impl Iterator<Item = UnitDef<'_>> {
        self.units.iter().enumerate().map(|(index, _)| self.unit_at(UnitId::from_index(index)))
    }

    pub fn iter_territories(&self) -> impl Iterator<Item = TerritoryDef<'_>> {
        self.territories.iter().enumerate().map(|(index, _)| self.territory_at(TerritoryId::from_index(index)))
    }

    pub fn iter_structures(&self) -> impl Iterator<Item = StructureDef<'_>> {
        self.structures.iter().enumerate().map(|(index, _)| self.structure_at(StructureId::from_index(index)))
    }

    pub fn alliance(&self, id: AllianceId) -> Result<AllianceDef<'_>, ValidateError> {
        AllianceDef::from_wire(self, &id)
    }

    pub fn power(&self, id: PowerId) -> Result<PowerDef<'_>, ValidateError> {
        PowerDef::from_wire(self, &id)
    }

    pub fn unit(&self, id: UnitId) -> Result<UnitDef<'_>, ValidateError> {
        UnitDef::from_wire(self, &id)
    }

    pub fn territory(&self, id: TerritoryId) -> Result<TerritoryDef<'_>, ValidateError> {
        TerritoryDef::from_wire(self, &id)
    }

    /// Infallible catalog access for ids already known to belong to this catalog
    /// (engine-originated or previously resolved). Panics on a bad id.
    pub fn alliance_at(&self, id: AllianceId) -> AllianceDef<'_> {
        self.alliance(id).unwrap_or_else(|_| panic!("unknown alliance `{id}` after validation"))
    }

    pub fn power_at(&self, id: PowerId) -> PowerDef<'_> {
        self.power(id).unwrap_or_else(|_| panic!("unknown power `{id}` after validation"))
    }

    pub fn unit_at(&self, id: UnitId) -> UnitDef<'_> {
        self.unit(id).unwrap_or_else(|_| panic!("unknown unit `{id}` after validation"))
    }

    pub fn territory_at(&self, id: TerritoryId) -> TerritoryDef<'_> {
        self.territory(id).unwrap_or_else(|_| panic!("unknown territory `{id}` after validation"))
    }

    pub fn structure(&self, id: StructureId) -> Result<StructureDef<'_>, ValidateError> {
        StructureDef::from_wire(self, &id)
    }

    pub fn structure_at(&self, id: StructureId) -> StructureDef<'_> {
        self.structure(id).unwrap_or_else(|_| panic!("unknown structure `{id}` after validation"))
    }

    /// The next power in catalog order after `power`, wrapping to the first.
    pub fn next_power_after(&self, power: PowerDef<'_>) -> PowerDef<'_> {
        let next = (power.id.as_usize() + 1) % self.powers.len();
        self.power_at(PowerId::from_index(next))
    }

    /// Resolve a wire stack into lifetime-resolved catalog references.
    pub fn resolve_stack<'a>(&'a self, stack: &openapi_gen::UnitStack) -> Result<UnitStack<'a>, ValidateError> {
        UnitStack::from_wire(self, stack)
    }

    /// Resolve wire stacks into lifetime-resolved catalog references.
    pub fn resolve_stacks<'a>(&'a self, stacks: &openapi_gen::UnitStacks) -> Result<UnitStacks<'a>, ValidateError> {
        UnitStacks::from_wire(self, stacks)
    }

    /// Encode a lifetime-resolved stack as a wire model.
    pub fn stack_to_wire(&self, stack: &UnitStack<'_>) -> openapi_gen::UnitStack {
        UnitStack::to_wire(self, stack)
    }

    /// Encode lifetime-resolved stacks as wire models.
    pub fn stacks_ids(&self, stacks: &UnitStacks<'_>) -> openapi_gen::UnitStacks {
        UnitStacks::to_wire(self, stacks)
    }

    /// Resolve wire-format territory placements into catalog references.
    pub fn resolve_placed_stacks<'a>(&'a self, placements: &BTreeMap<TerritoryId, openapi_gen::UnitStacks>) -> Result<PlacedUnitStacks<'a>, ValidateError> {
        PlacedUnitStacks::from_wire(self, placements)
    }

    /// Encode lifetime-resolved territory placements as wire-format stacks.
    pub fn placed_stacks_ids(&self, placed: &PlacedUnitStacks<'_>) -> openapi_gen::PlacedUnitStacks {
        crate::domain::api::convert::placed_unit_stacks_to_openapi(&PlacedUnitStacks::to_wire(self, placed))
    }
}
