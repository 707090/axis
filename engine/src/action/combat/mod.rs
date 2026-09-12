pub mod battle_order;
pub mod bombard;
pub mod casualties;
pub mod decision;
mod error;
pub mod resolve;
pub mod strategic_bombing;
pub mod submerge;
pub mod trivial;

pub use battle_order::{check_battle_order, resolvable_battles};
pub use decision::{AttackOrder, legal_retreat_destinations};
pub use error::CombatError;
pub use trivial::{drain_resolvable_trivial_battles, resolve_trivial_battle};
