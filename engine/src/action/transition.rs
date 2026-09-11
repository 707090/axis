use crate::action::phase::PendingBattle;
use crate::action::{
    AttackOrder, BattleKind, CombatError, CombatMoveOrders, MobilizationAction, NextPhaseError, PhaseAction, PurchaseAction, TurnPhase, air_carrier,
    air_landing, combat, mobilization, movement, purchase, resolvable_battles,
};
use crate::domain::api::convert;
use crate::domain::api::openapi_gen;
use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{Catalogs, TerritoryDef};
use crate::domain::combat::{with_active_first_strike, with_active_submersible};
use crate::domain::ruleset::Ruleset;
use crate::domain::stack::{BattleSide, LayeredUnitStacks, UnitMoves, UnitStackSlice};
use crate::domain::state::GameState;
use crate::domain::turn_history::TurnHistory;

impl<'a> GameState<'a> {
    pub fn next_phase(&mut self, catalogs: &'a Catalogs, ruleset: &'a Ruleset, action: PhaseAction<'a>) -> Result<(), NextPhaseError> {
        if action.phase() != self.phase {
            return Err(NextPhaseError::WrongPhase {
                expected: self.phase,
                got: action.phase(),
            });
        }

        let leaving_mobilization = self.phase == TurnPhase::Mobilization;

        self.phase = match action {
            PhaseAction::Purchase(action) => self.attempt_purchase(action)?,
            PhaseAction::CombatMove(movement) => self.attempt_combat_move(catalogs, &ruleset.board, movement)?,
            PhaseAction::ResolveCombat { territory, kind } => self.attempt_resolve_combat(&ruleset.board, territory, kind)?,
            PhaseAction::SelectBombardCasualties(casualties) => self.attempt_bombard_casualties(&ruleset.board, &casualties)?,
            PhaseAction::SelectAaaCasualties(casualties) => self.attempt_aaa_casualties(&ruleset.board, &casualties)?,
            PhaseAction::SelectAttackerSubmerge(selection) => self.attempt_submerge(&ruleset.board, &selection, BattleSide::Attacker)?,
            PhaseAction::SelectDefenderSubmerge(selection) => self.attempt_submerge(&ruleset.board, &selection, BattleSide::Defender)?,
            PhaseAction::SelectDefenderFirstStrikeCasualties(casualties) => self.attempt_defender_first_strike_casualties(&ruleset.board, &casualties)?,
            PhaseAction::SelectAttackerFirstStrikeCasualties(casualties) => self.attempt_attacker_first_strike_casualties(&ruleset.board, &casualties)?,
            PhaseAction::SelectDefenderCasualties(casualties) => self.attempt_defender_casualties(&ruleset.board, &casualties)?,
            PhaseAction::SelectAttackerCasualties(casualties) => self.attempt_attacker_casualties(&ruleset.board, &casualties)?,
            PhaseAction::AttackerCombatDecision { order } => self.attempt_attacker_combat_decision(&ruleset.board, order)?,
            PhaseAction::NoncombatMove(movement) => self.attempt_noncombat_move(catalogs, &ruleset.board, movement)?,
            PhaseAction::Mobilization(action) => self.attempt_mobilization(&ruleset.board, action)?,
        };

        if leaving_mobilization {
            self.collect_income();
            self.board.merge_up_moved(self.current_power);
            self.current_power = catalogs.next_power_after(self.current_power);
            self.board.refresh_air_fuel_for_power(self.current_power);
            self.turn_history = TurnHistory::begin_turn(&self.control);
        }
        Ok(())
    }

    /// Resolve an OpenAPI wire action and apply via [`GameState::next_phase`].
    pub fn play_wire(&mut self, catalogs: &'a Catalogs, ruleset: &'a Ruleset, wire: &openapi_gen::PhaseAction) -> Result<(), NextPhaseError> {
        self.next_phase(catalogs, ruleset, convert::phase_action_from_openapi(catalogs, ruleset, wire)?)
    }

    fn attempt_purchase(&mut self, action: PurchaseAction<'a>) -> Result<TurnPhase, NextPhaseError> {
        purchase::apply(self, action)?;
        air_carrier::launch_active_power_aircraft_from_carriers(self);
        Ok(TurnPhase::CombatMove)
    }

    fn attempt_combat_move(&mut self, catalogs: &'a Catalogs, board: &BoardTopology, orders: CombatMoveOrders<'a>) -> Result<TurnPhase, NextPhaseError> {
        movement::apply_combat_move_orders(self, catalogs, board, &orders)?;
        let pending = self.pending_battles(board);
        if pending.is_empty() {
            self.board.flatten_overlays_to_default()?;
            Ok(TurnPhase::NoncombatMove)
        } else {
            Ok(TurnPhase::CombatSelectBattle)
        }
    }

    fn attempt_noncombat_move(&mut self, catalogs: &Catalogs, board: &BoardTopology, movement: UnitMoves<'a>) -> Result<TurnPhase, NextPhaseError> {
        self.board.flatten_overlays_to_default()?;
        movement::apply_noncombat_move(self, catalogs, board, &movement)?;
        air_carrier::stow_aircraft_on_carriers(self);
        air_landing::check_active_power_aircraft_landed(self)?;
        Ok(TurnPhase::Mobilization)
    }

    /// Opens the next battle — a fresh caller-issued pick, or `end_battle` auto-chaining into the
    /// next step of an already-in-progress amphibious assault (another invading sea zone, or the
    /// assault's own land battle). This is the single place bombard-in-sequence fires: reached
    /// whether the land step follows several auto-chained sea battles or (an invading sea zone
    /// never contested to begin with) is the very first and only step, so both run identically.
    fn attempt_resolve_combat(&mut self, board: &BoardTopology, territory: TerritoryDef<'a>, kind: BattleKind) -> Result<TurnPhase, NextPhaseError> {
        combat::resolve::apply(self, board, territory, kind)?;
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        let battle_kind = battle.kind;
        let is_amphibious_land_step = battle.amphibious_target.is_some();
        if battle_kind == BattleKind::StrategicBombing {
            return self.begin_sbr_raid(board);
        }
        if battle_kind == BattleKind::Regular && is_amphibious_land_step && combat::bombard::roll_bombard(self)? {
            return Ok(TurnPhase::CombatBombardCasualties);
        }
        self.roll_aaa_or_begin_round(board)
    }

    /// Shared tail of battle-opening: AAA opening fire, then round 1 (or an immediate casualty
    /// phase). Reached both fresh off `attempt_resolve_combat` and after bombard casualties
    /// resolve, so AAA still gets its chance even when bombard fired first.
    fn roll_aaa_or_begin_round(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        if combat::casualties::roll_aaa(self, &battle_stacks)? {
            Ok(TurnPhase::CombatAaaCasualties)
        } else {
            self.begin_combat_round(board)
        }
    }

    fn attempt_bombard_casualties(&mut self, board: &BoardTopology, casualties: &LayeredUnitStacks<'a>) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        combat::casualties::stage_casualties(self, &battle_stacks, casualties, BattleSide::Defender)?;
        self.roll_aaa_or_begin_round(board)
    }

    fn begin_sbr_raid(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        match combat::strategic_bombing::begin_raid(self)? {
            combat::strategic_bombing::SbrRaidStep::FacilityAaaCasualties => Ok(TurnPhase::CombatAaaCasualties),
            combat::strategic_bombing::SbrRaidStep::Complete => self.end_battle(board, None),
        }
    }

    fn attempt_submerge(&mut self, board: &BoardTopology, selection: &LayeredUnitStacks<'a>, side: BattleSide) -> Result<TurnPhase, NextPhaseError> {
        combat::submerge::apply(self, selection, side)?;
        match side {
            BattleSide::Attacker => self.determine_defender_submersibles(board),
            BattleSide::Defender => self.execute_first_strike(board),
        }
    }

    fn attempt_aaa_casualties(&mut self, board: &BoardTopology, casualties: &LayeredUnitStacks<'a>) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let is_sbr = self.active_battle.as_ref().is_some_and(|battle| battle.kind == BattleKind::StrategicBombing);
        if is_sbr {
            combat::strategic_bombing::apply_aaa_casualties(self, &battle_stacks, casualties)?;
            return self.end_battle(board, None);
        }
        combat::casualties::apply_aaa(self, &battle_stacks, casualties)?;
        self.begin_combat_round(board)
    }

    fn attempt_defender_first_strike_casualties(&mut self, board: &BoardTopology, casualties: &LayeredUnitStacks<'a>) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        combat::casualties::apply_defender(self, &battle_stacks, casualties)?;
        self.enter_attacker_first_strike_casualties(board)
    }

    fn attempt_attacker_first_strike_casualties(&mut self, board: &BoardTopology, casualties: &LayeredUnitStacks<'a>) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        combat::casualties::apply_attacker(self, &battle_stacks, casualties)?;
        self.execute_general_combat(board)
    }

    fn attempt_defender_casualties(&mut self, board: &BoardTopology, casualties: &LayeredUnitStacks<'a>) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        combat::casualties::apply_defender(self, &battle_stacks, casualties)?;
        self.enter_attacker_casualties_or_order(board)
    }

    fn attempt_attacker_casualties(&mut self, board: &BoardTopology, casualties: &LayeredUnitStacks<'a>) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        combat::casualties::apply_attacker(self, &battle_stacks, casualties)?;
        self.enter_attacker_order_or_end(board)
    }

    fn attempt_attacker_combat_decision(&mut self, board: &BoardTopology, order: AttackOrder<'a>) -> Result<TurnPhase, NextPhaseError> {
        combat::decision::validate(self, board, order)?;

        match order {
            AttackOrder::Press => {
                combat::decision::begin_next_round(self)?;
                self.determine_attacker_submersibles(board)
            }
            AttackOrder::Retreat(destination) => {
                combat::decision::retreat_attackers(self, destination)?;
                let attackers_left = self.side_has_units_in_active_battle(BattleSide::Attacker);
                let defenders_left = self.side_has_units_in_active_battle(BattleSide::Defender);
                if attackers_left && defenders_left {
                    combat::decision::begin_next_round(self)?;
                    self.determine_attacker_submersibles(board)
                } else {
                    self.end_battle(board, None)
                }
            }
        }
    }

    /// After defender casualties: assign attacker hits if any, else press/retreat or end.
    fn enter_attacker_casualties_or_order(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.defender_hits.is_empty() {
            Ok(TurnPhase::CombatAttackerCasualties)
        } else {
            self.enter_attacker_order_or_end(board)
        }
    }

    /// Press/retreat only while both sides remain; otherwise the battle ends automatically.
    fn enter_attacker_order_or_end(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        if !self.side_has_units_in_active_battle(BattleSide::Attacker) || !self.side_has_units_in_active_battle(BattleSide::Defender) {
            self.end_battle(board, None)
        } else {
            Ok(TurnPhase::CombatAttackerDecision)
        }
    }

    fn attempt_mobilization(&mut self, board: &BoardTopology, action: MobilizationAction<'a>) -> Result<TurnPhase, NextPhaseError> {
        mobilization::apply(self, board, action)?;
        Ok(TurnPhase::Purchase)
    }

    fn determine_attacker_submersibles(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks().ok_or(CombatError::NoActiveBattle)?;
        let attacker = self.current_power();
        if battle_stacks.filter_units(BattleSide::attacking(attacker) & with_active_submersible(battle_stacks, attacker)).has_any() {
            Ok(TurnPhase::CombatAttackerSubmerge)
        } else {
            self.determine_defender_submersibles(board)
        }
    }

    fn determine_defender_submersibles(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks().ok_or(CombatError::NoActiveBattle)?;
        let attacker = self.current_power();
        if battle_stacks.filter_units(BattleSide::defending(attacker) & with_active_submersible(battle_stacks, attacker)).has_any() {
            Ok(TurnPhase::CombatDefenderSubmerge)
        } else {
            self.execute_first_strike(board)
        }
    }

    fn execute_first_strike(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let attacker = self.current_power();
        combat::casualties::roll_and_store_hits(self, &battle_stacks, with_active_first_strike(&battle_stacks, attacker))?;
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.attacker_hits.is_empty() {
            Ok(TurnPhase::CombatDefenderFirstStrikeCasualties)
        } else {
            self.enter_attacker_first_strike_casualties(board)
        }
    }

    fn begin_combat_round(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        if !self.side_has_units_in_active_battle(BattleSide::Attacker) || !self.side_has_units_in_active_battle(BattleSide::Defender) {
            return self.end_battle(board, None);
        }
        self.determine_attacker_submersibles(board)
    }

    fn enter_attacker_first_strike_casualties(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.defender_hits.is_empty() {
            Ok(TurnPhase::CombatAttackerFirstStrikeCasualties)
        } else {
            self.execute_general_combat(board)
        }
    }

    fn execute_general_combat(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        if !self.side_has_units_in_active_battle(BattleSide::Attacker) || !self.side_has_units_in_active_battle(BattleSide::Defender) {
            return self.end_battle(board, None);
        }
        let battle_stacks = self.active_battle_stacks_owned()?;
        let attacker = self.current_power();
        combat::casualties::roll_and_store_hits(self, &battle_stacks, !with_active_first_strike(&battle_stacks, attacker))?;
        // Casualties staged before this roll (e.g. shore bombardment's opening fire) fought as live
        // defenders in the roll above via the live-board read in `battle_stacks`; now that round is
        // resolved, actually remove them — before the defender is asked to pick further casualties.
        combat::casualties::resolve_staged_casualties(self)?;
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.attacker_hits.is_empty() {
            Ok(TurnPhase::CombatDefenderCasualties)
        } else {
            self.enter_attacker_casualties_or_order(board)
        }
    }

    fn end_battle(&mut self, board: &BoardTopology, retreat_to: Option<TerritoryDef<'a>>) -> Result<TurnPhase, NextPhaseError> {
        // Safety net: a battle can end before `execute_general_combat` ever resolves staged
        // casualties (e.g. the attacker is wiped out by AAA before round 1), so drain them here too.
        combat::casualties::resolve_staged_casualties(self)?;

        if let Some(destination) = retreat_to {
            combat::decision::retreat_attackers(self, destination)?;
        }

        let battle = self.active_battle.take().ok_or(CombatError::NoActiveBattle)?;
        let territory = battle.territory;
        let territory_id = territory.id;
        let kind = battle.kind;
        let amphibious_target = battle.amphibious_target;

        if retreat_to.is_none() {
            let stacks = if kind == BattleKind::StrategicBombing {
                self.board.stacks_in_airspace(territory_id).to_vec()
            } else {
                self.board.fighting_stacks_at(territory_id)
            };
            let attackers_left = stacks.filter_units(BattleSide::attacking(self.current_power)).has_any();
            let defenders_left = stacks.filter_units(BattleSide::defending(self.current_power)).has_any();
            let land_attacker_left = stacks.filter_units(BattleSide::attacking(self.current_power) & UnitDomain::Land).has_any();
            if attackers_left && !defenders_left && land_attacker_left && kind != BattleKind::StrategicBombing {
                combat::decision::capture_territory(self, territory)?;
            }
        }

        let pending = self.pending_battles(board);

        // Auto-chain into the next step of an in-progress amphibious assault (another invading
        // sea zone, or the assault's own land battle) rather than stopping at `CombatSelectBattle`
        // and waiting for a second, separate caller-issued action. Always re-enter through the
        // *land* territory + kind (exactly as a fresh caller pick would) rather than the concrete
        // sea/land battle `next_amphibious_step` names — `combat::resolve::apply` re-derives which
        // sea to actually open from that pair, and only tags the opened `ActiveBattle` with
        // `amphibious_target` when the territory it's given is the land itself. Passing the sea
        // territory directly here would open the right battle but lose that tag, breaking the
        // chain after the second hop.
        let next_kind = amphibious_target.and_then(|land| self.next_amphibious_step(land, board)).map(|(_, kind)| kind);
        if let (Some(land), Some(kind)) = (amphibious_target, next_kind) {
            if resolvable_battles(&pending).contains(&PendingBattle::new(land.id, kind)) {
                return self.attempt_resolve_combat(board, land, kind);
            }
        }

        if pending.is_empty() {
            self.board.flatten_overlays_to_default()?;
            Ok(TurnPhase::NoncombatMove)
        } else {
            Ok(TurnPhase::CombatSelectBattle)
        }
    }

    fn side_has_units_in_active_battle(&self, side: BattleSide) -> bool {
        self.active_battle_stacks_owned().ok().map(|stacks| stacks.filter_units(side.relative_to(self.current_power)).has_any()).unwrap_or(false)
    }
}
