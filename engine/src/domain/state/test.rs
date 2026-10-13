use crate::domain::catalog::Resolve;
use crate::domain::catalog::{Catalogs, PowerId};
use crate::domain::state::GameState;

/// Switch the active power and enter their turn via [`GameState::begin_turn_state`].
pub fn begin_as_power<'a>(state: &mut GameState, catalogs: &Catalogs, power: u16) {
    state.current_power = *PowerId::new(power).resolve(&catalogs);
    state.phase = state.begin_turn_state(catalogs, false);
}
