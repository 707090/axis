use std::collections::BTreeMap;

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
    pub placements: BTreeMap<TerritoryId, UnitStacksIds>,
}

impl MobilizationActionIds {
    pub fn new(placements: BTreeMap<TerritoryId, UnitStacksIds>) -> Self {
        Self { placements }
    }
}

/// Wire/history form of an attacker combat decision order.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind")]
pub enum AttackOrderIds {
    #[serde(rename = "Press")]
    Press,
    #[serde(rename = "Retreat")]
    Retreat { territory: TerritoryId },
}

/// Wire/history form of a phase action (catalog IDs only).
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind")]
pub enum PhaseActionIds {
    #[serde(rename = "Purchase")]
    Purchase(PurchaseActionIds),
    #[serde(rename = "CombatMove")]
    CombatMove(UnitMovementIds),
    #[serde(rename = "ResolveCombat")]
    ResolveCombat {
        #[serde(rename = "ResolveCombat")]
        territory: TerritoryId,
    },
    #[serde(rename = "SelectAaaCasualties")]
    SelectAaaCasualties {
        #[serde(rename = "SelectAaaCasualties")]
        stacks: UnitStacksIds,
    },
    #[serde(rename = "SelectAttackerSubmerge")]
    SelectAttackerSubmerge {
        #[serde(rename = "SelectAttackerSubmerge")]
        stacks: UnitStacksIds,
    },
    #[serde(rename = "SelectDefenderSubmerge")]
    SelectDefenderSubmerge {
        #[serde(rename = "SelectDefenderSubmerge")]
        stacks: UnitStacksIds,
    },
    #[serde(rename = "SelectDefenderFirstStrikeCasualties")]
    SelectDefenderFirstStrikeCasualties {
        #[serde(rename = "SelectDefenderFirstStrikeCasualties")]
        stacks: UnitStacksIds,
    },
    #[serde(rename = "SelectAttackerFirstStrikeCasualties")]
    SelectAttackerFirstStrikeCasualties {
        #[serde(rename = "SelectAttackerFirstStrikeCasualties")]
        stacks: UnitStacksIds,
    },
    #[serde(rename = "SelectDefenderCasualties")]
    SelectDefenderCasualties {
        #[serde(rename = "SelectDefenderCasualties")]
        stacks: UnitStacksIds,
    },
    #[serde(rename = "AttackerCombatDecision")]
    AttackerCombatDecision {
        casualties: UnitStacksIds,
        order: AttackOrderIds,
    },
    #[serde(rename = "NoncombatMove")]
    NoncombatMove(UnitMovementIds),
    #[serde(rename = "Mobilization")]
    Mobilization(MobilizationActionIds),
}

impl PhaseActionIds {
    pub fn phase(&self) -> TurnPhase {
        match self {
            Self::Purchase(_) => TurnPhase::Purchase,
            Self::CombatMove(_) => TurnPhase::CombatMove,
            Self::ResolveCombat { .. } => TurnPhase::CombatSelectBattle,
            Self::SelectAaaCasualties { .. } => TurnPhase::CombatAaaCasualties,
            Self::SelectAttackerSubmerge { .. } => TurnPhase::CombatAttackerSubmerge,
            Self::SelectDefenderSubmerge { .. } => TurnPhase::CombatDefenderSubmerge,
            Self::SelectDefenderFirstStrikeCasualties { .. } => {
                TurnPhase::CombatDefenderFirstStrikeCasualties
            }
            Self::SelectAttackerFirstStrikeCasualties { .. } => {
                TurnPhase::CombatAttackerFirstStrikeCasualties
            }
            Self::SelectDefenderCasualties { .. } => TurnPhase::CombatDefenderCasualties,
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
    fn phase_action_ids_phase_matches_variant() {
        assert_eq!(
            PhaseActionIds::Purchase(PurchaseActionIds::default()).phase(),
            TurnPhase::Purchase
        );
        assert_eq!(
            PhaseActionIds::CombatMove(UnitMovementIds::default()).phase(),
            TurnPhase::CombatMove
        );
        assert_eq!(
            PhaseActionIds::ResolveCombat {
                territory: TerritoryId::new(0)
            }
            .phase(),
            TurnPhase::CombatSelectBattle
        );
        assert_eq!(
            PhaseActionIds::SelectAaaCasualties {
                stacks: UnitStacksIds::default()
            }
            .phase(),
            TurnPhase::CombatAaaCasualties
        );
        assert_eq!(
            PhaseActionIds::SelectAttackerSubmerge {
                stacks: UnitStacksIds::default()
            }
            .phase(),
            TurnPhase::CombatAttackerSubmerge
        );
        assert_eq!(
            PhaseActionIds::SelectDefenderSubmerge {
                stacks: UnitStacksIds::default()
            }
            .phase(),
            TurnPhase::CombatDefenderSubmerge
        );
        assert_eq!(
            PhaseActionIds::SelectDefenderFirstStrikeCasualties {
                stacks: UnitStacksIds::default()
            }
            .phase(),
            TurnPhase::CombatDefenderFirstStrikeCasualties
        );
        assert_eq!(
            PhaseActionIds::SelectAttackerFirstStrikeCasualties {
                stacks: UnitStacksIds::default()
            }
            .phase(),
            TurnPhase::CombatAttackerFirstStrikeCasualties
        );
        assert_eq!(
            PhaseActionIds::SelectDefenderCasualties {
                stacks: UnitStacksIds::default()
            }
            .phase(),
            TurnPhase::CombatDefenderCasualties
        );
        assert_eq!(
            PhaseActionIds::AttackerCombatDecision {
                casualties: UnitStacksIds::default(),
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
            TurnPhase::Mobilization,
        );
    }
}
