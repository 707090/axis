use std::collections::BTreeMap;

use crate::ids::{PowerId, TerritoryId, UnitTypeId};
use crate::ruleset::Ruleset;
use crate::setup::UnitStack;
use crate::turn::TurnPhase;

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
    pub ipc: Vec<u32>,
    pub current_power: PowerId,
    pub phase: TurnPhase,
    pub pending_purchases: Vec<(UnitTypeId, u16)>,
    // TODO: apply legal actions (move, combat, mobilize).
}

impl GameState {
    pub fn from_ruleset(ruleset: &Ruleset) -> Self {
        let control = ruleset
            .board
            .territories
            .iter()
            .map(|territory| territory.original_owner())
            .collect();
        let ipc: Vec<u32> = ruleset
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

    pub fn ipc_of(&self, power: PowerId) -> u32 {
        self.ipc.get(power.as_usize()).copied().unwrap_or(0)
    }

    pub fn advance_phase(&mut self, power_count: usize) {
        self.phase = self.phase.next();
        if self.phase == TurnPhase::Purchase {
            self.pending_purchases.clear();
            if power_count > 0 {
                let next = (self.current_power.as_usize() + 1) % power_count;
                self.current_power = PowerId::from_index(next);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::{Alliance, Power};
    use crate::setup::UnitStack;
    use crate::territory::Territory;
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
    fn advance_phase_cycles_and_wraps_to_next_power() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset(&ruleset);
        state.pending_purchases.push((UnitTypeId::new(INFANTRY), 2));

        assert_eq!(state.phase, TurnPhase::Purchase);
        state.advance_phase(ruleset.powers.len());
        assert_eq!(state.phase, TurnPhase::CombatMove);
        state.advance_phase(ruleset.powers.len());
        assert_eq!(state.phase, TurnPhase::ConductCombat);
        state.advance_phase(ruleset.powers.len());
        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        state.advance_phase(ruleset.powers.len());
        assert_eq!(state.phase, TurnPhase::Mobilization);
        assert_eq!(state.current_power, PowerId::new(RED));
        assert!(!state.pending_purchases.is_empty());

        state.advance_phase(ruleset.powers.len());
        assert_eq!(state.phase, TurnPhase::Purchase);
        assert_eq!(state.current_power, PowerId::new(BLUE));
        assert!(state.pending_purchases.is_empty());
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
