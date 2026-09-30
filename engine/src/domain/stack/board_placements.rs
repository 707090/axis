//! Board placement layers: default map plus combat-phase overlays.

use std::fmt;
use std::ops::{Index, IndexMut};

use super::{PlacedUnitStacks, StackError, UnitStack, UnitStacks};
use crate::action::MovementError;
use crate::domain::catalog::{PowerDef, TerritoryDef, TerritoryId, UnitDef};

/// Number of [`BoardLayer`] variants; length of [`BoardPlacements`].
pub const BOARD_LAYER_COUNT: usize = 4;

/// Unit placements for every [`BoardLayer`], indexable as `board[BoardLayer::Default]`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BoardPlacements<'a> {
    layers: [PlacedUnitStacks<'a>; BOARD_LAYER_COUNT],
}

/// Where unit stacks live on the board.
///
/// Overlay layers (`StructureAirspace`, `Beaches`, `Retreated`) flatten into [`Self::Default`]
/// only on combat phase exit.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[repr(u8)]
pub enum BoardLayer {
    Default = 0,
    StructureAirspace = 1,
    Beaches = 2,
    /// Left the battle strip but still in the space: submerged subs, retreated attacking air.
    Retreated = 3,
}

impl BoardLayer {
    pub const COUNT: usize = BOARD_LAYER_COUNT;

    pub const ALL: [Self; Self::COUNT] = [Self::Default, Self::StructureAirspace, Self::Beaches, Self::Retreated];

    /// Overlay layers merged into [`Self::Default`] when the combat phase ends.
    pub const OVERLAYS: [Self; 3] = [Self::StructureAirspace, Self::Beaches, Self::Retreated];

    pub fn index(self) -> usize {
        self as u8 as usize
    }

    pub fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Default),
            1 => Some(Self::StructureAirspace),
            2 => Some(Self::Beaches),
            3 => Some(Self::Retreated),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::StructureAirspace => "structure_airspace",
            Self::Beaches => "beaches",
            Self::Retreated => "retreated",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        match key {
            "default" => Some(Self::Default),
            "structure_airspace" => Some(Self::StructureAirspace),
            "beaches" => Some(Self::Beaches),
            "retreated" => Some(Self::Retreated),
            _ => None,
        }
    }
}

impl fmt::Display for BoardLayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<'a> Index<BoardLayer> for BoardPlacements<'a> {
    type Output = PlacedUnitStacks<'a>;

    fn index(&self, layer: BoardLayer) -> &Self::Output {
        &self.layers[layer.index()]
    }
}

impl<'a> IndexMut<BoardLayer> for BoardPlacements<'a> {
    fn index_mut(&mut self, layer: BoardLayer) -> &mut Self::Output {
        &mut self.layers[layer.index()]
    }
}

impl<'a> BoardPlacements<'a> {
    pub fn empty() -> Self {
        Self {
            layers: std::array::from_fn(|_| PlacedUnitStacks::new()),
        }
    }

    pub fn layer(&self, layer: BoardLayer) -> &PlacedUnitStacks<'a> {
        &self[layer]
    }

    pub fn layer_mut(&mut self, layer: BoardLayer) -> &mut PlacedUnitStacks<'a> {
        &mut self[layer]
    }

    /// Default layer (compat).
    pub fn stacks(&self) -> &PlacedUnitStacks<'a> {
        self.layer(BoardLayer::Default)
    }

    pub fn stacks_mut(&mut self) -> &mut PlacedUnitStacks<'a> {
        self.layer_mut(BoardLayer::Default)
    }

    pub fn stacks_in(&self, territory: TerritoryId) -> &[UnitStack<'a>] {
        self.stacks_in_layer(BoardLayer::Default, territory)
    }

    pub fn stacks_in_layer(&self, layer: BoardLayer, territory: TerritoryId) -> &[UnitStack<'a>] {
        self.layer(layer).get(&territory).map_or(&[], UnitStacks::as_slice)
    }

    pub fn stacks_in_airspace(&self, territory: TerritoryId) -> &[UnitStack<'a>] {
        self.stacks_in_layer(BoardLayer::StructureAirspace, territory)
    }

    pub fn stacks_in_beaches(&self, territory: TerritoryId) -> &[UnitStack<'a>] {
        self.stacks_in_layer(BoardLayer::Beaches, territory)
    }

    /// Fighting stacks for an active non-SBR battle: Default ∪ Beaches at the battle territory.
    pub(crate) fn fighting_stacks_at(&self, territory: TerritoryId) -> Vec<UnitStack<'a>> {
        let mut combined = UnitStacks::new();
        for stack in self.stacks_in(territory) {
            combined.merge(stack.clone());
        }
        for stack in self.stacks_in_beaches(territory) {
            combined.merge(stack.clone());
        }
        combined.as_slice().to_vec()
    }

    pub(crate) fn remove_matching_in_layer(&mut self, layer: BoardLayer, territory: TerritoryId, stack: &UnitStack<'a>) -> Result<(), MovementError> {
        let power = stack.power;
        let unit = stack.unit;
        let count = stack.count;
        let unit_id = unit.id;
        let Some(stacks) = self.layer_mut(layer).get_mut(&territory) else {
            return Err(MovementError::InsufficientUnits {
                territory,
                unit: unit_id,
                need: count,
                have: 0,
            });
        };
        let mut remaining = count;
        let mut i = 0;
        while i < stacks.len() && remaining > 0 {
            let existing = &stacks[i];
            if existing.power.id != power.id || existing.unit.id != unit.id {
                i += 1;
                continue;
            }
            let have = existing.count;
            if have <= remaining {
                remaining -= have;
                stacks.remove(i);
            } else {
                stacks.replace(i, (&stacks[i] - remaining).map_err(|err| stack_to_movement(territory, unit, err))?);
                remaining = 0;
            }
        }
        if stacks.is_empty() {
            self.layer_mut(layer).remove(&territory);
        }
        if remaining > 0 {
            return Err(MovementError::InsufficientUnits {
                territory,
                unit: unit_id,
                need: count,
                have: count - remaining,
            });
        }
        Ok(())
    }

    pub(crate) fn add_stack(&mut self, destination: TerritoryDef<'a>, stack: UnitStack<'a>) -> Result<(), MovementError> {
        self.add_stack_to_layer(BoardLayer::Default, destination, stack)
    }

    pub(crate) fn add_stack_to_layer(&mut self, layer: BoardLayer, destination: TerritoryDef<'a>, stack: UnitStack<'a>) -> Result<(), MovementError> {
        self.layer_mut(layer).merge(destination, stack)
    }

    pub(crate) fn add_stack_to_airspace(&mut self, destination: TerritoryDef<'a>, stack: UnitStack<'a>) -> Result<(), MovementError> {
        self.add_stack_to_layer(BoardLayer::StructureAirspace, destination, stack)
    }

    /// Take `stack` from `from_layer` at `territory` and merge it into `to_layer`.
    pub(crate) fn transfer_stack_board_layer(
        &mut self,
        territory: TerritoryDef<'a>,
        from_layer: BoardLayer,
        to_layer: BoardLayer,
        stack: UnitStack<'a>,
    ) -> Result<(), MovementError> {
        let taken = {
            let from = &mut self[from_layer];
            let Some(stacks) = from.get_mut(&territory.id) else {
                return Err(MovementError::InsufficientUnits {
                    territory: territory.id,
                    unit: stack.unit.id,
                    need: stack.count,
                    have: 0,
                });
            };
            let taken = stacks.take_unit(&stack).map_err(|err| stack_to_movement(territory.id, stack.unit, err))?;
            if stacks.is_empty() {
                from.remove(&territory.id);
            }
            taken
        };
        self[to_layer].merge(territory, taken)
    }

    /// Transfer each stack from `from_layer` to `to_layer` at `territory`.
    pub(crate) fn transfer_stacks_board_layer(
        &mut self,
        territory: TerritoryDef<'a>,
        from_layer: BoardLayer,
        to_layer: BoardLayer,
        stacks: impl IntoIterator<Item = UnitStack<'a>>,
    ) -> Result<(), MovementError> {
        for stack in stacks {
            self.transfer_stack_board_layer(territory, from_layer, to_layer, stack)?;
        }
        Ok(())
    }

    /// Clear damaged markers on all SustainDamage units (end of combat phase).
    pub(crate) fn repair_sustained_damage(&mut self) {
        for layer in BoardLayer::ALL {
            for stacks in self.layer_mut(layer).values_mut() {
                for stack in stacks.iter_mut() {
                    if stack.abilities.sustain_damage == Some(true) {
                        stack.abilities.sustain_damage = Some(false);
                    }
                }
                stacks.consolidate();
            }
        }
    }

    /// Merge all overlay layers into Default (combat phase exit), then repair sustained damage.
    pub(crate) fn flatten_overlays_to_default(&mut self) -> Result<(), MovementError> {
        for overlay in BoardLayer::OVERLAYS {
            let overlay_stacks = std::mem::take(self.layer_mut(overlay));
            for (territory, stacks) in overlay_stacks {
                for stack in stacks {
                    self.stacks_mut().merge(territory, stack)?;
                }
            }
        }
        self.repair_sustained_damage();
        Ok(())
    }

    pub(crate) fn take_stack(&mut self, territory: TerritoryId, stack: &UnitStack<'a>) -> Result<(), MovementError> {
        self.take_stack_internal(territory, stack, TakeMode::Generic)
    }

    pub(crate) fn take_stack_for_move(&mut self, territory: TerritoryId, stack: &UnitStack<'a>) -> Result<(), MovementError> {
        self.take_stack_internal(territory, stack, TakeMode::ForMove)
    }

    fn take_stack_internal(&mut self, territory: TerritoryId, stack: &UnitStack<'a>, mode: TakeMode) -> Result<(), MovementError> {
        let unit = stack.unit;
        let unit_id = unit.id;
        let Some(stacks) = self.stacks_mut().get_mut(&territory) else {
            return Err(MovementError::InsufficientUnits {
                territory,
                unit: unit_id,
                need: stack.count,
                have: 0,
            });
        };

        match stacks.take(stack) {
            Ok(taken) => {
                if mode == TakeMode::Generic && taken.abilities.fuel.is_some() {
                    stacks.merge(taken);
                    return Err(MovementError::NonGenericStack);
                }
                // Clients echo board `moved: true` on noncombat orders; reject those stacks
                // even when take identity matches. Aircraft use fuel instead of `moved`.
                if mode == TakeMode::ForMove && taken.moved && !taken.spends_fuel() {
                    stacks.merge(taken);
                    return Err(MovementError::AlreadyMoved { territory, unit: unit_id });
                }
                if stacks.is_empty() {
                    self.stacks_mut().remove(&territory);
                }
                Ok(())
            }
            Err(StackError::Incompatible) => {
                let has_already_moved = !stack.moved
                    && stacks.iter().any(|existing| {
                        existing.abilities.fuel.is_none() && existing.power.id == stack.power.id && existing.unit.id == unit.id && existing.moved
                    });
                if has_already_moved {
                    return Err(MovementError::AlreadyMoved { territory, unit: unit_id });
                }
                Err(MovementError::InsufficientUnits {
                    territory,
                    unit: unit_id,
                    need: stack.count,
                    have: 0,
                })
            }
            Err(StackError::Insufficient { have, need }) => Err(MovementError::InsufficientUnits {
                territory,
                unit: unit_id,
                need,
                have,
            }),
        }
    }

    /// Re-merge equal identities in every layer (including cargo).
    pub(crate) fn consolidate_stacks(&mut self) {
        for layer in BoardLayer::ALL {
            for stacks in self.layer_mut(layer).values_mut() {
                stacks.consolidate();
            }
        }
    }

    /// Clear spent-movement flags for `power` and merge stacks that only differed by `moved`.
    pub(crate) fn merge_up_moved(&mut self, power: PowerDef<'a>) {
        for layer in BoardLayer::ALL {
            for stacks in self.layer_mut(layer).values_mut() {
                stacks.merge_up_for(power);
            }
        }
    }

    /// Reset remaining movement fuel for the active power's aircraft at turn start.
    pub(crate) fn refresh_air_fuel_for_power(&mut self, power: PowerDef<'a>) {
        for stacks in self.stacks_mut().values_mut() {
            stacks.refresh_fuel_for(power);
        }
    }
}

/// Empty placement array for every board layer.
pub fn empty_board_placements<'a>() -> BoardPlacements<'a> {
    BoardPlacements::empty()
}

fn stack_to_movement(territory: TerritoryId, unit: UnitDef<'_>, err: StackError) -> MovementError {
    match err {
        StackError::Insufficient { have, need } => MovementError::InsufficientUnits {
            territory,
            unit: unit.id,
            need,
            have,
        },
        StackError::Incompatible => MovementError::NonGenericStack,
    }
}

/// How [`BoardPlacements::take_stack_internal`] interprets stack identity when removing units.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TakeMode {
    /// Reject stacks that carry fuel (generic takes such as load).
    Generic,
    /// Allow fuel-bearing stacks; reject already-moved non-aircraft.
    ForMove,
}
