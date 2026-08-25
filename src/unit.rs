use std::collections::BTreeSet;

use crate::territory::TerritoryKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum UnitDomain {
    Land,
    Air,
    Sea,
}

pub fn domain_allowed_on(domain: UnitDomain, kind: TerritoryKind) -> bool {
    match (domain, kind) {
        (UnitDomain::Land, TerritoryKind::Land) => true,
        (UnitDomain::Sea, TerritoryKind::Sea) => true,
        (UnitDomain::Air, _) => true,
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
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
pub enum HitConstraint {
    Any,
    Air,
    Sea,
    NonSubmersible,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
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

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitType {
    pub name: String,
    pub domain: UnitDomain,
    pub stats: CombatStats,
    pub hit_constraint: HitConstraint,
    pub abilities: BTreeSet<UnitAbility>,
}

impl UnitType {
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
