use std::fmt;

use crate::ids::{PowerId, TerritoryId, UnitId};
use crate::ruleset::Ruleset;
use crate::setup::{UnitStacks, UnitStacksIds};
use crate::territory::Territory;
use crate::unit::Unit;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum TurnPhase {
    Purchase,
    CombatMove,
    CombatSelectBattle,
    CombatAttackerSubmerge,
    CombatDefenderSubmerge,
    /// Attacker assigns air casualties from defending AAA opening fire (round 1 only).
    CombatAaaCasualties,
    CombatDefenderFirstStrikeCasualties,
    CombatAttackerFirstStrikeCasualties,
    CombatDefenderCasualties,
    CombatAttackerDecision,
    NoncombatMove,
    Mobilization,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum BattleKind {
    Amphibious,
    StrategicBombing,
    Regular,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct PendingBattle {
    pub territory: TerritoryId,
    pub kind: BattleKind,
}

impl PendingBattle {
    pub fn new(territory: impl Into<TerritoryId>, kind: BattleKind) -> Self {
        Self {
            territory: territory.into(),
            kind,
        }
    }
}

/// Amphibious assaults must be chosen before strategic bombing or regular battles.
pub fn check_battle_order(
    pending: &[PendingBattle],
    chosen: &PendingBattle,
) -> Result<(), NextPhaseError> {
    let amphibious_pending = pending.iter().any(|b| b.kind == BattleKind::Amphibious);
    if amphibious_pending && chosen.kind != BattleKind::Amphibious {
        return Err(NextPhaseError::AmphibiousMustResolveFirst {
            territory: chosen.territory,
            kind: chosen.kind,
        });
    }
    Ok(())
}

/// Wire/history form of a single unit move (catalog IDs only).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitMoveIds {
    /// Full route including origin and destination: `[start, …, end]`.
    pub path: Vec<TerritoryId>,
    pub unit: UnitId,
    pub count: u16,
}

impl UnitMoveIds {
    pub fn new(
        path: impl IntoIterator<Item = impl Into<TerritoryId>>,
        unit: impl Into<UnitId>,
        count: u16,
    ) -> Self {
        Self {
            path: path.into_iter().map(Into::into).collect(),
            unit: unit.into(),
            count,
        }
    }
}

/// Wire/history form of a movement phase payload.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UnitMovementIds {
    pub moves: Vec<UnitMoveIds>,
}

impl UnitMovementIds {
    pub fn new(moves: Vec<UnitMoveIds>) -> Self {
        Self { moves }
    }
}

/// Wire/history form of a purchase phase payload.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PurchaseActionIds {
    pub orders: Vec<(UnitId, u16)>,
}

impl PurchaseActionIds {
    pub fn new(orders: Vec<(UnitId, u16)>) -> Self {
        Self { orders }
    }
}

/// Wire/history form of a mobilization phase payload.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MobilizationActionIds {
    pub placements: Vec<(UnitId, TerritoryId, u16)>,
}

impl MobilizationActionIds {
    pub fn new(placements: Vec<(UnitId, TerritoryId, u16)>) -> Self {
        Self { placements }
    }
}

/// Wire/history form of an attacker combat decision order.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum AttackOrderIds {
    Press,
    Retreat(TerritoryId),
}

/// Wire/history form of a phase action (catalog IDs only).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PhaseActionIds {
    Purchase(PurchaseActionIds),
    CombatMove(UnitMovementIds),
    ResolveCombat(TerritoryId),
    SelectAttackerSubmerge(UnitStacksIds),
    SelectDefenderSubmerge(UnitStacksIds),
    SelectAaaCasualties(UnitStacksIds),
    SelectDefenderFirstStrikeCasualties(UnitStacksIds),
    SelectAttackerFirstStrikeCasualties(UnitStacksIds),
    SelectDefenderCasualties(UnitStacksIds),
    AttackerCombatDecision {
        casualties: UnitStacksIds,
        order: AttackOrderIds,
    },
    NoncombatMove(UnitMovementIds),
    Mobilization(MobilizationActionIds),
}

impl PhaseActionIds {
    pub fn phase(&self) -> TurnPhase {
        match self {
            Self::Purchase(_) => TurnPhase::Purchase,
            Self::CombatMove(_) => TurnPhase::CombatMove,
            Self::ResolveCombat(_) => TurnPhase::CombatSelectBattle,
            Self::SelectAttackerSubmerge(_) => TurnPhase::CombatAttackerSubmerge,
            Self::SelectDefenderSubmerge(_) => TurnPhase::CombatDefenderSubmerge,
            Self::SelectAaaCasualties(_) => TurnPhase::CombatAaaCasualties,
            Self::SelectDefenderFirstStrikeCasualties(_) => {
                TurnPhase::CombatDefenderFirstStrikeCasualties
            }
            Self::SelectAttackerFirstStrikeCasualties(_) => {
                TurnPhase::CombatAttackerFirstStrikeCasualties
            }
            Self::SelectDefenderCasualties(_) => TurnPhase::CombatDefenderCasualties,
            Self::AttackerCombatDecision { .. } => TurnPhase::CombatAttackerDecision,
            Self::NoncombatMove(_) => TurnPhase::NoncombatMove,
            Self::Mobilization(_) => TurnPhase::Mobilization,
        }
    }
}

/// Resolved unit move: path and unit type borrow the ruleset catalogs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitMove<'a> {
    /// Full route including origin and destination: `[start, …, end]`.
    pub path: Vec<&'a Territory>,
    pub unit: &'a Unit,
    pub count: u16,
}

impl<'a> UnitMove<'a> {
    pub fn new(
        path: impl IntoIterator<Item = &'a Territory>,
        unit: &'a Unit,
        count: u16,
    ) -> Self {
        Self {
            path: path.into_iter().collect(),
            unit,
            count,
        }
    }

    pub fn resolve(
        ruleset: &'a Ruleset,
        ids: &UnitMoveIds,
    ) -> Result<Self, NextPhaseError> {
        let unit = ruleset
            .unit(ids.unit)
            .map_err(resolve_catalog_err)?;
        let mut path = Vec::with_capacity(ids.path.len());
        for &territory_id in &ids.path {
            path.push(
                ruleset
                    .territory(territory_id)
                    .map_err(resolve_catalog_err)?,
            );
        }
        Ok(Self {
            path,
            unit,
            count: ids.count,
        })
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UnitMovement<'a> {
    pub moves: Vec<UnitMove<'a>>,
}

impl<'a> UnitMovement<'a> {
    pub fn new(moves: Vec<UnitMove<'a>>) -> Self {
        Self { moves }
    }

    pub fn resolve(
        ruleset: &'a Ruleset,
        ids: &UnitMovementIds,
    ) -> Result<Self, NextPhaseError> {
        let mut moves = Vec::with_capacity(ids.moves.len());
        for unit_move in &ids.moves {
            moves.push(UnitMove::resolve(ruleset, unit_move)?);
        }
        Ok(Self { moves })
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PurchaseAction<'a> {
    pub orders: Vec<(&'a Unit, u16)>,
}

impl<'a> PurchaseAction<'a> {
    pub fn new(orders: Vec<(&'a Unit, u16)>) -> Self {
        Self { orders }
    }

    pub fn resolve(
        ruleset: &'a Ruleset,
        ids: &PurchaseActionIds,
    ) -> Result<Self, NextPhaseError> {
        let mut orders = Vec::with_capacity(ids.orders.len());
        for &(unit_id, count) in &ids.orders {
            let unit = ruleset
                .unit(unit_id)
                .map_err(resolve_catalog_err)?;
            orders.push((unit, count));
        }
        Ok(Self { orders })
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MobilizationAction<'a> {
    pub placements: Vec<(&'a Unit, &'a Territory, u16)>,
}

impl<'a> MobilizationAction<'a> {
    pub fn new(placements: Vec<(&'a Unit, &'a Territory, u16)>) -> Self {
        Self { placements }
    }

    pub fn resolve(
        ruleset: &'a Ruleset,
        ids: &MobilizationActionIds,
    ) -> Result<Self, NextPhaseError> {
        let mut placements = Vec::with_capacity(ids.placements.len());
        for &(unit_id, territory_id, count) in &ids.placements {
            let unit = ruleset
                .unit(unit_id)
                .map_err(resolve_catalog_err)?;
            let territory = ruleset
                .territory(territory_id)
                .map_err(resolve_catalog_err)?;
            placements.push((unit, territory, count));
        }
        Ok(Self { placements })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackOrder<'a> {
    Press,
    Retreat(&'a Territory),
}

impl<'a> AttackOrder<'a> {
    pub fn resolve(
        ruleset: &'a Ruleset,
        ids: &AttackOrderIds,
    ) -> Result<Self, NextPhaseError> {
        match ids {
            AttackOrderIds::Press => Ok(Self::Press),
            AttackOrderIds::Retreat(territory_id) => Ok(Self::Retreat(
                ruleset
                    .territory(*territory_id)
                    .map_err(resolve_catalog_err)?,
            )),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PhaseAction<'a> {
    Purchase(PurchaseAction<'a>),
    CombatMove(UnitMovement<'a>),
    ResolveCombat(&'a Territory),
    SelectAttackerSubmerge(UnitStacks<'a>),
    SelectDefenderSubmerge(UnitStacks<'a>),
    SelectAaaCasualties(UnitStacks<'a>),
    SelectDefenderFirstStrikeCasualties(UnitStacks<'a>),
    SelectAttackerFirstStrikeCasualties(UnitStacks<'a>),
    SelectDefenderCasualties(UnitStacks<'a>),
    AttackerCombatDecision {
        casualties: UnitStacks<'a>,
        order: AttackOrder<'a>,
    },
    NoncombatMove(UnitMovement<'a>),
    Mobilization(MobilizationAction<'a>),
}

impl<'a> PhaseAction<'a> {
    pub fn phase(&self) -> TurnPhase {
        match self {
            Self::Purchase(_) => TurnPhase::Purchase,
            Self::CombatMove(_) => TurnPhase::CombatMove,
            Self::ResolveCombat(_) => TurnPhase::CombatSelectBattle,
            Self::SelectAttackerSubmerge(_) => TurnPhase::CombatAttackerSubmerge,
            Self::SelectDefenderSubmerge(_) => TurnPhase::CombatDefenderSubmerge,
            Self::SelectAaaCasualties(_) => TurnPhase::CombatAaaCasualties,
            Self::SelectDefenderFirstStrikeCasualties(_) => {
                TurnPhase::CombatDefenderFirstStrikeCasualties
            }
            Self::SelectAttackerFirstStrikeCasualties(_) => {
                TurnPhase::CombatAttackerFirstStrikeCasualties
            }
            Self::SelectDefenderCasualties(_) => TurnPhase::CombatDefenderCasualties,
            Self::AttackerCombatDecision { .. } => TurnPhase::CombatAttackerDecision,
            Self::NoncombatMove(_) => TurnPhase::NoncombatMove,
            Self::Mobilization(_) => TurnPhase::Mobilization,
        }
    }

    /// Resolve wire/history ids into catalog borrows from `ruleset`.
    ///
    /// This is the trust boundary for action payloads: unknown ids become
    /// [`NextPhaseError::UnknownPower`] / [`UnknownUnit`](NextPhaseError::UnknownUnit) /
    /// [`UnknownTerritory`](NextPhaseError::UnknownTerritory). After a successful resolve,
    /// engine code may treat the returned refs as belonging to `ruleset`.
    pub fn resolve(
        ruleset: &'a Ruleset,
        ids: &PhaseActionIds,
    ) -> Result<Self, NextPhaseError> {
        Ok(match ids {
            PhaseActionIds::Purchase(action) => {
                Self::Purchase(PurchaseAction::resolve(ruleset, action)?)
            }
            PhaseActionIds::CombatMove(movement) => {
                Self::CombatMove(UnitMovement::resolve(ruleset, movement)?)
            }
            PhaseActionIds::ResolveCombat(territory_id) => Self::ResolveCombat(
                ruleset
                    .territory(*territory_id)
                    .map_err(resolve_catalog_err)?,
            ),
            PhaseActionIds::SelectAttackerSubmerge(stacks) => Self::SelectAttackerSubmerge(
                ruleset
                    .resolve_stacks(stacks)
                    .map_err(resolve_catalog_err)?,
            ),
            PhaseActionIds::SelectDefenderSubmerge(stacks) => Self::SelectDefenderSubmerge(
                ruleset
                    .resolve_stacks(stacks)
                    .map_err(resolve_catalog_err)?,
            ),
            PhaseActionIds::SelectAaaCasualties(stacks) => Self::SelectAaaCasualties(
                ruleset
                    .resolve_stacks(stacks)
                    .map_err(resolve_catalog_err)?,
            ),
            PhaseActionIds::SelectDefenderFirstStrikeCasualties(stacks) => {
                Self::SelectDefenderFirstStrikeCasualties(
                    ruleset
                        .resolve_stacks(stacks)
                        .map_err(resolve_catalog_err)?,
                )
            }
            PhaseActionIds::SelectAttackerFirstStrikeCasualties(stacks) => {
                Self::SelectAttackerFirstStrikeCasualties(
                    ruleset
                        .resolve_stacks(stacks)
                        .map_err(resolve_catalog_err)?,
                )
            }
            PhaseActionIds::SelectDefenderCasualties(stacks) => Self::SelectDefenderCasualties(
                ruleset
                    .resolve_stacks(stacks)
                    .map_err(resolve_catalog_err)?,
            ),
            PhaseActionIds::AttackerCombatDecision { casualties, order } => {
                Self::AttackerCombatDecision {
                    casualties: ruleset
                        .resolve_stacks(casualties)
                        .map_err(resolve_catalog_err)?,
                    order: AttackOrder::resolve(ruleset, order)?,
                }
            }
            PhaseActionIds::NoncombatMove(movement) => {
                Self::NoncombatMove(UnitMovement::resolve(ruleset, movement)?)
            }
            PhaseActionIds::Mobilization(action) => {
                Self::Mobilization(MobilizationAction::resolve(ruleset, action)?)
            }
        })
    }
}

fn resolve_catalog_err(err: crate::ruleset::ValidateError) -> NextPhaseError {
    match err {
        crate::ruleset::ValidateError::UnknownPower(id) => NextPhaseError::UnknownPower(id),
        crate::ruleset::ValidateError::UnknownUnit(id) => NextPhaseError::UnknownUnit(id),
        crate::ruleset::ValidateError::UnknownTerritory(id) => NextPhaseError::UnknownTerritory(id),
        other => unreachable!("unexpected catalog lookup error: {other}"),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NextPhaseError {
    WrongPhase {
        expected: TurnPhase,
        got: TurnPhase,
    },
    UnknownUnit(UnitId),
    CostOverflow {
        unit: Unit,
        count: u16,
    },
    InsufficientIpc {
        need: u16,
        have: u16,
    },
    UnknownTerritory(TerritoryId),
    DomainMismatch {
        unit: Unit,
        territory: Territory,
    },
    UnownedPlacement(TerritoryId),
    PurchaseMismatch,
    InsufficientUnits {
        territory: TerritoryId,
        unit: UnitId,
        need: u16,
        have: u16,
    },
    InvalidPath,
    NotAdjacent {
        from: TerritoryId,
        to: TerritoryId,
    },
    ExceedsMovement {
        unit_move: UnitMoveIds,
        movement_limit: u8,
    },
    NonGenericStack,
    UnitCountOverflow,
    PathTooLong(UnitMoveIds),
    NotContested(TerritoryId),
    AmphibiousMustResolveFirst {
        territory: TerritoryId,
        kind: BattleKind,
    },
    UnknownPower(PowerId),
    NoActiveBattle,
    BadCasualties,
    InvalidSubmerge,
    InvalidRetreat(TerritoryId),
}

impl fmt::Display for NextPhaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongPhase { expected, got } => {
                write!(f, "wrong phase action: expected {expected:?}, got {got:?}")
            }
            Self::UnknownUnit(id) => write!(f, "unknown unit type `{id}`"),
            Self::CostOverflow { unit, count } => {
                write!(
                    f,
                    "cost overflow for unit `{0}`: {count}. Total cost for units is too high",
                    unit.name
                )
            }
            Self::InsufficientIpc { need, have } => {
                write!(f, "insufficient IPC: need {need}, have {have}")
            }
            Self::UnknownTerritory(id) => write!(f, "unknown territory `{id}`"),
            Self::DomainMismatch { unit, territory } => write!(
                f,
                "unit `{0}` cannot occupy territory `{1}` due to domain mismatch",
                unit.name,
                territory.name()
            ),
            Self::UnownedPlacement(id) => {
                write!(f, "cannot place on unowned or foreign territory `{id}`")
            }
            Self::PurchaseMismatch => {
                write!(f, "placements do not match pending purchases")
            }
            Self::InsufficientUnits {
                territory,
                unit,
                need,
                have,
            } => write!(
                f,
                "insufficient `{unit}` in `{territory}`: need {need}, have {have}"
            ),
            Self::InvalidPath => write!(f, "invalid movement path"),
            Self::NotAdjacent { from, to } => {
                write!(f, "territories `{from}` and `{to}` are not adjacent")
            }
            Self::ExceedsMovement {
                unit_move,
                movement_limit,
            } => write!(
                f,
                "unit `{0}` path has {1} hops but movement limit is {movement_limit}",
                unit_move.unit,
                unit_move.path.len() - 1
            ),
            Self::NonGenericStack => {
                write!(f, "only generic stacks can move in this phase")
            }
            Self::UnitCountOverflow => write!(f, "unit stack count overflow"),
            Self::PathTooLong(unit_move) => write!(
                f,
                "movement path of length {1} is too long for unit `{0}`",
                unit_move.unit,
                unit_move.path.len() - 1
            ),
            Self::NotContested(territory) => {
                write!(f, "territory `{territory}` is not a pending battle")
            }
            Self::AmphibiousMustResolveFirst { territory, kind } => write!(
                f,
                "cannot resolve {kind:?} battle in `{territory}` while amphibious assaults remain"
            ),
            Self::UnknownPower(id) => write!(f, "unknown power `{id}`"),
            Self::NoActiveBattle => write!(f, "no active battle"),
            Self::BadCasualties => write!(f, "invalid casualty selection"),
            Self::InvalidSubmerge => write!(f, "invalid submerge selection"),
            Self::InvalidRetreat(territory) => {
                write!(f, "invalid retreat destination `{territory}`")
            }
        }
    }
}

impl std::error::Error for NextPhaseError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_action_maps_to_turn_phase() {
        assert_eq!(
            PhaseActionIds::Purchase(PurchaseActionIds::default()).phase(),
            TurnPhase::Purchase
        );
        assert_eq!(
            PhaseActionIds::CombatMove(UnitMovementIds::default()).phase(),
            TurnPhase::CombatMove
        );
        assert_eq!(
            PhaseActionIds::ResolveCombat(TerritoryId::new(0)).phase(),
            TurnPhase::CombatSelectBattle
        );
        assert_eq!(
            PhaseActionIds::SelectAttackerSubmerge(UnitStacksIds::new()).phase(),
            TurnPhase::CombatAttackerSubmerge
        );
        assert_eq!(
            PhaseActionIds::SelectDefenderSubmerge(UnitStacksIds::new()).phase(),
            TurnPhase::CombatDefenderSubmerge
        );
        assert_eq!(
            PhaseActionIds::SelectAaaCasualties(UnitStacksIds::new()).phase(),
            TurnPhase::CombatAaaCasualties
        );
        assert_eq!(
            PhaseActionIds::SelectDefenderFirstStrikeCasualties(UnitStacksIds::new()).phase(),
            TurnPhase::CombatDefenderFirstStrikeCasualties
        );
        assert_eq!(
            PhaseActionIds::SelectAttackerFirstStrikeCasualties(UnitStacksIds::new()).phase(),
            TurnPhase::CombatAttackerFirstStrikeCasualties
        );
        assert_eq!(
            PhaseActionIds::SelectDefenderCasualties(UnitStacksIds::new()).phase(),
            TurnPhase::CombatDefenderCasualties
        );
        assert_eq!(
            PhaseActionIds::AttackerCombatDecision {
                casualties: UnitStacksIds::new(),
                order: AttackOrderIds::Press,
            }
            .phase(),
            TurnPhase::CombatAttackerDecision
        );
        assert_eq!(
            PhaseActionIds::NoncombatMove(UnitMovementIds::default()).phase(),
            TurnPhase::NoncombatMove
        );
        assert_eq!(
            PhaseActionIds::Mobilization(MobilizationActionIds::default()).phase(),
            TurnPhase::Mobilization
        );
    }

    #[test]
    fn amphibious_must_resolve_before_regular_and_strategic_bombing() {
        let pending = vec![
            PendingBattle::new(0u16, BattleKind::Amphibious),
            PendingBattle::new(1u16, BattleKind::Regular),
            PendingBattle::new(2u16, BattleKind::StrategicBombing),
        ];
        assert!(check_battle_order(&pending, &pending[0]).is_ok());
        assert_eq!(
            check_battle_order(&pending, &pending[1]).unwrap_err(),
            NextPhaseError::AmphibiousMustResolveFirst {
                territory: TerritoryId::new(1),
                kind: BattleKind::Regular,
            }
        );
        assert_eq!(
            check_battle_order(&pending, &pending[2]).unwrap_err(),
            NextPhaseError::AmphibiousMustResolveFirst {
                territory: TerritoryId::new(2),
                kind: BattleKind::StrategicBombing,
            }
        );
    }

    #[test]
    fn strategic_bombing_allowed_when_no_amphibious_pending() {
        let pending = vec![
            PendingBattle::new(1u16, BattleKind::Regular),
            PendingBattle::new(2u16, BattleKind::StrategicBombing),
        ];
        assert!(check_battle_order(&pending, &pending[0]).is_ok());
        assert!(check_battle_order(&pending, &pending[1]).is_ok());
    }
}
