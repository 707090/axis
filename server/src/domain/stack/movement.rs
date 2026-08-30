use super::unit_stack::UnitStack;
use crate::action::error::{LoadError, MovementError};
use crate::domain::cargo::cargo_profile;
use crate::domain::catalog::TerritoryDef;

pub(crate) const MAX_UNIT_MOVE_PATH_LEN: usize = u16::MAX as usize + 1;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MoveAction<'a> {
    Travel(TerritoryDef<'a>),
    Load { territory: TerritoryDef<'a>, cargo: UnitStack<'a> },
    Unload(TerritoryDef<'a>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitMove<'a> {
    pub origin: TerritoryDef<'a>,
    path: Vec<MoveAction<'a>>,
    pub stack: UnitStack<'a>,
}

impl<'a> UnitMove<'a> {
    fn validate_path_len(len: usize) -> Result<(), MovementError> {
        if (1..=MAX_UNIT_MOVE_PATH_LEN).contains(&len) {
            Ok(())
        } else {
            Err(MovementError::InvalidPath)
        }
    }

    fn validate_path_carrier_actions(path: &[MoveAction<'a>], stack: &UnitStack<'a>) -> Result<(), MovementError> {
        let has_load_unload = path.iter().any(|step| matches!(step, MoveAction::Load { .. } | MoveAction::Unload(_)));
        if has_load_unload && cargo_profile(stack.unit.abilities).is_none() {
            return Err(MovementError::Load(LoadError::NonCarrierUnit { unit: stack.unit.id }));
        }
        Ok(())
    }

    pub(crate) fn new(origin: TerritoryDef<'a>, path: Vec<MoveAction<'a>>, stack: UnitStack<'a>) -> Result<Self, MovementError> {
        Self::validate_path_len(path.len())?;
        Self::validate_path_carrier_actions(&path, &stack)?;
        Ok(Self { origin, path, stack })
    }

    pub fn path(&self) -> &[MoveAction<'a>] {
        &self.path
    }

    pub fn travel_steps(&self) -> impl DoubleEndedIterator<Item = TerritoryDef<'a>> + '_ {
        self.path.iter().filter_map(|step| match step {
            MoveAction::Travel(territory) => Some(*territory),
            _ => None,
        })
    }

    pub fn hops(&self) -> u16 {
        self.travel_steps().count() as u16
    }

    pub fn destination(&self) -> TerritoryDef<'a> {
        self.path
            .iter()
            .rev()
            .find_map(|step| match step {
                MoveAction::Travel(territory) => Some(*territory),
                _ => None,
            })
            .unwrap_or(self.origin)
    }

    pub fn traveled(&self) -> bool {
        self.path.iter().any(|step| matches!(step, MoveAction::Travel(_)))
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UnitMoves<'a> {
    pub moves: Vec<UnitMove<'a>>,
}

impl<'a> UnitMoves<'a> {
    pub fn new(moves: Vec<UnitMove<'a>>) -> Self {
        Self { moves }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::error::{LoadError, NextPhaseError};
    use crate::domain::api::convert::{self, wire_move_with_actions, wire_stack_new, wire_travel, wire_unload};
    use crate::domain::catalog::{TerritoryId, UnitId};
    use crate::domain::loaded::LoadedRuleset;

    #[test]
    fn resolve_rejects_load_unload_on_non_carrier() {
        let loaded = LoadedRuleset::example_tiny();
        let mv = wire_move_with_actions(2u16, [wire_unload(0u16)], wire_stack_new(0u16, 0u16, 1));
        let err = convert::unit_move_from_openapi(&loaded.catalogs, &mv).unwrap_err();
        assert_eq!(err, NextPhaseError::LoadError(LoadError::NonCarrierUnit { unit: UnitId::new(0) }));
    }

    #[test]
    fn resolve_rejects_empty_path() {
        let loaded = LoadedRuleset::example_tiny();
        let mv = wire_move_with_actions(0u16, [], wire_stack_new(0u16, 0u16, 1));
        let err = convert::unit_move_from_openapi(&loaded.catalogs, &mv).unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::InvalidPath));
    }

    #[test]
    fn resolve_rejects_overlong_path() {
        let loaded = LoadedRuleset::example_tiny();
        let path = (0..=MAX_UNIT_MOVE_PATH_LEN).map(|_| wire_travel(TerritoryId::new(0))).collect::<Vec<_>>();
        let mv = wire_move_with_actions(0u16, path, wire_stack_new(0u16, 0u16, 1));
        let err = convert::unit_move_from_openapi(&loaded.catalogs, &mv).unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::InvalidPath));
    }
}
