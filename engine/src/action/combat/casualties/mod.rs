//! Casualty selection: eligibility queries, hit assignment, validation, and board application.

use std::ops::{Deref, DerefMut};

use crate::domain::combat::{BattleSide, CombatHits};
use crate::domain::stack::LayeredUnitStacks;

mod apply;
mod hits;
mod query;
mod suggest;
mod validate;

pub use apply::{apply, apply_aaa, resolve_staged_casualties, stage_casualties};
pub use query::{eligible_casualties, eligible_casualty_stacks, required_casualty_selection};
pub use suggest::suggested_casualties;
pub use validate::{validate, validate_aaa, validate_aaa_casualties, validate_casualties};

/// Casualties after the selection has been validated against the current hit bucket.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ValidatedCasualties(LayeredUnitStacks);

impl ValidatedCasualties {
    pub fn new(casualties: LayeredUnitStacks) -> Self {
        Self(casualties)
    }

    pub fn inner(&self) -> &LayeredUnitStacks {
        &self.0
    }

    pub fn into_inner(self) -> LayeredUnitStacks {
        self.0
    }
}

impl From<LayeredUnitStacks> for ValidatedCasualties {
    fn from(casualties: LayeredUnitStacks) -> Self {
        Self::new(casualties)
    }
}

impl Deref for ValidatedCasualties {
    type Target = LayeredUnitStacks;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ValidatedCasualties {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Side and hit bucket the active power must assign in the current casualty phase.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RequiredCasualtySelection {
    pub side: BattleSide,
    pub hits: CombatHits,
}
