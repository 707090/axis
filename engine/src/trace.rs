//! Optional play-trace sink for agent/CLI replay debugging.
//!
//! Silent unless a sink is installed. The server and WASM builds leave the sink unset.

use std::cell::RefCell;

use serde::Serialize;

/// Structured event emitted during play when a sink is installed.
///
/// Draft shape: only [`PlayEvent::ActionStart`] is emitted today (from [`crate::domain::Game::play_wire`]).
/// More variants will land as call sites are wired.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlayEvent {
    /// A wire phase action is about to be applied. `index` is the upcoming history length.
    ActionStart { index: usize, kind: String },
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
}
