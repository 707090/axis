//! Casualty selection: eligibility queries, hit assignment, validation, and board application.

use std::ops::{Deref, DerefMut};

use crate::domain::combat::{BattleSide, CombatHits};
use crate::domain::stack::LayeredUnitStacks;

mod apply;
mod hits;
mod query;
mod validate;

pub use apply::{apply, apply_aaa, resolve_staged_casualties, stage_casualties};
pub use query::{eligible_casualties, eligible_casualty_stacks, required_casualty_selection};
pub use validate::{validate, validate_aaa, validate_aaa_casualties, validate_casualties};

/// Casualties after the selection has been validated against the current hit bucket.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ValidatedCasualties<'a>(LayeredUnitStacks<'a>);

impl<'a> ValidatedCasualties<'a> {
    pub fn new(casualties: LayeredUnitStacks<'a>) -> Self {
        Self(casualties)
    }

    pub fn inner(&self) -> &LayeredUnitStacks<'a> {
        &self.0
    }

    pub fn into_inner(self) -> LayeredUnitStacks<'a> {
        self.0
    }
}

impl<'a> From<LayeredUnitStacks<'a>> for ValidatedCasualties<'a> {
    fn from(casualties: LayeredUnitStacks<'a>) -> Self {
        Self::new(casualties)
    }
}

impl<'a> Deref for ValidatedCasualties<'a> {
    type Target = LayeredUnitStacks<'a>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<'a> DerefMut for ValidatedCasualties<'a> {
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
