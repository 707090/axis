//! Extension impls for OpenAPI-generated catalog wire types.

use super::openapi_gen::{
    HitConstraint, Territory, TerritoryKind, TerritoryTrait, UnitAbility, UnitAbilityBase, UnitAbilityTag, UnitAbilityTagged, UnitDomain,
};
use crate::domain::catalog::{PowerId, UnitDef};

#[cfg(any(test, feature = "test-support"))]
use super::openapi_gen::{
    Alliance, CargoLayout, CombatStats, LandTerritory, Power, SeaTerritory, Structure, StructureAbility, TerritoryLand, TerritorySea, Unit, UnitAbilityBombard,
    UnitAbilityBombardAbility, UnitAbilityCargo, UnitAbilityCargoAbility, UnitAbilityImmunity, UnitAbilityImmunityAbility, UnitAbilitySupport,
    UnitAbilitySupportAbility, UnitAbilitySupportStat,
};

// ---------------------------------------------------------------------------
// Alliances and powers (test / test-support constructors)
// ---------------------------------------------------------------------------

#[cfg(any(test, feature = "test-support"))]
impl Alliance {
    pub fn new() -> Self {
        Self {}
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Power {
    pub fn new(alliance: impl Into<crate::domain::api::openapi_gen::AllianceId>, starting_ipc: u16) -> Self {
        Self {
            alliance: alliance.into(),
            starting_ipc,
        }
    }
}

// ---------------------------------------------------------------------------
// Territories
// ---------------------------------------------------------------------------

#[cfg(any(test, feature = "test-support"))]
impl Territory {
    pub fn land(ipc_value: u16, original_owner: impl Into<crate::domain::api::openapi_gen::PowerId>) -> Self {
        Self::TerritoryLand(TerritoryLand {
            land: LandTerritory {
                ipc_value,
                original_owner: Some(original_owner.into()),
                traits: Vec::new(),
            },
        })
    }

    pub fn land_neutral(ipc_value: u16) -> Self {
        Self::TerritoryLand(TerritoryLand {
            land: LandTerritory {
                ipc_value,
                original_owner: None,
                traits: Vec::new(),
            },
        })
    }

    pub fn sea() -> Self {
        Self::TerritorySea(TerritorySea { sea: SeaTerritory {} })
    }

    pub fn with_trait(mut self, trait_: TerritoryTrait) -> Self {
        if let Self::TerritoryLand(land) = &mut self {
            if !land.land.traits.contains(&trait_) {
                land.land.traits.push(trait_);
            }
        }
        self
    }
}

impl Territory {
    pub fn original_owner(&self) -> Option<PowerId> {
        match self {
            Self::TerritoryLand(land) => land.land.original_owner.map(PowerId::new),
            Self::TerritorySea(_) => None,
        }
    }

    pub fn has_trait(&self, trait_: TerritoryTrait) -> bool {
        match self {
            Self::TerritoryLand(land) => land.land.traits.contains(&trait_),
            Self::TerritorySea(_) => false,
        }
    }
}

// ---------------------------------------------------------------------------
// Structures (test / test-support constructors)
// ---------------------------------------------------------------------------

#[cfg(any(test, feature = "test-support"))]
impl Structure {
    pub fn new(cost: u16, abilities: impl IntoIterator<Item = StructureAbility>) -> Self {
        Self {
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

#[cfg(any(test, feature = "test-support"))]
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
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Unit {
    pub fn new(
        domain: UnitDomain,
        stats: CombatStats,
        hit_constraint: HitConstraint,
        abilities: impl IntoIterator<Item = crate::domain::api::openapi_gen::UnitAbility>,
    ) -> Self {
        Self {
            domain,
            stats,
            hit_constraint,
            abilities: abilities.into_iter().collect(),
        }
    }
}

impl From<UnitAbilityTag> for UnitAbility {
    fn from(name: UnitAbilityTag) -> Self {
        Self::named(name)
    }
}

impl From<UnitAbilityBase> for UnitAbility {
    fn from(ability: UnitAbilityBase) -> Self {
        Self { ability, suppressed_by: None }
    }
}

impl UnitAbility {
    pub fn named(name: UnitAbilityTag) -> Self {
        Self {
            ability: UnitAbilityBase::UnitAbilityTagged(UnitAbilityTagged { ability: name }),
            suppressed_by: None,
        }
    }

    pub fn base(&self) -> &UnitAbilityBase {
        &self.ability
    }

    pub fn tag(&self) -> Option<UnitAbilityTag> {
        match &self.ability {
            UnitAbilityBase::UnitAbilityTagged(tagged) => Some(tagged.ability),
            _ => None,
        }
    }

    /// True when this entry is not suppressed by an enemy-held tag.
    pub fn is_active(&self, enemy_has_suppressor: impl Fn(UnitAbilityTag) -> bool) -> bool {
        match self.suppressed_by {
            None => true,
            Some(tag) => !enemy_has_suppressor(tag),
        }
    }

    pub fn matches(&self, query: &UnitAbility) -> bool {
        match (&self.ability, &query.ability) {
            (UnitAbilityBase::UnitAbilityTagged(ability), UnitAbilityBase::UnitAbilityTagged(query)) => ability.ability == query.ability,
            (UnitAbilityBase::UnitAbilityCargo(ability), UnitAbilityBase::UnitAbilityCargo(query)) => ability == query,
            (UnitAbilityBase::UnitAbilityBombard(ability), UnitAbilityBase::UnitAbilityBombard(query)) => ability == query,
            (UnitAbilityBase::UnitAbilityImmunity(ability), UnitAbilityBase::UnitAbilityImmunity(query)) => ability == query,
            (UnitAbilityBase::UnitAbilitySupport(ability), UnitAbilityBase::UnitAbilitySupport(query)) => ability == query,
            _ => false,
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl UnitAbility {
    pub fn cargo(layouts: impl Into<Vec<CargoLayout>>) -> Self {
        Self {
            ability: UnitAbilityBase::UnitAbilityCargo(UnitAbilityCargo {
                ability: UnitAbilityCargoAbility::Cargo,
                layouts: layouts.into(),
            }),
            suppressed_by: None,
        }
    }

    pub fn bombard(attack: u16) -> Self {
        Self {
            ability: UnitAbilityBase::UnitAbilityBombard(UnitAbilityBombard {
                ability: UnitAbilityBombardAbility::Bombard,
                attack,
            }),
            suppressed_by: None,
        }
    }

    pub fn immunity(from: crate::domain::api::openapi_gen::UnitFilter) -> Self {
        Self {
            ability: UnitAbilityBase::UnitAbilityImmunity(UnitAbilityImmunity {
                ability: UnitAbilityImmunityAbility::Immunity,
                from,
            }),
            suppressed_by: None,
        }
    }

    pub fn support(stat: UnitAbilitySupportStat, bonus: u16, capacity_per_supporter: u16, targets: crate::domain::api::openapi_gen::UnitFilter) -> Self {
        Self {
            ability: UnitAbilityBase::UnitAbilitySupport(UnitAbilitySupport {
                ability: UnitAbilitySupportAbility::Support,
                stat,
                bonus,
                capacity_per_supporter,
                targets,
            }),
            suppressed_by: None,
        }
    }

    pub fn suppressed(mut self, suppressed_by: UnitAbilityTag) -> Self {
        self.suppressed_by = Some(suppressed_by);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::{CargoSlot, UnitAbilitySupportStat, UnitFilterInclude};

    fn carrier_cargo() -> UnitAbility {
        UnitAbility::cargo([CargoLayout {
            slots: vec![CargoSlot {
                min: 0,
                max: 2,
                filter: crate::domain::api::openapi_gen::UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![4] }),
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
    fn matches_support_by_params() {
        let targets = crate::domain::api::openapi_gen::UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![0] });
        let ability = UnitAbility::support(UnitAbilitySupportStat::Attack, 1, 2, targets.clone());
        assert!(ability.matches(&UnitAbility::support(UnitAbilitySupportStat::Attack, 1, 2, targets.clone())));
        assert!(!ability.matches(&UnitAbility::support(UnitAbilitySupportStat::Attack, 1, 1, targets)));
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
                filter: crate::domain::api::openapi_gen::UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![4] },),
            }],
        }])));
        assert!(!ability.matches(&UnitAbilityTag::FirstStrike.into()));
    }

    #[test]
    fn nested_suppressed_first_strike_round_trips() {
        let json = r#"{"ability":{"ability":"FirstStrike"},"suppressed_by":"AntiSubmarine"}"#;
        let ability: UnitAbility = serde_json::from_str(json).expect("deserialize");
        assert_eq!(ability.suppressed_by, Some(UnitAbilityTag::AntiSubmarine));
        assert!(ability.matches(&UnitAbilityTag::FirstStrike.into()));
        let encoded = serde_json::to_value(&ability).expect("serialize");
        assert_eq!(encoded["ability"]["ability"], "FirstStrike");
        assert_eq!(encoded["suppressed_by"], "AntiSubmarine");
    }

    #[test]
    fn nested_suppressed_immunity_round_trips() {
        let json = r#"{"ability":{"ability":"Immunity","from":{"Include":[4,5]}},"suppressed_by":"AntiSubmarine"}"#;
        let ability: UnitAbility = serde_json::from_str(json).expect("deserialize");
        assert_eq!(ability.suppressed_by, Some(UnitAbilityTag::AntiSubmarine));
        assert!(matches!(ability.base(), UnitAbilityBase::UnitAbilityImmunity(_)));
        let encoded = serde_json::to_value(&ability).expect("serialize");
        assert_eq!(encoded["ability"]["ability"], "Immunity");
        assert_eq!(encoded["suppressed_by"], "AntiSubmarine");
        assert_eq!(encoded["ability"]["from"]["Include"], serde_json::json!([4, 5]));
    }
}
