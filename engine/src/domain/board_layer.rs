//! Board placement layers: default map plus combat-phase overlays.

use std::fmt;
use std::ops::{Index, IndexMut};

use crate::domain::stack::PlacedUnitStacks;

/// Number of [`BoardLayer`] variants; length of [`BoardPlacements`].
pub const BOARD_LAYER_COUNT: usize = 4;

/// Unit placements for every [`BoardLayer`], indexable as `board[BoardLayer::Default]`.
pub type BoardPlacements<'a> = [PlacedUnitStacks<'a>; BOARD_LAYER_COUNT];

/// Where unit stacks live on the board.
///
/// Overlay layers (`StructureAirspace`, `Beaches`, `Submerged`) flatten into [`Self::Default`]
/// only on combat phase exit.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[repr(u8)]
pub enum BoardLayer {
    Default = 0,
    StructureAirspace = 1,
    Beaches = 2,
    Submerged = 3,
}

impl BoardLayer {
    pub const COUNT: usize = BOARD_LAYER_COUNT;

    pub const ALL: [Self; Self::COUNT] = [Self::Default, Self::StructureAirspace, Self::Beaches, Self::Submerged];

    /// Overlay layers merged into [`Self::Default`] when the combat phase ends.
    pub const OVERLAYS: [Self; 3] = [Self::StructureAirspace, Self::Beaches, Self::Submerged];

    pub fn index(self) -> usize {
        self as u8 as usize
    }

    pub fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Default),
            1 => Some(Self::StructureAirspace),
            2 => Some(Self::Beaches),
            3 => Some(Self::Submerged),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::StructureAirspace => "structure_airspace",
            Self::Beaches => "beaches",
            Self::Submerged => "submerged",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        match key {
            "default" => Some(Self::Default),
            "structure_airspace" => Some(Self::StructureAirspace),
            "beaches" => Some(Self::Beaches),
            "submerged" => Some(Self::Submerged),
            _ => None,
        }
    }
}

impl fmt::Display for BoardLayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<T> Index<BoardLayer> for [T; BOARD_LAYER_COUNT] {
    type Output = T;

    fn index(&self, layer: BoardLayer) -> &Self::Output {
        &self[layer.index()]
    }
}

impl<T> IndexMut<BoardLayer> for [T; BOARD_LAYER_COUNT] {
    fn index_mut(&mut self, layer: BoardLayer) -> &mut Self::Output {
        &mut self[layer.index()]
    }
}

/// Empty placement array for every board layer.
pub fn empty_board_placements<'a>() -> BoardPlacements<'a> {
    std::array::from_fn(|_| PlacedUnitStacks::new())
}
