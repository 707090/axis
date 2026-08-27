pub use crate::openapi_gen::{Alliance, Power};

impl Alliance {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

impl Power {
    pub fn new(
        name: impl Into<String>,
        alliance: impl Into<crate::openapi_gen::AllianceId>,
        starting_ipc: u16,
    ) -> Self {
        Self {
            name: name.into(),
            alliance: alliance.into(),
            starting_ipc,
        }
    }
}
