use crate::domain::catalog::AllianceId;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize)]
pub enum TurnPhase {
    Purchase,
    CombatMove,
    /// Defenders commit fighters as SBR interceptors after Combat Move (optional escorts rule).
    CommitInterceptors,
    CombatSelectBattle,
    /// Attacker assigns shore-bombardment firers for the land step of an amphibious assault
    /// (Conduct Combat step 2), before opening-fire rolls.
    CombatSelectBombardment,
    /// Defender assigns land casualties from attacker shore-bombardment opening fire (before AAA
    /// and before round 1 combat). Reached after a successful `SelectBombardment` that scored hits.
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
    /// Defender assigns interceptor casualties during an SBR air duel.
    StrategicBombingDefenderCasualties,
    /// Attacker assigns escort/bomber casualties during an SBR air duel.
    StrategicBombingAttackerCasualties,
    /// Attacker assigns bomber casualties from facility AA during an SBR.
    StrategicBombingAaaCasualties,
    /// Defending fighters stranded after combat (carrier destroyed, or SBR interceptors whose home
    /// was captured) take their one-space landing before the active player's Noncombat Move.
    /// [`GameState::acting_power`](crate::domain::state::GameState::acting_power) is the owner of
    /// the fighters currently landing — not [`current_power`](crate::domain::state::GameState::current_power).
    StrandedAircraftLanding,
    NoncombatMove,
    Mobilization,
    /// Terminal phase: an alliance has won. No further phase actions are legal.
    GameOver {
        victor: AllianceId,
    },
}
