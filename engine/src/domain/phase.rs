use crate::domain::api::openapi_gen::{
    CombatStep as ApiCombatStep, CombatStepAaaCasualties, CombatStepAttackerDecision, CombatStepBombardCasualties, CombatStepCasualties,
    CombatStepSelectBombardment, CombatStepSubmerge, GameOverReason as ApiGameOverReason, GameOverReasonResignation, GameOverReasonVictory,
    ResearchStep as ApiResearchStep, SbrRaidStep as ApiSbrRaidStep, TurnPhase as ApiTurnPhase, TurnPhaseCombat, TurnPhaseCombatMove,
    TurnPhaseCombatSelectBattle, TurnPhaseCommitInterceptors, TurnPhaseGameOver, TurnPhaseMobilization, TurnPhaseNoncombatMove, TurnPhasePurchase,
    TurnPhaseResearch, TurnPhaseSelectRocketTarget, TurnPhaseStrandedAircraftLanding, TurnPhaseStrategicBombing,
};
use crate::domain::catalog::{AllianceId, PowerId};
use crate::domain::stack::BattleSide;

/// Why a game reached [`TurnPhase::GameOver`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize, o2o::o2o)]
#[from_owned(ApiGameOverReason)]
#[owned_into(ApiGameOverReason)]
pub enum GameOverReason {
    /// `alliance` met its victory goals.
    #[pattern(ApiGameOverReason::GameOverReasonVictory(GameOverReasonVictory { alliance, .. }))]
    #[into(ApiGameOverReason::GameOverReasonVictory(GameOverReasonVictory { alliance: alliance.get() }))]
    Victory {
        #[from(AllianceId::new(alliance))]
        alliance: AllianceId,
    },
    /// `alliance` resigned (counts as a win for every other alliance once multi-alliance scoring exists).
    #[pattern(ApiGameOverReason::GameOverReasonResignation(GameOverReasonResignation { alliance, .. }))]
    #[into(ApiGameOverReason::GameOverReasonResignation(GameOverReasonResignation { alliance: alliance.get() }))]
    Resignation {
        #[from(AllianceId::new(alliance))]
        alliance: AllianceId,
    },
}

/// Casualty step within an active strategic bombing raid (wire / `TurnPhase` context).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize, o2o::o2o)]
#[map(ApiSbrRaidStep)]
pub enum SbrRaidStep {
    /// Attacker air fire scored hits; defender assigns interceptor casualties.
    DefenderCasualties,
    /// Interceptor return fire scored hits; attacker assigns escort/bomber casualties.
    AttackerCasualties,
    /// Facility AA scored hits; attacker assigns bomber casualties.
    FacilityAaaCasualties,
}

/// Step within an active in-battle combat nest (wire / `TurnPhase` context).
///
/// Every wire variant is its own kind-tagged object now (even the dataless ones), but each
/// still wraps its own empty struct as a single tuple field (e.g.
/// `CombatStepSelectBombardment(CombatStepSelectBombardment)`), so this side's bare unit
/// variants still need an explicit pattern/construction rather than a plain `#[map(...)]`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize, o2o::o2o)]
#[from_owned(ApiCombatStep)]
#[owned_into(ApiCombatStep)]
pub enum CombatStep {
    /// Attacker assigns shore-bombardment firers for the land step of an amphibious assault
    /// (Conduct Combat step 2), before opening-fire rolls.
    #[pattern(ApiCombatStep::CombatStepSelectBombardment(_))]
    #[into(ApiCombatStep::CombatStepSelectBombardment(CombatStepSelectBombardment {}))]
    SelectBombardment,
    /// Defender assigns land casualties from attacker shore-bombardment opening fire (before AAA
    /// and before round 1 combat). Reached after a successful `SelectBombardment` that scored hits.
    #[pattern(ApiCombatStep::CombatStepBombardCasualties(_))]
    #[into(ApiCombatStep::CombatStepBombardCasualties(CombatStepBombardCasualties {}))]
    BombardCasualties,
    /// Attacker assigns air casualties from defending AAA opening fire (before round 1 combat).
    #[pattern(ApiCombatStep::CombatStepAaaCasualties(_))]
    #[into(ApiCombatStep::CombatStepAaaCasualties(CombatStepAaaCasualties {}))]
    AaaCasualties,
    /// Submersible submerge pause for `battleside` (attacker then defender before first strike).
    #[pattern(ApiCombatStep::CombatStepSubmerge(CombatStepSubmerge { battleside, .. }))]
    #[into(ApiCombatStep::CombatStepSubmerge(CombatStepSubmerge {
        battleside: battleside.into(),
    }))]
    Submerge {
        #[from(battleside.into())]
        battleside: BattleSide,
    },
    /// Casualty assignment for `battleside`; `firststrike` distinguishes opening first-strike from
    /// general-combat casualties.
    #[pattern(ApiCombatStep::CombatStepCasualties(CombatStepCasualties { battleside, firststrike, .. }))]
    #[into(ApiCombatStep::CombatStepCasualties(CombatStepCasualties {
        battleside: battleside.into(),
        firststrike,
    }))]
    Casualties {
        #[from(battleside.into())]
        battleside: BattleSide,
        firststrike: bool,
    },
    /// Attacker chooses press or retreat after casualties; only reached while both sides remain.
    #[pattern(ApiCombatStep::CombatStepAttackerDecision(_))]
    #[into(ApiCombatStep::CombatStepAttackerDecision(CombatStepAttackerDecision {}))]
    AttackerDecision,
}

/// Step within an active Research nest (wire / `TurnPhase` context).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize, o2o::o2o)]
#[map(ApiResearchStep)]
pub enum ResearchStep {
    /// Active power buys research dice (or skips with zero dice).
    BuyDice,
    /// Active power chooses a breakthrough chart after a successful research roll.
    SelectChart,
}

/// Same tuple-variant-wrapping-a-named-struct shape as `CombatStep` (every `TurnPhaseX` wire
/// struct is its own kind-tagged type), so the derive follows the same `#[pattern]`/`#[into]`
/// pattern throughout.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize, o2o::o2o)]
#[from_owned(ApiTurnPhase)]
#[owned_into(ApiTurnPhase)]
pub enum TurnPhase {
    /// Research & Development before Purchase when the optional rule is enabled.
    #[pattern(ApiTurnPhase::TurnPhaseResearch(TurnPhaseResearch { step, .. }))]
    #[into(ApiTurnPhase::TurnPhaseResearch(TurnPhaseResearch { step: step.into() }))]
    Research {
        #[from(step.into())]
        step: ResearchStep,
    },
    #[pattern(ApiTurnPhase::TurnPhasePurchase(_))]
    #[into(ApiTurnPhase::TurnPhasePurchase(TurnPhasePurchase {}))]
    Purchase,
    #[pattern(ApiTurnPhase::TurnPhaseCombatMove(_))]
    #[into(ApiTurnPhase::TurnPhaseCombatMove(TurnPhaseCombatMove {}))]
    CombatMove,
    /// Defender `power` commits fighters as SBR interceptors after Combat Move (optional escorts rule).
    #[pattern(ApiTurnPhase::TurnPhaseCommitInterceptors(TurnPhaseCommitInterceptors { power, .. }))]
    #[into(ApiTurnPhase::TurnPhaseCommitInterceptors(TurnPhaseCommitInterceptors { power: power.get() }))]
    CommitInterceptors {
        #[from(PowerId::new(power))]
        power: PowerId,
    },
    #[pattern(ApiTurnPhase::TurnPhaseCombatSelectBattle(_))]
    #[into(ApiTurnPhase::TurnPhaseCombatSelectBattle(TurnPhaseCombatSelectBattle {}))]
    CombatSelectBattle,
    /// Choose a rocket target (or decline) for the active Rockets battle (airbase in `active_battle`).
    #[pattern(ApiTurnPhase::TurnPhaseSelectRocketTarget(_))]
    #[into(ApiTurnPhase::TurnPhaseSelectRocketTarget(TurnPhaseSelectRocketTarget {}))]
    SelectRocketTarget,
    /// Active in-battle combat nest at the given step.
    #[pattern(ApiTurnPhase::TurnPhaseCombat(TurnPhaseCombat { step, .. }))]
    #[into(ApiTurnPhase::TurnPhaseCombat(TurnPhaseCombat { step: step.into() }))]
    Combat {
        #[from(step.into())]
        step: CombatStep,
    },
    /// Active strategic bombing raid at the given casualty step.
    #[pattern(ApiTurnPhase::TurnPhaseStrategicBombing(TurnPhaseStrategicBombing { step, .. }))]
    #[into(ApiTurnPhase::TurnPhaseStrategicBombing(TurnPhaseStrategicBombing { step: step.into() }))]
    StrategicBombing {
        #[from(step.into())]
        step: SbrRaidStep,
    },
    /// Defending fighters stranded after combat (carrier destroyed, or SBR interceptors whose home
    /// was captured) take their one-space landing before the active player's Noncombat Move.
    /// `power` is the owner currently landing — not [`current_power`](crate::domain::state::GameState::current_power).
    #[pattern(ApiTurnPhase::TurnPhaseStrandedAircraftLanding(TurnPhaseStrandedAircraftLanding { power, .. }))]
    #[into(ApiTurnPhase::TurnPhaseStrandedAircraftLanding(TurnPhaseStrandedAircraftLanding { power: power.get() }))]
    StrandedAircraftLanding {
        #[from(PowerId::new(power))]
        power: PowerId,
    },
    #[pattern(ApiTurnPhase::TurnPhaseNoncombatMove(_))]
    #[into(ApiTurnPhase::TurnPhaseNoncombatMove(TurnPhaseNoncombatMove {}))]
    NoncombatMove,
    #[pattern(ApiTurnPhase::TurnPhaseMobilization(_))]
    #[into(ApiTurnPhase::TurnPhaseMobilization(TurnPhaseMobilization {}))]
    Mobilization,
    /// Terminal phase. No further phase actions are legal.
    #[pattern(ApiTurnPhase::TurnPhaseGameOver(TurnPhaseGameOver { reason, .. }))]
    #[into(ApiTurnPhase::TurnPhaseGameOver(TurnPhaseGameOver { reason: reason.into() }))]
    GameOver {
        #[from(reason.into())]
        reason: GameOverReason,
    },
}

#[cfg(test)]
mod tests {
    use super::{ApiCombatStep, ApiTurnPhase, CombatStep, GameOverReason, TurnPhase};
    use crate::domain::catalog::{AllianceId, PowerId};
    use crate::domain::stack::BattleSide;

    #[test]
    fn combat_step_wire_shape_is_kind_tagged_throughout() {
        let wire: ApiCombatStep = CombatStep::SelectBombardment.into();
        assert_eq!(serde_json::to_string(&wire).unwrap(), r#"{"kind":"SelectBombardment"}"#);
        let wire: ApiCombatStep = CombatStep::Submerge {
            battleside: BattleSide::Attacker,
        }
        .into();
        assert_eq!(serde_json::to_string(&wire).unwrap(), r#"{"kind":"Submerge","battleside":"Attacker"}"#);
        let wire: ApiCombatStep = CombatStep::Casualties {
            battleside: BattleSide::Defender,
            firststrike: true,
        }
        .into();
        assert_eq!(
            serde_json::to_string(&wire).unwrap(),
            r#"{"kind":"Casualties","battleside":"Defender","firststrike":true}"#
        );
    }

    #[test]
    fn turn_phase_wire_round_trips_through_every_variant() {
        let phases = [
            TurnPhase::Research {
                step: super::ResearchStep::BuyDice,
            },
            TurnPhase::Purchase,
            TurnPhase::CombatMove,
            TurnPhase::CommitInterceptors { power: PowerId::new(1) },
            TurnPhase::CombatSelectBattle,
            TurnPhase::SelectRocketTarget,
            TurnPhase::Combat {
                step: CombatStep::AttackerDecision,
            },
            TurnPhase::StrategicBombing {
                step: super::SbrRaidStep::AttackerCasualties,
            },
            TurnPhase::StrandedAircraftLanding { power: PowerId::new(2) },
            TurnPhase::NoncombatMove,
            TurnPhase::Mobilization,
            TurnPhase::GameOver {
                reason: GameOverReason::Victory { alliance: AllianceId::new(3) },
            },
            TurnPhase::GameOver {
                reason: GameOverReason::Resignation { alliance: AllianceId::new(1) },
            },
        ];
        for phase in phases {
            let wire: ApiTurnPhase = phase.into();
            let json = serde_json::to_string(&wire).unwrap();
            let back: ApiTurnPhase = serde_json::from_str(&json).unwrap();
            let round_tripped: TurnPhase = back.into();
            assert_eq!(round_tripped, phase, "round trip through {json}");
        }
    }
}
