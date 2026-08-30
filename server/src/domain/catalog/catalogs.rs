use std::collections::BTreeMap;

use super::defs::{PowerDef, StructureDef, TerritoryDef, UnitDef};
use super::ids::{AllianceId, PowerId, StructureId, TerritoryId, UnitId};
use super::validate;
use crate::domain::api::openapi_gen;
use crate::domain::api::openapi_gen::{Alliance, Power, Structure, Territory, TerritoryKind, Unit};
use crate::domain::cargo::cargo_profile;
use crate::domain::ruleset::ValidateError;
use crate::domain::stack::{AbilityState, PlacedUnitStacks, UnitStack, UnitStacks};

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

    pub fn iter_alliances(&self) -> impl Iterator<Item = super::defs::AllianceDef<'_>> {
        self.alliances.iter().enumerate().map(|(index, alliance)| super::defs::AllianceDef {
            id: AllianceId::from_index(index),
            name: &alliance.name,
        })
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

    pub fn alliance(&self, id: AllianceId) -> Result<super::defs::AllianceDef<'_>, ValidateError> {
        let alliance = self.alliances.get(id.as_usize()).ok_or(ValidateError::UnknownAllianceId(id))?;
        Ok(super::defs::AllianceDef { id, name: &alliance.name })
    }

    pub fn power(&self, id: PowerId) -> Result<PowerDef<'_>, ValidateError> {
        let power = self.powers.get(id.as_usize()).ok_or(ValidateError::UnknownPower(id))?;
        Ok(PowerDef {
            id,
            name: &power.name,
            alliance: AllianceId::new(power.alliance),
            starting_ipc: power.starting_ipc,
        })
    }

    pub fn unit(&self, id: UnitId) -> Result<UnitDef<'_>, ValidateError> {
        let unit = self.units.get(id.as_usize()).ok_or(ValidateError::UnknownUnit(id))?;
        Ok(UnitDef::from_wire(id, unit))
    }

    pub fn territory(&self, id: TerritoryId) -> Result<TerritoryDef<'_>, ValidateError> {
        let territory = self.territories.get(id.as_usize()).ok_or(ValidateError::UnknownTerritory(id))?;
        Ok(territory_def_from_wire(self, id, territory))
    }

    /// Infallible catalog access for ids already known to belong to this catalog
    /// (engine-originated or previously resolved). Panics on a bad id.
    pub fn alliance_at(&self, id: AllianceId) -> super::defs::AllianceDef<'_> {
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
        let structure = self.structures.get(id.as_usize()).ok_or(ValidateError::UnknownStructure(id))?;
        Ok(StructureDef::from_wire(id, structure))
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
        let power = self.power(PowerId::new(stack.power))?;
        let unit = self.unit(UnitId::new(stack.unit))?;
        let expected = AbilityState::for_unit(unit);
        let wire = stack.abilities.as_ref();

        if wire.cargo.is_some() && expected.cargo.is_none() {
            return Err(ValidateError::UnexpectedStackAbility {
                unit: unit.id,
                ability: "cargo",
            });
        }
        if wire.fuel.is_some() && expected.fuel.is_none() {
            return Err(ValidateError::UnexpectedStackAbility {
                unit: unit.id,
                ability: "fuel",
            });
        }

        let cargo = if let Some(cargo) = &wire.cargo {
            Some(self.resolve_stacks(cargo.as_ref())?)
        } else if expected.cargo.is_some() {
            Some(UnitStacks::new())
        } else {
            None
        };

        let fuel = if let Some(fuel) = wire.fuel {
            Some(u16::try_from(fuel).map_err(|_| ValidateError::ValueOutOfRange {
                field: "abilities.fuel",
                value: u16::MAX,
            })?)
        } else {
            expected.fuel
        };

        Ok(UnitStack {
            power,
            unit,
            count: stack.count,
            moved: stack.moved.unwrap_or(false),
            abilities: AbilityState { cargo, fuel },
        })
    }

    /// Resolve wire stacks into lifetime-resolved catalog references.
    pub fn resolve_stacks<'a>(&'a self, stacks: &openapi_gen::UnitStacks) -> Result<UnitStacks<'a>, ValidateError> {
        let mut out = UnitStacks::new();
        for stack in stacks.iter() {
            if crate::domain::api::convert::wire_stack_count(stack) > 0 {
                out.push(self.resolve_stack(stack)?);
            }
        }
        Ok(out)
    }

    /// Encode a lifetime-resolved stack as a wire model.
    pub fn stack_to_wire(&self, stack: &UnitStack<'_>) -> openapi_gen::UnitStack {
        openapi_gen::UnitStack {
            power: stack.power.id.get(),
            unit: stack.unit.id.get(),
            count: stack.count,
            moved: Some(stack.moved),
            abilities: Box::new(openapi_gen::AbilityState {
                cargo: if let Some(cargo) = &stack.abilities.cargo {
                    Some(Box::new(self.stacks_ids(cargo)))
                } else if cargo_profile(stack.unit.abilities).is_some() {
                    Some(Box::new(openapi_gen::UnitStacks::new()))
                } else {
                    None
                },
                fuel: stack.abilities.fuel.map(i64::from),
            }),
        }
    }

    /// Encode lifetime-resolved stacks as wire models.
    pub fn stacks_ids(&self, stacks: &UnitStacks<'_>) -> openapi_gen::UnitStacks {
        stacks.iter().filter(|stack| stack.count > 0).map(|stack| Box::new(self.stack_to_wire(stack))).collect()
    }

    /// Resolve wire-format territory placements into catalog references.
    pub fn resolve_placed_stacks<'a>(&'a self, placements: &BTreeMap<TerritoryId, openapi_gen::UnitStacks>) -> Result<PlacedUnitStacks<'a>, ValidateError> {
        let mut placed = PlacedUnitStacks::new();
        for (territory_id, stacks) in placements {
            let territory = self.territory_at(*territory_id);
            let stacks = self.resolve_stacks(stacks)?;
            for stack in stacks {
                let unit = stack.unit;
                let unit_id = unit.id;
                let domain = unit.domain;
                placed.merge(territory, stack).map_err(|err| match err {
                    crate::action::error::NextPhaseError::DomainMismatch { .. } => ValidateError::DomainMismatch {
                        unit: unit_id,
                        domain,
                        territory: *territory_id,
                        kind: territory.kind,
                    },
                    other => panic!("unexpected placement error: {other:?}"),
                })?;
            }
        }
        Ok(placed)
    }

    /// Encode lifetime-resolved territory placements as wire-format stacks.
    pub fn placed_stacks_ids(&self, placed: &PlacedUnitStacks<'_>) -> openapi_gen::MobilizationActionPlacements {
        crate::domain::api::convert::mobilization_placements_to_openapi(
            &placed.iter().map(|(territory, stacks)| (territory.id, self.stacks_ids(stacks))).collect(),
        )
    }
}

fn territory_def_from_wire<'a>(catalogs: &'a Catalogs, id: TerritoryId, territory: &'a Territory) -> TerritoryDef<'a> {
    match territory {
        Territory::TerritoryLand(land) => TerritoryDef::from_parts(
            id,
            &land.land.name,
            TerritoryKind::Land,
            land.land.original_owner.map(|power| catalogs.power_at(PowerId::new(power))),
            land.land.ipc_value,
            &land.land.traits,
            territory,
        ),
        Territory::TerritorySea(sea) => TerritoryDef::from_parts(id, &sea.sea.name, TerritoryKind::Sea, None, 0, &[], territory),
    }
}
