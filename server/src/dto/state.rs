use std::collections::BTreeMap;

use crate::action::{PendingBattle, TurnPhase};
use crate::combat::{ActiveBattle, CombatHits};
use crate::ids::{PowerId, TerritoryId, UnitId};
use crate::ruleset::Ruleset;
use crate::state::GameState;
use crate::dto::stack::UnitStacksIds;

/// Wire form of an active battle (catalog IDs only).
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ActiveBattleIds {
    pub territory: TerritoryId,
    pub round: u16,
    pub attacker_hits: CombatHits,
    pub defender_hits: CombatHits,
    pub submerged: UnitStacksIds,
}

impl ActiveBattleIds {
    pub fn from_battle(ruleset: &Ruleset, battle: &ActiveBattle<'_>) -> Self {
        Self {
            territory: battle.territory,
            round: battle.round,
            attacker_hits: battle.attacker_hits.clone(),
            defender_hits: battle.defender_hits.clone(),
            submerged: ruleset.stacks_ids(&battle.submerged),
        }
    }
}

/// Wire form of live game state (catalog IDs only).
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GameStateIds {
    pub control: Vec<Option<PowerId>>,
    pub stacks: BTreeMap<TerritoryId, UnitStacksIds>,
    pub ipc: Vec<u16>,
    pub current_power: PowerId,
    pub phase: TurnPhase,
    pub pending_purchases: Vec<(UnitId, u16)>,
    pub rng_seed: u64,
    pub active_battle: Option<ActiveBattleIds>,
    pub pending_battles: Vec<PendingBattle>,
}

impl GameStateIds {
    pub fn from_state(ruleset: &Ruleset, state: &GameState<'_>) -> Self {
        let control = state
            .control
            .iter()
            .map(|owner| owner.map(|power| ruleset.power_id(power)))
            .collect();
        let stacks = state
            .stacks
            .iter()
            .map(|(territory, stacks)| (*territory, ruleset.stacks_ids(stacks)))
            .collect();
        let pending_purchases = state
            .pending_purchases
            .iter()
            .map(|(unit, count)| (ruleset.unit_id(unit), *count))
            .collect();
        Self {
            control,
            stacks,
            ipc: state.ipc.clone(),
            current_power: ruleset.power_id(state.current_power),
            phase: state.phase,
            pending_purchases,
            rng_seed: state.rng_seed,
            active_battle: state
                .active_battle
                .as_ref()
                .map(|battle| ActiveBattleIds::from_battle(ruleset, battle)),
            pending_battles: state.pending_battles(),
        }
    }
}
