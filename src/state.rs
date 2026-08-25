use std::collections::BTreeMap;

use crate::ids::{PowerId, TerritoryId, UnitTypeId};
use crate::ruleset::Ruleset;
use crate::setup::UnitStack;
use crate::territory::TerritoryKind;
use crate::turn::{
    MobilizationAction, NextPhaseError, PhaseAction, PurchaseAction, TurnPhase, UnitMovement,
};
use crate::unit::{UnitDomain, domain_allowed_on};

fn stack_kind(stack: &UnitStack) -> u8 {
    match stack {
        UnitStack::Generic(_) => 0,
        UnitStack::Carrier(_) => 1,
        UnitStack::Aircraft(_) => 2,
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameState {
    pub control: Vec<Option<PowerId>>,
    pub stacks: Vec<UnitStack>,
    pub ipc: Vec<u16>,
    pub current_power: PowerId,
    pub phase: TurnPhase,
    pub pending_purchases: Vec<(UnitTypeId, u16)>,
}

impl GameState {
    pub fn from_ruleset(ruleset: &Ruleset) -> Self {
        let control = ruleset
            .board
            .territories
            .iter()
            .map(|territory| territory.original_owner())
            .collect();
        let ipc: Vec<u16> = ruleset
            .powers
            .iter()
            .map(|power| power.starting_ipc)
            .collect();

        let mut merged: BTreeMap<(TerritoryId, PowerId, UnitTypeId, u8), UnitStack> =
            BTreeMap::new();
        for stack in &ruleset.setup.stacks {
            if stack.count() == 0 {
                continue;
            }
            let key = (
                stack.territory(),
                stack.power(),
                stack.unit_type(),
                stack_kind(stack),
            );
            merged
                .entry(key)
                .and_modify(|existing| existing.stack_mut().count += stack.count())
                .or_insert(stack.clone());
        }
        let stacks = merged.into_values().collect();

        Self {
            control,
            stacks,
            ipc,
            current_power: PowerId::from_index(0),
            phase: TurnPhase::Purchase,
            pending_purchases: Vec::new(),
        }
    }

    pub fn owner(&self, territory: TerritoryId) -> Option<PowerId> {
        self.control.get(territory.as_usize()).copied().flatten()
    }

    pub fn stacks_in(&self, territory: TerritoryId) -> impl Iterator<Item = &UnitStack> {
        self.stacks
            .iter()
            .filter(move |stack| stack.territory() == territory)
    }

    pub fn ipc_of(&self, power: PowerId) -> u16 {
        self.ipc.get(power.as_usize()).copied().unwrap_or(0u16)
    }

    pub fn next_phase(
        &mut self,
        ruleset: &Ruleset,
        action: PhaseAction,
    ) -> Result<(), NextPhaseError> {
        if action.phase() != self.phase {
            return Err(NextPhaseError::WrongPhase {
                expected: self.phase,
                got: action.phase(),
            });
        }

        let leaving_mobilization = self.phase == TurnPhase::Mobilization;

        match action {
            PhaseAction::Purchase(action) => self.apply_purchase(ruleset, action)?,
            PhaseAction::CombatMove(movement) | PhaseAction::NoncombatMove(movement) => {
                self.apply_movement(ruleset, &movement)?;
            }
            PhaseAction::ConductCombat(_) => {}
            PhaseAction::Mobilization(action) => self.apply_mobilization(ruleset, action)?,
        }

        self.phase = self.phase.next();
        if leaving_mobilization {
            let next = (self.current_power.as_usize() + 1) % ruleset.powers.len();
            self.current_power = PowerId::from_index(next);
        }
        Ok(())
    }

    fn apply_purchase(
        &mut self,
        ruleset: &Ruleset,
        action: PurchaseAction,
    ) -> Result<(), NextPhaseError> {
        let mut need = 0u16;
        for &(unit_type, count) in &action.orders {
            if count == 0 {
                continue;
            }
            let unit = ruleset
                .unit_types
                .get(unit_type.as_usize())
                .ok_or(NextPhaseError::UnknownUnitType(unit_type))?;
            let total_cost = u16::from(unit.stats.cost).checked_mul(count).ok_or(
                NextPhaseError::CostOverflow {
                    unit: unit.clone(),
                    count,
                },
            )?;
            need = need
                .checked_add(total_cost)
                .ok_or(NextPhaseError::CostOverflow {
                    unit: unit.clone(),
                    count: total_cost,
                })?;
        }

        let have = self.ipc_of(self.current_power);
        if need > have {
            return Err(NextPhaseError::InsufficientIpc { need, have });
        }

        if let Some(wallet) = self.ipc.get_mut(self.current_power.as_usize()) {
            *wallet -= need;
        }
        self.pending_purchases = action
            .orders
            .into_iter()
            .filter(|(_, count)| *count > 0)
            .collect();
        Ok(())
    }

    fn apply_movement(
        &mut self,
        ruleset: &Ruleset,
        movement: &UnitMovement,
    ) -> Result<(), NextPhaseError> {
        for unit_move in &movement.moves {
            if unit_move.count == 0 {
                continue;
            }
            if unit_move.path.len() < 2 {
                return Err(NextPhaseError::InvalidPath);
            }

            // Check that all territories are compatible with the unit type.
            for territory in &unit_move.path {
                let territory = ruleset
                    .board
                    .territory(*territory)
                    .ok_or(NextPhaseError::UnknownTerritory(*territory))?;
                let unit = ruleset
                    .unit_types
                    .get(unit_move.unit_type.as_usize())
                    .ok_or(NextPhaseError::UnknownUnitType(unit_move.unit_type))?;
                if !domain_allowed_on(unit.domain, territory.kind()) {
                    return Err(NextPhaseError::DomainMismatch {
                        unit: unit.clone(),
                        territory: territory.clone(),
                    });
                }
            }

            // Check that all territories are adjacent.
            for window in unit_move.path.windows(2) {
                let from = window[0];
                let to = window[1];
                if !ruleset.board.neighbors(from).contains(&to) {
                    return Err(NextPhaseError::NotAdjacent { from, to });
                }
            }

            let unit = ruleset
                .unit_types
                .get(unit_move.unit_type.as_usize())
                .ok_or(NextPhaseError::UnknownUnitType(unit_move.unit_type))?;

            let hops = u8::try_from(unit_move.path.len() - 1)
                .map_err(|_| NextPhaseError::PathTooLong(unit_move.clone()))?;
            if hops > unit.stats.movement {
                return Err(NextPhaseError::ExceedsMovement {
                    unit_move: unit_move.clone(),
                    movement_limit: unit.stats.movement,
                });
            }

            let origin = unit_move.path[0];
            self.take_generic_units(origin, unit_move.unit_type, unit_move.count)?;
            self.add_generic_units(
                *unit_move.path.last().ok_or(NextPhaseError::InvalidPath)?,
                unit_move.unit_type,
                unit_move.count,
            );
        }
        Ok(())
    }

    fn take_generic_units(
        &mut self,
        territory: TerritoryId,
        unit_type: UnitTypeId,
        count: u16,
    ) -> Result<(), NextPhaseError> {
        let power = self.current_power;
        let index = self.stacks.iter().position(|stack| {
            matches!(stack, UnitStack::Generic(_))
                && stack.territory() == territory
                && stack.power() == power
                && stack.unit_type() == unit_type
        });

        let Some(index) = index else {
            // If a non-generic stack matches the identity, surface that limitation.
            let has_non_generic = self.stacks.iter().any(|stack| {
                !matches!(stack, UnitStack::Generic(_))
                    && stack.territory() == territory
                    && stack.power() == power
                    && stack.unit_type() == unit_type
            });
            if has_non_generic {
                return Err(NextPhaseError::NonGenericStack);
            }
            return Err(NextPhaseError::InsufficientUnits {
                territory,
                unit_type,
                need: count,
                have: 0,
            });
        };

        let have = self.stacks[index].count();
        if have < count {
            return Err(NextPhaseError::InsufficientUnits {
                territory,
                unit_type,
                need: count,
                have,
            });
        }

        if have == count {
            self.stacks.remove(index);
        } else {
            self.stacks[index].stack_mut().count -= count;
        }
        Ok(())
    }

    fn add_generic_units(&mut self, destination: TerritoryId, unit_type: UnitTypeId, count: u16) {
        let power = self.current_power;
        if let Some(stack) = self.stacks.iter_mut().find(|stack| {
            matches!(stack, UnitStack::Generic(_))
                && stack.territory() == destination
                && stack.power() == power
                && stack.unit_type() == unit_type
        }) {
            stack.stack_mut().count += count;
        } else {
            self.stacks
                .push(UnitStack::new(destination, power, unit_type, count));
        }
    }

    fn apply_mobilization(
        &mut self,
        ruleset: &Ruleset,
        action: MobilizationAction,
    ) -> Result<(), NextPhaseError> {
        let mut pending_totals: BTreeMap<UnitTypeId, u16> = BTreeMap::new();
        for &(unit_type, count) in &self.pending_purchases {
            *pending_totals.entry(unit_type).or_insert(0) += count;
        }

        let mut placed_totals: BTreeMap<UnitTypeId, u16> = BTreeMap::new();
        for &(unit_type, territory, count) in &action.placements {
            if count == 0 {
                continue;
            }
            let unit = ruleset
                .unit_types
                .get(unit_type.as_usize())
                .ok_or(NextPhaseError::UnknownUnitType(unit_type))?;
            let Some(dest) = ruleset.board.territory(territory) else {
                return Err(NextPhaseError::UnknownTerritory(territory));
            };
            if !domain_allowed_on(unit.domain, dest.kind()) {
                return Err(NextPhaseError::DomainMismatch {
                    unit: unit.clone(),
                    territory: dest.clone(),
                });
            }
            match unit.domain {
                UnitDomain::Land => {
                    if self.owner(territory) != Some(self.current_power) {
                        return Err(NextPhaseError::UnownedPlacement(territory));
                    }
                }
                UnitDomain::Air => {
                    if dest.kind() == TerritoryKind::Land
                        && self.owner(territory) != Some(self.current_power)
                    {
                        return Err(NextPhaseError::UnownedPlacement(territory));
                    }
                }
                UnitDomain::Sea => {}
            }
            *placed_totals.entry(unit_type).or_insert(0) += count;
        }

        if placed_totals != pending_totals {
            return Err(NextPhaseError::PurchaseMismatch);
        }

        for &(unit_type, territory, count) in &action.placements {
            if count == 0 {
                continue;
            }
            self.add_generic_units(territory, unit_type, count);
        }

        self.collect_income(ruleset);
        self.pending_purchases.clear();
        Ok(())
    }

    fn collect_income(&mut self, ruleset: &Ruleset) {
        let power = self.current_power;
        let mut income = 0u16;
        for (territory_id, territory) in ruleset.board.iter() {
            if self.owner(territory_id) == Some(power) {
                income += territory.ipc_value();
            }
        }
        if let Some(wallet) = self.ipc.get_mut(power.as_usize()) {
            *wallet = wallet.saturating_add(income);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::{Alliance, Power};
    use crate::setup::UnitStack;
    use crate::territory::Territory;
    use crate::turn::{
        ConductCombatAction, MobilizationAction, PhaseAction, PurchaseAction, UnitMove,
        UnitMovement,
    };
    use crate::unit::{CombatStats, UnitDomain, UnitType};

    const AXIS: u16 = 0;
    const RED: u16 = 0;
    const BLUE: u16 = 1;
    const INFANTRY: u16 = 0;
    const FIGHTER: u16 = 1;
    const TRANSPORT: u16 = 2;
    const EASTLAND: u16 = 0;
    const WESTLAND: u16 = 1;
    const NARROW_SEA: u16 = 2;
    const HOME_A: u16 = 0;
    const HOME_B: u16 = 1;

    #[test]
    fn from_example_tiny() {
        let ruleset = Ruleset::example_tiny();
        let state = GameState::from_ruleset(&ruleset);

        assert_eq!(
            state.owner(TerritoryId::new(EASTLAND)),
            Some(PowerId::new(RED))
        );
        assert_eq!(
            state.owner(TerritoryId::new(WESTLAND)),
            Some(PowerId::new(BLUE))
        );
        assert_eq!(state.owner(TerritoryId::new(NARROW_SEA)), None);

        let east: Vec<_> = state.stacks_in(TerritoryId::new(EASTLAND)).collect();
        assert_eq!(east.len(), 2);
        assert!(east.iter().any(|s| {
            s.power() == PowerId::new(RED)
                && s.unit_type() == UnitTypeId::new(INFANTRY)
                && s.count() == 3
        }));
        assert!(east.iter().any(|s| {
            s.power() == PowerId::new(RED)
                && s.unit_type() == UnitTypeId::new(FIGHTER)
                && s.count() == 1
        }));

        let west: Vec<_> = state.stacks_in(TerritoryId::new(WESTLAND)).collect();
        assert_eq!(west.len(), 1);
        assert_eq!(west[0].power(), PowerId::new(BLUE));
        assert_eq!(west[0].unit_type(), UnitTypeId::new(INFANTRY));
        assert_eq!(west[0].count(), 2);
        assert!(matches!(west[0], UnitStack::Generic(_)));

        let sea: Vec<_> = state.stacks_in(TerritoryId::new(NARROW_SEA)).collect();
        assert_eq!(sea.len(), 1);
        assert_eq!(sea[0].power(), PowerId::new(BLUE));
        assert_eq!(sea[0].unit_type(), UnitTypeId::new(TRANSPORT));
        assert_eq!(sea[0].count(), 1);

        assert_eq!(state.ipc_of(PowerId::new(RED)), 20);
        assert_eq!(state.ipc_of(PowerId::new(BLUE)), 18);
        assert_eq!(state.current_power, PowerId::new(RED));
        assert_eq!(state.phase, TurnPhase::Purchase);
        assert!(state.pending_purchases.is_empty());
    }

    #[test]
    fn wrong_phase_action_is_rejected() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset(&ruleset);
        let err = state
            .next_phase(&ruleset, PhaseAction::CombatMove(UnitMovement::default()))
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::WrongPhase {
                expected: TurnPhase::Purchase,
                got: TurnPhase::CombatMove,
            }
        );
    }

    #[test]
    fn purchase_spends_ipc_and_sets_pending() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset(&ruleset);
        state
            .next_phase(
                &ruleset,
                PhaseAction::Purchase(PurchaseAction::new(vec![(UnitTypeId::new(INFANTRY), 2)])),
            )
            .unwrap();
        assert_eq!(state.phase, TurnPhase::CombatMove);
        assert_eq!(state.ipc_of(PowerId::new(RED)), 14);
        assert_eq!(
            state.pending_purchases,
            vec![(UnitTypeId::new(INFANTRY), 2)]
        );
    }

    #[test]
    fn full_turn_purchase_skip_moves_mobilize() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset(&ruleset);

        state
            .next_phase(
                &ruleset,
                PhaseAction::Purchase(PurchaseAction::new(vec![(UnitTypeId::new(INFANTRY), 2)])),
            )
            .unwrap();
        state
            .next_phase(&ruleset, PhaseAction::CombatMove(UnitMovement::default()))
            .unwrap();
        state
            .next_phase(&ruleset, PhaseAction::ConductCombat(ConductCombatAction))
            .unwrap();
        state
            .next_phase(
                &ruleset,
                PhaseAction::NoncombatMove(UnitMovement::default()),
            )
            .unwrap();
        state
            .next_phase(
                &ruleset,
                PhaseAction::Mobilization(MobilizationAction::new(vec![(
                    UnitTypeId::new(INFANTRY),
                    TerritoryId::new(EASTLAND),
                    2,
                )])),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::Purchase);
        assert_eq!(state.current_power, PowerId::new(BLUE));
        assert!(state.pending_purchases.is_empty());
        // 20 - 6 + 3 Eastland income
        assert_eq!(state.ipc_of(PowerId::new(RED)), 17);

        let east: Vec<_> = state.stacks_in(TerritoryId::new(EASTLAND)).collect();
        let infantry = east
            .iter()
            .find(|s| s.power() == PowerId::new(RED) && s.unit_type() == UnitTypeId::new(INFANTRY))
            .expect("red infantry on eastland");
        assert_eq!(infantry.count(), 5);
    }

    fn two_land_ruleset() -> Ruleset {
        Ruleset::from_catalogs(
            "two-land",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 20)],
            vec![UnitType::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 1, 3),
                [],
            )],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Home B", 2, RED),
            ],
            vec![(HOME_A, HOME_B)],
            vec![UnitStack::new(HOME_A, RED, INFANTRY, 3)],
        )
        .expect("two-land ruleset")
    }

    #[test]
    fn combat_move_along_path_relocates_units() {
        let ruleset = two_land_ruleset();
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .next_phase(
                &ruleset,
                PhaseAction::CombatMove(UnitMovement::new(vec![UnitMove::new(
                    [HOME_A, HOME_B],
                    INFANTRY,
                    2,
                )])),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::ConductCombat);
        let a: Vec<_> = state.stacks_in(TerritoryId::new(HOME_A)).collect();
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].count(), 1);
        let b: Vec<_> = state.stacks_in(TerritoryId::new(HOME_B)).collect();
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].count(), 2);
        assert_eq!(b[0].power(), PowerId::new(RED));
    }

    #[test]
    fn rejects_non_adjacent_path() {
        let ruleset = two_land_ruleset();
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .next_phase(
                &ruleset,
                PhaseAction::NoncombatMove(UnitMovement::new(vec![UnitMove::new(
                    [HOME_A, HOME_A],
                    INFANTRY,
                    1,
                )])),
            )
            .unwrap_err();
        assert!(matches!(err, NextPhaseError::NotAdjacent { .. }));
    }

    #[test]
    fn rejects_path_exceeding_movement() {
        let ruleset = Ruleset::from_catalogs(
            "long",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 20)],
            vec![UnitType::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 1, 3),
                [],
            )],
            vec![
                Territory::land("A", 1, RED),
                Territory::land("B", 1, RED),
                Territory::land("C", 1, RED),
            ],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![UnitStack::new(0u16, RED, INFANTRY, 1)],
        )
        .expect("long path");
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .next_phase(
                &ruleset,
                PhaseAction::CombatMove(UnitMovement::new(vec![UnitMove::new(
                    [0u16, 1u16, 2u16],
                    INFANTRY,
                    1,
                )])),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::ExceedsMovement {
                unit_move: UnitMove::new([0u16, 1u16, 2u16], INFANTRY, 1),
                movement_limit: 1,
            }
        );
    }

    #[test]
    fn merges_duplicate_placement_keys() {
        let ruleset = Ruleset::from_catalogs(
            "merge",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 10)],
            vec![UnitType::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 1, 3),
                [],
            )],
            vec![Territory::land("Home", 1, RED)],
            Vec::<(u16, u16)>::new(),
            vec![
                UnitStack::new(0u16, RED, INFANTRY, 2),
                UnitStack::new(0u16, RED, INFANTRY, 3),
            ],
        )
        .expect("duplicate placements of the same stack are valid setup data");

        let state = GameState::from_ruleset(&ruleset);
        let stacks: Vec<_> = state.stacks_in(TerritoryId::new(0)).collect();
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count(), 5);
        assert_eq!(stacks[0].power(), PowerId::new(RED));
        assert_eq!(stacks[0].unit_type(), UnitTypeId::new(INFANTRY));
        assert!(matches!(stacks[0], UnitStack::Generic(_)));
    }

    #[test]
    fn does_not_merge_generic_and_carrier_stacks() {
        let ruleset = Ruleset::from_catalogs(
            "special",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 10)],
            vec![UnitType::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 1, 3),
                [],
            )],
            vec![Territory::land("Home", 1, RED)],
            Vec::<(u16, u16)>::new(),
            vec![
                UnitStack::new(0u16, RED, INFANTRY, 2),
                UnitStack::carrier(0u16, RED, INFANTRY, 1, vec![]),
            ],
        )
        .expect("carrier cargo stacks are distinct from generic stacks");

        let state = GameState::from_ruleset(&ruleset);
        let stacks: Vec<_> = state.stacks_in(TerritoryId::new(0)).collect();
        assert_eq!(stacks.len(), 2);
    }
}
