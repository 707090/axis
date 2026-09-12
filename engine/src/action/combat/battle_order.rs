use crate::action::phase::{BattleKind, PendingBattle};

use super::CombatError;

/// Strategic bombing raids, then amphibious assaults, then regular battles.
pub fn check_battle_order(pending: &[PendingBattle<'_>], chosen: &PendingBattle<'_>) -> Result<(), CombatError> {
    let sbr_pending = pending.iter().any(|b| b.kind == BattleKind::StrategicBombing);
    if sbr_pending && chosen.kind != BattleKind::StrategicBombing {
        return Err(CombatError::SbrMustResolveFirst {
            territory: chosen.territory.id,
            kind: chosen.kind,
        });
    }
    if chosen.kind != BattleKind::StrategicBombing {
        let amphibious_pending = pending.iter().any(|b| b.kind == BattleKind::Amphibious);
        if amphibious_pending && chosen.kind != BattleKind::Amphibious {
            return Err(CombatError::AmphibiousMustResolveFirst {
                territory: chosen.territory.id,
                kind: chosen.kind,
            });
        }
    }
    Ok(())
}

/// Pending battles that may be resolved now (same membership set action validation uses).
pub fn resolvable_battles<'a>(pending: &[PendingBattle<'a>]) -> Vec<PendingBattle<'a>> {
    pending.iter().copied().filter(|battle| check_battle_order(pending, battle).is_ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::NextPhaseError;
    use crate::domain::api::openapi_gen::{Territory, TerritoryKind};
    use crate::domain::catalog::{TerritoryDef, TerritoryId};

    fn land(id: u16) -> TerritoryDef<'static> {
        crate::test_support::stub_land_territory(id)
    }

    #[test]
    fn sbr_must_resolve_before_amphibious_and_regular() {
        let pending = vec![
            PendingBattle::new(land(0), BattleKind::StrategicBombing),
            PendingBattle::new(land(1), BattleKind::Amphibious),
            PendingBattle::new(land(2), BattleKind::Regular),
        ];
        assert!(check_battle_order(&pending, &pending[0]).is_ok());
        assert_eq!(
            check_battle_order(&pending, &pending[1]).unwrap_err(),
            CombatError::SbrMustResolveFirst {
                territory: TerritoryId::new(1),
                kind: BattleKind::Amphibious,
            }
        );
        assert_eq!(
            check_battle_order(&pending, &pending[2]).unwrap_err(),
            CombatError::SbrMustResolveFirst {
                territory: TerritoryId::new(2),
                kind: BattleKind::Regular,
            }
        );
    }

    #[test]
    fn amphibious_must_resolve_before_regular_when_no_sbr_pending() {
        let pending = vec![
            PendingBattle::new(land(1), BattleKind::Amphibious),
            PendingBattle::new(land(2), BattleKind::Regular),
        ];
        assert!(check_battle_order(&pending, &pending[0]).is_ok());
        assert_eq!(
            check_battle_order(&pending, &pending[1]).unwrap_err(),
            CombatError::AmphibiousMustResolveFirst {
                territory: TerritoryId::new(2),
                kind: BattleKind::Regular,
            }
        );
    }

    #[test]
    fn regular_allowed_when_no_sbr_or_amphibious_pending() {
        let pending = vec![PendingBattle::new(land(1), BattleKind::Regular)];
        assert!(check_battle_order(&pending, &pending[0]).is_ok());
    }

    #[test]
    fn resolvable_battles_filters_by_order() {
        let pending = vec![
            PendingBattle::new(land(0), BattleKind::StrategicBombing),
            PendingBattle::new(land(1), BattleKind::Amphibious),
            PendingBattle::new(land(2), BattleKind::Regular),
        ];
        assert_eq!(resolvable_battles(&pending), vec![PendingBattle::new(land(0), BattleKind::StrategicBombing)]);

        let pending = vec![
            PendingBattle::new(land(1), BattleKind::Amphibious),
            PendingBattle::new(land(2), BattleKind::Regular),
        ];
        assert_eq!(resolvable_battles(&pending), vec![PendingBattle::new(land(1), BattleKind::Amphibious)]);
    }

    #[test]
    fn maps_to_next_phase_error() {
        let _pending = vec![PendingBattle::new(land(1), BattleKind::Regular)];
        let err = NextPhaseError::from(CombatError::NotContested(TerritoryId::new(0)));
        assert!(matches!(err, NextPhaseError::Combat(CombatError::NotContested(_))));
    }
}
