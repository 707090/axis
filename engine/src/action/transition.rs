use crate::action::combat::ValidatedCasualties;
use crate::action::movement::{CombatMoveOrders, MovementError, air_carrier, air_landing};
use crate::action::{AttackOrder, MobilizationAction, NextPhaseError, PhaseAction, PurchaseAction, combat, mobilization, movement, purchase, research};
use crate::domain::active_battle::ActiveBattle;
use crate::domain::api::convert;
use crate::domain::api::openapi_gen::{self, DiceMode, GameConfigOptionalRules, TerritoryKind, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::CatalogResolved;
use crate::domain::catalog::Resolve;
use crate::domain::catalog::{Catalogs, Territory};
use crate::domain::combat::BattleKind;
use crate::domain::combat::CombatError;
use crate::domain::combat::{with_active_first_strike, with_active_submersible};
use crate::domain::phase::{CombatStep, ResearchStep, SbrRaidStep, TurnPhase};
use crate::domain::research::ResearchRules;
use crate::domain::ruleset::Ruleset;
use crate::domain::stack::{BattleSide, LayeredUnitStacks, UnitMoves, UnitStackSlice};
use crate::domain::state::GameState;
use crate::domain::turn_history::TurnHistory;
use crate::random::GameRng;

impl<'a> GameState {
    /// Apply one action. `rng` supplies combat dice; it mints a fresh public sub-seed per roll
    /// batch (see [`crate::random`]).
    pub fn next_phase(
        &mut self,
        catalogs: &Catalogs,
        ruleset: &Ruleset,
        optional_rules: &GameConfigOptionalRules,
        action: PhaseAction,
        rng: &mut dyn GameRng,
    ) -> Result<(), NextPhaseError> {
        if let TurnPhase::GameOver { victor } = self.phase {
            return Err(NextPhaseError::GameOver { victor });
        }

        if !action.valid_for(self.phase) {
            return Err(NextPhaseError::WrongPhase { expected: self.phase });
        }

        let board = &ruleset.board;
        let escorts_allowed = optional_rules.sbr_escorts_interceptors;
        let dice_mode = optional_rules.dice_mode.as_ref().unwrap_or(&DiceMode::Normal);
        let research_enabled = optional_rules.research.is_some();
        let research = optional_rules.research.as_ref().map(|wire| ResearchRules::expect_from_wire(catalogs, wire));

        self.phase = match action {
            PhaseAction::ResearchBuy { dice_count } => {
                let research = research.as_ref().expect("Research phase requires optional_rules.research");
                research::apply_buy(self, research, dice_count, dice_mode, rng)?
            }
            PhaseAction::ResearchSelectChart { chart } => {
                let research = research.as_ref().expect("Research phase requires optional_rules.research");
                research::apply_select_chart(self, research, chart, rng)?
            }
            PhaseAction::Purchase(action) => self.attempt_purchase(board, action)?,
            PhaseAction::CombatMove(movement) => self.attempt_combat_move(board, movement, escorts_allowed)?,
            PhaseAction::ResolveCombat { territory, kind } => {
                self.attempt_resolve_combat(board, *territory.resolve(catalogs), kind, dice_mode, escorts_allowed, rng)?
            }
            PhaseAction::SelectBombardment(commitments) => self.attempt_select_bombardment(board, &commitments, dice_mode, escorts_allowed, rng)?,
            PhaseAction::SelectStacks(stacks) => match self.phase {
                TurnPhase::Combat {
                    step: CombatStep::BombardCasualties,
                } => self.attempt_bombard_casualties(board, &stacks, dice_mode, escorts_allowed, rng)?,
                TurnPhase::Combat {
                    step: CombatStep::AaaCasualties,
                } => self.attempt_aaa_casualties(board, &stacks, dice_mode, escorts_allowed, rng)?,
                TurnPhase::Combat {
                    step: CombatStep::Casualties { battleside, firststrike: true },
                } => self.attempt_first_strike_casualties(board, &stacks, battleside, dice_mode, escorts_allowed, rng)?,
                TurnPhase::Combat {
                    step: CombatStep::Casualties {
                        battleside,
                        firststrike: false,
                    },
                } => self.attempt_casualties(board, &stacks, battleside, dice_mode, escorts_allowed, rng)?,
                TurnPhase::StrategicBombing {
                    step: SbrRaidStep::DefenderCasualties,
                } => self.attempt_sbr_defender_casualties(board, &stacks, dice_mode, escorts_allowed, rng)?,
                TurnPhase::StrategicBombing {
                    step: SbrRaidStep::AttackerCasualties,
                } => self.attempt_sbr_attacker_casualties(board, &stacks, dice_mode, escorts_allowed, rng)?,
                TurnPhase::StrategicBombing {
                    step: SbrRaidStep::FacilityAaaCasualties,
                } => self.attempt_sbr_aaa_casualties(board, &stacks, dice_mode, escorts_allowed, rng)?,
                _ => return Err(NextPhaseError::WrongPhase { expected: self.phase }),
            },
            PhaseAction::AttackerCombatDecision { order } => self.attempt_attacker_combat_decision(board, order, dice_mode, escorts_allowed, rng)?,
            PhaseAction::Move(movement) => match self.phase {
                TurnPhase::StrandedAircraftLanding { .. } => self.attempt_stranded_aircraft_landing(board, movement)?,
                TurnPhase::NoncombatMove => self.attempt_noncombat_move(board, movement, catalogs, ruleset, research_enabled)?,
                TurnPhase::CommitInterceptors { .. } => self.attempt_commit_interceptors(board, movement)?,
                TurnPhase::Combat {
                    step: CombatStep::Submerge { battleside },
                } => self.attempt_submerge(board, &movement, battleside, dice_mode, escorts_allowed, rng)?,
                _ => return Err(NextPhaseError::WrongPhase { expected: self.phase }),
            },
            PhaseAction::Mobilization(action) => self.attempt_mobilization(board, action, catalogs, ruleset, research_enabled)?,
        };
        Ok(())
    }

    /// Resolve an OpenAPI wire action and apply via [`GameState::next_phase`].
    pub fn play_wire(
        &mut self,
        catalogs: &Catalogs,
        ruleset: &Ruleset,
        optional_rules: &GameConfigOptionalRules,
        wire: &openapi_gen::PhaseAction,
        rng: &mut dyn GameRng,
    ) -> Result<(), NextPhaseError> {
        self.next_phase(
            &catalogs,
            ruleset,
            optional_rules,
            convert::phase_action_from_openapi(&catalogs, ruleset, wire)?,
            rng,
        )
    }

    /// Start the active power's turn: refresh air fuel, snapshot turn history, and enter Research
    /// (when enabled) or Purchase — or skip straight to Combat Move when the capital is enemy-held
    /// (1942 2e p.19).
    pub(crate) fn begin_turn_state(&mut self, catalogs: &Catalogs, research_enabled: bool) -> TurnPhase {
        self.board.refresh_air_fuel_for_power(catalogs, self.current_power);
        self.turn_history = TurnHistory::begin_turn(
            &self.control,
            &self.board,
            self.current_power(),
            catalogs.iter_territories().map(|id| *id.resolve(&catalogs)),
            catalogs,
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

    /// Launch carrier aircraft and enter Combat Move (after Purchase, or when Purchase is skipped).
    fn begin_combat_move(&mut self) -> TurnPhase {
        let power = self.current_power();
        air_carrier::launch_active_power_aircraft_from_carriers(&self.catalogs, &mut self.board, power);
        TurnPhase::CombatMove
    }

    /// Collect income (when allowed), advance to the next power, then [`begin_turn_state`].
    fn end_turn(&mut self, catalogs: &Catalogs, ruleset: &Ruleset, research_enabled: bool) -> TurnPhase {
        // Capital held: no Collect Income phase (1942 2e p.21); turn routing already skipped Purchase.
        if self.capital_controlled_by_original_owner(self.current_power()) {
            self.collect_income();
        }
        self.board.merge_up_moved(catalogs, self.current_power);
        let next = catalogs.next_power_after(self.current_power);
        if next.as_usize() == 0 {
            if let Some(victor) = self.concluding_victor(&ruleset.victory_cities_to_win) {
                return TurnPhase::GameOver { victor };
            }
        }
        #[cfg(feature = "trace")]
        crate::trace::emit(crate::trace::PlayEvent::TurnAdvanced {
            from_power: self.current_power.get(),
            to_power: next.get(),
        });
        self.current_power = next;
        self.begin_turn_state(catalogs, research_enabled)
    }

    /// After Noncombat Move: Mobilization, or end the turn when Purchase was skipped (capital held).
    fn after_noncombat(&mut self, catalogs: &Catalogs, ruleset: &Ruleset, research_enabled: bool) -> TurnPhase {
        if self.capital_controlled_by_original_owner(self.current_power()) {
            TurnPhase::Mobilization
        } else {
            self.end_turn(catalogs, ruleset, research_enabled)
        }
    }

    fn attempt_purchase(&mut self, board: &BoardTopology, action: PurchaseAction) -> Result<TurnPhase, NextPhaseError> {
        purchase::apply(self, board, action)?;
        Ok(self.begin_combat_move())
    }

    fn attempt_combat_move(&mut self, board: &BoardTopology, orders: CombatMoveOrders, escorts_allowed: bool) -> Result<TurnPhase, NextPhaseError> {
        // Scratch the whole combat-move + pending-resolution sequence so a late failure
        // (trivial drain / flatten) cannot leave relocated units on the live board.
        let mut scratch = self.clone();
        movement::apply_combat_move_orders(&mut scratch, board, &orders, escorts_allowed)?;
        let next = if escorts_allowed && scratch.pending_battles(board).iter().any(|battle| battle.kind == BattleKind::StrategicBombing) {
            scratch.enter_commit_interceptors_or_after(board, None)?
        } else {
            scratch.after_pending_resolved(board)?
        };
        *self = scratch;
        Ok(next)
    }

    fn enter_commit_interceptors_or_after(
        &mut self,
        board: &BoardTopology,
        after: Option<crate::domain::catalog::PowerId>,
    ) -> Result<TurnPhase, NextPhaseError> {
        let next = self.powers_needing_sbr_interceptor_commit(board).into_iter().find(|power| after.is_none_or(|prior| power.id > prior));
        match next {
            Some(power) => Ok(TurnPhase::CommitInterceptors { power: power.id }),
            None => self.after_pending_resolved(board),
        }
    }

    fn attempt_commit_interceptors(&mut self, board: &BoardTopology, movement: UnitMoves) -> Result<TurnPhase, NextPhaseError> {
        let TurnPhase::CommitInterceptors { power: acting_id } = self.phase else {
            return Err(NextPhaseError::WrongPhase { expected: self.phase });
        };
        movement::strategic_bombing::validate_for_commit_interceptors(self, board, &movement)?;
        let mut scratch = self.clone();
        let phase = scratch.phase;
        movement::apply_relocation(&mut scratch, board, &movement, phase)?;
        let next = scratch.enter_commit_interceptors_or_after(board, Some(acting_id))?;
        *self = scratch;
        Ok(next)
    }

    fn attempt_noncombat_move(
        &mut self,
        board: &BoardTopology,
        movement: UnitMoves,
        catalogs: &Catalogs,
        ruleset: &Ruleset,
        research_enabled: bool,
    ) -> Result<TurnPhase, NextPhaseError> {
        // Scratch flatten + relocate + stow + landing check so an unlanded-aircraft rejection
        // cannot leave partial noncombat relocation on the live board.
        let mut scratch = self.clone();
        scratch.board.flatten_overlays_to_default(catalogs)?;
        movement::apply_noncombat_move(&mut scratch, board, &movement)?;
        air_carrier::stow_aircraft_on_carriers(&scratch.catalogs, &mut scratch.board, scratch.current_power);
        air_landing::validate_active_power_aircraft_landed(&scratch)?;
        // Land/sea cannot move again this turn; collapse moved vs unmoved splits now
        // instead of waiting after mobilization.
        scratch.board.merge_up_moved(catalogs, scratch.current_power);
        let next = scratch.after_noncombat(catalogs, ruleset, research_enabled);
        *self = scratch;
        Ok(next)
    }

    fn attempt_mobilization(
        &mut self,
        board: &BoardTopology,
        action: MobilizationAction,
        catalogs: &Catalogs,
        ruleset: &Ruleset,
        research_enabled: bool,
    ) -> Result<TurnPhase, NextPhaseError> {
        mobilization::apply(self, board, action)?;
        Ok(self.end_turn(catalogs, ruleset, research_enabled))
    }

    fn attempt_stranded_aircraft_landing(&mut self, board: &BoardTopology, movement: UnitMoves) -> Result<TurnPhase, NextPhaseError> {
        let TurnPhase::StrandedAircraftLanding { power: acting_id } = self.phase else {
            return Err(NextPhaseError::WrongPhase { expected: self.phase });
        };
        let Some(power) =
            movement::stranded_aircraft_owners(&self.control, &self.board, self.current_power, &self.catalogs).into_iter().find(|owner| owner.id == acting_id)
        else {
            return Err(MovementError::NoStrandedAircraft.into());
        };
        let mut scratch = self.clone();
        movement::apply_stranded_aircraft_landing(&mut scratch, board, power, &movement)?;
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
        board: &BoardTopology,
        territory: Territory,
        kind: BattleKind,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let pending = ActiveBattle::validate(self, board, territory.id, kind)?;
        if pending.trivial {
            #[cfg(feature = "trace")]
            crate::trace::emit(crate::trace::PlayEvent::TrivialResolved {
                territory: pending.territory.get(),
                kind: format!("{:?}", pending.kind),
            });
            combat::resolve_trivial_battle(self, board, pending)?;
            return self.after_pending_resolved(board);
        }

        let opened = ActiveBattle::create(self, board, territory, kind)?;
        let land_step = opened.kind == BattleKind::Amphibious && opened.amphibious_target.is_none();
        let land = opened.territory;
        let battle_territory = opened.territory;
        #[cfg(feature = "trace")]
        crate::trace::emit(crate::trace::PlayEvent::BattleOpened {
            territory: opened.territory.get(),
            kind: format!("{:?}", opened.kind),
            defender_actor: opened.defender_actor.get(),
            amphibious_target: opened.amphibious_target.map(|id| id.get()),
        });
        self.active_battle = Some(opened);
        let power = self.current_power();
        combat::mark_participating_stacks_moved(&self.catalogs, &mut self.board, power, battle_territory);

        if kind == BattleKind::StrategicBombing {
            return self.begin_sbr_raid(board, dice_mode, escorts_allowed, rng);
        }
        if land_step && combat::bombard::land_needs_bombardment_select(&self.catalogs, &self.turn_history, &self.board, self.current_power, board, land) {
            return self.after_combat_step(board, Some(CombatStep::SelectBombardment), dice_mode, escorts_allowed, rng);
        }
        self.attempt_aaa_defense(board, dice_mode, escorts_allowed, rng)
    }

    fn attempt_select_bombardment(
        &mut self,
        board: &BoardTopology,
        selections: &[crate::action::movement::BombardSelection],
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        combat::bombard::apply_selection(self, board, selections)?;
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        if combat::roll::roll_bombard(&self.catalogs, battle, selections, rng, dice_mode) {
            self.after_combat_step(board, Some(CombatStep::BombardCasualties), dice_mode, escorts_allowed, rng)
        } else {
            self.attempt_aaa_defense(board, dice_mode, escorts_allowed, rng)
        }
    }

    /// Shared tail of battle-opening: AAA opening fire, then round 1 (or an immediate casualty
    /// phase). Reached both fresh off `attempt_resolve_combat` and after bombard casualties
    /// resolve, so AAA still gets its chance even when bombard fired first.
    fn attempt_aaa_defense(
        &mut self,
        board: &BoardTopology,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let attacker = self.current_power();
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        if combat::roll::roll_aaa(&self.catalogs, battle, &battle_stacks, attacker, rng, dice_mode) {
            self.after_combat_step(board, Some(CombatStep::AaaCasualties), dice_mode, escorts_allowed, rng)
        } else {
            self.begin_combat_round(board, dice_mode, escorts_allowed, rng)
        }
    }

    fn attempt_bombard_casualties(
        &mut self,
        board: &BoardTopology,
        casualties: &LayeredUnitStacks,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let casualties = ValidatedCasualties::new(casualties.clone());
        let current = self.current_power;
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        combat::casualties::stage_casualties(&self.catalogs, battle, current, &battle_stacks, &casualties, BattleSide::Defender)?;
        self.attempt_aaa_defense(board, dice_mode, escorts_allowed, rng)
    }

    fn begin_sbr_raid(
        &mut self,
        board: &BoardTopology,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let step = combat::strategic_bombing::begin_raid(self, escorts_allowed, dice_mode, rng)?;
        self.after_sbr_raid_step(board, step, dice_mode, escorts_allowed, rng)
    }

    fn after_sbr_raid_step(
        &mut self,
        board: &BoardTopology,
        step: Option<crate::domain::phase::SbrRaidStep>,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        match step {
            Some(step) => Ok(TurnPhase::StrategicBombing { step }),
            None => self.end_battle(board, dice_mode, escorts_allowed, rng),
        }
    }

    fn after_combat_step(
        &mut self,
        board: &BoardTopology,
        step: Option<CombatStep>,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        match step {
            Some(step) => {
                #[cfg(feature = "trace")]
                self.emit_casualty_step_trace(&step);
                Ok(TurnPhase::Combat { step })
            }
            None => self.end_battle(board, dice_mode, escorts_allowed, rng),
        }
    }

    #[cfg(feature = "trace")]
    fn emit_casualty_step_trace(&self, step: &CombatStep) {
        let Some(battle) = self.active_battle.as_ref() else {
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
                (crate::trace::battle_side_name(battleside), firststrike, required)
            }
            _ => return,
        };
        crate::trace::emit(crate::trace::PlayEvent::CasualtyStep {
            side: side.into(),
            first_strike,
            required_hits: required,
        });
    }

    fn attempt_sbr_defender_casualties(
        &mut self,
        board: &BoardTopology,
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
            combat::casualties::apply(
                &self.catalogs,
                &mut self.board,
                battle,
                current,
                &battle_stacks,
                &casualties,
                BattleSide::Defender,
            )?;
        }
        let step = combat::strategic_bombing::after_defender_intercept_casualties(self, dice_mode, rng)?;
        self.after_sbr_raid_step(board, step, dice_mode, escorts_allowed, rng)
    }

    fn attempt_sbr_attacker_casualties(
        &mut self,
        board: &BoardTopology,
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
            combat::casualties::apply(
                &self.catalogs,
                &mut self.board,
                battle,
                current,
                &battle_stacks,
                &casualties,
                BattleSide::Attacker,
            )?;
        }
        let step = combat::strategic_bombing::after_attacker_intercept_casualties(self, dice_mode, rng)?;
        self.after_sbr_raid_step(board, step, dice_mode, escorts_allowed, rng)
    }

    fn attempt_sbr_aaa_casualties(
        &mut self,
        board: &BoardTopology,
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
            combat::casualties::apply_aaa(&self.catalogs, &mut self.board, battle, current, &battle_stacks, &casualties)?;
        }
        combat::strategic_bombing::apply_structure_damage(self, rng)?;
        self.end_battle(board, dice_mode, escorts_allowed, rng)
    }

    fn attempt_submerge(
        &mut self,
        board: &BoardTopology,
        movement: &UnitMoves,
        side: BattleSide,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        combat::submerge::validate_for_submerge(self, movement)?;
        let phase = self.phase;
        movement::apply_relocation(self, board, movement, phase)?;
        #[cfg(feature = "trace")]
        crate::trace::emit(crate::trace::PlayEvent::SubmergeDecision {
            side: crate::trace::battle_side_name(side).into(),
            stacks: movement
                .moves
                .iter()
                .map(|m| crate::trace::TraceStack {
                    power: m.stack.power.get(),
                    unit: m.stack.unit.get(),
                    count: m.stack.count,
                })
                .collect(),
        });
        match side {
            BattleSide::Attacker => self.determine_defender_submersibles(board, dice_mode, escorts_allowed, rng),
            BattleSide::Defender => self.execute_first_strike(board, dice_mode, escorts_allowed, rng),
        }
    }

    fn attempt_aaa_casualties(
        &mut self,
        board: &BoardTopology,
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
            combat::casualties::apply_aaa(&self.catalogs, &mut self.board, battle, current, &battle_stacks, &casualties)?;
        }
        self.begin_combat_round(board, dice_mode, escorts_allowed, rng)
    }

    fn attempt_first_strike_casualties(
        &mut self,
        board: &BoardTopology,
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
            combat::casualties::apply(&self.catalogs, &mut self.board, battle, current, &battle_stacks, &casualties, side)?;
        }
        match side {
            BattleSide::Defender => self.enter_attacker_first_strike_casualties(board, dice_mode, escorts_allowed, rng),
            BattleSide::Attacker => self.execute_general_combat(board, dice_mode, escorts_allowed, rng),
        }
    }

    fn attempt_casualties(
        &mut self,
        board: &BoardTopology,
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
            combat::casualties::apply(&self.catalogs, &mut self.board, battle, current, &battle_stacks, &casualties, side)?;
        }
        match side {
            BattleSide::Defender => self.enter_attacker_casualties_or_order(board, dice_mode, escorts_allowed, rng),
            BattleSide::Attacker => self.enter_attacker_order_or_end(board, dice_mode, escorts_allowed, rng),
        }
    }

    fn attempt_attacker_combat_decision(
        &mut self,
        board: &BoardTopology,
        order: AttackOrder,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        combat::decision::validate(self, board, order)?;
        #[cfg(feature = "trace")]
        crate::trace::emit(crate::trace::PlayEvent::AttackerDecision {
            order: match order {
                AttackOrder::Press => "press".into(),
                AttackOrder::Retreat(None) => "retreat_air".into(),
                AttackOrder::Retreat(Some(destination)) => format!("retreat:{}", destination.get()),
            },
        });

        match order {
            AttackOrder::Press => {
                combat::decision::begin_next_round(self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?);
                self.determine_attacker_submersibles(board, dice_mode, escorts_allowed, rng)
            }
            AttackOrder::Retreat(destination) => {
                combat::decision::retreat_attackers(self, destination)?;
                let attackers_left = self.side_has_units_in_active_battle(BattleSide::Attacker);
                let defenders_left = self.side_has_units_in_active_battle(BattleSide::Defender);
                if attackers_left && defenders_left {
                    combat::decision::begin_next_round(self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?);
                    self.determine_attacker_submersibles(board, dice_mode, escorts_allowed, rng)
                } else {
                    self.end_battle(board, dice_mode, escorts_allowed, rng)
                }
            }
        }
    }

    /// After defender casualties: assign attacker hits if any, else press/retreat or end.
    fn enter_attacker_casualties_or_order(
        &mut self,
        board: &BoardTopology,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.defender_hits.is_empty() {
            self.after_combat_step(
                board,
                Some(CombatStep::Casualties {
                    battleside: BattleSide::Attacker,
                    firststrike: false,
                }),
                dice_mode,
                escorts_allowed,
                rng,
            )
        } else {
            self.enter_attacker_order_or_end(board, dice_mode, escorts_allowed, rng)
        }
    }

    /// Press/retreat only while both sides remain; otherwise the battle ends automatically.
    fn enter_attacker_order_or_end(
        &mut self,
        board: &BoardTopology,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        if !self.side_has_units_in_active_battle(BattleSide::Attacker) || !self.side_has_units_in_active_battle(BattleSide::Defender) {
            self.end_battle(board, dice_mode, escorts_allowed, rng)
        } else {
            self.after_combat_step(board, Some(CombatStep::AttackerDecision), dice_mode, escorts_allowed, rng)
        }
    }

    fn determine_attacker_submersibles(
        &mut self,
        board: &BoardTopology,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks().ok_or(CombatError::NoActiveBattle)?;
        let attacker = self.current_power;
        if battle_stacks
            .filter_units(
                &self.catalogs,
                BattleSide::attacking(attacker) & with_active_submersible(battle_stacks, attacker),
            )
            .has_any()
        {
            self.after_combat_step(
                board,
                Some(CombatStep::Submerge {
                    battleside: BattleSide::Attacker,
                }),
                dice_mode,
                escorts_allowed,
                rng,
            )
        } else {
            self.determine_defender_submersibles(board, dice_mode, escorts_allowed, rng)
        }
    }

    fn determine_defender_submersibles(
        &mut self,
        board: &BoardTopology,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks().ok_or(CombatError::NoActiveBattle)?;
        let attacker = self.current_power;
        if battle_stacks
            .filter_units(
                &self.catalogs,
                BattleSide::defending(attacker) & with_active_submersible(battle_stacks, attacker),
            )
            .has_any()
        {
            self.after_combat_step(
                board,
                Some(CombatStep::Submerge {
                    battleside: BattleSide::Defender,
                }),
                dice_mode,
                escorts_allowed,
                rng,
            )
        } else {
            self.execute_first_strike(board, dice_mode, escorts_allowed, rng)
        }
    }

    fn execute_first_strike(
        &mut self,
        board: &BoardTopology,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let attacker = self.current_power;
        let rolling: Vec<_> = battle_stacks.filter_units(&self.catalogs, with_active_first_strike(&battle_stacks, attacker)).cloned().collect();
        let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
        combat::roll::roll_and_store_hits(&self.catalogs, battle, &rolling, attacker, rng, dice_mode, "first_strike");
        if !battle.attacker_hits.is_empty() {
            self.after_combat_step(
                board,
                Some(CombatStep::Casualties {
                    battleside: BattleSide::Defender,
                    firststrike: true,
                }),
                dice_mode,
                escorts_allowed,
                rng,
            )
        } else {
            self.enter_attacker_first_strike_casualties(board, dice_mode, escorts_allowed, rng)
        }
    }

    fn begin_combat_round(
        &mut self,
        board: &BoardTopology,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        if !self.side_has_units_in_active_battle(BattleSide::Attacker) || !self.side_has_units_in_active_battle(BattleSide::Defender) {
            return self.end_battle(board, dice_mode, escorts_allowed, rng);
        }
        self.determine_attacker_submersibles(board, dice_mode, escorts_allowed, rng)
    }

    fn enter_attacker_first_strike_casualties(
        &mut self,
        board: &BoardTopology,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.defender_hits.is_empty() {
            self.after_combat_step(
                board,
                Some(CombatStep::Casualties {
                    battleside: BattleSide::Attacker,
                    firststrike: true,
                }),
                dice_mode,
                escorts_allowed,
                rng,
            )
        } else {
            self.execute_general_combat(board, dice_mode, escorts_allowed, rng)
        }
    }

    fn execute_general_combat(
        &mut self,
        board: &BoardTopology,
        dice_mode: &DiceMode,
        escorts_allowed: bool,
        rng: &mut dyn GameRng,
    ) -> Result<TurnPhase, NextPhaseError> {
        if !self.side_has_units_in_active_battle(BattleSide::Attacker) || !self.side_has_units_in_active_battle(BattleSide::Defender) {
            return self.end_battle(board, dice_mode, escorts_allowed, rng);
        }
        let battle_stacks = self.active_battle_stacks_owned()?;
        let attacker = self.current_power;
        let rolling: Vec<_> = battle_stacks.filter_units(&self.catalogs, !with_active_first_strike(&battle_stacks, attacker)).cloned().collect();
        {
            let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
            combat::roll::roll_and_store_hits(&self.catalogs, battle, &rolling, attacker, rng, dice_mode, "general");
        }
        // Casualties staged before this roll (e.g. shore bombardment's opening fire) fought as live
        // defenders in the roll above via the live-board read in `battle_stacks`; now that round is
        // resolved, actually remove them — before the defender is asked to pick further casualties.
        {
            let battle = self.active_battle.as_mut().ok_or(CombatError::NoActiveBattle)?;
            combat::casualties::resolve_staged_casualties(&self.catalogs, &mut self.board, battle)?;
        }
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.attacker_hits.is_empty() {
            self.after_combat_step(
                board,
                Some(CombatStep::Casualties {
                    battleside: BattleSide::Defender,
                    firststrike: false,
                }),
                dice_mode,
                escorts_allowed,
                rng,
            )
        } else {
            self.enter_attacker_casualties_or_order(board, dice_mode, escorts_allowed, rng)
        }
    }

    fn end_battle(&mut self, board: &BoardTopology, dice_mode: &DiceMode, escorts_allowed: bool, rng: &mut dyn GameRng) -> Result<TurnPhase, NextPhaseError> {
        // Safety net: a battle can end before `execute_general_combat` ever resolves staged
        // casualties (e.g. the attacker is wiped out by AAA before round 1), so drain them here too.
        if let Some(battle) = self.active_battle.as_mut() {
            combat::casualties::resolve_staged_casualties(&self.catalogs, &mut self.board, battle)?;
        }

        let battle = self.active_battle.take().ok_or(CombatError::NoActiveBattle)?;
        let territory_id = battle.territory;
        let territory = *territory_id.resolve(&self.catalogs);
        self.turn_history.record_concluded_combat(territory_id);

        // If the active battle has an amphibious target, it means the battle is part of an amphibious assault and we need to resolve the next step of that assault.
        if let Some(land) = battle.amphibious_target {
            #[cfg(feature = "trace")]
            {
                crate::trace::emit(crate::trace::PlayEvent::BattleEnded {
                    territory: territory_id.get(),
                    reason: "chain".into(),
                });
                crate::trace::emit(crate::trace::PlayEvent::BattleChained {
                    from: territory_id.get(),
                    to: land.get(),
                    kind: "amphibious".into(),
                });
            }
            let land = *land.resolve(&self.catalogs);
            return self.attempt_resolve_combat(board, land, BattleKind::Amphibious, dice_mode, escorts_allowed, rng);
        }

        #[cfg(feature = "trace")]
        crate::trace::emit(crate::trace::PlayEvent::BattleEnded {
            territory: territory_id.get(),
            reason: "resolved".into(),
        });

        let stacks = self.board.fighting_stacks_at(territory_id);
        // Territory capture
        if stacks.filter_units(&self.catalogs, BattleSide::attacking(self.current_power) & UnitDomain::Land).has_any() && territory.kind == TerritoryKind::Land
        {
            // end_battle should not be called if there are still defending units left.
            debug_assert!(
                !stacks.filter_units(&self.catalogs, BattleSide::defending(self.current_power)).has_any(),
                "battle ended with defenders still present in land territory {territory:?}"
            );
            let current = self.current_power();
            combat::decision::capture_territory(&mut self.control, &mut self.ipc, current, territory, &self.catalogs)?;
        }

        self.after_pending_resolved(board)
    }

    /// After a battle (trivial or otherwise) finishes: drain newly-resolvable trivials, then
    /// CombatSelectBattle, StrandedAircraftLanding, or NoncombatMove.
    fn after_pending_resolved(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        combat::drain_resolvable_trivial_battles(self, board)?;
        if self.pending_battles(board).is_empty() {
            self.board.flatten_overlays_to_default(&self.catalogs)?;
            self.enter_stranded_landing_or_noncombat(None)
        } else {
            Ok(TurnPhase::CombatSelectBattle)
        }
    }

    fn enter_stranded_landing_or_noncombat(&mut self, after: Option<crate::domain::catalog::PowerId>) -> Result<TurnPhase, NextPhaseError> {
        movement::restow_non_active_aircraft_onto_carriers(&self.catalogs, &mut self.board, self.current_power);
        let next = movement::stranded_aircraft_owners(&self.control, &self.board, self.current_power, &self.catalogs)
            .into_iter()
            .find(|owner| after.is_none_or(|prior| owner.id > prior));
        match next {
            Some(owner) => Ok(TurnPhase::StrandedAircraftLanding { power: owner.id }),
            None => Ok(TurnPhase::NoncombatMove),
        }
    }

    fn side_has_units_in_active_battle(&self, side: BattleSide) -> bool {
        self.active_battle_stacks_owned()
            .ok()
            .map(|stacks| stacks.filter_units(&self.catalogs, side.relative_to(self.current_power)).has_any())
            .unwrap_or(false)
    }
}
