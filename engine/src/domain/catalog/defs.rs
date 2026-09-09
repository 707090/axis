use std::borrow::Borrow;

use educe::Educe;

use super::ids::{AllianceId, PowerId, StructureId, TerritoryId, UnitId};
use crate::domain::api::openapi_gen::{
    CombatStats, HitConstraint, Structure, Territory, TerritoryKind, TerritoryTrait, Unit, UnitAbility, UnitAbilityBase, UnitAbilityCargo, UnitAbilityTag,
    UnitDomain,
};
use crate::domain::cargo::unit_matches_filter;

#[derive(Clone, Copy, Debug, Educe)]
#[educe(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AllianceDef<'a> {
    pub id: AllianceId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub name: &'a str,
}

impl<'a> Borrow<AllianceId> for AllianceDef<'a> {
    fn borrow(&self) -> &AllianceId {
        &self.id
    }
}

#[derive(Clone, Copy, Debug, Educe)]
#[educe(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PowerDef<'a> {
    pub id: PowerId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub name: &'a str,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub alliance: AllianceId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub starting_ipc: u16,
}

impl<'a> Borrow<PowerId> for PowerDef<'a> {
    fn borrow(&self) -> &PowerId {
        &self.id
    }
}

#[derive(Clone, Copy, Debug, Educe)]
#[educe(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnitDef<'a> {
    pub id: UnitId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub name: &'a str,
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

    pub fn has_ability(self, ability: impl Into<UnitAbility>) -> bool {
        self.wire.has_ability(ability)
    }

    pub fn ability_active(self, ability: impl Into<UnitAbility>, enemy_has_suppressor: impl Fn(UnitAbilityTag) -> bool) -> bool {
        self.wire.ability_active(ability, enemy_has_suppressor)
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

    pub(super) fn from_wire(id: UnitId, wire: &'a Unit) -> Self {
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

impl<'a> Borrow<UnitId> for UnitDef<'a> {
    fn borrow(&self) -> &UnitId {
        &self.id
    }
}

#[derive(Clone, Copy, Debug, Educe)]
#[educe(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StructureDef<'a> {
    pub id: StructureId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub name: &'a str,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub cost: u16,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub abilities: &'a [crate::domain::api::openapi_gen::StructureAbility],
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    wire: &'a Structure,
}

impl<'a> StructureDef<'a> {
    pub fn wire(self) -> &'a Structure {
        self.wire
    }

    pub(super) fn from_wire(id: StructureId, wire: &'a Structure) -> Self {
        Self {
            id,
            name: &wire.name,
            cost: wire.cost,
            abilities: &wire.abilities,
            wire,
        }
    }
}

impl<'a> Borrow<StructureId> for StructureDef<'a> {
    fn borrow(&self) -> &StructureId {
        &self.id
    }
}

#[derive(Clone, Copy, Debug, Educe)]
#[educe(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TerritoryDef<'a> {
    pub id: TerritoryId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub name: &'a str,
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

    pub(super) fn from_parts(
        id: TerritoryId,
        name: &'a str,
        kind: TerritoryKind,
        original_owner: Option<PowerDef<'a>>,
        ipc_value: u16,
        traits: &'a [TerritoryTrait],
        wire: &'a Territory,
    ) -> Self {
        Self {
            id,
            name,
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
