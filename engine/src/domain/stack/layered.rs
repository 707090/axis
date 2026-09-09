use std::collections::BTreeMap;

use educe::Educe;

use super::unit_stacks::UnitStacks;
use crate::domain::board_layer::BoardLayer;

/// Unit stacks keyed by [`BoardLayer`] (casualty / submerge selections).
#[derive(Clone, Debug, Default, Eq, PartialEq, Educe)]
#[educe(Deref, DerefMut)]
pub struct LayeredUnitStacks<'a> {
    #[educe(Deref, DerefMut)]
    inner: BTreeMap<BoardLayer, UnitStacks<'a>>,
}

impl<'a> LayeredUnitStacks<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_layer(layer: BoardLayer, stacks: UnitStacks<'a>) -> Self {
        let mut out = Self::new();
        if !stacks.is_empty() {
            out.inner.insert(layer, stacks);
        }
        out
    }

    /// True when every layer is empty (not merely when the layer map has no keys).
    pub fn is_empty(&self) -> bool {
        self.inner.values().all(|stacks| stacks.is_empty())
    }

    pub fn into_iter_layers(self) -> impl Iterator<Item = (BoardLayer, UnitStacks<'a>)> {
        self.inner.into_iter()
    }

    /// Flatten all layers into one stack list (order: Default, StructureAirspace, Beaches, Submerged).
    pub fn flattened(&self) -> UnitStacks<'a> {
        let mut out = UnitStacks::new();
        for layer in BoardLayer::ALL {
            if let Some(stacks) = self.inner.get(&layer) {
                for stack in stacks.iter() {
                    out.merge(stack.clone());
                }
            }
        }
        out
    }
}
