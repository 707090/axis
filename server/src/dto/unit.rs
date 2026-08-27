pub use crate::openapi_gen::{
    CombatStats, HitConstraint, Unit, UnitAbility, UnitAbilityCarrier, UnitAbilityCarrierAbility,
    UnitAbilityName, UnitAbilityTransport, UnitAbilityTransportAbility, UnitDomain,
};
use crate::territory::TerritoryKind;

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
