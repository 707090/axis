use crate::ids::{PowerId, TerritoryId, UnitTypeId};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct GenericStack {
    pub territory: TerritoryId,
    pub power: PowerId,
    pub unit_type: UnitTypeId,
    pub count: u16,
}

impl GenericStack {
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

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CarrierStack {
    pub stack: GenericStack,
    pub cargo: Vec<UnitStack>,
}

impl CarrierStack {
    pub fn new(
        territory: impl Into<TerritoryId>,
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
        cargo: Vec<UnitStack>,
    ) -> Self {
        Self {
            stack: GenericStack::new(territory, power, unit_type, count),
            cargo,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct AircraftStack {
    pub stack: GenericStack,
    pub fuel: u16,
}

impl AircraftStack {
    pub fn new(
        territory: impl Into<TerritoryId>,
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
        fuel: u16,
    ) -> Self {
        Self {
            stack: GenericStack::new(territory, power, unit_type, count),
            fuel,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UnitStack {
    Generic(GenericStack),
    Carrier(CarrierStack),
    Aircraft(AircraftStack),
}

impl UnitStack {
    pub fn new(
        territory: impl Into<TerritoryId>,
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
    ) -> Self {
        Self::Generic(GenericStack::new(territory, power, unit_type, count))
    }

    pub fn carrier(
        territory: impl Into<TerritoryId>,
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
        cargo: Vec<UnitStack>,
    ) -> Self {
        Self::Carrier(CarrierStack::new(territory, power, unit_type, count, cargo))
    }

    pub fn aircraft(
        territory: impl Into<TerritoryId>,
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
        fuel: u16,
    ) -> Self {
        Self::Aircraft(AircraftStack::new(territory, power, unit_type, count, fuel))
    }

    pub fn stack(&self) -> &GenericStack {
        match self {
            Self::Generic(stack) => stack,
            Self::Carrier(stack) => &stack.stack,
            Self::Aircraft(stack) => &stack.stack,
        }
    }

    pub fn stack_mut(&mut self) -> &mut GenericStack {
        match self {
            Self::Generic(stack) => stack,
            Self::Carrier(stack) => &mut stack.stack,
            Self::Aircraft(stack) => &mut stack.stack,
        }
    }

    pub fn territory(&self) -> TerritoryId {
        self.stack().territory
    }

    pub fn power(&self) -> PowerId {
        self.stack().power
    }

    pub fn unit_type(&self) -> UnitTypeId {
        self.stack().unit_type
    }

    pub fn count(&self) -> u16 {
        self.stack().count
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Default)]
pub struct StartingSetup {
    pub stacks: Vec<UnitStack>,
}

impl StartingSetup {
    pub fn new(stacks: Vec<UnitStack>) -> Self {
        Self { stacks }
    }
}
