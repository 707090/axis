use crate::catalog::PowerId;
use crate::catalog::UnitDef;
use crate::openapi_gen::{
    Alliance, CargoLayout, CombatStats, HitConstraint, LandTerritory, Power, SeaTerritory,
    Structure, StructureAbility, StructureAbilityBombingTarget,
    StructureAbilityBombingTargetAbility, StructureAbilityMobilize,
    StructureAbilityMobilizeAbility, StructureCap, Territory, TerritoryKind, TerritoryLand,
    TerritorySea, TerritoryTrait, Unit, UnitAbility, UnitAbilityBombard, UnitAbilityBombardAbility,
    UnitAbilityCargo, UnitAbilityCargoAbility, UnitAbilityName, UnitDomain,
};

impl Alliance {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

impl Power {
    pub fn new(
        name: impl Into<String>,
        alliance: impl Into<crate::openapi_gen::AllianceId>,
        starting_ipc: u16,
    ) -> Self {
        Self {
            name: name.into(),
            alliance: alliance.into(),
            starting_ipc,
        }
    }
}

impl Territory {
    pub fn land(
        name: impl Into<String>,
        ipc_value: u16,
        original_owner: impl Into<crate::openapi_gen::PowerId>,
    ) -> Self {
        Self::TerritoryLand(TerritoryLand {
            land: LandTerritory {
                name: name.into(),
                ipc_value,
                original_owner: Some(original_owner.into()),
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

    pub fn kind(&self) -> TerritoryKind {
        match self {
            Self::TerritoryLand(_) => TerritoryKind::Land,
            Self::TerritorySea(_) => TerritoryKind::Sea,
        }
    }

    pub fn original_owner(&self) -> Option<PowerId> {
        match self {
            Self::TerritoryLand(land) => land.land.original_owner.map(PowerId::new),
            Self::TerritorySea(_) => None,
        }
    }

    pub fn ipc_value(&self) -> u16 {
        match self {
            Self::TerritoryLand(land) => land.land.ipc_value,
            Self::TerritorySea(_) => 0,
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
            HitConstraint::NonSubmersible => !target.has_ability(UnitAbilityName::Submersible),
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
        abilities: impl IntoIterator<Item = crate::openapi_gen::UnitAbility>,
    ) -> Self {
        Self {
            name: name.into(),
            domain,
            stats,
            hit_constraint,
            abilities: abilities.into_iter().collect(),
        }
    }
}

// TODO: This should really take any unitability not just named ones
pub fn unit_has_ability(unit: &Unit, ability: UnitAbilityName) -> bool {
    unit.abilities
        .iter()
        .any(|entry| matches!(entry, UnitAbility::UnitAbilityName(name) if *name == ability))
}

pub fn ability_named(name: UnitAbilityName) -> UnitAbility {
    UnitAbility::UnitAbilityName(name)
}

pub fn ability_cargo(layouts: impl Into<Vec<CargoLayout>>) -> UnitAbility {
    UnitAbility::UnitAbilityCargo(UnitAbilityCargo {
        ability: UnitAbilityCargoAbility::Cargo,
        layouts: layouts.into(),
    })
}

pub fn ability_bombard(attack: u16) -> UnitAbility {
    UnitAbility::UnitAbilityBombard(UnitAbilityBombard {
        ability: UnitAbilityBombardAbility::Bombard,
        attack,
    })
}

impl Structure {
    pub fn new(
        name: impl Into<String>,
        cost: u16,
        abilities: impl IntoIterator<Item = StructureAbility>,
    ) -> Self {
        Self {
            name: name.into(),
            cost,
            abilities: abilities.into_iter().collect(),
        }
    }
}

pub fn ability_mobilize(cap: StructureCap) -> StructureAbility {
    StructureAbility::StructureAbilityMobilize(StructureAbilityMobilize {
        ability: StructureAbilityMobilizeAbility::Mobilize,
        cap,
    })
}

pub fn ability_bombing_target(max_damage: StructureCap) -> StructureAbility {
    StructureAbility::StructureAbilityBombingTarget(StructureAbilityBombingTarget {
        ability: StructureAbilityBombingTargetAbility::BombingTarget,
        max_damage,
    })
}
