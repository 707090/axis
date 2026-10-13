//! Optional play-trace sink for agent/CLI replay debugging.
//!
//! Silent unless a sink is installed. Gated behind the `trace` feature (axis-cli enables it;
//! server/WASM builds leave it off).

use std::cell::RefCell;

use serde::Serialize;

use crate::domain::combat::{BattleSide, CombatHits};
use crate::domain::stack::{LayeredUnitStacks, UnitStack};

/// One die slot in a [`PlayEvent::RollBatch`], in draw order.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct TraceDiceSlot {
    pub side: String,
    pub power: u16,
    pub unit: u16,
    pub threshold: u16,
}

/// Hit counts for one firer unit.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct TraceUnitHits {
    pub unit: u16,
    pub hits: u16,
}

/// Compact stack summary for casualty / submerge events.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct TraceStack {
    pub power: u16,
    pub unit: u16,
    pub count: u16,
}

/// Structured event emitted during play when a sink is installed.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlayEvent {
    /// A wire phase action is about to be applied. `index` is the upcoming history length.
    ActionStart { index: usize, kind: String },
    /// Wire action applied successfully.
    ActionEnd { index: usize, phase: String, current_power: u16 },
    /// Wire action failed (convert or rules error).
    ActionError { index: usize, error: String },

    /// Non-trivial active battle opened.
    BattleOpened {
        territory: u16,
        kind: String,
        defender_actor: u16,
        amphibious_target: Option<u16>,
    },
    /// Active battle closed.
    BattleEnded { territory: u16, reason: String },
    /// Amphibious auto-chain into the next battle without a new history action.
    BattleChained { from: u16, to: u16, kind: String },
    /// Trivial pending battle short-circuited (no ActiveBattle).
    TrivialResolved { territory: u16, kind: String },

    /// One published roll batch after dice were drawn.
    RollBatch {
        purpose: String,
        seed_hex: String,
        faces: Vec<u8>,
        slots: Vec<TraceDiceSlot>,
    },
    /// Hit buckets stored on the active battle after a roll.
    HitsStored {
        purpose: String,
        attacker_hits: Vec<TraceUnitHits>,
        defender_hits: Vec<TraceUnitHits>,
    },

    /// Entering a casualty-selection combat step.
    CasualtyStep { side: String, first_strike: bool, required_hits: u16 },
    /// Casualties validated and applied (or staged).
    CasualtiesApplied { side: String, stacks: Vec<TraceStack> },
    /// Casualty validation failed.
    CasualtyRejected { side: String, required_hits: u16, error: String },

    /// Attacker press/retreat decision.
    AttackerDecision { order: String },
    /// Submerge move applied for one side.
    SubmergeDecision { side: String, stacks: Vec<TraceStack> },

    /// Turn advanced to the next power.
    TurnAdvanced { from_power: u16, to_power: u16 },
}

thread_local! {
    static SINK: RefCell<Option<Box<dyn FnMut(PlayEvent)>>> = const { RefCell::new(None) };
}

/// Install a sink that receives every subsequent [`emit`]. Replaces any previous sink.
pub fn install(sink: impl FnMut(PlayEvent) + 'static) {
    SINK.with(|cell| {
        *cell.borrow_mut() = Some(Box::new(sink));
    });
}

/// Remove the current sink (no-op if none).
pub fn clear() {
    SINK.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

/// Emit an event to the installed sink, if any.
pub fn emit(event: PlayEvent) {
    SINK.with(|cell| {
        if let Some(sink) = cell.borrow_mut().as_mut() {
            sink(event);
        }
    });
}

/// RAII clear for CLI / tests so a panic cannot leave a sink installed on the thread.
pub struct SinkGuard;

impl Drop for SinkGuard {
    fn drop(&mut self) {
        clear();
    }
}

/// Install `sink` and return a guard that clears on drop.
pub fn install_guarded(sink: impl FnMut(PlayEvent) + 'static) -> SinkGuard {
    install(sink);
    SinkGuard
}

pub fn battle_side_name(side: BattleSide) -> &'static str {
    match side {
        BattleSide::Attacker => "attacker",
        BattleSide::Defender => "defender",
    }
}

pub fn hit_list(hits: &CombatHits) -> Vec<TraceUnitHits> {
    hits.by_unit
        .iter()
        .map(|(unit, count)| TraceUnitHits {
            unit: unit.get(),
            hits: *count,
        })
        .collect()
}

pub fn stack_list(stacks: &LayeredUnitStacks) -> Vec<TraceStack> {
    stacks
        .flattened()
        .iter()
        .map(|stack| TraceStack {
            power: stack.power.get(),
            unit: stack.unit.get(),
            count: stack.count,
        })
        .collect()
}

pub fn stack_list_flat(stacks: &[UnitStack]) -> Vec<TraceStack> {
    stacks
        .iter()
        .map(|stack| TraceStack {
            power: stack.power.get(),
            unit: stack.unit.get(),
            count: stack.count,
        })
        .collect()
}

pub fn emit_roll_batch(purpose: &str, seed_hex: String, faces: Vec<u8>, slots: Vec<TraceDiceSlot>) {
    emit(PlayEvent::RollBatch {
        purpose: purpose.to_owned(),
        seed_hex,
        faces,
        slots,
    });
}

pub fn emit_hits_stored(purpose: &str, attacker: &CombatHits, defender: &CombatHits) {
    emit(PlayEvent::HitsStored {
        purpose: purpose.to_owned(),
        attacker_hits: hit_list(attacker),
        defender_hits: hit_list(defender),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn emit_is_silent_without_sink() {
        clear();
        emit(PlayEvent::ActionStart {
            index: 0,
            kind: "Purchase".into(),
        });
    }

    #[test]
    fn install_receives_emitted_events() {
        let captured = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&captured);
        let _guard = install_guarded(move |event| log.lock().unwrap().push(event));

        emit(PlayEvent::ActionStart {
            index: 3,
            kind: "ResolveCombat".into(),
        });

        let events = captured.lock().unwrap().clone();
        assert_eq!(
            events,
            vec![PlayEvent::ActionStart {
                index: 3,
                kind: "ResolveCombat".into(),
            }]
        );
    }

    #[test]
    fn json_shape_is_tagged() {
        let json = serde_json::to_string(&PlayEvent::ActionStart {
            index: 1,
            kind: "CombatMove".into(),
        })
        .unwrap();
        assert_eq!(json, r#"{"type":"action_start","index":1,"kind":"CombatMove"}"#);
    }

    #[test]
    fn roll_batch_json_includes_slots_and_faces() {
        let json = serde_json::to_string(&PlayEvent::RollBatch {
            purpose: "aaa".into(),
            seed_hex: "ab".into(),
            faces: vec![1, 6],
            slots: vec![TraceDiceSlot {
                side: "defender".into(),
                power: 1,
                unit: 2,
                threshold: 1,
            }],
        })
        .unwrap();
        assert!(json.contains(r#""type":"roll_batch""#));
        assert!(json.contains(r#""purpose":"aaa""#));
        assert!(json.contains(r#""faces":[1,6]"#));
    }
}
