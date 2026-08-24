use crate::ids::{PowerId, TerritoryId, UnitTypeId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Placement {
    pub territory: TerritoryId,
    pub power: PowerId,
    pub unit_type: UnitTypeId,
    pub count: u16,
}

impl Placement {
    pub fn new(
        territory: impl Into<TerritoryId>,
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
    ) -> Self {
        Self {
            territory: territory.into(),
            power: power.into(),
            unit_type: unit_type.into(),
            count,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Default)]
pub struct StartingSetup {
    pub placements: Vec<Placement>,
}

impl StartingSetup {
    pub fn new(placements: Vec<Placement>) -> Self {
        Self { placements }
    }
}
