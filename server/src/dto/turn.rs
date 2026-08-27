use crate::ids::{TerritoryId, UnitId};
use crate::action::TurnPhase;
use crate::dto::stack::{UnitMovementIds, UnitStacksIds};

/// Wire/history form of a purchase phase payload.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PurchaseActionIds {
    pub orders: Vec<(UnitId, u16)>,
}

impl PurchaseActionIds {
    pub fn new(orders: Vec<(UnitId, u16)>) -> Self {
        Self { orders }
    }
}

/// Wire/history form of a mobilization phase payload.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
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
#[derive(serde::Serialize, serde::Deserialize)]
pub enum AttackOrderIds {
    Press,
    Retreat(TerritoryId),
}

/// Wire/history form of a phase action (catalog IDs only).
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum PhaseActionIds {
    Purchase(PurchaseActionIds),
    CombatMove(UnitMovementIds),
    ResolveCombat(TerritoryId),
    SelectAaaCasualties(UnitStacksIds),
    SelectAttackerSubmerge(UnitStacksIds),
    SelectDefenderSubmerge(UnitStacksIds),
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
            Self::SelectAaaCasualties(_) => TurnPhase::CombatAaaCasualties,
            Self::SelectAttackerSubmerge(_) => TurnPhase::CombatAttackerSubmerge,
            Self::SelectDefenderSubmerge(_) => TurnPhase::CombatDefenderSubmerge,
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
            PhaseActionIds::SelectAaaCasualties(UnitStacksIds::new()).phase(),
            TurnPhase::CombatAaaCasualties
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
}
