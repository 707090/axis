use crate::domain::catalog::{CatalogResolved, Catalogs, PowerDef, PowerId};
use crate::domain::state::GameState;

/// Switch the active power and enter their turn via [`GameState::begin_turn_state`].
pub fn begin_as_power<'a>(state: &mut GameState<'a>, catalogs: &Catalogs<'a>, power: u16) {
    state.current_power = PowerDef::expect_from_wire(&catalogs, &PowerId::new(power));
    state.phase = state.begin_turn_state(catalogs, false);
}
