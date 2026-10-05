use std::borrow::Borrow;

use educe::Educe;

use super::Catalogs;
use super::ids::{AllianceId, PowerId, StructureId, TechId, TerritoryId, UnitId};
use super::resolved::CatalogResolved;
use crate::domain::api::openapi_gen::{
    CombatStats, HitConstraint, Structure, Tech, Territory, TerritoryKind, TerritoryTrait, Unit, UnitAbility, UnitAbilityBase, UnitAbilityCargo,
    UnitAbilityTag, UnitDomain, StructureCap, StructureAbility
};
use crate::domain::ruleset::ValidateError;
use crate::domain::stack::unit_matches_filter;

#[derive(Clone, Copy, Debug, Educe)]
#[educe(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AllianceDef<'a> {
    pub id: AllianceId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    _marker: std::marker::PhantomData<&'a ()>,
}

impl<'a> Borrow<AllianceId> for AllianceDef<'a> {
    fn borrow(&self) -> &AllianceId {
        &self.id
    }
}

impl<'a> CatalogResolved<'a> for AllianceDef<'a> {
    type Input = AllianceId;
    type Output = AllianceDef<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, input: &AllianceId) -> Result<AllianceDef<'a>, ValidateError> {
        catalogs.alliances.get(input).ok_or(ValidateError::UnknownAllianceId(*input))?;
        Ok(AllianceDef {
            id: *input,
            _marker: std::marker::PhantomData,
        })
    }

    fn to_wire(_catalogs: &Catalogs<'_>, output: &AllianceDef<'a>) -> AllianceId {
        output.id
    }
}

#[derive(Clone, Copy, Debug, Educe)]
#[educe(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PowerDef<'a> {
    pub id: PowerId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub alliance: AllianceId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub starting_ipc: u16,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    _marker: std::marker::PhantomData<&'a ()>,
}

impl<'a> Borrow<PowerId> for PowerDef<'a> {
    fn borrow(&self) -> &PowerId {
        &self.id
    }
}

impl<'a> CatalogResolved<'a> for PowerDef<'a> {
    type Input = PowerId;
    type Output = PowerDef<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, input: &PowerId) -> Result<PowerDef<'a>, ValidateError> {
        let power = catalogs.powers.get(input).ok_or(ValidateError::UnknownPower(*input))?;
        Ok(PowerDef {
            id: *input,
            alliance: AllianceId::new(power.alliance),
            starting_ipc: power.starting_ipc,
            _marker: std::marker::PhantomData,
        })
    }

    fn to_wire(_catalogs: &Catalogs<'_>, output: &PowerDef<'a>) -> PowerId {
        output.id
    }
}

#[derive(Clone, Copy, Debug, Educe)]
#[educe(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnitDef<'a> {
    pub id: UnitId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub domain: UnitDomain,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub stats: CombatStats,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub hit_constraint: HitConstraint,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub abilities: &'a [UnitAbility],
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    wire: &'a Unit,
}

impl<'a> UnitDef<'a> {
    pub fn wire(self) -> &'a Unit {
        self.wire
    }

    pub fn get_ability(self, ability: impl Into<UnitAbility>) -> Option<&'a UnitAbility> {
        let ability = ability.into();
        self.abilities.iter().find(|entry| entry.matches(&ability))
    }

    pub fn has_ability(self, ability: impl Into<UnitAbility>) -> bool {
        let ability = ability.into();
        self.abilities.iter().any(|entry| entry.matches(&ability))
    }

    /// Active Immunity whose `from` filter matches `firer`.
    pub fn active_immunity_blocks(self, firer: UnitId, enemy_has_suppressor: impl Fn(UnitAbilityTag) -> bool) -> bool {
        self.abilities.iter().any(|entry| {
            let UnitAbilityBase::UnitAbilityImmunity(immunity) = entry.base() else {
                return false;
            };
            entry.is_active(&enemy_has_suppressor) && unit_matches_filter(firer, &immunity.from)
        })
    }

    pub fn cargo_profile(self) -> Option<&'a UnitAbilityCargo> {
        self.abilities.iter().find_map(|entry| match entry.base() {
            UnitAbilityBase::UnitAbilityCargo(profile) => Some(profile),
            _ => None,
        })
    }

    /// Whether this unit is a 1942 2e transport (Passive cargo carrier).
    ///
    /// TODO: Passive + cargo is 1942 rules overfitting — prefer an edition-generic transport
    /// identity later.
    pub fn is_1942_transport(self) -> bool {
        self.has_ability(UnitAbilityTag::Passive) && self.cargo_profile().is_some()
    }

    /// The `Bombard.attack` value, if this unit carries a shore-bombardment ability.
    pub fn bombard_attack(self) -> Option<u16> {
        self.abilities.iter().find_map(|entry| match entry.base() {
            UnitAbilityBase::UnitAbilityBombard(bombard) => Some(bombard.attack),
            _ => None,
        })
    }
}

impl<'a> Borrow<UnitId> for UnitDef<'a> {
    fn borrow(&self) -> &UnitId {
        &self.id
    }
}

impl<'a> CatalogResolved<'a> for UnitDef<'a> {
    type Input = UnitId;
    type Output = UnitDef<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, input: &UnitId) -> Result<UnitDef<'a>, ValidateError> {
        let unit = *catalogs.units.get(input).ok_or(ValidateError::UnknownUnit(*input))?;
        Ok(UnitDef {
            id: *input,
            domain: unit.domain,
            stats: unit.stats,
            hit_constraint: unit.hit_constraint,
            abilities: &unit.abilities,
            wire: unit,
        })
    }

    fn to_wire(_catalogs: &Catalogs<'_>, output: &UnitDef<'a>) -> UnitId {
        output.id
    }
}

#[derive(Clone, Copy, Debug, Educe)]
#[educe(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StructureDef<'a> {
    pub id: StructureId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub cost: u16,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub abilities: &'a [crate::domain::api::openapi_gen::StructureAbility],
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    wire: &'a Structure,
}

impl<'a> StructureDef<'a> {

    pub fn is_bombing_target(&self) -> bool {
        self.abilities.iter().any(|ability| matches!(ability, StructureAbility::StructureAbilityBombingTarget(_)))
    }

    pub fn bombing_target_max_damage(&self, territory_ipc: u16) -> Option<u16> {
        self.abilities.iter().find_map(|ability| {
            if let StructureAbility::StructureAbilityBombingTarget(target) = ability {
                match target.max_damage {
                    StructureCap::TerritoryIpc => Some(territory_ipc),
                    StructureCap::DoubleTerritoryIpc => Some(territory_ipc.saturating_mul(2)),
                }
            } else {
                None
            }
        })
    }

    pub fn has_mobilize_ability(&self) -> bool {
        self.abilities.iter().any(|ability| matches!(ability, StructureAbility::StructureAbilityMobilize(_)))
    }

    pub fn mobilize_max_capacity(&self, territory_ipc: u16) -> Option<u16> {
        // Max units mobilizable at this IC: territory IPC minus bombing damage (0 if damage exceeds IPC).
        self
            .abilities
            .iter()
            .find_map(|ability| match ability {
                StructureAbility::StructureAbilityMobilize(mobilize) => Some(match mobilize.cap {
                    StructureCap::TerritoryIpc => territory_ipc,
                    StructureCap::DoubleTerritoryIpc => territory_ipc.saturating_mul(2),
                }),
                _ => None,
            })
    }

    pub fn wire(self) -> &'a Structure {
        self.wire
    }
}

impl<'a> Borrow<StructureId> for StructureDef<'a> {
    fn borrow(&self) -> &StructureId {
        &self.id
    }
}

impl<'a> CatalogResolved<'a> for StructureDef<'a> {
    type Input = StructureId;
    type Output = StructureDef<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, input: &StructureId) -> Result<StructureDef<'a>, ValidateError> {
        let structure = *catalogs.structures.get(input).ok_or(ValidateError::UnknownStructure(*input))?;
        Ok(StructureDef {
            id: *input,
            cost: structure.cost,
            abilities: &structure.abilities,
            wire: structure,
        })
    }

    fn to_wire(_catalogs: &Catalogs<'_>, output: &StructureDef<'a>) -> StructureId {
        output.id
    }
}

#[derive(Clone, Copy, Debug, Educe)]
#[educe(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TechDef<'a> {
    pub id: TechId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    wire: &'a Tech,
}

impl<'a> TechDef<'a> {
    pub fn wire(self) -> &'a Tech {
        self.wire
    }
}

impl<'a> Borrow<TechId> for TechDef<'a> {
    fn borrow(&self) -> &TechId {
        &self.id
    }
}

impl<'a> CatalogResolved<'a> for TechDef<'a> {
    type Input = TechId;
    type Output = TechDef<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, input: &TechId) -> Result<TechDef<'a>, ValidateError> {
        let tech = *catalogs.techs.get(input).ok_or(ValidateError::UnknownTech(*input))?;
        Ok(TechDef { id: *input, wire: tech })
    }

    fn to_wire(_catalogs: &Catalogs<'_>, output: &TechDef<'a>) -> TechId {
        output.id
    }
}

#[derive(Clone, Copy, Debug, Educe)]
#[educe(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TerritoryDef<'a> {
    pub id: TerritoryId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub kind: TerritoryKind,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub original_owner: Option<PowerDef<'a>>,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub ipc_value: u16,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub traits: &'a [TerritoryTrait],
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    wire: &'a Territory,
}

impl<'a> TerritoryDef<'a> {
    pub fn wire(self) -> &'a Territory {
        self.wire
    }

    pub fn has_trait(self, trait_: TerritoryTrait) -> bool {
        self.traits.contains(&trait_)
    }

    pub(crate) fn from_parts(
        id: TerritoryId,
        kind: TerritoryKind,
        original_owner: Option<PowerDef<'a>>,
        ipc_value: u16,
        traits: &'a [TerritoryTrait],
        wire: &'a Territory,
    ) -> Self {
        Self {
            id,
            kind,
            original_owner,
            ipc_value,
            traits,
            wire,
        }
    }
}

impl<'a> Borrow<TerritoryId> for TerritoryDef<'a> {
    fn borrow(&self) -> &TerritoryId {
        &self.id
    }
}

impl<'a> CatalogResolved<'a> for TerritoryDef<'a> {
    type Input = TerritoryId;
    type Output = TerritoryDef<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, input: &TerritoryId) -> Result<TerritoryDef<'a>, ValidateError> {
        let territory = *catalogs.territories.get(input).ok_or(ValidateError::UnknownTerritory(*input))?;
        Ok(match territory {
            Territory::TerritoryLand(land) => TerritoryDef::from_parts(
                *input,
                TerritoryKind::Land,
                land.land.original_owner.map(|power| PowerDef::expect_from_wire(&catalogs, &(PowerId::new(power)))),
                land.land.ipc_value,
                &land.land.traits,
                territory,
            ),
            Territory::TerritorySea(_) => TerritoryDef::from_parts(*input, TerritoryKind::Sea, None, 0, &[], territory),
        })
    }

    fn to_wire(_catalogs: &Catalogs<'_>, output: &TerritoryDef<'a>) -> TerritoryId {
        output.id
    }
}
