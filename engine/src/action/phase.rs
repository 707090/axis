use std::fmt;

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

/// Combat resolve priority is variant declaration order (derived [`Ord`]): strategic bombing,
/// then amphibious, then regular.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize)]
pub enum BattleKind {
    StrategicBombing,
    Amphibious,
    Regular,
}

impl fmt::Display for BattleKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::StrategicBombing => "strategic bombing raids",
            Self::Amphibious => "amphibious assaults",
            Self::Regular => "regular battles",
        })
    }
}
