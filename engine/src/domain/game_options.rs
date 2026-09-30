//! Per-game behavioral flags copied onto [`crate::domain::Game`] / [`crate::domain::GameState`].

use crate::domain::api::openapi_gen::{self, DiceMode};

/// Options projected from a composed [`openapi_gen::GameConfig`]'s `optional_rules`.
///
/// Overlay / component choices live on the stored [`openapi_gen::GameConfigDerivation`]; these
/// fields are the Game flags that [`crate::domain::Game`] copies at construction.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GameOptions {
    pub dice_mode: DiceMode,
    pub sbr_escorts_interceptors: bool,
}

impl GameOptions {
    pub fn from_openapi(wire: Option<&openapi_gen::GameOptions>) -> Self {
        let Some(wire) = wire else {
            return Self::default();
        };
        Self {
            dice_mode: wire.dice_mode.clone().unwrap_or_default(),
            sbr_escorts_interceptors: wire.sbr_escorts_interceptors.unwrap_or(false),
        }
    }

    /// Project behavioral flags from a composed document's `optional_rules`.
    pub fn from_optional_rules(optional_rules: Option<&openapi_gen::GameConfigOptionalRules>) -> Self {
        let Some(rules) = optional_rules else {
            return Self::default();
        };
        Self {
            dice_mode: rules.dice_mode.clone().unwrap_or_default(),
            sbr_escorts_interceptors: rules.sbr_escorts_interceptors.unwrap_or(false),
        }
    }

    pub fn to_openapi(&self) -> openapi_gen::GameOptions {
        openapi_gen::GameOptions {
            optional_rule_choices: None,
            dice_mode: Some(self.dice_mode.clone()),
            sbr_escorts_interceptors: Some(self.sbr_escorts_interceptors),
        }
    }
}
