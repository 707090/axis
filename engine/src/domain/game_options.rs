//! Per-game options: overlay choices plus behavioral flags.

use std::collections::BTreeMap;

use crate::domain::api::openapi_gen::{self, DiceMode};

/// Options fixed at game create. Overlay choices select `ruleset.overlays` (applied as JSON
/// before the ruleset is parsed); the rest are Session flags.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GameOptions {
    pub optional_rule_choices: BTreeMap<String, String>,
    pub dice_mode: DiceMode,
    pub sbr_escorts_interceptors: bool,
}

impl GameOptions {
    pub fn from_openapi(wire: Option<&openapi_gen::GameOptions>) -> Self {
        let Some(wire) = wire else {
            return Self::default();
        };
        Self {
            optional_rule_choices: wire.optional_rule_choices.as_ref().map(|choices| choices.additional_properties.clone()).unwrap_or_default(),
            dice_mode: wire.dice_mode.clone().unwrap_or_default(),
            sbr_escorts_interceptors: wire.sbr_escorts_interceptors.unwrap_or(false),
        }
    }

    pub fn to_openapi(&self) -> openapi_gen::GameOptions {
        openapi_gen::GameOptions {
            optional_rule_choices: if self.optional_rule_choices.is_empty() {
                None
            } else {
                Some(openapi_gen::GameOptionsOptionalRuleChoices {
                    additional_properties: self.optional_rule_choices.clone(),
                })
            },
            dice_mode: Some(self.dice_mode.clone()),
            sbr_escorts_interceptors: Some(self.sbr_escorts_interceptors),
        }
    }
}
