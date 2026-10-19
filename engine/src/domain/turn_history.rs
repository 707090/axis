use crate::domain::catalog::Resolve;
use std::collections::{BTreeMap, BTreeSet};

use super::catalog::{Power, PowerId, Territory, TerritoryId};
use super::stack::{BoardLayer, BoardPlacements, MoveAction, UnitMove, UnitMoves, UnitStack};
use super::territory_status::is_territory_friendly;
use crate::domain::api::openapi_gen::TerritoryKind;
use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::rules::Rules;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TurnHistory {
    pub control_at_turn_start: BTreeMap<TerritoryId, PowerId>,
    /// Sea zones friendly to the active power at turn start (no enemy surface warships).
    pub sea_friendly_at_turn_start: BTreeSet<TerritoryId>,
    /// Hostile-land unload events during this turn's combat move, recorded as abbreviated "tail"
    /// moves truncated to just the unload: `origin` is the carrier's resting sea zone as combat
    /// begins, and the single path step is the unload itself, with `stack` snapshotting the
    /// carrier (and its cargo hold) at that point. Storing the real stack -- rather than just a
    /// `(sea, land, count)` edge -- is what lets `materialize_amphibious_unloads_for_land` take
    /// the *exact* cargo that was announced, instead of guessing from whatever matching cargo
    /// happens to still be in the sea (ambiguous whenever two different assaults share a sea zone
    /// with differently-composed cargo). Used for amphibious assault classification (edge
    /// presence) and shore-bombardment ship caps (summed cargo count across entries sharing the
    /// same sea/land pair).
    pub combat_unloads: UnitMoves,
    /// Battle territory → territories attackers entered from during combat move.
    pub combat_attack_sources: BTreeMap<TerritoryId, BTreeSet<TerritoryId>>,
    /// Territories where Conduct Combat has been fought this turn (including trivial
    /// takeovers / transport sinks / amphibious captures). Shore bombardment is ineligible
    /// from seas in this set even after the zone is cleared.
    pub concluded_combats: BTreeSet<TerritoryId>,
    /// Territories the attacker opted out of Air-only combat during Combat Move.
    pub disengaged_territories: BTreeSet<TerritoryId>,
    /// Airbase territories whose Rockets attack was fired or declined this turn.
    pub rockets_resolved: BTreeSet<TerritoryId>,
}

impl TurnHistory {
    /// Snapshot start-of-turn land control and sea friendliness for `power`, clearing combat logs.
    pub fn begin_turn(
        control: &BTreeMap<TerritoryId, PowerId>,
        placements: &BoardPlacements,
        power: Power,
        territories: impl IntoIterator<Item = Territory>,
        rules: &Rules,
    ) -> Self {
        let sea_friendly_at_turn_start = territories
            .into_iter()
            .filter(|territory| territory.kind == TerritoryKind::Sea)
            .filter(|territory| is_territory_friendly(control, placements, *territory, power, rules))
            .map(|territory| territory.id)
            .collect();
        Self {
            control_at_turn_start: control.clone(),
            sea_friendly_at_turn_start,
            combat_unloads: UnitMoves::new(Vec::new()),
            combat_attack_sources: BTreeMap::new(),
            concluded_combats: BTreeSet::new(),
            disengaged_territories: BTreeSet::new(),
            rockets_resolved: BTreeSet::new(),
        }
    }

    pub fn has_rocket_resolved(&self, airbase: TerritoryId) -> bool {
        self.rockets_resolved.contains(&airbase)
    }

    pub fn record_rocket_resolved(&mut self, airbase: TerritoryId) {
        self.rockets_resolved.insert(airbase);
    }

    /// Whether `sea` was friendly to the active power at the start of this turn.
    pub fn sea_was_friendly_at_turn_start(&self, sea: TerritoryId) -> bool {
        self.sea_friendly_at_turn_start.contains(&sea)
    }

    /// Total units unloaded from `sea` into `land` this turn (0 if no such edge exists).
    ///
    /// Sums every recorded unload event's cargo for this exact pair — used to cap
    /// shore-bombardment ships per sea zone, not by the land territory's total beached units
    /// (which would blur together unloads from multiple sea zones targeting the same land).
    pub fn combat_unload_count(&self, rules: &Rules, sea: TerritoryId, land: TerritoryId) -> u16 {
        self.combat_unloads
            .moves
            .iter()
            .filter(|mv| mv.origin == sea && matches!(mv.path().first(), Some(MoveAction::Unload(l)) if *l == land))
            .map(|mv| mv.stack.cargo(rules).map_or(0, |cargo| cargo.iter().map(|stack| stack.count).sum()))
            .sum()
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

    pub fn record_combat_unit_move(&mut self, rules: &Rules, unit_move: &UnitMove) {
        // Air origins are not legal retreat destinations — only land/sea attack sources count.
        if unit_move.stack.unit.resolve(&rules).domain == UnitDomain::Air {
            return;
        }
        let mut current = unit_move.origin;
        // Snapshot of the carrier (identity + cargo hold) as it stands at each point along the
        // path -- mirrors `commit_unit_move`'s own `moving` so that, by the time we reach an
        // Unload step, this exactly matches what ends up resting on the board (same identity,
        // same final `moved`), and can later be taken back off it by identity alone.
        let mut carrier = unit_move.stack.clone();
        let final_moved = unit_move.traveled();
        for step in unit_move.path() {
            match step {
                MoveAction::Travel(dest) => {
                    self.record_attack_source(*dest, current);
                    current = *dest;
                }
                MoveAction::Load { cargo, .. } => {
                    if let Ok(hold) = carrier.cargo_mut(rules) {
                        hold.merge(cargo.clone());
                    }
                }
                MoveAction::Unload(land) => {
                    let resting = carrier.clone().with_moved(rules, final_moved);
                    self.record_combat_unload(rules, current, *land, resting);
                    self.record_attack_source(*land, current);
                }
            }
        }
    }

    /// Record an unload as an abbreviated "tail" move: `sea` → `[Unload(land)]`, carrying
    /// `resting_carrier` (the carrier's identity + cargo hold at the moment it unloads) so
    /// `materialize_amphibious_unloads_for_land` can later take the exact matching stack back off
    /// the board instead of guessing. Construction mirrors an already-validated path, so this
    /// can't fail in practice.
    fn record_combat_unload(&mut self, rules: &Rules, sea: TerritoryId, land: TerritoryId, resting_carrier: UnitStack) {
        let tail = UnitMove::new(sea, vec![MoveAction::Unload(land)], resting_carrier, BoardLayer::Default, rules)
            .expect("tail unload move reconstructed from an already-validated combat move path");
        self.combat_unloads.moves.push(tail);
    }

    pub fn record_attack_source(&mut self, battle_territory: TerritoryId, from_territory: TerritoryId) {
        self.combat_attack_sources.entry(battle_territory).or_default().insert(from_territory);
    }

    pub fn controlled_at_turn_start(&self, territory: TerritoryId, power: PowerId) -> bool {
        self.control_at_turn_start.get(&territory) == Some(&power)
    }

    /// Whether `territory` was controlled by `power`'s alliance at the start of this turn.
    pub fn alliance_controlled_at_turn_start(&self, territory: TerritoryId, power: Power, rules: &Rules) -> bool {
        self.control_at_turn_start.get(&territory).is_some_and(|&start_owner| start_owner.resolve(&rules).alliance == power.alliance)
    }

    pub fn alliance_controlled_land_at_turn_start(&self, territory: Territory, power: Power, rules: &Rules) -> bool {
        if territory.kind != TerritoryKind::Land {
            return false;
        }
        self.control_at_turn_start.get(&territory.id).is_some_and(|&start_owner| start_owner.resolve(&rules).alliance == power.alliance)
    }

    pub fn combat_unloaded_between(&self, sea: TerritoryId, land: TerritoryId) -> bool {
        self.combat_unloads.unloads_with_location().any(|(at, dest)| at == sea && dest == land)
    }

    pub fn valid_retreat_destination(&self, battle_territory: TerritoryId, destination: TerritoryId) -> bool {
        self.combat_attack_sources.get(&battle_territory).is_some_and(|sources| sources.contains(&destination))
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::rules::test::GameConfigBuilder;

    use super::*;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::PowerId;
    use crate::domain::catalog::test::*;
    use crate::domain::stack::UnitMove;
    use crate::domain::state::GameState;

    #[test]
    fn begin_turn_snapshots_control_and_clears_combat_log() {
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.turn_history.record_attack_source(WESTLAND, EASTLAND);

        state.turn_history = TurnHistory::begin_turn(
            &state.control,
            &state.board,
            state.current_power(),
            rules.iter_territories().map(|id| *id.resolve(&rules)),
            &rules,
        );

        assert!(state.turn_history.controlled_at_turn_start(EASTLAND, RED));
        assert!(state.turn_history.combat_unloads.moves.is_empty());
        assert!(state.turn_history.combat_attack_sources.is_empty());
        // example_tiny's Narrow Sea has only a Blue transport (Passive) → friendly to Red.
        assert!(state.turn_history.sea_was_friendly_at_turn_start(NARROW_SEA));
    }

    #[test]
    fn controlled_at_turn_start_reads_snapshot_only() {
        let game_config = GameConfigBuilder::new("turn-history-control")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(1, RED), Territory::land(1, BLUE)])
            .expect_build("ruleset");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let red = *RED.resolve(&rules);
        let east = EASTLAND.resolve(&rules).clone();
        let west = WESTLAND.resolve(&rules).clone();

        assert!(state.turn_history.controlled_at_turn_start(east.id, red.id));
        assert!(!state.turn_history.controlled_at_turn_start(west.id, red.id));

        let mut flipped = state.clone();
        flipped.control.insert(west.id, red.id);
        assert!(!flipped.turn_history.controlled_at_turn_start(west.id, red.id));
    }

    #[test]
    fn record_combat_unit_move_tracks_multihop_attack_source() {
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let east = EASTLAND.resolve(&rules).clone();
        let west = WESTLAND.resolve(&rules).clone();
        let stack = state.board.stacks_in(east.id)[0].clone();
        let unit_move = UnitMove::new(east.id, vec![MoveAction::Travel(west.id)], stack, Default::default(), &rules).expect("move");

        let mut history = TurnHistory::begin_turn(
            &state.control,
            &state.board,
            state.current_power(),
            rules.iter_territories().map(|id| *id.resolve(&rules)),
            &rules,
        );
        history.record_combat_unit_move(&rules, &unit_move);

        assert!(history.valid_retreat_destination(west.id, east.id));
        assert!(!history.valid_retreat_destination(west.id, NARROW_SEA));
    }
}
