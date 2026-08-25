use std::collections::BTreeMap;

use crate::ids::{PowerId, TerritoryId, UnitTypeId};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct GenericStack {
    pub power: PowerId,
    pub unit_type: UnitTypeId,
    pub count: u16,
}

impl GenericStack {
    pub fn new(
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
    ) -> Self {
        Self {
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
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
        cargo: Vec<UnitStack>,
    ) -> Self {
        Self {
            stack: GenericStack::new(power, unit_type, count),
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
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
        fuel: u16,
    ) -> Self {
        Self {
            stack: GenericStack::new(power, unit_type, count),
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
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
    ) -> Self {
        Self::Generic(GenericStack::new(power, unit_type, count))
    }

    pub fn carrier(
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
        cargo: Vec<UnitStack>,
    ) -> Self {
        Self::Carrier(CarrierStack::new(power, unit_type, count, cargo))
    }

    pub fn aircraft(
        power: impl Into<PowerId>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
        fuel: u16,
    ) -> Self {
        Self::Aircraft(AircraftStack::new(power, unit_type, count, fuel))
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
    pub stacks: BTreeMap<TerritoryId, Vec<UnitStack>>,
}

impl StartingSetup {
    pub fn new(stacks: BTreeMap<TerritoryId, Vec<UnitStack>>) -> Self {
        Self { stacks }
    }

    pub fn from_placements<T>(
        placements: impl IntoIterator<Item = (T, UnitStack)>,
    ) -> Self
    where
        T: Into<TerritoryId>,
    {
        let mut stacks: BTreeMap<TerritoryId, Vec<UnitStack>> = BTreeMap::new();
        for (territory, stack) in placements {
            stacks.entry(territory.into()).or_default().push(stack);
        }
        Self { stacks }
    }
}
