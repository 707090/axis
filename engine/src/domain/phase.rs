use crate::domain::catalog::{AllianceId, PowerId};
use crate::domain::stack::BattleSide;

/// Casualty step within an active strategic bombing raid (wire / `TurnPhase` context).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize, o2o::o2o)]
#[map(crate::domain::api::openapi_gen::SbrRaidStep)]
pub enum SbrRaidStep {
    /// Attacker air fire scored hits; defender assigns interceptor casualties.
    DefenderCasualties,
    /// Interceptor return fire scored hits; attacker assigns escort/bomber casualties.
    AttackerCasualties,
    /// Facility AA scored hits; attacker assigns bomber casualties.
    FacilityAaaCasualties,
}

/// Step within an active in-battle combat nest (wire / `TurnPhase` context).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize)]
pub enum CombatStep {
    /// Attacker assigns shore-bombardment firers for the land step of an amphibious assault
    /// (Conduct Combat step 2), before opening-fire rolls.
    SelectBombardment,
    /// Defender assigns land casualties from attacker shore-bombardment opening fire (before AAA
    /// and before round 1 combat). Reached after a successful `SelectBombardment` that scored hits.
    BombardCasualties,
    /// Attacker assigns air casualties from defending AAA opening fire (before round 1 combat).
    AaaCasualties,
    /// Submersible submerge pause for `battleside` (attacker then defender before first strike).
    Submerge { battleside: BattleSide },
    /// Casualty assignment for `battleside`; `firststrike` distinguishes opening first-strike from
    /// general-combat casualties.
    Casualties { battleside: BattleSide, firststrike: bool },
    /// Attacker chooses press or retreat after casualties; only reached while both sides remain.
    AttackerDecision,
}

/// Step within an active Research nest (wire / `TurnPhase` context).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize, o2o::o2o)]
#[map(crate::domain::api::openapi_gen::ResearchStep)]
pub enum ResearchStep {
    /// Active power buys research dice (or skips with zero dice).
    BuyDice,
    /// Active power chooses a breakthrough chart after a successful research roll.
    SelectChart,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize)]
pub enum TurnPhase {
    /// Research & Development before Purchase when the optional rule is enabled.
    Research {
        step: ResearchStep,
    },
    Purchase,
    CombatMove,
    /// Defender `power` commits fighters as SBR interceptors after Combat Move (optional escorts rule).
    CommitInterceptors {
        power: PowerId,
    },
    CombatSelectBattle,
    /// Active in-battle combat nest at the given step.
    Combat {
        step: CombatStep,
    },
    /// Active strategic bombing raid at the given casualty step.
    StrategicBombing {
        step: SbrRaidStep,
    },
    /// Defending fighters stranded after combat (carrier destroyed, or SBR interceptors whose home
    /// was captured) take their one-space landing before the active player's Noncombat Move.
    /// `power` is the owner currently landing — not [`current_power`](crate::domain::state::GameState::current_power).
    StrandedAircraftLanding {
        power: PowerId,
    },
    NoncombatMove,
    Mobilization,
    /// Terminal phase: an alliance has won. No further phase actions are legal.
    GameOver {
        victor: AllianceId,
    },
}
