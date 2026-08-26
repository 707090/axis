use std::collections::BTreeSet;

use crate::territory::TerritoryKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum UnitDomain {
    Land,
    Air,
    Sea,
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CombatStats {
    pub attack: u8,
    pub defense: u8,
    pub movement: u8,
    pub cost: u8,
}

impl CombatStats {
    pub fn new(attack: u8, defense: u8, movement: u8, cost: u8) -> Self {
        Self {
            attack,
            defense,
            movement,
            cost,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum HitConstraint {
    Any,
    Air,
    Sea,
    NonSubmersible,
}

impl HitConstraint {
    pub fn can_hit(self, target: &Unit) -> bool {
        match self {
            HitConstraint::Any => true,
            HitConstraint::Air => target.domain == UnitDomain::Air,
            HitConstraint::Sea => target.domain == UnitDomain::Sea,
            HitConstraint::NonSubmersible => !target.abilities.contains(&UnitAbility::Submersible),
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum UnitAbility {
    Transport { capacity: u8 },
    Carrier { capacity: u8 },
    Bombard,
    Submersible,
    FirstStrike,
    AntiSubmarine,
    AntiAircraft,
    StrategicBomber,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Unit {
    pub name: String,
    pub domain: UnitDomain,
    pub stats: CombatStats,
    pub hit_constraint: HitConstraint,
    pub abilities: BTreeSet<UnitAbility>,
}

impl Unit {
    pub fn new(
        name: impl Into<String>,
        domain: UnitDomain,
        stats: CombatStats,
        hit_constraint: HitConstraint,
        abilities: impl IntoIterator<Item = UnitAbility>,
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
