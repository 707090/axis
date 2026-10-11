use std::borrow::Borrow;

use educe::Educe;

use super::Catalogs;
use super::ids::{AllianceId, PowerId, StructureId, TechId, TerritoryId, UnitId};
use super::resolved::CatalogResolved;
use crate::domain::api::openapi_gen::{
    CombatStats, HitConstraint, Structure, StructureAbility, StructureCap, Tech, Territory as ApiTerritory, TerritoryKind, TerritoryTrait, Unit, UnitAbility,
    UnitAbilityBase, UnitAbilityCargo, UnitAbilityTag, UnitDomain,
};
use crate::domain::ruleset::ValidateError;
use crate::domain::stack::unit_matches_filter;

/// Catalog entry for an [`AllianceId`]. Display name lives in the strings pack.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Alliance {
    pub id: AllianceId,
}

impl Alliance {
    pub(super) fn from_api(id: AllianceId, _wire: &crate::domain::api::openapi_gen::Alliance) -> Self {
        Self { id }
    }

    pub(super) fn to_api(&self) -> crate::domain::api::openapi_gen::Alliance {
        crate::domain::api::openapi_gen::Alliance {}
    }
}

/// Catalog entry for a [`PowerId`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Power {
    pub id: PowerId,
    pub alliance: AllianceId,
    pub starting_ipc: u16,
}

impl Power {
    pub(super) fn from_api(id: PowerId, wire: &crate::domain::api::openapi_gen::Power) -> Self {
        Self {
            id,
            alliance: AllianceId::new(wire.alliance),
            starting_ipc: wire.starting_ipc,
        }
    }

    pub(super) fn to_api(&self) -> crate::domain::api::openapi_gen::Power {
        crate::domain::api::openapi_gen::Power {
            alliance: self.alliance.get(),
            starting_ipc: self.starting_ipc,
        }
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
        self.abilities.iter().find_map(|ability| match ability {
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

/// Compact `Copy` set of [`TerritoryTrait`]s (the wire form's `Vec<TerritoryTrait>` isn't `Copy`,
/// and territories are passed around by value pervasively).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct TerritoryTraits(u8);

impl TerritoryTraits {
    fn bit(trait_: TerritoryTrait) -> u8 {
        match trait_ {
            TerritoryTrait::VictoryCity => 1 << 0,
            TerritoryTrait::Capital => 1 << 1,
            TerritoryTrait::Neutral => 1 << 2,
            TerritoryTrait::Impassable => 1 << 3,
        }
    }

    pub fn contains(self, trait_: TerritoryTrait) -> bool {
        self.0 & Self::bit(trait_) != 0
    }

    pub fn to_vec(self) -> Vec<TerritoryTrait> {
        [
            TerritoryTrait::VictoryCity,
            TerritoryTrait::Capital,
            TerritoryTrait::Neutral,
            TerritoryTrait::Impassable,
        ]
        .into_iter()
        .filter(|&trait_| self.contains(trait_))
        .collect()
    }
}

impl FromIterator<TerritoryTrait> for TerritoryTraits {
    fn from_iter<I: IntoIterator<Item = TerritoryTrait>>(iter: I) -> Self {
        let mut bits = 0u8;
        for trait_ in iter {
            bits |= Self::bit(trait_);
        }
        Self(bits)
    }
}

/// Catalog entry for a [`TerritoryId`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Territory {
    pub id: TerritoryId,
    pub kind: TerritoryKind,
    pub original_owner: Option<Power>,
    pub ipc_value: u16,
    pub traits: TerritoryTraits,
}

impl Borrow<TerritoryId> for Territory {
    fn borrow(&self) -> &TerritoryId {
        &self.id
    }
}

impl Territory {
    pub fn has_trait(self, trait_: TerritoryTrait) -> bool {
        self.traits.contains(trait_)
    }

    /// `powers` must already hold every power this territory's `original_owner` can reference —
    /// i.e. alliances/powers must be parsed before territories.
    pub(super) fn from_api(id: TerritoryId, wire: &ApiTerritory, powers: &std::collections::BTreeMap<PowerId, Power>) -> Result<Self, ValidateError> {
        match wire {
            ApiTerritory::TerritoryLand(land) => {
                let original_owner = match land.land.original_owner {
                    Some(raw) => {
                        let power_id = PowerId::new(raw);
                        Some(*powers.get(&power_id).ok_or(ValidateError::UnknownOriginalOwner {
                            territory: id,
                            power: power_id,
                        })?)
                    }
                    None => None,
                };
                Ok(Territory {
                    id,
                    kind: TerritoryKind::Land,
                    original_owner,
                    ipc_value: land.land.ipc_value,
                    traits: land.land.traits.iter().copied().collect(),
                })
            }
            ApiTerritory::TerritorySea(_) => Ok(Territory {
                id,
                kind: TerritoryKind::Sea,
                original_owner: None,
                ipc_value: 0,
                traits: TerritoryTraits::default(),
            }),
        }
    }

    pub(super) fn to_api(&self) -> ApiTerritory {
        match self.kind {
            TerritoryKind::Land => ApiTerritory::TerritoryLand(crate::domain::api::openapi_gen::TerritoryLand {
                land: crate::domain::api::openapi_gen::LandTerritory {
                    ipc_value: self.ipc_value,
                    original_owner: self.original_owner.map(|power| power.id.get()),
                    traits: self.traits.to_vec(),
                },
            }),
            TerritoryKind::Sea => ApiTerritory::TerritorySea(crate::domain::api::openapi_gen::TerritorySea {
                sea: crate::domain::api::openapi_gen::SeaTerritory {},
            }),
        }
    }
}
