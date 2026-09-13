pub mod casualties;
pub mod decision;
mod error;
pub mod roll;
pub mod strategic_bombing;
pub mod submerge;
pub mod trivial;

pub use casualties::{ValidatedCasualties, eligible_casualties};
pub use decision::{AttackOrder, legal_retreat_destinations};
pub use error::CombatError;
pub use trivial::{drain_resolvable_trivial_battles, resolve_trivial_battle};
