use crate::domain::api::openapi_gen::{
    Alliance, CargoLayout, CombatStats, HitConstraint, LandTerritory, Power, SeaTerritory, Structure, StructureAbility, Territory, TerritoryLand, TerritorySea,
    TerritoryTrait, Unit, UnitAbility, UnitAbilityBase, UnitAbilityBombard, UnitAbilityBombardAbility, UnitAbilityCargo, UnitAbilityCargoAbility,
    UnitAbilityImmunity, UnitAbilityImmunityAbility, UnitAbilityStatAdjustment, UnitAbilityStatAdjustmentAbility, UnitAbilityStatAdjustments,
    UnitAbilitySupport, UnitAbilitySupportAbility, UnitAbilitySupportStat, UnitAbilityTag, UnitDomain,
};

impl Alliance {
    pub fn new() -> Self {
        Self {}
    }
}

impl crate::domain::api::openapi_gen::Tech {
    pub fn new() -> Self {
        Self {}
    }
}

impl Power {
    pub fn new(alliance: impl Into<crate::domain::catalog::AllianceId>, starting_ipc: u16) -> Self {
        Self {
            alliance: alliance.into().0,
            starting_ipc,
        }
    }
}

impl Territory {
    pub fn land(ipc_value: u16, original_owner: impl Into<crate::domain::catalog::PowerId>) -> Self {
        Self::TerritoryLand(TerritoryLand {
            land: LandTerritory {
                ipc_value,
                original_owner: Some(original_owner.into().0),
                traits: Vec::new(),
            },
        })
    }

    pub fn land_neutral(ipc_value: u16) -> Self {
        Self::TerritoryLand(TerritoryLand {
            land: LandTerritory {
                ipc_value,
                original_owner: None,
                traits: Vec::new(),
            },
        })
    }

    pub fn sea() -> Self {
        Self::TerritorySea(TerritorySea { sea: SeaTerritory {} })
    }

    pub fn with_trait(mut self, trait_: TerritoryTrait) -> Self {
        if let Self::TerritoryLand(land) = &mut self {
            if !land.land.traits.contains(&trait_) {
                land.land.traits.push(trait_);
            }
        }
        self
    }
}

impl Structure {
    pub fn new(cost: u16, abilities: impl IntoIterator<Item = StructureAbility>) -> Self {
        Self {
            cost,
            abilities: abilities.into_iter().collect(),
        }
    }
}

impl CombatStats {
    /// Base combat/purchase stats; AAA / SBR fields default to 0 (irrelevant for most units).
    pub fn new(attack: u16, defense: u16, movement: u16, cost: u16) -> Self {
        Self {
            attack,
            defense,
            movement,
            cost,
            aaa_fire: 0,
            sbr_attack: 0,
            sbr_defense: 0,
        }
    }

    pub fn with_aaa_fire(mut self, aaa_fire: u16) -> Self {
        self.aaa_fire = aaa_fire;
        self
    }

    pub fn with_sbr_attack(mut self, sbr_attack: u16) -> Self {
        self.sbr_attack = sbr_attack;
        self
    }

    pub fn with_sbr_defense(mut self, sbr_defense: u16) -> Self {
        self.sbr_defense = sbr_defense;
        self
    }
}

impl Unit {
    pub fn new(
        domain: UnitDomain,
        stats: CombatStats,
        hit_constraint: HitConstraint,
        abilities: impl IntoIterator<Item = crate::domain::api::openapi_gen::UnitAbility>,
    ) -> Self {
        Self {
            domain,
            stats,
            hit_constraint,
            abilities: abilities.into_iter().collect(),
        }
    }
}

impl UnitAbility {
    pub fn cargo(layouts: impl Into<Vec<CargoLayout>>) -> Self {
        Self {
            ability: UnitAbilityBase::UnitAbilityCargo(UnitAbilityCargo {
                ability: UnitAbilityCargoAbility::Cargo,
                layouts: layouts.into(),
            }),
            suppressed_by: None,
            requires_tech: None,
        }
    }

    pub fn bombard(attack: u16) -> Self {
        Self {
            ability: UnitAbilityBase::UnitAbilityBombard(UnitAbilityBombard {
                ability: UnitAbilityBombardAbility::Bombard,
                attack,
            }),
            suppressed_by: None,
            requires_tech: None,
        }
    }

    pub fn immunity(from: crate::domain::api::openapi_gen::UnitFilter) -> Self {
        Self {
            ability: UnitAbilityBase::UnitAbilityImmunity(UnitAbilityImmunity {
                ability: UnitAbilityImmunityAbility::Immunity,
                from,
            }),
            suppressed_by: None,
            requires_tech: None,
        }
    }

    pub fn support(stat: UnitAbilitySupportStat, bonus: u16, capacity_per_supporter: u16, targets: crate::domain::api::openapi_gen::UnitFilter) -> Self {
        Self {
            ability: UnitAbilityBase::UnitAbilitySupport(UnitAbilitySupport {
                ability: UnitAbilitySupportAbility::Support,
                stat,
                bonus,
                capacity_per_supporter,
                targets,
            }),
            suppressed_by: None,
            requires_tech: None,
        }
    }

    fn stat_adjustment(stats: UnitAbilityStatAdjustments, requires_tech: u16) -> Self {
        Self {
            ability: UnitAbilityBase::UnitAbilityStatAdjustment(UnitAbilityStatAdjustment {
                ability: UnitAbilityStatAdjustmentAbility::UnitStatAdjustment,
                stats,
            }),
            suppressed_by: None,
            requires_tech: Some(requires_tech),
        }
    }

    pub fn stat_adjustment_attack(delta: i32, requires_tech: u16) -> Self {
        Self::stat_adjustment(
            UnitAbilityStatAdjustments {
                attack: Some(i64::from(delta)),
                defense: None,
                movement: None,
                cost: None,
                aaa_fire: None,
                sbr_attack: None,
                sbr_defense: None,
            },
            requires_tech,
        )
    }

    pub fn stat_adjustment_defense(delta: i32, requires_tech: u16) -> Self {
        Self::stat_adjustment(
            UnitAbilityStatAdjustments {
                attack: None,
                defense: Some(i64::from(delta)),
                movement: None,
                cost: None,
                aaa_fire: None,
                sbr_attack: None,
                sbr_defense: None,
            },
            requires_tech,
        )
    }

    pub fn stat_adjustment_movement(delta: i32, requires_tech: u16) -> Self {
        Self::stat_adjustment(
            UnitAbilityStatAdjustments {
                attack: None,
                defense: None,
                movement: Some(i64::from(delta)),
                cost: None,
                aaa_fire: None,
                sbr_attack: None,
                sbr_defense: None,
            },
            requires_tech,
        )
    }

    pub fn stat_adjustment_cost(delta: i32, requires_tech: u16) -> Self {
        Self::stat_adjustment(
            UnitAbilityStatAdjustments {
                attack: None,
                defense: None,
                movement: None,
                cost: Some(i64::from(delta)),
                aaa_fire: None,
                sbr_attack: None,
                sbr_defense: None,
            },
            requires_tech,
        )
    }

    pub fn stat_adjustment_aaa_fire(delta: i32, requires_tech: u16) -> Self {
        Self::stat_adjustment(
            UnitAbilityStatAdjustments {
                attack: None,
                defense: None,
                movement: None,
                cost: None,
                aaa_fire: Some(i64::from(delta)),
                sbr_attack: None,
                sbr_defense: None,
            },
            requires_tech,
        )
    }

    /// Jet Fighters: +1 general attack and +1/+1 SBR air-duel attack/defense.
    pub fn stat_adjustment_jets(requires_tech: u16) -> Self {
        Self::stat_adjustment(
            UnitAbilityStatAdjustments {
                attack: Some(1),
                defense: None,
                movement: None,
                cost: None,
                aaa_fire: None,
                sbr_attack: Some(1),
                sbr_defense: Some(1),
            },
            requires_tech,
        )
    }

    pub fn suppressed(mut self, suppressed_by: UnitAbilityTag) -> Self {
        self.suppressed_by = Some(suppressed_by);
        self
    }

    pub fn requiring_tech(mut self, tech: u16) -> Self {
        self.requires_tech = Some(tech);
        self
    }
}
