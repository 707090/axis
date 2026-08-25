#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum TurnPhase {
    Purchase,
    CombatMove,
    ConductCombat,
    NoncombatMove,
    Mobilization,
}

impl TurnPhase {
    pub fn next(self) -> Self {
        match self {
            Self::Purchase => Self::CombatMove,
            Self::CombatMove => Self::ConductCombat,
            Self::ConductCombat => Self::NoncombatMove,
            Self::NoncombatMove => Self::Mobilization,
            Self::Mobilization => Self::Purchase,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_through_five_phases() {
        let mut phase = TurnPhase::Purchase;
        assert_eq!(phase.next(), TurnPhase::CombatMove);
        phase = phase.next();
        assert_eq!(phase.next(), TurnPhase::ConductCombat);
        phase = phase.next();
        assert_eq!(phase.next(), TurnPhase::NoncombatMove);
        phase = phase.next();
        assert_eq!(phase.next(), TurnPhase::Mobilization);
        phase = phase.next();
        assert_eq!(phase.next(), TurnPhase::Purchase);
    }
}
