use crate::domain::catalog::TerritoryId;

use super::error::NextPhaseError;

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum TurnPhase {
    Purchase,
    CombatMove,
    CombatSelectBattle,
    /// Attacker assigns air casualties from defending AAA opening fire (before round 1 combat).
    CombatAaaCasualties,
    CombatAttackerSubmerge,
    CombatDefenderSubmerge,
    CombatDefenderFirstStrikeCasualties,
    CombatAttackerFirstStrikeCasualties,
    CombatDefenderCasualties,
    CombatAttackerDecision,
    NoncombatMove,
    Mobilization,
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum BattleKind {
    Amphibious,
    StrategicBombing,
    Regular,
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize,
)]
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

/// Strategic bombing raids, then amphibious assaults, then regular battles.
pub fn check_battle_order(
    pending: &[PendingBattle],
    chosen: &PendingBattle,
) -> Result<(), NextPhaseError> {
    let sbr_pending = pending
        .iter()
        .any(|b| b.kind == BattleKind::StrategicBombing);
    if sbr_pending && chosen.kind != BattleKind::StrategicBombing {
        return Err(NextPhaseError::SbrMustResolveFirst {
            territory: chosen.territory,
            kind: chosen.kind,
        });
    }
    if chosen.kind != BattleKind::StrategicBombing {
        let amphibious_pending = pending.iter().any(|b| b.kind == BattleKind::Amphibious);
        if amphibious_pending && chosen.kind != BattleKind::Amphibious {
            return Err(NextPhaseError::AmphibiousMustResolveFirst {
                territory: chosen.territory,
                kind: chosen.kind,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::catalog::TerritoryId;

    #[test]
    fn sbr_must_resolve_before_amphibious_and_regular() {
        let pending = vec![
            PendingBattle::new(0u16, BattleKind::StrategicBombing),
            PendingBattle::new(1u16, BattleKind::Amphibious),
            PendingBattle::new(2u16, BattleKind::Regular),
        ];
        assert!(check_battle_order(&pending, &pending[0]).is_ok());
        assert_eq!(
            check_battle_order(&pending, &pending[1]).unwrap_err(),
            NextPhaseError::SbrMustResolveFirst {
                territory: TerritoryId::new(1),
                kind: BattleKind::Amphibious,
            }
        );
        assert_eq!(
            check_battle_order(&pending, &pending[2]).unwrap_err(),
            NextPhaseError::SbrMustResolveFirst {
                territory: TerritoryId::new(2),
                kind: BattleKind::Regular,
            }
        );
    }

    #[test]
    fn amphibious_must_resolve_before_regular_when_no_sbr_pending() {
        let pending = vec![
            PendingBattle::new(1u16, BattleKind::Amphibious),
            PendingBattle::new(2u16, BattleKind::Regular),
        ];
        assert!(check_battle_order(&pending, &pending[0]).is_ok());
        assert_eq!(
            check_battle_order(&pending, &pending[1]).unwrap_err(),
            NextPhaseError::AmphibiousMustResolveFirst {
                territory: TerritoryId::new(2),
                kind: BattleKind::Regular,
            }
        );
    }

    #[test]
    fn regular_allowed_when_no_sbr_or_amphibious_pending() {
        let pending = vec![PendingBattle::new(1u16, BattleKind::Regular)];
        assert!(check_battle_order(&pending, &pending[0]).is_ok());
    }
}
