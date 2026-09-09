use crate::domain::catalog::TerritoryId;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize)]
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
    /// Attacker assigns general-combat casualties (before press/retreat when both sides remain).
    CombatAttackerCasualties,
    /// Attacker chooses press or retreat after casualties; only reached while both sides remain.
    CombatAttackerDecision,
    NoncombatMove,
    Mobilization,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize)]
pub enum BattleKind {
    Amphibious,
    StrategicBombing,
    Regular,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize)]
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
