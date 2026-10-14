use crate::domain::catalog::PowerId;
use crate::domain::rules::Rules;
use crate::domain::state::GameState;

/// Switch the active power and enter their turn via [`GameState::begin_turn_state`].
pub fn begin_as_power<'a>(state: &mut GameState, rules: &Rules, power: u16) {
    state.current_power = PowerId::new(power);
    state.phase = state.begin_turn_state(rules, false);
}
