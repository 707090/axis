use crate::domain::catalog::TerritoryId;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize)]
pub enum TurnPhase {
    Purchase,
    CombatMove,
    CombatSelectBattle,
    /// Defender assigns land casualties from attacker shore-bombardment opening fire (before AAA
    /// and before round 1 combat) — only for a Regular land battle that was the target of a
    /// combat-unload edge this turn, and only once (round 1). See `domain::combat::bombard_can_fire`.
    CombatBombardCasualties,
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
    /// No dice / casualty UI — empty or AAA-only land takeover, transport-only sea, or
    /// amphibious with clear seas and trivial land. Engine auto-resolves when resolvable.
    pub trivial: bool,
}

impl PendingBattle {
    pub fn new(territory: impl Into<TerritoryId>, kind: BattleKind) -> Self {
        Self {
            territory: territory.into(),
            kind,
            trivial: false,
        }
    }

    pub fn trivial(territory: impl Into<TerritoryId>, kind: BattleKind) -> Self {
        Self {
            territory: territory.into(),
            kind,
            trivial: true,
        }
    }
}
