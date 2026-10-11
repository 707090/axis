use super::Catalogs;
use super::defs::{Alliance, Power, Structure, Tech, Territory, Unit};
use super::ids::{AllianceId, PowerId, StructureId, TechId, TerritoryId, UnitId};

/// Look up a catalog id's owned domain entry via [`Catalogs`]. Panics if the id is not present —
/// use only with ids already known to belong to the catalog (engine-originated or previously
/// validated at the wire boundary).
pub trait Resolve {
    type Target;

    fn resolve<'c>(self, catalogs: &'c Catalogs) -> &'c Self::Target;
}

impl Resolve for PowerId {
    type Target = Power;

    fn resolve<'c>(self, catalogs: &'c Catalogs) -> &'c Power {
        catalogs.expect_power(self)
    }
}

impl Resolve for AllianceId {
    type Target = Alliance;

    fn resolve<'c>(self, catalogs: &'c Catalogs) -> &'c Alliance {
        catalogs.expect_alliance(self)
    }
}

impl Resolve for TerritoryId {
    type Target = Territory;

    fn resolve<'c>(self, catalogs: &'c Catalogs) -> &'c Territory {
        catalogs.expect_territory(self)
    }
}

impl Resolve for UnitId {
    type Target = Unit;

    fn resolve<'c>(self, catalogs: &'c Catalogs) -> &'c Unit {
        catalogs.expect_unit(self)
    }
}

impl Resolve for StructureId {
    type Target = Structure;

    fn resolve<'c>(self, catalogs: &'c Catalogs) -> &'c Structure {
        catalogs.expect_structure(self)
    }
}

impl Resolve for TechId {
    type Target = Tech;

    fn resolve<'c>(self, catalogs: &'c Catalogs) -> &'c Tech {
        catalogs.expect_tech(self)
    }
}

impl PowerId {
    /// Whether `self` and `other` belong to the same alliance.
    pub fn same_alliance(self, other: PowerId, catalogs: &Catalogs) -> bool {
        self.resolve(catalogs).alliance == other.resolve(catalogs).alliance
    }
}
