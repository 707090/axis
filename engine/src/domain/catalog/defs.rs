use std::borrow::Borrow;

use educe::Educe;

use super::ids::{AllianceId, PowerId, StructureId, TechId, TerritoryId, UnitId};
use crate::domain::api::openapi_gen::{
    CombatStats, HitConstraint, Structure as ApiStructure, StructureAbility, StructureCap, Tech as ApiTech, Territory as ApiTerritory, TerritoryKind,
    TerritoryTrait, Unit as ApiUnit, UnitAbility, UnitAbilityBase, UnitAbilityCargo, UnitAbilityTag, UnitDomain,
};
use crate::domain::rules::ValidateError;
use crate::domain::stack::unit_matches_filter;

/// Catalog entry for an [`AllianceId`]. Display name lives in the strings pack.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Alliance {
    pub id: AllianceId,
}

impl Alliance {
    pub(crate) fn from_api(id: AllianceId, _wire: &crate::domain::api::openapi_gen::Alliance) -> Self {
        Self { id }
    }

    #[cfg(any(test, feature = "test-support"))]

    pub(crate) fn to_api(&self) -> crate::domain::api::openapi_gen::Alliance {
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
    pub(crate) fn from_api(id: PowerId, wire: &crate::domain::api::openapi_gen::Power) -> Self {
        Self {
            id,
            alliance: AllianceId::new(wire.alliance),
            starting_ipc: wire.starting_ipc,
        }
    }

    #[cfg(any(test, feature = "test-support"))]

    pub(crate) fn to_api(&self) -> crate::domain::api::openapi_gen::Power {
        crate::domain::api::openapi_gen::Power {
            alliance: self.alliance.get(),
            starting_ipc: self.starting_ipc,
        }
    }
}

/// Catalog entry for a [`UnitId`].
#[derive(Clone, Debug, Educe)]
#[educe(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Unit {
    pub id: UnitId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub domain: UnitDomain,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub stats: CombatStats,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub hit_constraint: HitConstraint,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub abilities: Vec<UnitAbility>,
}

impl Unit {
    pub(crate) fn from_api(id: UnitId, wire: &ApiUnit) -> Self {
        Self {
            id,
            domain: wire.domain,
            stats: wire.stats,
            hit_constraint: wire.hit_constraint,
            abilities: wire.abilities.clone(),
        }
    }

    #[cfg(any(test, feature = "test-support"))]

    pub(crate) fn to_api(&self) -> ApiUnit {
        ApiUnit {
            abilities: self.abilities.clone(),
            domain: self.domain,
            hit_constraint: self.hit_constraint,
            stats: self.stats,
        }
    }

    pub fn get_ability(&self, ability: impl Into<UnitAbility>) -> Option<&UnitAbility> {
        let ability = ability.into();
        self.abilities.iter().find(|entry| entry.matches(&ability))
    }

    pub fn has_ability(&self, ability: impl Into<UnitAbility>) -> bool {
        let ability = ability.into();
        self.abilities.iter().any(|entry| entry.matches(&ability))
    }

    /// Active Immunity whose `from` filter matches `firer`.
    pub fn active_immunity_blocks(&self, firer: UnitId, enemy_has_suppressor: impl Fn(UnitAbilityTag) -> bool) -> bool {
        self.abilities.iter().any(|entry| {
            let UnitAbilityBase::UnitAbilityImmunity(immunity) = entry.base() else {
                return false;
            };
            entry.is_active(&enemy_has_suppressor) && unit_matches_filter(firer, &immunity.from)
        })
    }

    pub fn cargo_profile(&self) -> Option<&UnitAbilityCargo> {
        self.abilities.iter().find_map(|entry| match entry.base() {
            UnitAbilityBase::UnitAbilityCargo(profile) => Some(profile),
            _ => None,
        })
    }

    /// Whether this unit is a 1942 2e transport (Passive cargo carrier).
    ///
    /// TODO: Passive + cargo is 1942 rules overfitting — prefer an edition-generic transport
    /// identity later.
    pub fn is_1942_transport(&self) -> bool {
        self.has_ability(UnitAbilityTag::Passive) && self.cargo_profile().is_some()
    }

    /// The `Bombard.attack` value, if this unit carries a shore-bombardment ability.
    pub fn bombard_attack(&self) -> Option<u16> {
        self.abilities.iter().find_map(|entry| match entry.base() {
            UnitAbilityBase::UnitAbilityBombard(bombard) => Some(bombard.attack),
            _ => None,
        })
    }
}

impl Borrow<UnitId> for Unit {
    fn borrow(&self) -> &UnitId {
        &self.id
    }
}

/// Catalog entry for a [`StructureId`].
#[derive(Clone, Debug, Educe)]
#[educe(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Structure {
    pub id: StructureId,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub cost: u16,
    #[educe(PartialEq(ignore), PartialOrd(ignore), Ord(ignore), Hash(ignore))]
    pub abilities: Vec<StructureAbility>,
}

impl Structure {
    pub(crate) fn from_api(id: StructureId, wire: &ApiStructure) -> Self {
        Self {
            id,
            cost: wire.cost,
            abilities: wire.abilities.clone(),
        }
    }

    #[cfg(any(test, feature = "test-support"))]

    pub(crate) fn to_api(&self) -> ApiStructure {
        ApiStructure {
            abilities: self.abilities.clone(),
            cost: self.cost,
        }
    }

    pub fn is_bombing_target(&self) -> bool {
        self.abilities.iter().any(|ability| matches!(ability, StructureAbility::StructureAbilityBombingTarget(_)))
    }

    pub fn bombing_target_max_damage(&self, territory_ipc: u16) -> Option<u16> {
        self.abilities.iter().find_map(|ability| {
            if let StructureAbility::StructureAbilityBombingTarget(target) = ability {
                Some(target.max_damage.resolve(territory_ipc))
            } else {
                None
            }
        })
    }

    /// Whether this structure accepts damage from the given bombing source kind.
    pub fn accepts_bombing_source(&self, source: crate::domain::api::openapi_gen::BombingTargetSource) -> bool {
        self.abilities.iter().any(|ability| {
            matches!(
                ability,
                StructureAbility::StructureAbilityBombingTarget(target) if target.source.contains(&source)
            )
        })
    }

    pub fn has_rocket_launch(&self) -> bool {
        self.abilities.iter().any(|ability| matches!(ability, StructureAbility::StructureAbilityRocketLaunch(_)))
    }

    pub fn has_mobilize_ability(&self) -> bool {
        self.abilities.iter().any(|ability| matches!(ability, StructureAbility::StructureAbilityMobilize(_)))
    }

    /// Mobilize production cap from the structure catalog, if this structure can mobilize.
    pub fn mobilize_max_capacity(&self) -> Option<&StructureCap> {
        self.abilities.iter().find_map(|ability| match ability {
            StructureAbility::StructureAbilityMobilize(mobilize) => Some(&mobilize.cap),
            _ => None,
        })
    }
}

impl Borrow<StructureId> for Structure {
    fn borrow(&self) -> &StructureId {
        &self.id
    }
}

/// Catalog entry for a [`TechId`]. The wire [`ApiTech`] carries no data today.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Tech {
    pub id: TechId,
}

impl Tech {
    pub(crate) fn from_api(id: TechId, _wire: &ApiTech) -> Self {
        Self { id }
    }

    #[cfg(any(test, feature = "test-support"))]

    pub(crate) fn to_api(&self) -> ApiTech {
        ApiTech {}
    }
}

impl Borrow<TechId> for Tech {
    fn borrow(&self) -> &TechId {
        &self.id
    }
}

/// Compact `Copy` set of [`TerritoryTrait`]s (the wire form's `Vec<TerritoryTrait>` isn't `Copy`,
/// and territories are passed around by value pervasively). Capacity matches the number of
/// `TerritoryTrait` variants, so a deduplicated set can never overflow it.
pub type TerritoryTraits = tinyvec::ArrayVec<[TerritoryTrait; 4]>;

fn territory_traits_from_api(wire: &[TerritoryTrait]) -> TerritoryTraits {
    let mut traits = TerritoryTraits::new();
    for &trait_ in wire {
        if !traits.contains(&trait_) {
            traits.push(trait_);
        }
    }
    traits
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
        self.traits.contains(&trait_)
    }

    /// `powers` must already hold every power this territory's `original_owner` can reference —
    /// i.e. alliances/powers must be parsed before territories.
    pub(crate) fn from_api(id: TerritoryId, wire: &ApiTerritory, powers: &std::collections::BTreeMap<PowerId, Power>) -> Result<Self, ValidateError> {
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
                    traits: territory_traits_from_api(&land.land.traits),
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

    #[cfg(any(test, feature = "test-support"))]

    pub(crate) fn to_api(&self) -> ApiTerritory {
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
