use std::iter::FusedIterator;
use std::slice;

use super::board_placements::BoardLayer;
use super::unit_stack::UnitStack;
use crate::action::MovementError;
use crate::domain::api::openapi_gen::TerritoryKind;
use crate::domain::catalog::TerritoryDef;

pub(crate) const MAX_UNIT_MOVE_PATH_LEN: usize = u16::MAX as usize + 1;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MoveAction<'a> {
    Travel(TerritoryDef<'a>),
    Load { territory: TerritoryDef<'a>, cargo: UnitStack<'a> },
    Unload(TerritoryDef<'a>),
}

impl<'a> From<TerritoryDef<'a>> for MoveAction<'a> {
    fn from(territory: TerritoryDef<'a>) -> Self {
        MoveAction::Travel(territory)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitMove<'a> {
    pub origin: TerritoryDef<'a>,
    path: Vec<MoveAction<'a>>,
    pub stack: UnitStack<'a>,
    /// Board layer where the stack is placed after the path completes.
    pub destination_layer: BoardLayer,
}

impl<'a> UnitMove<'a> {
    /// Empty path is only legal for same-territory layer transfers (non-default `destination_layer`).
    fn validate_path_len(len: usize, destination_layer: BoardLayer) -> Result<(), MovementError> {
        if len > MAX_UNIT_MOVE_PATH_LEN {
            return Err(MovementError::InvalidPath);
        }
        if len == 0 && destination_layer == BoardLayer::Default {
            return Err(MovementError::InvalidPath);
        }
        Ok(())
    }

    fn validate_carrier_actions_only_on_carrier_units(path: &[MoveAction<'a>], stack: &UnitStack<'a>) -> Result<(), MovementError> {
        let has_load_unload = path.iter().any(|step| matches!(step, MoveAction::Load { .. } | MoveAction::Unload(_)));
        if has_load_unload && stack.unit.cargo_profile().is_none() {
            return Err(MovementError::NonCarrierUnit { unit: stack.unit.id });
        }
        Ok(())
    }

    fn validate_carrier_loads_and_unloads_only_with_land(path: &[MoveAction<'a>]) -> Result<(), MovementError> {
        for step in path {
            match step {
                MoveAction::Load { territory, .. } | MoveAction::Unload(territory) => {
                    if territory.kind != TerritoryKind::Land {
                        return Err(MovementError::InvalidPath);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(crate) fn new(origin: TerritoryDef<'a>, path: Vec<MoveAction<'a>>, stack: UnitStack<'a>, destination_layer: BoardLayer) -> Result<Self, MovementError> {
        Self::validate_path_len(path.len(), destination_layer)?;
        Self::validate_carrier_actions_only_on_carrier_units(&path, &stack)?;
        Self::validate_carrier_loads_and_unloads_only_with_land(&path)?;
        Ok(Self {
            origin,
            path,
            stack,
            destination_layer,
        })
    }

    /// Like [`Self::new`] but allows an empty path with `destination_layer: Default`.
    ///
    /// Used by graded destination search seeds (tip = origin, not yet committed). Submit still
    /// goes through [`Self::new`] / validators that reject empty default-layer moves.
    pub(crate) fn for_search(
        origin: TerritoryDef<'a>,
        path: Vec<MoveAction<'a>>,
        stack: UnitStack<'a>,
        destination_layer: BoardLayer,
    ) -> Result<Self, MovementError> {
        if path.len() > MAX_UNIT_MOVE_PATH_LEN {
            return Err(MovementError::InvalidPath);
        }
        Self::validate_carrier_actions_only_on_carrier_units(&path, &stack)?;
        Self::validate_carrier_loads_and_unloads_only_with_land(&path)?;
        Ok(Self {
            origin,
            path,
            stack,
            destination_layer,
        })
    }

    pub fn path(&self) -> &[MoveAction<'a>] {
        &self.path
    }

    pub fn empty_path(&self) -> bool {
        self.path.is_empty()
    }

    pub fn travel_steps(&self) -> impl DoubleEndedIterator<Item = TerritoryDef<'a>> + '_ {
        self.path.iter().filter_map(|step| match step {
            MoveAction::Travel(territory) => Some(*territory),
            _ => None,
        })
    }

    pub fn traveled(&self) -> bool {
        self.travel_steps().next().is_some()
    }

    pub fn distance_travelled(&self) -> u16 {
        self.travel_steps().count() as u16
    }

    pub fn destination(&self) -> TerritoryDef<'a> {
        self.travel_steps().rev().next().unwrap_or(self.origin)
    }

    /// Unload steps with the location of the carrier at that moment.
    ///
    /// Travels update the location without being yielded. Loads are skipped.
    pub fn unloads_with_location(&self) -> UnloadsWithLocation<'a, '_> {
        UnloadsWithLocation::new(std::slice::from_ref(self))
    }

    /// Load steps with the location of the carrier at that moment.
    ///
    /// Travels update the location without being yielded. Loads are skipped.
    pub fn loads_with_location(&self) -> LoadsWithLocation<'a, '_> {
        LoadsWithLocation::new(std::slice::from_ref(self))
    }
}

/// Walks [`UnitMove`] paths, yielding `(current, unload)` for each [`MoveAction::Unload`].
///
/// `current` starts at each move's origin and follows every [`MoveAction::Travel`].
#[derive(Clone, Debug)]
pub struct UnloadsWithLocation<'a, 'm> {
    rest: slice::Iter<'m, UnitMove<'a>>,
    current: Option<TerritoryDef<'a>>,
    steps: Option<slice::Iter<'m, MoveAction<'a>>>,
}

impl<'a, 'm> UnloadsWithLocation<'a, 'm> {
    fn new(moves: &'m [UnitMove<'a>]) -> Self {
        Self {
            rest: moves.iter(),
            current: None,
            steps: None,
        }
    }
}

impl<'a, 'm> Iterator for UnloadsWithLocation<'a, 'm> {
    type Item = (TerritoryDef<'a>, TerritoryDef<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(steps) = self.steps.as_mut() {
                match steps.next() {
                    Some(MoveAction::Travel(dest)) => self.current = Some(*dest),
                    Some(MoveAction::Load { .. }) => {}
                    Some(MoveAction::Unload(land)) => {
                        let at = self.current.expect("unload location starts at the move origin");
                        return Some((at, *land));
                    }
                    None => self.steps = None,
                }
            } else {
                let unit_move = self.rest.next()?;
                self.current = Some(unit_move.origin);
                self.steps = Some(unit_move.path().iter());
            }
        }
    }
}

impl FusedIterator for UnloadsWithLocation<'_, '_> {}

/// Walks [`UnitMove`] paths, yielding `(current, load)` for each [`MoveAction::Load`].
///
/// `current` starts at each move's origin and follows every [`MoveAction::Travel`].
#[derive(Clone, Debug)]
pub struct LoadsWithLocation<'a, 'm> {
    rest: slice::Iter<'m, UnitMove<'a>>,
    current: Option<TerritoryDef<'a>>,
    steps: Option<slice::Iter<'m, MoveAction<'a>>>,
}

impl<'a, 'm> LoadsWithLocation<'a, 'm> {
    fn new(moves: &'m [UnitMove<'a>]) -> Self {
        Self {
            rest: moves.iter(),
            current: None,
            steps: None,
        }
    }
}

impl<'a, 'm> Iterator for LoadsWithLocation<'a, 'm> {
    type Item = (TerritoryDef<'a>, TerritoryDef<'a>, UnitStack<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(steps) = self.steps.as_mut() {
                match steps.next() {
                    Some(MoveAction::Travel(dest)) => self.current = Some(*dest),
                    Some(MoveAction::Load { territory, cargo }) => {
                        let at = self.current.expect("unload location starts at the move origin");
                        return Some((at, *territory, cargo.clone()));
                    }
                    Some(MoveAction::Unload(_)) => {}
                    None => self.steps = None,
                }
            } else {
                let unit_move = self.rest.next()?;
                self.current = Some(unit_move.origin);
                self.steps = Some(unit_move.path().iter());
            }
        }
    }
}

impl FusedIterator for LoadsWithLocation<'_, '_> {}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UnitMoves<'a> {
    pub moves: Vec<UnitMove<'a>>,
}

impl<'a> UnitMoves<'a> {
    pub fn new(moves: Vec<UnitMove<'a>>) -> Self {
        Self { moves }
    }

    /// Unload steps across every move, with the carrier's location at that moment.
    pub fn unloads_with_location(&self) -> UnloadsWithLocation<'a, '_> {
        UnloadsWithLocation::new(&self.moves)
    }

    /// Select `index` as the focused move within this batch.
    pub fn select(&self, index: usize) -> UnitMoveInBatch<'a, '_> {
        UnitMoveInBatch::new(self, index)
    }
}

/// A selected [`UnitMove`] viewed together with its full turn batch.
///
/// Validators that need both the focused move and either the full batch or its
/// siblings (every other move) take this instead of cloning/`push`ing `UnitMoves`.
#[derive(Clone, Copy, Debug)]
pub struct UnitMoveInBatch<'a, 'm> {
    moves: &'m UnitMoves<'a>,
    index: usize,
}

impl<'a, 'm> UnitMoveInBatch<'a, 'm> {
    pub fn new(moves: &'m UnitMoves<'a>, index: usize) -> Self {
        debug_assert!(index < moves.moves.len(), "selected move index out of batch");
        Self { moves, index }
    }

    pub fn index(&self) -> usize {
        self.index
    }

    /// The focused move.
    pub fn selected(&self) -> &'m UnitMove<'a> {
        &self.moves.moves[self.index]
    }

    /// The full batch, including the selected move.
    pub fn batch(&self) -> &'m UnitMoves<'a> {
        self.moves
    }

    /// Sibling moves — every move in the batch except the selected one.
    pub fn others(&self) -> impl Iterator<Item = &'m UnitMove<'a>> {
        let index = self.index;
        self.moves.moves.iter().enumerate().filter_map(move |(i, m)| (i != index).then_some(m))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::convert::test::{wire_load, wire_move_with_actions, wire_stack_carrier, wire_stack_new, wire_travel, wire_unload};
    use crate::domain::api::convert::{self, ConvertError};
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::catalog::test::{BLUE, EASTLAND, NARROW_SEA, RED, TRANSPORT, WESTLAND};
    use crate::domain::catalog::{TerritoryId, UnitId};

    #[test]
    fn resolve_rejects_load_unload_on_non_carrier() {
        let game_config = GameConfig::example_tiny();
        let mv = wire_move_with_actions(2u16, [wire_unload(0u16)], wire_stack_new(0u16, 0u16, 1));
        let err = convert::unit_move_from_openapi(&game_config.try_catalogs().expect("validated"), &mv).unwrap_err();
        assert_eq!(err, ConvertError::NonCarrierLoadUnload { unit: UnitId::new(0) });
    }

    #[test]
    fn resolve_allows_empty_path_for_same_territory_layer_transfer() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let mut mv = wire_move_with_actions(0u16, [], wire_stack_new(0u16, 0u16, 1));
        mv.destination_layer = Some(crate::domain::api::openapi_gen::BoardLayer::Retreated);
        let resolved = convert::unit_move_from_openapi(&catalogs, &mv).unwrap();
        assert!(resolved.empty_path());
        assert_eq!(resolved.destination().id, TerritoryId::new(0));
        assert_eq!(resolved.destination_layer, BoardLayer::Retreated);
    }

    #[test]
    fn resolve_rejects_empty_path_on_default_destination_layer() {
        let game_config = GameConfig::example_tiny();
        let mv = wire_move_with_actions(0u16, [], wire_stack_new(0u16, 0u16, 1));
        let err = convert::unit_move_from_openapi(&game_config.try_catalogs().expect("validated"), &mv).unwrap_err();
        assert_eq!(err, ConvertError::InvalidWire("invalid movement path".to_string()));
    }

    #[test]
    fn resolve_rejects_overlong_path() {
        let game_config = GameConfig::example_tiny();
        let path = (0..=MAX_UNIT_MOVE_PATH_LEN).map(|_| wire_travel(TerritoryId::new(0))).collect::<Vec<_>>();
        let mv = wire_move_with_actions(0u16, path, wire_stack_new(0u16, 0u16, 1));
        let err = convert::unit_move_from_openapi(&game_config.try_catalogs().expect("validated"), &mv).unwrap_err();
        assert_eq!(err, ConvertError::InvalidWire("invalid movement path".to_string()));
    }

    #[test]
    fn unloads_with_location_skips_travel_and_yields_carrier_location() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let mv = convert::unit_move_from_openapi(
            &catalogs,
            &wire_move_with_actions(
                EASTLAND,
                [wire_travel(NARROW_SEA), wire_unload(WESTLAND)],
                wire_stack_carrier(BLUE, TRANSPORT, Vec::new()),
            ),
        )
        .expect("travel then unload");
        assert_eq!(
            mv.unloads_with_location().map(|(at, land)| (at.id, land.id)).collect::<Vec<_>>(),
            vec![(TerritoryId::new(NARROW_SEA), TerritoryId::new(WESTLAND))]
        );
    }

    #[test]
    fn unloads_with_location_uses_origin_when_there_is_no_travel() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let mv = convert::unit_move_from_openapi(
            &catalogs,
            &wire_move_with_actions(
                NARROW_SEA,
                [wire_load(EASTLAND, wire_stack_new(RED, 0u16, 1)), wire_unload(WESTLAND)],
                wire_stack_carrier(BLUE, TRANSPORT, Vec::new()),
            ),
        )
        .expect("load then unload");
        assert_eq!(
            mv.unloads_with_location().map(|(at, land)| (at.id, land.id)).collect::<Vec<_>>(),
            vec![(TerritoryId::new(NARROW_SEA), TerritoryId::new(WESTLAND))]
        );
    }

    #[test]
    fn unloads_with_location_is_empty_when_there_is_no_unload() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let mv = convert::unit_move_from_openapi(
            &catalogs,
            &wire_move_with_actions(EASTLAND, [wire_travel(NARROW_SEA)], wire_stack_new(RED, 0u16, 1)),
        )
        .expect("travel only");
        assert!(mv.unloads_with_location().next().is_none());
    }

    #[test]
    fn unit_move_in_batch_selected_batch_and_others() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let first = convert::unit_move_from_openapi(
            &catalogs,
            &wire_move_with_actions(NARROW_SEA, [wire_unload(EASTLAND)], wire_stack_carrier(BLUE, TRANSPORT, Vec::new())),
        )
        .expect("first");
        let mut second_stack = wire_stack_carrier(BLUE, TRANSPORT, Vec::new());
        second_stack.count = 2;
        let second = convert::unit_move_from_openapi(&catalogs, &wire_move_with_actions(NARROW_SEA, [wire_unload(WESTLAND)], second_stack)).expect("second");
        let batch = UnitMoves::new(vec![first.clone(), second.clone()]);
        let ctx = batch.select(0);
        assert_eq!(ctx.selected(), &first);
        assert_eq!(ctx.batch().moves.len(), 2);
        assert_eq!(ctx.others().collect::<Vec<_>>(), vec![&second]);
        let ctx1 = batch.select(1);
        assert_eq!(ctx1.selected(), &second);
        assert_eq!(ctx1.others().collect::<Vec<_>>(), vec![&first]);
    }

    #[test]
    fn unit_moves_unloads_with_location_walks_every_move() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let first = convert::unit_move_from_openapi(
            &catalogs,
            &wire_move_with_actions(NARROW_SEA, [wire_unload(EASTLAND)], wire_stack_carrier(BLUE, TRANSPORT, Vec::new())),
        )
        .expect("first unload");
        let mut second_stack = wire_stack_carrier(BLUE, TRANSPORT, Vec::new());
        second_stack.count = 2;
        let second =
            convert::unit_move_from_openapi(&catalogs, &wire_move_with_actions(NARROW_SEA, [wire_unload(WESTLAND)], second_stack)).expect("second unload");
        let movement = UnitMoves::new(vec![first, second]);
        assert_eq!(
            movement.unloads_with_location().map(|(at, land)| (at.id, land.id)).collect::<Vec<_>>(),
            vec![
                (TerritoryId::new(NARROW_SEA), TerritoryId::new(EASTLAND)),
                (TerritoryId::new(NARROW_SEA), TerritoryId::new(WESTLAND)),
            ]
        );
    }
}
