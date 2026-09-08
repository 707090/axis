use std::borrow::Borrow;
use std::cmp::Ordering;
use std::hash::{Hash, Hasher};

use super::ids::{AllianceId, PowerId, StructureId, TerritoryId, UnitId};
use crate::domain::api::openapi_gen::{
    CombatStats, HitConstraint, Structure, Territory, TerritoryKind, TerritoryTrait, Unit, UnitAbility, UnitAbilityBase, UnitAbilityCargo, UnitAbilityTag,
    UnitDomain,
};
use crate::domain::cargo::unit_matches_filter;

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
    pub abilities: &'a [crate::domain::api::openapi_gen::StructureAbility],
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
