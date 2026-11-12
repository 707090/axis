use super::defs::{Alliance, Power, Structure, Tech, Territory, Unit};
use super::ids::{AllianceId, PowerId, StructureId, TechId, TerritoryId, UnitId};
use crate::domain::rules::Rules;

/// Look up a catalog id's owned domain entry via [`Rules`]. Panics if the id is not present —
/// use only with ids already known to belong to the catalog (engine-originated or previously
/// validated at the wire boundary).
pub trait Resolve {
    type Target;

    fn resolve<'c>(self, rules: &'c Rules) -> &'c Self::Target;
}

impl Resolve for PowerId {
    type Target = Power;

    fn resolve<'c>(self, rules: &'c Rules) -> &'c Power {
        rules.expect_power(self)
    }
}

impl Resolve for AllianceId {
    type Target = Alliance;

    fn resolve<'c>(self, rules: &'c Rules) -> &'c Alliance {
        rules.expect_alliance(self)
    }
}

impl Resolve for TerritoryId {
    type Target = Territory;

    fn resolve<'c>(self, rules: &'c Rules) -> &'c Territory {
        rules.expect_territory(self)
    }
}

impl Resolve for UnitId {
    type Target = Unit;

    fn resolve<'c>(self, rules: &'c Rules) -> &'c Unit {
        rules.expect_unit(self)
    }
}

impl Resolve for StructureId {
    type Target = Structure;

    fn resolve<'c>(self, rules: &'c Rules) -> &'c Structure {
        rules.expect_structure(self)
    }
}

impl Resolve for TechId {
    type Target = Tech;

    fn resolve<'c>(self, rules: &'c Rules) -> &'c Tech {
        rules.expect_tech(self)
    }
}

impl PowerId {
    /// Whether `self` and `other` belong to the same alliance.
    pub fn same_alliance(self, other: PowerId, rules: &Rules) -> bool {
        self.resolve(rules).alliance == other.resolve(rules).alliance
    }
}
