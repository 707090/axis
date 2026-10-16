use crate::action::combat::ValidatedCasualties;
use crate::action::combat::trivial::destroy_defenseless_units;
use crate::action::movement::{CombatMoveOrders, MovementError, air_carrier, air_landing};
use crate::action::{AttackOrder, MobilizationAction, NextPhaseError, PhaseAction, PurchaseAction, combat, mobilization, movement, purchase, research};
use crate::domain::active_battle::ActiveBattle;
use crate::domain::api::convert;
use crate::domain::api::openapi_gen::{self, DiceMode, TerritoryKind, UnitDomain};
use crate::domain::catalog::CatalogResolved;
use crate::domain::catalog::Resolve;
use crate::domain::catalog::Territory;
use crate::domain::combat::BattleKind;
use crate::domain::combat::CombatError;
use crate::domain::combat::{with_active_first_strike, with_active_submersible};
use crate::domain::phase::{CombatStep, ResearchStep, SbrRaidStep, TurnPhase};
use crate::domain::research::ResearchRules;
use crate::domain::rules::Rules;
use crate::domain::stack::{BattleSide, LayeredUnitStacks, UnitMoves, UnitStackSlice};
use crate::domain::state::GameState;
use crate::domain::tech::owned_techs;
use crate::domain::turn_history::TurnHistory;
use crate::random::GameRng;

impl GameState {
    /// Apply one action. `rng` supplies combat dice; it mints a fresh public sub-seed per roll
    /// batch (see [`crate::random`]).
    pub fn next_phase(&mut self, rules: &Rules, action: PhaseAction, rng: &mut dyn GameRng) -> Result<(), NextPhaseError> {
        if let TurnPhase::GameOver { victor } = self.phase {
            return Err(NextPhaseError::GameOver { victor });
        }

        if !action.valid_for(self.phase) {
            return Err(NextPhaseError::WrongPhase { expected: self.phase });
        }

        let options = rules.options.as_ref();
        let escorts_allowed = options.map(|o| o.sbr_escorts_interceptors).unwrap_or(false);
        let dice_mode = options.and_then(|o| o.dice_mode.as_ref()).unwrap_or(&DiceMode::Normal);
        let research_enabled = options.and_then(|o| o.research.as_ref()).is_some();
        let research = options.and_then(|o| o.research.as_ref()).map(|wire| ResearchRules::expect_from_wire(rules, wire));

        self.phase = match action {
            PhaseAction::ResearchBuy { dice_count } => {
                let research = research.as_ref().expect("Research phase requires rules.options.research");
                research::apply_buy(self, research, dice_count, dice_mode, rng)?
            }
            PhaseAction::ResearchSelectChart { chart } => {
                let research = research.as_ref().expect("Research phase requires rules.options.research");
                research::apply_select_chart(self, research, chart, rng)?
            }
            PhaseAction::Purchase(action) => self.attempt_purchase(action, research.as_ref())?,
            PhaseAction::CombatMove(movement) => self.attempt_combat_move(movement, escorts_allowed)?,
            PhaseAction::ResolveCombat { territory, kind } => self.attempt_resolve_combat(*territory.resolve(rules), kind, dice_mode, escorts_allowed, rng)?,
            PhaseAction::SelectBombardment(commitments) => self.attempt_select_bombardment(&commitments, dice_mode, escorts_allowed, rng)?,
            PhaseAction::SelectStacks(stacks) => match self.phase {
                TurnPhase::Combat {
                    step: CombatStep::BombardCasualties,
                } => self.attempt_bombard_casualties(&stacks, dice_mode, escorts_allowed, rng)?,
                TurnPhase::Combat {
                    step: CombatStep::AaaCasualties,
                } => self.attempt_aaa_casualties(&stacks, dice_mode, escorts_allowed, rng)?,
                TurnPhase::Combat {
                    step: CombatStep::Casualties { battleside, firststrike: true },
                } => self.attempt_first_strike_casualties(&stacks, battleside, dice_mode, escorts_allowed, rng)?,
                TurnPhase::Combat {
                    step: CombatStep::Casualties {
                        battleside,
                        firststrike: false,
                    },
                } => self.attempt_casualties(&stacks, battleside, dice_mode, escorts_allowed, rng)?,
                TurnPhase::StrategicBombing {
                    step: SbrRaidStep::DefenderCasualties,
                } => self.attempt_sbr_defender_casualties(&stacks, dice_mode, escorts_allowed, rng)?,
                TurnPhase::StrategicBombing {
                    step: SbrRaidStep::AttackerCasualties,
                } => self.attempt_sbr_attacker_casualties(&stacks, dice_mode, escorts_allowed, rng)?,
                TurnPhase::StrategicBombing {
                    step: SbrRaidStep::FacilityAaaCasualties,
                } => self.attempt_sbr_aaa_casualties(&stacks, dice_mode, escorts_allowed, rng)?,
                _ => return Err(NextPhaseError::WrongPhase { expected: self.phase }),
            },
            PhaseAction::AttackerCombatDecision { order } => self.attempt_attacker_combat_decision(order, dice_mode, escorts_allowed, rng)?,
            PhaseAction::Move(movement) => match self.phase {
                TurnPhase::StrandedAircraftLanding { .. } => self.attempt_stranded_aircraft_landing(movement)?,
                TurnPhase::NoncombatMove => self.attempt_noncombat_move(movement, rules, research_enabled, rng)?,
                TurnPhase::CommitInterceptors { .. } => self.attempt_commit_interceptors(movement)?,
                TurnPhase::Combat {
                    step: CombatStep::Submerge { battleside },
                } => self.attempt_submerge(&movement, battleside, dice_mode, escorts_allowed, rng)?,
                _ => return Err(NextPhaseError::WrongPhase { expected: self.phase }),
            },
            PhaseAction::Mobilization(action) => self.attempt_mobilization(action, rules, research_enabled, rng)?,
        };
        Ok(())
    }

    /// Resolve an OpenAPI wire action and apply via [`GameState::next_phase`].
    pub fn play_wire(&mut self, rules: &Rules, wire: &openapi_gen::PhaseAction, rng: &mut dyn GameRng) -> Result<(), NextPhaseError> {
        self.next_phase(rules, convert::phase_action_from_openapi(rules, wire)?, rng)
    }

    /// Start the active power's turn: snapshot turn history, and enter Research (when enabled) or
    /// Purchase — or skip straight to Combat Move when the capital is enemy-held (1942 2e p.19).
    ///
    /// Air fuel is refreshed at combat-move entry (after Research) so Long-Range granted this turn
    /// applies immediately.
    pub(crate) fn begin_turn_state(&mut self, rules: &Rules, research_enabled: bool) -> TurnPhase {
        self.turn_history = TurnHistory::begin_turn(
            &self.control,
            &self.board,
            self.current_power(),
            rules.iter_territories().map(|id| *id.resolve(&rules)),
            rules,
        );
        if self.capital_controlled_by_original_owner(self.current_power()) {
            if research_enabled {
                TurnPhase::Research { step: ResearchStep::BuyDice }
            } else {
                TurnPhase::Purchase
            }
        } else {
            self.begin_combat_move()
        }
    }

    /// Refresh air fuel, launch carrier aircraft, and enter Combat Move (after Purchase / Research,
    /// or when Purchase is skipped).
    fn begin_combat_move(&mut self) -> TurnPhase {
        let power = self.current_power();
        let owned = owned_techs(&self.techs, power.id).clone();
        self.board.refresh_air_fuel_for_power(&self.rules, power.id, &owned);
        air_carrier::launch_active_power_aircraft_from_carriers(&self.rules, &mut self.board, power);
        TurnPhase::CombatMove
    }

    /// Collect income (when allowed), advance to the next power, then [`begin_turn_state`].
    fn end_turn(&mut self, rules: &Rules, research_enabled: bool, rng: &mut dyn GameRng) -> TurnPhase {
        // Capital held: no Collect Income phase (1942 2e p.21); turn routing already skipped Purchase.
        if self.capital_controlled_by_original_owner(self.current_power()) {
            self.collect_income(rng);
        }
        self.board.merge_up_moved(rules, self.current_power);
        let next = rules.next_power_after(self.current_power);
        if next.as_usize() == 0 {
            if let Some(victor) = self.concluding_victor(&rules.victory_cities_to_win) {
                return TurnPhase::GameOver { victor };
            }
        }
        self.current_power = next;
        self.begin_turn_state(rules, research_enabled)
    }

    /// After Noncombat Move: Mobilization, or end the turn when Purchase was skipped (capital held).
    fn after_noncombat(&mut self, rules: &Rules, research_enabled: bool, rng: &mut dyn GameRng) -> TurnPhase {
        if self.capital_controlled_by_original_owner(self.current_power()) {
            TurnPhase::Mobilization
        } else {
            self.end_turn(rules, research_enabled, rng)
        }
    }

    fn attempt_purchase(&mut self, action: PurchaseAction, research: Option<&ResearchRules>) -> Result<TurnPhase, NextPhaseError> {
        purchase::apply(self, action, research)?;
        Ok(self.begin_combat_move())
    }

    fn attempt_combat_move(&mut self, orders: CombatMoveOrders, escorts_allowed: bool) -> Result<TurnPhase, NextPhaseError> {
        // Scratch the whole combat-move + pending-resolution sequence so a late failure
        // (trivial drain / flatten) cannot leave relocated units on the live board.
        let mut scratch = self.clone();
        movement::apply_combat_move_orders(&mut scratch, &orders, escorts_allowed)?;
        let next = if escorts_allowed && scratch.pending_battles().iter().any(|battle| battle.kind == BattleKind::StrategicBombing) {
            scratch.enter_commit_interceptors_or_after(None)?
        } else {
            scratch.after_pending_resolved()?
        };
        *self = scratch;
        Ok(next)
    }

    fn enter_commit_interceptors_or_after(&mut self, after: Option<crate::domain::catalog::PowerId>) -> Result<TurnPhase, NextPhaseError> {
        let next = self.powers_needing_sbr_interceptor_commit().into_iter().find(|power| after.is_none_or(|prior| power.id > prior));
        match next {
            Some(power) => Ok(TurnPhase::CommitInterceptors { power: power.id }),
            None => self.after_pending_resolved(),
        }
    }

    fn attempt_commit_interceptors(&mut self, movement: UnitMoves) -> Result<TurnPhase, NextPhaseError> {
        let TurnPhase::CommitInterceptors { power: acting_id } = self.phase else {
            return Err(NextPhaseError::WrongPhase { expected: self.phase });
        };
        movement::strategic_bombing::validate_for_commit_interceptors(self, &movement)?;
        let mut scratch = self.clone();
        movement::apply_relocation(&mut scratch, &movement)?;
        let next = scratch.enter_commit_interceptors_or_after(Some(acting_id))?;
        *self = scratch;
        Ok(next)
    }

    fn attempt_noncombat_move(
        &mut self,
        movement: UnitMoves,
        rules: &Rules,
        research_enabled: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        // Scratch flatten + relocate + stow + landing check so an unlanded-aircraft rejection
        // cannot leave partial noncombat relocation on the live board.
        let mut scratch = self.clone();
        scratch.board.flatten_overlays_to_default(rules)?;
        movement::apply_noncombat_move(&mut scratch, &movement)?;
        air_carrier::stow_aircraft_on_carriers(&scratch.rules, &mut scratch.board, scratch.current_power);
        air_landing::validate_active_power_aircraft_landed(&scratch)?;
        // Land/sea cannot move again this turn; collapse moved vs unmoved splits now
        // instead of waiting after mobilization.
        scratch.board.merge_up_moved(rules, scratch.current_power);
        let next = scratch.after_noncombat(rules, research_enabled, rng);
        *self = scratch;
        Ok(next)
    }

    fn attempt_mobilization(
        &mut self,
        action: MobilizationAction,
        rules: &Rules,
        research_enabled: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        mobilization::apply(self, action)?;
        Ok(self.end_turn(rules, research_enabled, rng))
    }

    fn attempt_stranded_aircraft_landing(&mut self, movement: UnitMoves) -> Result<TurnPhase, NextPhaseError> {
        let TurnPhase::StrandedAircraftLanding { power: acting_id } = self.phase else {
            return Err(NextPhaseError::WrongPhase { expected: self.phase });
        };
        let Some(power) =
            movement::stranded_aircraft_owners(&self.control, &self.board, self.current_power, &self.rules).into_iter().find(|owner| owner.id == acting_id)
        else {
            return Err(MovementError::NoStrandedAircraft.into());
        };
        let mut scratch = self.clone();
        movement::apply_stranded_aircraft_landing(&mut scratch, power, &movement)?;
        let next = scratch.enter_stranded_landing_or_noncombat(Some(acting_id))?;
        *self = scratch;
        Ok(next)
    }

    /// Opens the next battle — a fresh caller-issued pick, or `end_battle` auto-chaining into the
    /// next step of an already-in-progress amphibious assault (another invading sea zone, or the
    /// assault's own land battle). The land step pauses on `Combat { SelectBombardment }` when an
    /// unfought unloading sea still has eligible BB/CA; otherwise it continues into AAA / round 1.
    ///
    /// Trivial pending battles short-circuit here as a safety net (players should not need to
    /// Resolve them — auto-drain handles the normal path).
    fn attempt_resolve_combat(
        &mut self,
        territory: Territory,
        kind: BattleKind,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let pending = ActiveBattle::validate(self, territory.id, kind)?;
        if pending.trivial {
            combat::resolve_trivial_battle(self, pending)?;
            return self.after_pending_resolved();
        }

        let opened = ActiveBattle::create(self, territory, kind)?;
        let land_step = opened.kind == BattleKind::Amphibious && opened.amphibious_target.is_none();
        let land = opened.territory;
        let battle_territory = opened.territory;
        self.active_battle = Some(opened);
        let power = self.current_power();
        combat::mark_participating_stacks_moved(&self.rules, &mut self.board, power, battle_territory);

        if kind == BattleKind::StrategicBombing {
            return self.begin_sbr_raid(dice_mode, escorts_allowed, rng);
        }
        if land_step
            && combat::bombard::land_needs_bombardment_select(&self.rules, &self.turn_history, &self.board, self.current_power, &self.rules.board, land)
        {
            return self.after_combat_step(Some(CombatStep::SelectBombardment), dice_mode, escorts_allowed, rng);
        }
        self.attempt_aaa_defense(dice_mode, escorts_allowed, rng)
    }

    fn attempt_select_bombardment(
        &mut self,
        selections: &[crate::action::movement::BombardSelection],
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        combat::bombard::apply_selection(self, selections)?;
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        if combat::roll::roll_bombard(&self.rules, battle, selections, rng, dice_mode) {
            self.after_combat_step(Some(CombatStep::BombardCasualties), dice_mode, escorts_allowed, rng)
        } else {
            self.attempt_aaa_defense(dice_mode, escorts_allowed, rng)
        }
    }

    /// Shared tail of battle-opening: AAA opening fire, then round 1 (or an immediate casualty
    /// phase). Reached both fresh off `attempt_resolve_combat` and after bombard casualties
    /// resolve, so AAA still gets its chance even when bombard fired first.
    fn attempt_aaa_defense(&mut self, dice_mode: &DiceMode, escorts_allowed: bool, rng: &mut dyn GameRng) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let attacker = self.current_power();
        let techs = self.techs.clone();
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        if combat::roll::roll_aaa(&self.rules, battle, &battle_stacks, attacker, rng, dice_mode, &techs) {
            self.after_combat_step(Some(CombatStep::AaaCasualties), dice_mode, escorts_allowed, rng)
        } else {
            self.begin_combat_round(dice_mode, escorts_allowed, rng)
        }
    }

    fn attempt_bombard_casualties(
        &mut self,
        casualties: &LayeredUnitStacks,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let casualties = ValidatedCasualties::new(casualties.clone());
        let current = self.current_power;
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        combat::casualties::stage_casualties(&self.rules, battle, current, &battle_stacks, &casualties, BattleSide::Defender)?;
        self.attempt_aaa_defense(dice_mode, escorts_allowed, rng)
    }

    fn begin_sbr_raid(&mut self, dice_mode: &DiceMode, escorts_allowed: bool, rng: &mut dyn GameRng) -> Result<TurnPhase, NextPhaseError> {
        let step = combat::strategic_bombing::begin_raid(self, escorts_allowed, dice_mode, rng)?;
        self.after_sbr_raid_step(step, dice_mode, escorts_allowed, rng)
    }

    fn after_sbr_raid_step(
        &mut self,
        step: Option<crate::domain::phase::SbrRaidStep>,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        match step {
            Some(step) => Ok(TurnPhase::StrategicBombing { step }),
            None => self.end_battle(dice_mode, escorts_allowed, rng),
        }
    }

    fn after_combat_step(
        &mut self,
        step: Option<CombatStep>,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        match step {
            Some(step) => Ok(TurnPhase::Combat { step }),
            None => self.end_battle(dice_mode, escorts_allowed, rng),
        }
    }

    fn attempt_sbr_defender_casualties(
        &mut self,
        casualties: &LayeredUnitStacks,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let casualties = ValidatedCasualties::new(casualties.clone());
        let current = self.current_power;
        {
            let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
            combat::casualties::apply(&self.rules, &mut self.board, battle, current, &battle_stacks, &casualties, BattleSide::Defender)?;
        }
        let step = combat::strategic_bombing::after_defender_intercept_casualties(self, dice_mode, rng)?;
        self.after_sbr_raid_step(step, dice_mode, escorts_allowed, rng)
    }

    fn attempt_sbr_attacker_casualties(
        &mut self,
        casualties: &LayeredUnitStacks,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let casualties = ValidatedCasualties::new(casualties.clone());
        let current = self.current_power;
        {
            let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
            combat::casualties::apply(&self.rules, &mut self.board, battle, current, &battle_stacks, &casualties, BattleSide::Attacker)?;
        }
        let step = combat::strategic_bombing::after_attacker_intercept_casualties(self, dice_mode, rng)?;
        self.after_sbr_raid_step(step, dice_mode, escorts_allowed, rng)
    }

    fn attempt_sbr_aaa_casualties(
        &mut self,
        casualties: &LayeredUnitStacks,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let casualties = ValidatedCasualties::new(casualties.clone());
        let current = self.current_power;
        {
            let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
            combat::casualties::apply_aaa(&self.rules, &mut self.board, battle, current, &battle_stacks, &casualties)?;
        }
        combat::strategic_bombing::apply_structure_damage(self, rng)?;
        self.end_battle(dice_mode, escorts_allowed, rng)
    }

    fn attempt_submerge(
        &mut self,
        movement: &UnitMoves,
        side: BattleSide,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        combat::submerge::validate_for_submerge(self, movement)?;
        movement::apply_relocation(self, movement)?;
        match side {
            BattleSide::Attacker => self.determine_defender_submersibles(dice_mode, escorts_allowed, rng),
            BattleSide::Defender => self.execute_first_strike(dice_mode, escorts_allowed, rng),
        }
    }

    fn attempt_aaa_casualties(
        &mut self,
        casualties: &LayeredUnitStacks,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        if self.active_battle.as_ref().is_some_and(|battle| battle.kind == BattleKind::StrategicBombing) {
            return Err(NextPhaseError::InvalidWire(
                "SBR facility AA casualties must be submitted during StrategicBombing FacilityAaaCasualties".into(),
            ));
        }
        let battle_stacks = self.active_battle_stacks_owned()?;
        let casualties = ValidatedCasualties::new(casualties.clone());
        let current = self.current_power;
        {
            let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
            combat::casualties::apply_aaa(&self.rules, &mut self.board, battle, current, &battle_stacks, &casualties)?;
        }
        self.begin_combat_round(dice_mode, escorts_allowed, rng)
    }

    fn attempt_first_strike_casualties(
        &mut self,
        casualties: &LayeredUnitStacks,
        side: BattleSide,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let casualties = ValidatedCasualties::new(casualties.clone());
        let current = self.current_power;
        {
            let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
            combat::casualties::apply(&self.rules, &mut self.board, battle, current, &battle_stacks, &casualties, side)?;
        }
        match side {
            BattleSide::Defender => self.enter_attacker_first_strike_casualties(dice_mode, escorts_allowed, rng),
            BattleSide::Attacker => self.execute_general_combat(dice_mode, escorts_allowed, rng),
        }
    }

    fn attempt_casualties(
        &mut self,
        casualties: &LayeredUnitStacks,
        side: BattleSide,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let casualties = ValidatedCasualties::new(casualties.clone());
        let current = self.current_power;
        {
            let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
            combat::casualties::apply(&self.rules, &mut self.board, battle, current, &battle_stacks, &casualties, side)?;
        }
        match side {
            BattleSide::Defender => self.enter_attacker_casualties_or_order(dice_mode, escorts_allowed, rng),
            BattleSide::Attacker => self.enter_attacker_order_or_end(dice_mode, escorts_allowed, rng),
        }
    }

    fn attempt_attacker_combat_decision(
        &mut self,
        order: AttackOrder,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        combat::decision::validate(self, order)?;

        match order {
            AttackOrder::Press => {
                combat::decision::begin_next_round(self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?);
                self.determine_attacker_submersibles(dice_mode, escorts_allowed, rng)
            }
            AttackOrder::Retreat(destination) => {
                combat::decision::retreat_attackers(self, destination)?;
                let attackers_left = self.side_has_units_in_active_battle(BattleSide::Attacker);
                let defenders_left = self.side_has_units_in_active_battle(BattleSide::Defender);
                if attackers_left && defenders_left {
                    combat::decision::begin_next_round(self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?);
                    self.determine_attacker_submersibles(dice_mode, escorts_allowed, rng)
                } else {
                    self.end_battle(dice_mode, escorts_allowed, rng)
                }
            }
        }
    }

    /// After defender casualties: assign attacker hits if any, else press/retreat or end.
    fn enter_attacker_casualties_or_order(&mut self, dice_mode: &DiceMode, escorts_allowed: bool, rng: &mut dyn GameRng) -> Result<TurnPhase, NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.defender_hits.is_empty() {
            self.after_combat_step(
                Some(CombatStep::Casualties {
                    battleside: BattleSide::Attacker,
                    firststrike: false,
                }),
                dice_mode,
                escorts_allowed,
                rng,
            )
        } else {
            self.enter_attacker_order_or_end(dice_mode, escorts_allowed, rng)
        }
    }

    /// Press/retreat only while both sides remain; otherwise the battle ends automatically.
    fn enter_attacker_order_or_end(&mut self, dice_mode: &DiceMode, escorts_allowed: bool, rng: &mut dyn GameRng) -> Result<TurnPhase, NextPhaseError> {
        let battle_territory = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?.territory;
        if destroy_defenseless_units(self, battle_territory)
            || !self.side_has_units_in_active_battle(BattleSide::Attacker)
            || !self.side_has_units_in_active_battle(BattleSide::Defender)
        {
            self.end_battle(dice_mode, escorts_allowed, rng)
        } else {
            self.after_combat_step(Some(CombatStep::AttackerDecision), dice_mode, escorts_allowed, rng)
        }
    }

    fn determine_attacker_submersibles(&mut self, dice_mode: &DiceMode, escorts_allowed: bool, rng: &mut dyn GameRng) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks().ok_or(CombatError::NoActiveBattle)?;
        let attacker = self.current_power;
        if battle_stacks.filter_units(&self.rules, BattleSide::attacking(attacker) & with_active_submersible(battle_stacks, attacker)).has_any() {
            self.after_combat_step(
                Some(CombatStep::Submerge {
                    battleside: BattleSide::Attacker,
                }),
                dice_mode,
                escorts_allowed,
                rng,
            )
        } else {
            self.determine_defender_submersibles(dice_mode, escorts_allowed, rng)
        }
    }

    fn determine_defender_submersibles(&mut self, dice_mode: &DiceMode, escorts_allowed: bool, rng: &mut dyn GameRng) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks().ok_or(CombatError::NoActiveBattle)?;
        let attacker = self.current_power;
        if battle_stacks.filter_units(&self.rules, BattleSide::defending(attacker) & with_active_submersible(battle_stacks, attacker)).has_any() {
            self.after_combat_step(
                Some(CombatStep::Submerge {
                    battleside: BattleSide::Defender,
                }),
                dice_mode,
                escorts_allowed,
                rng,
            )
        } else {
            self.execute_first_strike(dice_mode, escorts_allowed, rng)
        }
    }

    fn execute_first_strike(&mut self, dice_mode: &DiceMode, escorts_allowed: bool, rng: &mut dyn GameRng) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let attacker = self.current_power;
        let rolling: Vec<_> = battle_stacks.filter_units(&self.rules, with_active_first_strike(&battle_stacks, attacker)).cloned().collect();
        let techs = self.techs.clone();
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        combat::roll::roll_and_store_hits(&self.rules, battle, &rolling, attacker, rng, dice_mode, &techs);
        if !battle.attacker_hits.is_empty() {
            self.after_combat_step(
                Some(CombatStep::Casualties {
                    battleside: BattleSide::Defender,
                    firststrike: true,
                }),
                dice_mode,
                escorts_allowed,
                rng,
            )
        } else {
            self.enter_attacker_first_strike_casualties(dice_mode, escorts_allowed, rng)
        }
    }

    fn begin_combat_round(&mut self, dice_mode: &DiceMode, escorts_allowed: bool, rng: &mut dyn GameRng) -> Result<TurnPhase, NextPhaseError> {
        let battle_territory = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?.territory;
        if destroy_defenseless_units(self, battle_territory)
            || !self.side_has_units_in_active_battle(BattleSide::Attacker)
            || !self.side_has_units_in_active_battle(BattleSide::Defender)
        {
            return self.end_battle(dice_mode, escorts_allowed, rng);
        }
        self.determine_attacker_submersibles(dice_mode, escorts_allowed, rng)
    }

    fn enter_attacker_first_strike_casualties(
        &mut self,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.defender_hits.is_empty() {
            self.after_combat_step(
                Some(CombatStep::Casualties {
                    battleside: BattleSide::Attacker,
                    firststrike: true,
                }),
                dice_mode,
                escorts_allowed,
                rng,
            )
        } else {
            self.execute_general_combat(dice_mode, escorts_allowed, rng)
        }
    }

    fn execute_general_combat(&mut self, dice_mode: &DiceMode, escorts_allowed: bool, rng: &mut dyn GameRng) -> Result<TurnPhase, NextPhaseError> {
        let battle_territory = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?.territory;
        if destroy_defenseless_units(self, battle_territory)
            || !self.side_has_units_in_active_battle(BattleSide::Attacker)
            || !self.side_has_units_in_active_battle(BattleSide::Defender)
        {
            return self.end_battle(dice_mode, escorts_allowed, rng);
        }
        let battle_stacks = self.active_battle_stacks_owned()?;
        let attacker = self.current_power;
        let rolling: Vec<_> = battle_stacks.filter_units(&self.rules, !with_active_first_strike(&battle_stacks, attacker)).cloned().collect();
        let techs = self.techs.clone();
        {
            let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
            combat::roll::roll_and_store_hits(&self.rules, battle, &rolling, attacker, rng, dice_mode, &techs);
        }
        // Casualties staged before this roll (e.g. shore bombardment's opening fire) fought as live
        // defenders in the roll above via the live-board read in `battle_stacks`; now that round is
        // resolved, actually remove them — before the defender is asked to pick further casualties.
        {
            let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
            combat::casualties::resolve_staged_casualties(&self.rules, &mut self.board, battle)?;
        }
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.attacker_hits.is_empty() {
            self.after_combat_step(
                Some(CombatStep::Casualties {
                    battleside: BattleSide::Defender,
                    firststrike: false,
                }),
                dice_mode,
                escorts_allowed,
                rng,
            )
        } else {
            self.enter_attacker_casualties_or_order(dice_mode, escorts_allowed, rng)
        }
    }

    fn end_battle(&mut self, dice_mode: &DiceMode, escorts_allowed: bool, rng: &mut dyn GameRng) -> Result<TurnPhase, NextPhaseError> {
        // Safety net: a battle can end before `execute_general_combat` ever resolves staged
        // casualties (e.g. the attacker is wiped out by AAA before round 1), so drain them here too.
        if let Some(battle) = self.active_battle.as_mut() {
            combat::casualties::resolve_staged_casualties(&self.rules, &mut self.board, battle)?;
        }

        let battle = self.active_battle.take().ok_or(CombatError::NoActiveBattle)?;
        let territory_id = battle.territory;
        let territory = *territory_id.resolve(&self.rules);
        self.turn_history.record_concluded_combat(territory_id);

        // If the active battle has an amphibious target, it means the battle is part of an amphibious assault and we need to resolve the next step of that assault.
        if let Some(land) = battle.amphibious_target {
            let land = *land.resolve(&self.rules);
            return self.attempt_resolve_combat(land, BattleKind::Amphibious, dice_mode, escorts_allowed, rng);
        }

        let stacks = self.board.fighting_stacks_at(territory_id);
        // Territory capture
        if stacks.filter_units(&self.rules, BattleSide::attacking(self.current_power) & UnitDomain::Land).has_any() && territory.kind == TerritoryKind::Land {
            // end_battle should not be called if there are still defending units left.
            debug_assert!(
                !stacks.filter_units(&self.rules, BattleSide::defending(self.current_power)).has_any(),
                "battle ended with defenders still present in land territory {territory:?}"
            );
            let current = self.current_power();
            combat::decision::capture_territory(&mut self.control, &mut self.ipc, current, territory, &self.rules)?;
        }

        self.after_pending_resolved()
    }

    /// After a battle (trivial or otherwise) finishes: drain newly-resolvable trivials, then
    /// CombatSelectBattle, StrandedAircraftLanding, or NoncombatMove.
    fn after_pending_resolved(&mut self) -> Result<TurnPhase, NextPhaseError> {
        combat::drain_resolvable_trivial_battles(self)?;
        if self.pending_battles().is_empty() {
            self.board.flatten_overlays_to_default(&self.rules)?;
            self.enter_stranded_landing_or_noncombat(None)
        } else {
            Ok(TurnPhase::CombatSelectBattle)
        }
    }

    fn enter_stranded_landing_or_noncombat(&mut self, after: Option<crate::domain::catalog::PowerId>) -> Result<TurnPhase, NextPhaseError> {
        movement::restow_non_active_aircraft_onto_carriers(&self.rules, &mut self.board, self.current_power);
        let next = movement::stranded_aircraft_owners(&self.control, &self.board, self.current_power, &self.rules)
            .into_iter()
            .find(|owner| after.is_none_or(|prior| owner.id > prior));
        match next {
            Some(owner) => Ok(TurnPhase::StrandedAircraftLanding { power: owner.id }),
            None => Ok(TurnPhase::NoncombatMove),
        }
    }

    fn side_has_units_in_active_battle(&self, side: BattleSide) -> bool {
        self.active_battle_stacks_owned().ok().map(|stacks| stacks.filter_units(&self.rules, side.relative_to(self.current_power)).has_any()).unwrap_or(false)
    }
}
