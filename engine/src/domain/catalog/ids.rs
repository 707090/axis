use std::fmt;
#[cfg(feature = "wasm")]
use wasm_bindgen::prelude::wasm_bindgen;

macro_rules! int_id {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize)]
        #[serde(transparent)]
        #[cfg_attr(feature = "wasm", wasm_bindgen)]
        pub struct $name(u16);

        // Opaque handle to JS (inner field stays private even under `wasm` -- native code keeps
        // using `.get()`/`.new()`; `value()` below is the wasm-only read accessor). Letting this
        // type itself be a real wasm_bindgen value is what lets a containing struct's field just
        // say `#[wasm_bindgen(readonly)] pub unit: UnitId` instead of hand-writing a flattened
        // `u16`-returning getter on every struct that happens to hold one of these ids.
        #[cfg(feature = "wasm")]
        #[wasm_bindgen]
        impl $name {
            /// `new ThisId(id)` on the JS side -- a distinct Rust name avoids colliding with the
            /// native `new` below (both exist at once when `wasm` is on; wasm_bindgen's
            /// `constructor` attribute doesn't care what the underlying fn is called).
            #[wasm_bindgen(constructor)]
            pub fn wasm_new(id: u16) -> Self {
                Self(id)
            }

            /// The raw id value, for JS that needs the number (e.g. building a wire payload).
            pub fn value(&self) -> u16 {
                self.0
            }
        }

        impl $name {
            pub const fn new(id: u16) -> Self {
                Self(id)
            }

            pub const fn get(self) -> u16 {
                self.0
            }

            pub const fn as_usize(self) -> usize {
                self.0 as usize
            }

            pub fn from_index(index: usize) -> Self {
                let id = u16::try_from(index).expect("catalog exceeds u16::MAX");
                Self::new(id)
            }
        }

        impl From<u16> for $name {
            fn from(value: u16) -> Self {
                Self::new(value)
            }
        }

        impl From<u8> for $name {
            fn from(value: u8) -> Self {
                Self::new(u16::from(value))
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

int_id!(AllianceId);
int_id!(PowerId);
int_id!(UnitId);
int_id!(TerritoryId);
int_id!(StructureId);
int_id!(TechId);
