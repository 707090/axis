use std::fmt;

use crate::openapi_gen::{
    Alliance, CombatStats, HitConstraint, LandTerritory, Power, SeaTerritory, Territory,
    TerritoryKind, TerritoryLand, TerritorySea, TerritoryTrait, Unit, UnitAbility,
    UnitAbilityCarrier, UnitAbilityCarrierAbility, UnitAbilityName, UnitAbilityTransport,
    UnitAbilityTransportAbility, UnitDomain,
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
    pub fn can_hit(self, target: &Unit) -> bool {
        match self {
            HitConstraint::Any => true,
            HitConstraint::Air => target.domain == UnitDomain::Air,
            HitConstraint::Sea => target.domain == UnitDomain::Sea,
            HitConstraint::NonSubmersible => {
                !unit_has_ability(target, UnitAbilityName::Submersible)
            }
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

pub fn ability_transport(capacity: u16) -> UnitAbility {
    UnitAbility::UnitAbilityTransport(UnitAbilityTransport {
        ability: UnitAbilityTransportAbility::Transport,
        capacity,
    })
}

pub fn ability_carrier(capacity: u16) -> UnitAbility {
    UnitAbility::UnitAbilityCarrier(UnitAbilityCarrier {
        ability: UnitAbilityCarrierAbility::Carrier,
        capacity,
    })
}
