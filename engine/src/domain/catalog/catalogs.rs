use super::defs::{AllianceDef, PowerDef, StructureDef, TerritoryDef, UnitDef};
use super::ids::{AllianceId, PowerId, StructureId, TerritoryId, UnitId};
use super::resolved::CatalogResolved;
use super::validate;
use crate::domain::api::openapi_gen::{Alliance, Power, Structure, Territory, Unit};
use crate::domain::ruleset::ValidateError;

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
        self.alliances.iter().enumerate().map(|(index, _)| AllianceDef::expect_from_wire(self, &AllianceId::from_index(index)))
    }

    pub fn iter_powers(&self) -> impl Iterator<Item = PowerDef<'_>> {
        self.powers.iter().enumerate().map(|(index, _)| PowerDef::expect_from_wire(self, &PowerId::from_index(index)))
    }

    pub fn iter_units(&self) -> impl Iterator<Item = UnitDef<'_>> {
        self.units.iter().enumerate().map(|(index, _)| UnitDef::expect_from_wire(self, &UnitId::from_index(index)))
    }

    pub fn iter_territories(&self) -> impl Iterator<Item = TerritoryDef<'_>> {
        self.territories.iter().enumerate().map(|(index, _)| TerritoryDef::expect_from_wire(self, &TerritoryId::from_index(index)))
    }

    pub fn iter_structures(&self) -> impl Iterator<Item = StructureDef<'_>> {
        self.structures.iter().enumerate().map(|(index, _)| StructureDef::expect_from_wire(self, &StructureId::from_index(index)))
    }

    /// The next power in catalog order after `power`, wrapping to the first.
    pub fn next_power_after(&self, power: PowerDef<'_>) -> PowerDef<'_> {
        let next = (power.id.as_usize() + 1) % self.powers.len();
        PowerDef::expect_from_wire(self, &PowerId::from_index(next))
    }
}
