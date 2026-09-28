//! Per-game behavioral flags copied onto [`crate::domain::Session`] / [`crate::domain::GameState`].

use serde_json::Value;

use crate::domain::api::openapi_gen::{self, DiceMode};

/// Options fixed at game create. Overlay / component choices live on the stored
/// [`openapi_gen::GameConfigDerivation`]; these fields are Session flags only.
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

    /// Project behavioral flags from a composed document's `optional_rules` object.
    pub fn from_optional_rules(optional_rules: Option<&Value>) -> Self {
        let mut options = Self::default();
        let Some(rules) = optional_rules else {
            return options;
        };
        if let Some(mode) = rules.get("dice_mode").and_then(Value::as_str) {
            match mode {
                "LowLuck" => options.dice_mode = DiceMode::LowLuck,
                "Normal" => options.dice_mode = DiceMode::Normal,
                _ => {}
            }
        }
        if let Some(flag) = rules.get("sbr_escorts_interceptors").and_then(Value::as_bool) {
            options.sbr_escorts_interceptors = flag;
        }
        options
    }

    pub fn to_openapi(&self) -> openapi_gen::GameOptions {
        openapi_gen::GameOptions {
            optional_rule_choices: None,
            dice_mode: Some(self.dice_mode.clone()),
            sbr_escorts_interceptors: Some(self.sbr_escorts_interceptors),
        }
    }
}
