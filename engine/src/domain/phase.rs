use crate::domain::api::openapi_gen::{
    CombatStep as ApiCombatStep, CombatStepAaaCasualties, CombatStepAttackerDecision, CombatStepBombardCasualties, CombatStepCasualties,
    CombatStepSelectBombardment, CombatStepSubmerge, ResearchStep as ApiResearchStep, SbrRaidStep as ApiSbrRaidStep,
};
use crate::domain::catalog::{AllianceId, PowerId};
use crate::domain::stack::BattleSide;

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

#[cfg(test)]
mod tests {
    use super::{ApiCombatStep, CombatStep};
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
}
