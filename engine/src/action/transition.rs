use crate::action::{
    AttackOrder, BattleKind, CombatError, CombatMoveOrders, MobilizationAction, NextPhaseError, PhaseAction, PurchaseAction, TurnPhase, air_carrier,
    air_landing, combat, mobilization, movement, purchase,
};
use crate::domain::api::convert;
use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::api::openapi_gen::{self, TerritoryKind};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{Catalogs, TerritoryDef};
use crate::domain::combat::{with_active_first_strike, with_active_submersible};
use crate::domain::ruleset::Ruleset;
use crate::domain::stack::{BattleSide, LayeredUnitStacks, UnitMoves, UnitStackSlice};
use crate::domain::state::GameState;
use crate::domain::turn_history::TurnHistory;
use crate::random::CombatRng;

impl<'a> GameState<'a> {
    /// Apply one action. `rng` supplies combat dice; it mints a fresh public sub-seed per roll
    /// batch (see [`crate::random`]).
    pub fn next_phase(&mut self, catalogs: &'a Catalogs, ruleset: &'a Ruleset, action: PhaseAction<'a>, rng: &mut dyn CombatRng) -> Result<(), NextPhaseError> {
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
            PhaseAction::ResolveCombat { territory, kind } => self.attempt_resolve_combat(&ruleset.board, territory, kind, rng)?,
            PhaseAction::SelectBombardCasualties(casualties) => self.attempt_bombard_casualties(&ruleset.board, &casualties, rng)?,
            PhaseAction::SelectAaaCasualties(casualties) => self.attempt_aaa_casualties(&ruleset.board, &casualties, rng)?,
            PhaseAction::SelectAttackerSubmerge(selection) => self.attempt_submerge(&ruleset.board, &selection, BattleSide::Attacker, rng)?,
            PhaseAction::SelectDefenderSubmerge(selection) => self.attempt_submerge(&ruleset.board, &selection, BattleSide::Defender, rng)?,
            PhaseAction::SelectDefenderFirstStrikeCasualties(casualties) => {
                self.attempt_first_strike_casualties(&ruleset.board, &casualties, BattleSide::Defender, rng)?
            }
            PhaseAction::SelectAttackerFirstStrikeCasualties(casualties) => {
                self.attempt_first_strike_casualties(&ruleset.board, &casualties, BattleSide::Attacker, rng)?
            }
            PhaseAction::SelectDefenderCasualties(casualties) => self.attempt_casualties(&ruleset.board, &casualties, BattleSide::Defender, rng)?,
            PhaseAction::SelectAttackerCasualties(casualties) => self.attempt_casualties(&ruleset.board, &casualties, BattleSide::Attacker, rng)?,
            PhaseAction::AttackerCombatDecision { order } => self.attempt_attacker_combat_decision(&ruleset.board, order, rng)?,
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
    pub fn play_wire(
        &mut self,
        catalogs: &'a Catalogs,
        ruleset: &'a Ruleset,
        wire: &openapi_gen::PhaseAction,
        rng: &mut dyn CombatRng,
    ) -> Result<(), NextPhaseError> {
        self.next_phase(catalogs, ruleset, convert::phase_action_from_openapi(catalogs, ruleset, wire)?, rng)
    }

    fn attempt_purchase(&mut self, action: PurchaseAction<'a>) -> Result<TurnPhase, NextPhaseError> {
        purchase::apply(self, action)?;
        air_carrier::launch_active_power_aircraft_from_carriers(self);
        Ok(TurnPhase::CombatMove)
    }

    fn attempt_combat_move(&mut self, catalogs: &'a Catalogs, board: &BoardTopology, orders: CombatMoveOrders<'a>) -> Result<TurnPhase, NextPhaseError> {
        movement::apply_combat_move_orders(self, catalogs, board, &orders)?;
        self.after_pending_resolved(board)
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
    ///
    /// Trivial pending battles short-circuit here as a safety net (players should not need to
    /// Resolve them — auto-drain handles the normal path).
    fn attempt_resolve_combat(
        &mut self,
        board: &BoardTopology,
        territory: TerritoryDef<'a>,
        kind: BattleKind,
        rng: &mut dyn CombatRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let pending = combat::resolve::validate(self, board, territory, kind)?;
        if pending.trivial {
            combat::resolve_trivial_battle(self, board, pending)?;
            return self.after_pending_resolved(board);
        }

        let active_battle = combat::resolve::create_active_battle(self, board, territory, kind)?;
        let remaining_amphibious_target = active_battle.amphibious_target.is_none();
        self.active_battle = Some(active_battle);

        if kind == BattleKind::StrategicBombing {
            return self.begin_sbr_raid(board, rng);
        } else if kind == BattleKind::Amphibious {
            if remaining_amphibious_target {
                let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
                if combat::bombard::roll_bombard(battle, &self.turn_history, &self.board, self.current_power, rng)? {
                    return Ok(TurnPhase::CombatBombardCasualties);
                }
            }
        }
        self.roll_aaa_or_begin_round(board, rng)
    }

    /// Shared tail of battle-opening: AAA opening fire, then round 1 (or an immediate casualty
    /// phase). Reached both fresh off `attempt_resolve_combat` and after bombard casualties
    /// resolve, so AAA still gets its chance even when bombard fired first.
    fn roll_aaa_or_begin_round(&mut self, board: &BoardTopology, rng: &mut dyn CombatRng) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        if combat::casualties::roll_aaa(battle, self.current_power, &battle_stacks, rng)? {
            Ok(TurnPhase::CombatAaaCasualties)
        } else {
            self.begin_combat_round(board, rng)
        }
    }

    fn attempt_bombard_casualties(
        &mut self,
        board: &BoardTopology,
        casualties: &LayeredUnitStacks<'a>,
        rng: &mut dyn CombatRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        combat::casualties::stage_casualties(battle, self.current_power, &battle_stacks, casualties, BattleSide::Defender)?;
        self.roll_aaa_or_begin_round(board, rng)
    }

    fn begin_sbr_raid(&mut self, board: &BoardTopology, rng: &mut dyn CombatRng) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let current_power = self.current_power;
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        match combat::strategic_bombing::begin_raid(battle, &battle_stacks, current_power, &mut self.structures, rng)? {
            combat::strategic_bombing::SbrRaidStep::FacilityAaaCasualties => Ok(TurnPhase::CombatAaaCasualties),
            combat::strategic_bombing::SbrRaidStep::Complete => self.end_battle(board, rng),
        }
    }

    fn attempt_submerge(
        &mut self,
        board: &BoardTopology,
        selection: &LayeredUnitStacks<'a>,
        side: BattleSide,
        rng: &mut dyn CombatRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let current_power = self.current_power;
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        combat::submerge::apply(&mut self.board, battle, current_power, selection, side)?;
        match side {
            BattleSide::Attacker => self.determine_defender_submersibles(board, rng),
            BattleSide::Defender => self.execute_first_strike(board, rng),
        }
    }

    fn attempt_aaa_casualties(
        &mut self,
        board: &BoardTopology,
        casualties: &LayeredUnitStacks<'a>,
        rng: &mut dyn CombatRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let is_sbr = self.active_battle.as_ref().is_some_and(|battle| battle.kind == BattleKind::StrategicBombing);
        let current_power = self.current_power;
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        if is_sbr {
            combat::strategic_bombing::apply_aaa_casualties(&mut self.board, battle, current_power, &battle_stacks, casualties, &mut self.structures, rng)?;
            return self.end_battle(board, rng);
        }
        combat::casualties::apply_aaa(&mut self.board, battle, current_power, &battle_stacks, casualties)?;
        self.begin_combat_round(board, rng)
    }

    fn attempt_first_strike_casualties(
        &mut self,
        board: &BoardTopology,
        casualties: &LayeredUnitStacks<'a>,
        side: BattleSide,
        rng: &mut dyn CombatRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        combat::casualties::apply(&mut self.board, battle, self.current_power, &battle_stacks, casualties, side)?;
        match side {
            BattleSide::Defender => self.enter_attacker_first_strike_casualties(board, rng),
            BattleSide::Attacker => self.execute_general_combat(board, rng),
        }
    }

    fn attempt_casualties(
        &mut self,
        board: &BoardTopology,
        casualties: &LayeredUnitStacks<'a>,
        side: BattleSide,
        rng: &mut dyn CombatRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        combat::casualties::apply(&mut self.board, battle, self.current_power, &battle_stacks, casualties, side)?;
        match side {
            BattleSide::Defender => self.enter_attacker_casualties_or_order(board, rng),
            BattleSide::Attacker => self.enter_attacker_order_or_end(board, rng),
        }
    }

    fn attempt_attacker_combat_decision(
        &mut self,
        board: &BoardTopology,
        order: AttackOrder<'a>,
        rng: &mut dyn CombatRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        combat::decision::validate(self, battle, board, order)?;

        match order {
            AttackOrder::Press => {
                let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
                combat::decision::begin_next_round(battle);
                self.determine_attacker_submersibles(board, rng)
            }
            AttackOrder::Retreat(destination) => {
                combat::decision::retreat_attackers(self, destination)?;
                let attackers_left = self.side_has_units_in_active_battle(BattleSide::Attacker);
                let defenders_left = self.side_has_units_in_active_battle(BattleSide::Defender);
                if attackers_left && defenders_left {
                    let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
                    combat::decision::begin_next_round(battle);
                    self.determine_attacker_submersibles(board, rng)
                } else {
                    self.end_battle(board, rng)
                }
            }
        }
    }

    /// After defender casualties: assign attacker hits if any, else press/retreat or end.
    fn enter_attacker_casualties_or_order(&mut self, board: &BoardTopology, rng: &mut dyn CombatRng) -> Result<TurnPhase, NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.defender_hits.is_empty() {
            Ok(TurnPhase::CombatAttackerCasualties)
        } else {
            self.enter_attacker_order_or_end(board, rng)
        }
    }

    /// Press/retreat only while both sides remain; otherwise the battle ends automatically.
    fn enter_attacker_order_or_end(&mut self, board: &BoardTopology, rng: &mut dyn CombatRng) -> Result<TurnPhase, NextPhaseError> {
        if !self.side_has_units_in_active_battle(BattleSide::Attacker) || !self.side_has_units_in_active_battle(BattleSide::Defender) {
            self.end_battle(board, rng)
        } else {
            Ok(TurnPhase::CombatAttackerDecision)
        }
    }

    fn attempt_mobilization(&mut self, board: &BoardTopology, action: MobilizationAction<'a>) -> Result<TurnPhase, NextPhaseError> {
        mobilization::apply(self, board, action)?;
        Ok(TurnPhase::Purchase)
    }

    fn determine_attacker_submersibles(&mut self, board: &BoardTopology, rng: &mut dyn CombatRng) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks().ok_or(CombatError::NoActiveBattle)?;
        let attacker = self.current_power();
        if battle_stacks.filter_units(BattleSide::attacking(attacker) & with_active_submersible(battle_stacks, attacker)).has_any() {
            Ok(TurnPhase::CombatAttackerSubmerge)
        } else {
            self.determine_defender_submersibles(board, rng)
        }
    }

    fn determine_defender_submersibles(&mut self, board: &BoardTopology, rng: &mut dyn CombatRng) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks().ok_or(CombatError::NoActiveBattle)?;
        let attacker = self.current_power();
        if battle_stacks.filter_units(BattleSide::defending(attacker) & with_active_submersible(battle_stacks, attacker)).has_any() {
            Ok(TurnPhase::CombatDefenderSubmerge)
        } else {
            self.execute_first_strike(board, rng)
        }
    }

    fn execute_first_strike(&mut self, board: &BoardTopology, rng: &mut dyn CombatRng) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let attacker = self.current_power;
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        combat::casualties::roll_and_store_hits(battle, attacker, &battle_stacks, with_active_first_strike(&battle_stacks, attacker), rng)?;
        if !battle.attacker_hits.is_empty() {
            Ok(TurnPhase::CombatDefenderFirstStrikeCasualties)
        } else {
            self.enter_attacker_first_strike_casualties(board, rng)
        }
    }

    fn begin_combat_round(&mut self, board: &BoardTopology, rng: &mut dyn CombatRng) -> Result<TurnPhase, NextPhaseError> {
        if !self.side_has_units_in_active_battle(BattleSide::Attacker) || !self.side_has_units_in_active_battle(BattleSide::Defender) {
            return self.end_battle(board, rng);
        }
        self.determine_attacker_submersibles(board, rng)
    }

    fn enter_attacker_first_strike_casualties(&mut self, board: &BoardTopology, rng: &mut dyn CombatRng) -> Result<TurnPhase, NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.defender_hits.is_empty() {
            Ok(TurnPhase::CombatAttackerFirstStrikeCasualties)
        } else {
            self.execute_general_combat(board, rng)
        }
    }

    fn execute_general_combat(&mut self, board: &BoardTopology, rng: &mut dyn CombatRng) -> Result<TurnPhase, NextPhaseError> {
        if !self.side_has_units_in_active_battle(BattleSide::Attacker) || !self.side_has_units_in_active_battle(BattleSide::Defender) {
            return self.end_battle(board, rng);
        }
        let battle_stacks = self.active_battle_stacks_owned()?;
        let attacker = self.current_power;
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        combat::casualties::roll_and_store_hits(battle, attacker, &battle_stacks, !with_active_first_strike(&battle_stacks, attacker), rng)?;
        // Casualties staged before this roll (e.g. shore bombardment's opening fire) fought as live
        // defenders in the roll above via the live-board read in `battle_stacks`; now that round is
        // resolved, actually remove them — before the defender is asked to pick further casualties.
        combat::casualties::resolve_staged_casualties(&mut self.board, battle)?;
        if !battle.attacker_hits.is_empty() {
            Ok(TurnPhase::CombatDefenderCasualties)
        } else {
            self.enter_attacker_casualties_or_order(board, rng)
        }
    }

    fn end_battle(&mut self, board: &BoardTopology, rng: &mut dyn CombatRng) -> Result<TurnPhase, NextPhaseError> {
        // Safety net: a battle can end before `execute_general_combat` ever resolves staged
        // casualties (e.g. the attacker is wiped out by AAA before round 1), so drain them here too.
        {
            let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
            combat::casualties::resolve_staged_casualties(&mut self.board, battle)?;
        }

        let battle = self.active_battle.take().ok_or(CombatError::NoActiveBattle)?;
        let territory = battle.territory;

        // If the active battle has an amphibious target, it means the battle is part of an amphibious assault and we need to resolve the next step of that assault.
        if let Some(land) = battle.amphibious_target {
            return self.attempt_resolve_combat(board, land, BattleKind::Amphibious, rng);
        }

        let stacks = self.board.fighting_stacks_at(territory.id);
        // Territory capture
        if stacks.filter_units(BattleSide::attacking(self.current_power) & UnitDomain::Land).has_any() && territory.kind == TerritoryKind::Land {
            // end_battle should not be called if there are still defending units left.
            debug_assert!(
                !stacks.filter_units(BattleSide::defending(self.current_power)).has_any(),
                "battle ended with defenders still present in land territory {territory:?}"
            );
            combat::decision::capture_territory(self, territory)?;
        }

        self.after_pending_resolved(board)
    }

    /// After a battle (trivial or otherwise) finishes: drain newly-resolvable trivials, then
    /// CombatSelectBattle or NoncombatMove.
    fn after_pending_resolved(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        combat::drain_resolvable_trivial_battles(self, board)?;
        if self.pending_battles(board).is_empty() {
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
