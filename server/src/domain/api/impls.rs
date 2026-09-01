//! Extension impls for OpenAPI-generated catalog wire types.

use super::openapi_gen::{
    Alliance, CargoLayout, CombatStats, HitConstraint, LandTerritory, Power, SeaTerritory, Structure, StructureAbility, Territory, TerritoryKind,
    TerritoryLand, TerritorySea, TerritoryTrait, Unit, UnitAbility, UnitAbilityBombard, UnitAbilityBombardAbility, UnitAbilityCargo, UnitAbilityCargoAbility,
    UnitAbilityTag, UnitDomain,
};
use crate::domain::catalog::{PowerId, UnitDef};

// ---------------------------------------------------------------------------
// Alliances and powers
// ---------------------------------------------------------------------------

impl Alliance {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

impl Power {
    pub fn new(name: impl Into<String>, alliance: impl Into<crate::domain::api::openapi_gen::AllianceId>, starting_ipc: u16) -> Self {
        Self {
            name: name.into(),
            alliance: alliance.into(),
            starting_ipc,
        }
    }
}

// ---------------------------------------------------------------------------
// Territories
// ---------------------------------------------------------------------------

impl Territory {
    pub fn land(name: impl Into<String>, ipc_value: u16, original_owner: impl Into<crate::domain::api::openapi_gen::PowerId>) -> Self {
        Self::TerritoryLand(TerritoryLand {
            land: LandTerritory {
                name: name.into(),
                ipc_value,
                original_owner: Some(original_owner.into()),
                traits: Vec::new(),
            },
        })
    }

    pub fn land_neutral(name: impl Into<String>, ipc_value: u16) -> Self {
        Self::TerritoryLand(TerritoryLand {
            land: LandTerritory {
                name: name.into(),
                ipc_value,
                original_owner: None,
                traits: Vec::new(),
            },
        })
    }

    pub fn sea(name: impl Into<String>) -> Self {
        Self::TerritorySea(TerritorySea {
            sea: SeaTerritory { name: name.into() },
        })
    }

    pub fn name(&self) -> &str {
        match self {
            Self::TerritoryLand(land) => &land.land.name,
            Self::TerritorySea(sea) => &sea.sea.name,
        }
    }

    pub fn original_owner(&self) -> Option<PowerId> {
        match self {
            Self::TerritoryLand(land) => land.land.original_owner.map(PowerId::new),
            Self::TerritorySea(_) => None,
        }
    }

    pub fn with_trait(mut self, trait_: TerritoryTrait) -> Self {
        if let Self::TerritoryLand(land) = &mut self {
            if !land.land.traits.contains(&trait_) {
                land.land.traits.push(trait_);
            }
        }
        self
    }

    pub fn has_trait(&self, trait_: TerritoryTrait) -> bool {
        match self {
            Self::TerritoryLand(land) => land.land.traits.contains(&trait_),
            Self::TerritorySea(_) => false,
        }
    }
}

// ---------------------------------------------------------------------------
// Structures
// ---------------------------------------------------------------------------

impl Structure {
    pub fn new(name: impl Into<String>, cost: u16, abilities: impl IntoIterator<Item = StructureAbility>) -> Self {
        Self {
            name: name.into(),
            cost,
            abilities: abilities.into_iter().collect(),
        }
    }
}

// ---------------------------------------------------------------------------
// Units
// ---------------------------------------------------------------------------

impl UnitDomain {
    pub fn allowed_on(self, kind: TerritoryKind) -> bool {
        match (self, kind) {
            (UnitDomain::Land, TerritoryKind::Land) => true,
            (UnitDomain::Sea, TerritoryKind::Sea) => true,
            (UnitDomain::Air, _) => true,
            _ => false,
        }
    }
}

impl CombatStats {
    pub fn new(attack: u16, defense: u16, movement: u16, cost: u16) -> Self {
        Self {
            attack,
            defense,
            movement,
            cost,
        }
    }
}

impl HitConstraint {
    pub fn can_hit(self, target: UnitDef<'_>) -> bool {
        match self {
            HitConstraint::Any => true,
            HitConstraint::Air => target.domain == UnitDomain::Air,
            HitConstraint::Sea => target.domain == UnitDomain::Sea,
            HitConstraint::NonSubmersible => !target.has_ability(UnitAbilityTag::Submersible),
        }
    }

    /// Upgrade NonSubmersible to Any when the firer's side has anti-submarine support.
    pub fn with_antisubmarine_support(self) -> Self {
        match self {
            HitConstraint::NonSubmersible => HitConstraint::Any,
            other => other,
        }
    }
}

impl Unit {
    pub fn new(
        name: impl Into<String>,
        domain: UnitDomain,
        stats: CombatStats,
        hit_constraint: HitConstraint,
        abilities: impl IntoIterator<Item = crate::domain::api::openapi_gen::UnitAbility>,
    ) -> Self {
        Self {
            name: name.into(),
            domain,
            stats,
            hit_constraint,
            abilities: abilities.into_iter().collect(),
        }
    }

    pub fn has_ability(&self, ability: impl Into<UnitAbility>) -> bool {
        let ability = ability.into();
        self.abilities.iter().any(|entry| entry.matches(&ability))
    }
}

impl From<UnitAbilityTag> for UnitAbility {
    fn from(name: UnitAbilityTag) -> Self {
        Self::named(name)
    }
}

impl UnitAbility {
    pub fn named(name: UnitAbilityTag) -> Self {
        Self::UnitAbilityTag(name)
    }

    pub fn cargo(layouts: impl Into<Vec<CargoLayout>>) -> Self {
        Self::UnitAbilityCargo(UnitAbilityCargo {
            ability: UnitAbilityCargoAbility::Cargo,
            layouts: layouts.into(),
        })
    }

    pub fn bombard(attack: u16) -> Self {
        Self::UnitAbilityBombard(UnitAbilityBombard {
            ability: UnitAbilityBombardAbility::Bombard,
            attack,
        })
    }

    pub fn matches(&self, query: &UnitAbility) -> bool {
        match (self, query) {
            (Self::UnitAbilityTag(ability), Self::UnitAbilityTag(query)) => ability == query,
            (Self::UnitAbilityCargo(ability), Self::UnitAbilityCargo(query)) => ability == query,
            (Self::UnitAbilityBombard(ability), Self::UnitAbilityBombard(query)) => ability == query,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::{CargoSlot, CargoUnitFilterInclude};

    fn carrier_cargo() -> UnitAbility {
        UnitAbility::cargo([CargoLayout {
            slots: vec![CargoSlot {
                min: 0,
                max: 2,
                filter: crate::domain::api::openapi_gen::CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude { include: vec![4] }),
            }],
        }])
    }

    #[test]
    fn matches_named_abilities() {
        let ability = UnitAbility::named(UnitAbilityTag::Submersible);
        assert!(ability.matches(&UnitAbilityTag::Submersible.into()));
        assert!(!ability.matches(&UnitAbilityTag::FirstStrike.into()));
    }

    #[test]
    fn matches_bombard_by_attack_value() {
        let ability = UnitAbility::bombard(3);
        assert!(ability.matches(&UnitAbility::bombard(3)));
        assert!(!ability.matches(&UnitAbility::bombard(4)));
        assert!(!ability.matches(&UnitAbilityTag::FirstStrike.into()));
    }

    #[test]
    fn matches_cargo_by_layout() {
        let ability = carrier_cargo();
        assert!(ability.matches(&carrier_cargo()));
        assert!(!ability.matches(&UnitAbility::cargo([CargoLayout {
            slots: vec![CargoSlot {
                min: 0,
                max: 1,
                filter: crate::domain::api::openapi_gen::CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude { include: vec![4] },),
            }],
        }])));
        assert!(!ability.matches(&UnitAbilityTag::FirstStrike.into()));
    }

    #[test]
    fn unit_has_ability_accepts_any_unit_ability() {
        let unit = Unit::new(
            "Cruiser",
            UnitDomain::Sea,
            CombatStats::new(3, 3, 2, 12),
            HitConstraint::Any,
            [UnitAbility::bombard(3), carrier_cargo()],
        );

        assert!(unit.has_ability(UnitAbility::bombard(3)));
        assert!(!unit.has_ability(UnitAbility::bombard(4)));
        assert!(unit.has_ability(carrier_cargo()));
        assert!(!unit.has_ability(UnitAbilityTag::Submersible));
        assert!(!unit.has_ability(UnitAbilityTag::FirstStrike));
    }
}
