use std::fmt;

use crate::ids::{PowerId, TerritoryId, UnitTypeId};
use crate::setup::UnitStacks;
use crate::territory::Territory;
use crate::unit::UnitType;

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
    pub unit_type: UnitTypeId,
    pub count: u16,
}

impl UnitMoveIds {
    pub fn new(
        path: impl IntoIterator<Item = impl Into<TerritoryId>>,
        unit_type: impl Into<UnitTypeId>,
        count: u16,
    ) -> Self {
        Self {
            path: path.into_iter().map(Into::into).collect(),
            unit_type: unit_type.into(),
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
    pub orders: Vec<(UnitTypeId, u16)>,
}

impl PurchaseActionIds {
    pub fn new(orders: Vec<(UnitTypeId, u16)>) -> Self {
        Self { orders }
    }
}

/// Wire/history form of a mobilization phase payload.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MobilizationActionIds {
    pub placements: Vec<(UnitTypeId, TerritoryId, u16)>,
}

impl MobilizationActionIds {
    pub fn new(placements: Vec<(UnitTypeId, TerritoryId, u16)>) -> Self {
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
    SelectAttackerSubmerge(UnitStacks),
    SelectDefenderSubmerge(UnitStacks),
    SelectAaaCasualties(UnitStacks),
    SelectDefenderFirstStrikeCasualties(UnitStacks),
    SelectAttackerFirstStrikeCasualties(UnitStacks),
    SelectDefenderCasualties(UnitStacks),
    AttackerCombatDecision {
        casualties: UnitStacks,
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

// Domain names remain aliases of the ID forms until Step 3 introduces lifetime-resolved types.
pub type UnitMove = UnitMoveIds;
pub type UnitMovement = UnitMovementIds;
pub type PurchaseAction = PurchaseActionIds;
pub type MobilizationAction = MobilizationActionIds;
pub type AttackOrder = AttackOrderIds;
pub type PhaseAction = PhaseActionIds;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NextPhaseError {
    WrongPhase {
        expected: TurnPhase,
        got: TurnPhase,
    },
    UnknownUnitType(UnitTypeId),
    CostOverflow {
        unit: UnitType,
        count: u16,
    },
    InsufficientIpc {
        need: u16,
        have: u16,
    },
    UnknownTerritory(TerritoryId),
    DomainMismatch {
        unit: UnitType,
        territory: Territory,
    },
    UnownedPlacement(TerritoryId),
    PurchaseMismatch,
    InsufficientUnits {
        territory: TerritoryId,
        unit_type: UnitTypeId,
        need: u16,
        have: u16,
    },
    InvalidPath,
    NotAdjacent {
        from: TerritoryId,
        to: TerritoryId,
    },
    ExceedsMovement {
        unit_move: UnitMove,
        movement_limit: u8,
    },
    NonGenericStack,
    UnitCountOverflow,
    PathTooLong(UnitMove),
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
            Self::UnknownUnitType(id) => write!(f, "unknown unit type `{id}`"),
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
                unit_type,
                need,
                have,
            } => write!(
                f,
                "insufficient `{unit_type}` in `{territory}`: need {need}, have {have}"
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
                unit_move.unit_type,
                unit_move.path.len() - 1
            ),
            Self::NonGenericStack => {
                write!(f, "only generic stacks can move in this phase")
            }
            Self::UnitCountOverflow => write!(f, "unit stack count overflow"),
            Self::PathTooLong(unit_move) => write!(
                f,
                "movement path of length {1} is too long for unit `{0}`",
                unit_move.unit_type,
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
            PhaseAction::Purchase(PurchaseAction::default()).phase(),
            TurnPhase::Purchase
        );
        assert_eq!(
            PhaseAction::CombatMove(UnitMovement::default()).phase(),
            TurnPhase::CombatMove
        );
        assert_eq!(
            PhaseAction::ResolveCombat(TerritoryId::new(0)).phase(),
            TurnPhase::CombatSelectBattle
        );
        assert_eq!(
            PhaseAction::SelectAttackerSubmerge(UnitStacks::new()).phase(),
            TurnPhase::CombatAttackerSubmerge
        );
        assert_eq!(
            PhaseAction::SelectDefenderSubmerge(UnitStacks::new()).phase(),
            TurnPhase::CombatDefenderSubmerge
        );
        assert_eq!(
            PhaseAction::SelectAaaCasualties(UnitStacks::new()).phase(),
            TurnPhase::CombatAaaCasualties
        );
        assert_eq!(
            PhaseAction::SelectDefenderFirstStrikeCasualties(UnitStacks::new()).phase(),
            TurnPhase::CombatDefenderFirstStrikeCasualties
        );
        assert_eq!(
            PhaseAction::SelectAttackerFirstStrikeCasualties(UnitStacks::new()).phase(),
            TurnPhase::CombatAttackerFirstStrikeCasualties
        );
        assert_eq!(
            PhaseAction::SelectDefenderCasualties(UnitStacks::new()).phase(),
            TurnPhase::CombatDefenderCasualties
        );
        assert_eq!(
            PhaseAction::AttackerCombatDecision {
                casualties: UnitStacks::new(),
                order: AttackOrder::Press,
            }
            .phase(),
            TurnPhase::CombatAttackerDecision
        );
        assert_eq!(
            PhaseAction::NoncombatMove(UnitMovement::default()).phase(),
            TurnPhase::NoncombatMove
        );
        assert_eq!(
            PhaseAction::Mobilization(MobilizationAction::default()).phase(),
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
