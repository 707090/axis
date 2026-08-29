use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::hash::{Hash, Hasher};

use super::cargo::cargo_profile;
use super::ruleset::{CatalogKind, ValidateError};
use super::stack::{AbilityState, PlacedUnitStacks, UnitStack, UnitStacks};
use crate::domain::api::openapi_gen;
use crate::domain::api::openapi_gen::{
    Alliance, CombatStats, HitConstraint, Power, Structure, Territory, TerritoryKind,
    TerritoryTrait, Unit, UnitAbility, UnitDomain,
};

macro_rules! int_id {
    ($name:ident) => {
        #[derive(
            Clone,
            Copy,
            Debug,
            Eq,
            PartialEq,
            Ord,
            PartialOrd,
            Hash,
            serde::Serialize,
            serde::Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(u16);

        impl $name {
            pub const fn new(id: u16) -> Self {
                Self(id)
            }

            pub const fn get(self) -> u16 {
                self.0
            }

            pub const fn as_usize(self) -> usize {
                self.0 as usize
            }

            pub fn from_index(index: usize) -> Self {
                let id = u16::try_from(index).expect("catalog exceeds u16::MAX");
                Self::new(id)
            }
        }

        impl From<u16> for $name {
            fn from(value: u16) -> Self {
                Self::new(value)
            }
        }

        impl From<u8> for $name {
            fn from(value: u8) -> Self {
                Self::new(u16::from(value))
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

int_id!(AllianceId);
int_id!(PowerId);
int_id!(UnitId);
int_id!(TerritoryId);
int_id!(StructureId);

#[derive(Clone, Copy, Debug)]
pub struct AllianceDef<'a> {
    pub id: AllianceId,
    pub name: &'a str,
}

impl<'a> PartialEq for AllianceDef<'a> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<'a> Eq for AllianceDef<'a> {}

impl<'a> PartialOrd for AllianceDef<'a> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<'a> Ord for AllianceDef<'a> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.id.cmp(&other.id)
    }
}

impl<'a> Hash for AllianceDef<'a> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl<'a> Borrow<AllianceId> for AllianceDef<'a> {
    fn borrow(&self) -> &AllianceId {
        &self.id
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PowerDef<'a> {
    pub id: PowerId,
    pub name: &'a str,
    pub alliance: AllianceId,
    pub starting_ipc: u16,
}

impl<'a> PartialEq for PowerDef<'a> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<'a> Eq for PowerDef<'a> {}

impl<'a> PartialOrd for PowerDef<'a> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<'a> Ord for PowerDef<'a> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.id.cmp(&other.id)
    }
}

impl<'a> Hash for PowerDef<'a> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl<'a> Borrow<PowerId> for PowerDef<'a> {
    fn borrow(&self) -> &PowerId {
        &self.id
    }
}

#[derive(Clone, Copy, Debug)]
pub struct UnitDef<'a> {
    pub id: UnitId,
    pub name: &'a str,
    pub domain: UnitDomain,
    pub stats: CombatStats,
    pub hit_constraint: HitConstraint,
    pub abilities: &'a [UnitAbility],
    wire: &'a Unit,
}

impl<'a> UnitDef<'a> {
    pub fn wire(self) -> &'a Unit {
        self.wire
    }

    pub fn has_ability(self, ability: impl Into<UnitAbility>) -> bool {
        self.wire.has_ability(ability)
    }

    fn from_wire(id: UnitId, wire: &'a Unit) -> Self {
        Self {
            id,
            name: &wire.name,
            domain: wire.domain,
            stats: wire.stats,
            hit_constraint: wire.hit_constraint,
            abilities: &wire.abilities,
            wire,
        }
    }
}

impl<'a> PartialEq for UnitDef<'a> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<'a> Eq for UnitDef<'a> {}

impl<'a> PartialOrd for UnitDef<'a> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<'a> Ord for UnitDef<'a> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.id.cmp(&other.id)
    }
}

impl<'a> Hash for UnitDef<'a> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl<'a> Borrow<UnitId> for UnitDef<'a> {
    fn borrow(&self) -> &UnitId {
        &self.id
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StructureDef<'a> {
    pub id: StructureId,
    pub name: &'a str,
    pub cost: u16,
    pub abilities: &'a [openapi_gen::StructureAbility],
    wire: &'a Structure,
}

impl<'a> StructureDef<'a> {
    pub fn wire(self) -> &'a Structure {
        self.wire
    }

    fn from_wire(id: StructureId, wire: &'a Structure) -> Self {
        Self {
            id,
            name: &wire.name,
            cost: wire.cost,
            abilities: &wire.abilities,
            wire,
        }
    }
}

impl<'a> PartialEq for StructureDef<'a> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<'a> Eq for StructureDef<'a> {}

impl<'a> PartialOrd for StructureDef<'a> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<'a> Ord for StructureDef<'a> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.id.cmp(&other.id)
    }
}

impl<'a> Hash for StructureDef<'a> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl<'a> Borrow<StructureId> for StructureDef<'a> {
    fn borrow(&self) -> &StructureId {
        &self.id
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TerritoryDef<'a> {
    pub id: TerritoryId,
    pub name: &'a str,
    pub kind: TerritoryKind,
    pub original_owner: Option<PowerDef<'a>>,
    pub ipc_value: u16,
    pub traits: &'a [TerritoryTrait],
    wire: &'a Territory,
}

impl<'a> TerritoryDef<'a> {
    pub fn wire(self) -> &'a Territory {
        self.wire
    }

    pub fn has_trait(self, trait_: TerritoryTrait) -> bool {
        self.traits.contains(&trait_)
    }

    fn from_wire(catalogs: &'a Catalogs, id: TerritoryId, territory: &'a Territory) -> Self {
        match territory {
            Territory::TerritoryLand(land) => Self {
                id,
                name: &land.land.name,
                kind: TerritoryKind::Land,
                original_owner: land
                    .land
                    .original_owner
                    .map(|power| catalogs.power_at(PowerId::new(power))),
                ipc_value: land.land.ipc_value,
                traits: &land.land.traits,
                wire: territory,
            },
            Territory::TerritorySea(sea) => Self {
                id,
                name: &sea.sea.name,
                kind: TerritoryKind::Sea,
                original_owner: None,
                ipc_value: 0,
                traits: &[],
                wire: territory,
            },
        }
    }
}

impl<'a> PartialEq for TerritoryDef<'a> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<'a> Eq for TerritoryDef<'a> {}

impl<'a> PartialOrd for TerritoryDef<'a> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<'a> Ord for TerritoryDef<'a> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.id.cmp(&other.id)
    }
}

impl<'a> Hash for TerritoryDef<'a> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl<'a> Borrow<TerritoryId> for TerritoryDef<'a> {
    fn borrow(&self) -> &TerritoryId {
        &self.id
    }
}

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
        let mut errors = Vec::new();
        if self.alliances.is_empty() {
            errors.push(ValidateError::NoValues {
                kind: CatalogKind::Alliance,
            });
        }
        if self.powers.is_empty() {
            errors.push(ValidateError::NoValues {
                kind: CatalogKind::Power,
            });
        }
        if self.units.is_empty() {
            errors.push(ValidateError::NoValues {
                kind: CatalogKind::Unit,
            });
        }
        if self.territories.is_empty() {
            errors.push(ValidateError::NoValues {
                kind: CatalogKind::Territory,
            });
        }
        check_unique_names(
            CatalogKind::Alliance,
            self.alliances.iter().map(|alliance| alliance.name.as_str()),
            &mut errors,
        );
        check_unique_names(
            CatalogKind::Power,
            self.powers.iter().map(|power| power.name.as_str()),
            &mut errors,
        );
        check_unique_names(
            CatalogKind::Unit,
            self.units.iter().map(|unit| unit.name.as_str()),
            &mut errors,
        );
        check_unique_names(
            CatalogKind::Territory,
            self.territories.iter().map(Territory::name),
            &mut errors,
        );
        check_unique_names(
            CatalogKind::Structure,
            self.structures
                .iter()
                .map(|structure| structure.name.as_str()),
            &mut errors,
        );
        errors.extend(self.reference_errors());
        errors.extend(self.cargo_profile_errors());
        errors.extend(self.structure_ability_errors());
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    pub fn iter_alliances(&self) -> impl Iterator<Item = AllianceDef<'_>> {
        self.alliances
            .iter()
            .enumerate()
            .map(|(index, alliance)| AllianceDef {
                id: AllianceId::from_index(index),
                name: &alliance.name,
            })
    }

    pub fn iter_powers(&self) -> impl Iterator<Item = PowerDef<'_>> {
        self.powers
            .iter()
            .enumerate()
            .map(|(index, _)| self.power_at(PowerId::from_index(index)))
    }

    pub fn iter_units(&self) -> impl Iterator<Item = UnitDef<'_>> {
        self.units
            .iter()
            .enumerate()
            .map(|(index, _)| self.unit_at(UnitId::from_index(index)))
    }

    pub fn iter_territories(&self) -> impl Iterator<Item = TerritoryDef<'_>> {
        self.territories
            .iter()
            .enumerate()
            .map(|(index, _)| self.territory_at(TerritoryId::from_index(index)))
    }

    pub fn iter_structures(&self) -> impl Iterator<Item = StructureDef<'_>> {
        self.structures
            .iter()
            .enumerate()
            .map(|(index, _)| self.structure_at(StructureId::from_index(index)))
    }

    pub fn alliance(&self, id: AllianceId) -> Result<AllianceDef<'_>, ValidateError> {
        let alliance = self
            .alliances
            .get(id.as_usize())
            .ok_or(ValidateError::UnknownAllianceId(id))?;
        Ok(AllianceDef {
            id,
            name: &alliance.name,
        })
    }

    pub fn power(&self, id: PowerId) -> Result<PowerDef<'_>, ValidateError> {
        let power = self
            .powers
            .get(id.as_usize())
            .ok_or(ValidateError::UnknownPower(id))?;
        Ok(PowerDef {
            id,
            name: &power.name,
            alliance: AllianceId::new(power.alliance),
            starting_ipc: power.starting_ipc,
        })
    }

    pub fn unit(&self, id: UnitId) -> Result<UnitDef<'_>, ValidateError> {
        let unit = self
            .units
            .get(id.as_usize())
            .ok_or(ValidateError::UnknownUnit(id))?;
        Ok(UnitDef::from_wire(id, unit))
    }

    pub fn territory(&self, id: TerritoryId) -> Result<TerritoryDef<'_>, ValidateError> {
        let territory = self
            .territories
            .get(id.as_usize())
            .ok_or(ValidateError::UnknownTerritory(id))?;
        Ok(TerritoryDef::from_wire(self, id, territory))
    }

    /// Infallible catalog access for ids already known to belong to this catalog
    /// (engine-originated or previously resolved). Panics on a bad id.
    pub fn alliance_at(&self, id: AllianceId) -> AllianceDef<'_> {
        self.alliance(id)
            .unwrap_or_else(|_| panic!("unknown alliance `{id}` after validation"))
    }

    pub fn power_at(&self, id: PowerId) -> PowerDef<'_> {
        self.power(id)
            .unwrap_or_else(|_| panic!("unknown power `{id}` after validation"))
    }

    pub fn unit_at(&self, id: UnitId) -> UnitDef<'_> {
        self.unit(id)
            .unwrap_or_else(|_| panic!("unknown unit `{id}` after validation"))
    }

    pub fn territory_at(&self, id: TerritoryId) -> TerritoryDef<'_> {
        self.territory(id)
            .unwrap_or_else(|_| panic!("unknown territory `{id}` after validation"))
    }

    pub fn structure(&self, id: StructureId) -> Result<StructureDef<'_>, ValidateError> {
        let structure = self
            .structures
            .get(id.as_usize())
            .ok_or(ValidateError::UnknownStructure(id))?;
        Ok(StructureDef::from_wire(id, structure))
    }

    pub fn structure_at(&self, id: StructureId) -> StructureDef<'_> {
        self.structure(id)
            .unwrap_or_else(|_| panic!("unknown structure `{id}` after validation"))
    }

    /// The next power in catalog order after `power`, wrapping to the first.
    pub fn next_power_after(&self, power: PowerDef<'_>) -> PowerDef<'_> {
        let next = (power.id.as_usize() + 1) % self.powers.len();
        self.power_at(PowerId::from_index(next))
    }

    /// Resolve a wire stack into lifetime-resolved catalog references.
    pub fn resolve_stack<'a>(
        &'a self,
        stack: &openapi_gen::UnitStack,
    ) -> Result<UnitStack<'a>, ValidateError> {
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
            Some(
                u16::try_from(fuel).map_err(|_| ValidateError::ValueOutOfRange {
                    field: "abilities.fuel",
                    value: u16::MAX,
                })?,
            )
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
    pub fn resolve_stacks<'a>(
        &'a self,
        stacks: &openapi_gen::UnitStacks,
    ) -> Result<UnitStacks<'a>, ValidateError> {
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
        stacks
            .iter()
            .filter(|stack| stack.count > 0)
            .map(|stack| Box::new(self.stack_to_wire(stack)))
            .collect()
    }

    /// Resolve wire-format territory placements into catalog references.
    pub fn resolve_placed_stacks<'a>(
        &'a self,
        placements: &BTreeMap<TerritoryId, openapi_gen::UnitStacks>,
    ) -> Result<PlacedUnitStacks<'a>, ValidateError> {
        let mut placed = PlacedUnitStacks::new();
        for (territory_id, stacks) in placements {
            let territory = self.territory_at(*territory_id);
            let stacks = self.resolve_stacks(stacks)?;
            for stack in stacks {
                let unit = stack.unit;
                let unit_id = unit.id;
                let domain = unit.domain;
                placed.merge(territory, stack).map_err(|err| match err {
                    crate::action::error::NextPhaseError::DomainMismatch { .. } => {
                        ValidateError::DomainMismatch {
                            unit: unit_id,
                            domain,
                            territory: *territory_id,
                            kind: territory.kind,
                        }
                    }
                    other => panic!("unexpected placement error: {other:?}"),
                })?;
            }
        }
        Ok(placed)
    }

    /// Encode lifetime-resolved territory placements as wire-format stacks.
    pub fn placed_stacks_ids(
        &self,
        placed: &PlacedUnitStacks<'_>,
    ) -> openapi_gen::MobilizationActionPlacements {
        crate::domain::api::convert::mobilization_placements_to_openapi(
            &placed
                .iter()
                .map(|(territory, stacks)| (territory.id, self.stacks_ids(stacks)))
                .collect(),
        )
    }

    fn has_alliance(&self, id: AllianceId) -> bool {
        self.alliance(id).is_ok()
    }

    fn has_power(&self, id: PowerId) -> bool {
        self.power(id).is_ok()
    }

    fn has_structure(&self, id: StructureId) -> bool {
        self.structure(id).is_ok()
    }

    fn structure_ability_errors(&self) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        for (index, structure) in self.structures.iter().enumerate() {
            let structure_id = StructureId::from_index(index);
            let mut mobilize = 0u8;
            let mut bombing_target = 0u8;
            for ability in &structure.abilities {
                match ability {
                    openapi_gen::StructureAbility::StructureAbilityMobilize(_) => {
                        mobilize += 1;
                    }
                    openapi_gen::StructureAbility::StructureAbilityBombingTarget(_) => {
                        bombing_target += 1;
                    }
                }
            }
            if mobilize > 1 {
                errors.push(ValidateError::DuplicateStructureAbility {
                    structure: structure_id,
                    ability: "Mobilize",
                });
            }
            if bombing_target > 1 {
                errors.push(ValidateError::DuplicateStructureAbility {
                    structure: structure_id,
                    ability: "BombingTarget",
                });
            }
        }
        errors
    }

    fn cargo_profile_errors(&self) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        let unit_count = self.units.len();
        for (index, unit) in self.units.iter().enumerate() {
            let owner = UnitId::from_index(index);
            if let Some(profile) = super::cargo::cargo_profile(&unit.abilities) {
                errors.extend(super::cargo::validate_cargo_profile(
                    owner, profile, unit_count,
                ));
            }
        }
        errors
    }

    fn reference_errors(&self) -> Vec<ValidateError> {
        let mut errors = Vec::new();

        for power in self.iter_powers() {
            if !self.has_alliance(power.alliance) {
                errors.push(ValidateError::UnknownAlliance {
                    power: power.id,
                    alliance: power.alliance,
                });
            }
        }

        for (index, territory) in self.territories.iter().enumerate() {
            let territory_id = TerritoryId::from_index(index);
            if let Some(owner) = territory.original_owner() {
                if !self.has_power(owner) {
                    errors.push(ValidateError::UnknownOriginalOwner {
                        territory: territory_id,
                        power: owner,
                    });
                }
            }
        }

        errors
    }
}

fn check_unique_names<'a>(
    kind: CatalogKind,
    names: impl Iterator<Item = &'a str>,
    errors: &mut Vec<ValidateError>,
) {
    let mut seen = BTreeSet::new();
    for name in names {
        if !seen.insert(name) {
            errors.push(ValidateError::DuplicateName {
                kind: kind.clone(),
                name: name.to_string(),
            });
        }
    }
}
