use std::collections::{BTreeMap, BTreeSet};

use super::catalog::{PowerDef, TerritoryDef, TerritoryId};
use super::stack::{BoardPlacements, MoveAction, UnitMove, UnitStacks};
use super::territory_status::is_territory_friendly;
use crate::domain::api::openapi_gen::TerritoryKind;
use crate::domain::api::openapi_gen::UnitDomain;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TurnHistory<'a> {
    pub control_at_turn_start: BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    /// Sea zones friendly to the active power at turn start (no enemy surface warships).
    pub sea_friendly_at_turn_start: BTreeSet<TerritoryId>,
    /// Combat Move carrier moves that announced an amphibious Unload.
    ///
    /// Source of truth for assault edges, shore-bombardment caps (own land units the Unload
    /// would beach), and deferred beach materialization at land-battle start.
    pub combat_unloads: Vec<UnitMove<'a>>,
    /// Lands for which announced combat unloads have already been materialized onto beaches.
    /// Keeps deferred-unload detection from matching sibling assaults' still-loaded transports.
    pub materialized_combat_unload_lands: BTreeSet<TerritoryId>,
    /// Battle territory → territories attackers entered from during combat move.
    pub combat_attack_sources: BTreeMap<TerritoryId, BTreeSet<TerritoryId>>,
    /// Territories where Conduct Combat has been fought this turn. Shore bombardment is
    /// ineligible from seas in this set even after the zone is cleared.
    pub concluded_combats: BTreeSet<TerritoryId>,
    /// Territories the attacker opted out of Air-only combat during Combat Move.
    pub disengaged_territories: BTreeSet<TerritoryId>,
}

impl<'a> TurnHistory<'a> {
    /// Snapshot start-of-turn land control and sea friendliness for `power`, clearing combat logs.
    pub fn begin_turn(
        control: &BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
        placements: &BoardPlacements<'a>,
        power: PowerDef<'a>,
        territories: impl IntoIterator<Item = TerritoryDef<'a>>,
    ) -> Self {
        let sea_friendly_at_turn_start = territories
            .into_iter()
            .filter(|territory| territory.kind == TerritoryKind::Sea)
            .filter(|territory| is_territory_friendly(control, placements, *territory, power))
            .map(|territory| territory.id)
            .collect();
        Self {
            control_at_turn_start: control.clone(),
            sea_friendly_at_turn_start,
            combat_unloads: Vec::new(),
            materialized_combat_unload_lands: BTreeSet::new(),
            combat_attack_sources: BTreeMap::new(),
            concluded_combats: BTreeSet::new(),
            disengaged_territories: BTreeSet::new(),
        }
    }

    /// Whether `sea` was friendly to the active power at the start of this turn.
    pub fn sea_was_friendly_at_turn_start(&self, sea: TerritoryId) -> bool {
        self.sea_friendly_at_turn_start.contains(&sea)
    }

    /// Own land units announced to unload from `sea` into `land` this turn (0 if no such edge).
    ///
    /// Sums cargo that each matching unload move would beach for `current` — used to cap
    /// shore-bombardment ships per sea zone.
    pub fn combat_unload_count(&self, sea: TerritoryId, land: TerritoryId, current: PowerDef<'a>) -> u16 {
        self.combat_unloads
            .iter()
            .filter(|unit_move| unit_move.unloads_with_location().any(|(s, l)| s.id == sea && l.id == land))
            .map(|unit_move| announced_own_unload_cargo_count(unit_move, current))
            .fold(0u16, u16::saturating_add)
    }

    pub fn has_combat_concluded(&self, territory: TerritoryId) -> bool {
        self.concluded_combats.contains(&territory)
    }

    pub fn record_concluded_combat(&mut self, territory: TerritoryId) {
        self.concluded_combats.insert(territory);
    }

    pub fn is_disengaged(&self, territory: TerritoryId) -> bool {
        self.disengaged_territories.contains(&territory)
    }

    pub fn set_disengaged_territories(&mut self, territories: BTreeSet<TerritoryId>) {
        self.disengaged_territories = territories;
    }

    pub fn record_combat_unit_move(&mut self, unit_move: &UnitMove<'a>) {
        // Air origins are not legal retreat destinations — only land/sea attack sources count.
        if unit_move.stack.unit.domain == UnitDomain::Air {
            return;
        }
        let mut current = unit_move.origin;
        let mut has_unload = false;
        for step in unit_move.path() {
            match step {
                MoveAction::Travel(dest) => {
                    self.record_attack_source(dest.id, current.id);
                    current = *dest;
                }
                MoveAction::Unload(land) => {
                    has_unload = true;
                    self.record_attack_source(land.id, current.id);
                }
                MoveAction::Load { .. } => {}
            }
        }
        if has_unload {
            self.combat_unloads.push(unit_move.clone());
        }
    }

    pub fn record_attack_source(&mut self, battle_territory: TerritoryId, from_territory: TerritoryId) {
        self.combat_attack_sources.entry(battle_territory).or_default().insert(from_territory);
    }

    pub fn controlled_at_turn_start(&self, territory: TerritoryId, power: PowerDef<'a>) -> bool {
        self.control_at_turn_start.get(&territory) == Some(&power)
    }

    /// Whether `territory` was controlled by `power`'s alliance at the start of this turn.
    pub fn alliance_controlled_at_turn_start(&self, territory: TerritoryId, power: PowerDef<'a>) -> bool {
        self.control_at_turn_start.get(&territory).is_some_and(|start_owner| start_owner.alliance == power.alliance)
    }

    pub fn alliance_controlled_land_at_turn_start(&self, territory: TerritoryDef<'a>, power: PowerDef<'a>) -> bool {
        if territory.kind != TerritoryKind::Land {
            return false;
        }
        self.control_at_turn_start.get(&territory.id).is_some_and(|start_owner| start_owner.alliance == power.alliance)
    }

    pub fn combat_unloaded_between(&self, sea: TerritoryId, land: TerritoryId) -> bool {
        self.combat_unloads.iter().any(|unit_move| unit_move.unloads_with_location().any(|(s, l)| s.id == sea && l.id == land))
    }

    /// Land territories targeted by at least one announced combat unload this turn.
    pub fn combat_unload_lands(&self) -> BTreeSet<TerritoryId> {
        let mut lands = BTreeSet::new();
        for unit_move in &self.combat_unloads {
            for (_, land) in unit_move.unloads_with_location() {
                lands.insert(land.id);
            }
        }
        lands
    }

    /// Seas that announced an unload into `land` this turn.
    pub fn combat_unload_seas_into(&self, land: TerritoryId) -> BTreeSet<TerritoryId> {
        let mut seas = BTreeSet::new();
        for unit_move in &self.combat_unloads {
            for (sea, unload_land) in unit_move.unloads_with_location() {
                if unload_land.id == land {
                    seas.insert(sea.id);
                }
            }
        }
        seas
    }

    pub fn valid_retreat_destination(&self, battle_territory: TerritoryId, destination: TerritoryId) -> bool {
        self.combat_attack_sources.get(&battle_territory).is_some_and(|sources| sources.contains(&destination))
    }
}

/// Own-power cargo count a combat unload move would beach (starting hold + Load steps).
pub fn announced_own_unload_cargo_count(unit_move: &UnitMove<'_>, current: PowerDef<'_>) -> u16 {
    let mut hold = unit_move.stack.abilities.cargo.clone().unwrap_or_else(UnitStacks::new);
    for step in unit_move.path() {
        match step {
            MoveAction::Load { cargo, .. } => hold.merge(cargo.clone()),
            MoveAction::Unload(_) => break,
            MoveAction::Travel(_) => {}
        }
    }
    hold.iter().filter(|stack| stack.power.id == current.id).map(|stack| stack.count).fold(0u16, u16::saturating_add)
}

#[cfg(test)]
mod tests {
    use crate::domain::ruleset::test::GameConfigBuilder;

    use super::*;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::test::*;
    use crate::domain::catalog::{CatalogResolved, PowerId};
    use crate::domain::stack::UnitMove;
    use crate::domain::state::GameState;

    #[test]
    fn begin_turn_snapshots_control_and_clears_combat_log() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.turn_history.record_attack_source(TerritoryId::new(WESTLAND), TerritoryId::new(EASTLAND));

        state.turn_history = TurnHistory::begin_turn(&state.control, &state.board, state.current_power(), catalogs.iter_territories());

        assert!(state.turn_history.controlled_at_turn_start(TerritoryId::new(EASTLAND), PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)))));
        assert!(state.turn_history.combat_unloads.is_empty());
        assert!(state.turn_history.combat_attack_sources.is_empty());
        // example_tiny's Narrow Sea has only a Blue transport (Passive) → friendly to Red.
        assert!(state.turn_history.sea_was_friendly_at_turn_start(TerritoryId::new(NARROW_SEA)));
    }

    #[test]
    fn controlled_at_turn_start_reads_snapshot_only() {
        let game_config = GameConfigBuilder::new("turn-history-control")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(1, RED), Territory::land(1, BLUE)])
            .expect_build("ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let east = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(EASTLAND)));
        let west = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(WESTLAND)));

        assert!(state.turn_history.controlled_at_turn_start(east.id, red));
        assert!(!state.turn_history.controlled_at_turn_start(west.id, red));

        let mut flipped = state.clone();
        flipped.control.insert(west, red);
        assert!(!flipped.turn_history.controlled_at_turn_start(west.id, red));
    }

    #[test]
    fn record_combat_unit_move_tracks_multihop_attack_source() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let east = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(EASTLAND)));
        let west = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(WESTLAND)));
        let stack = state.board.stacks_in(east.id)[0].clone();
        let unit_move = UnitMove::new(east, vec![MoveAction::Travel(west)], stack, Default::default()).expect("move");

        let mut history = TurnHistory::begin_turn(&state.control, &state.board, state.current_power(), catalogs.iter_territories());
        history.record_combat_unit_move(&unit_move);

        assert!(history.valid_retreat_destination(west.id, east.id));
        assert!(!history.valid_retreat_destination(west.id, TerritoryId::new(NARROW_SEA)));
    }
}
