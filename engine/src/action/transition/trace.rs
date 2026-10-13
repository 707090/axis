//! Play-trace helpers for combat-step / battle lifecycle emits from transition.

use crate::domain::combat::BattleSide;
use crate::domain::phase::CombatStep;
use crate::domain::state::GameState;
use crate::trace::{self, PlayEvent};

pub(super) fn emit_casualty_step(state: &GameState, step: &CombatStep) {
    let Some(battle) = state.active_battle.as_ref() else {
        return;
    };
    let (side, first_strike, required) = match *step {
        CombatStep::AaaCasualties => ("attacker", false, battle.defender_hits.total()),
        CombatStep::BombardCasualties => ("defender", false, battle.attacker_hits.total()),
        CombatStep::Casualties { battleside, firststrike } => {
            let required = match battleside {
                BattleSide::Attacker => battle.defender_hits.total(),
                BattleSide::Defender => battle.attacker_hits.total(),
            };
            (trace::battle_side_name(battleside), firststrike, required)
        }
        _ => return,
    };
    trace::emit(PlayEvent::CasualtyStep {
        side: side.into(),
        first_strike,
        required_hits: required,
    });
}
