pub mod bombard;
pub mod casualties;
pub mod decision;
mod error;
pub mod resolve;
pub mod strategic_bombing;
pub mod submerge;

pub use decision::{AttackOrder, legal_retreat_destinations};
pub use error::CombatError;
