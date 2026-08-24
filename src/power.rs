use crate::ids::AllianceId;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Alliance {
    pub name: String,
}

impl Alliance {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Power {
    pub name: String,
    pub alliance: AllianceId,
    pub starting_ipc: u32,
}

impl Power {
    pub fn new(
        name: impl Into<String>,
        alliance: impl Into<AllianceId>,
        starting_ipc: u32,
    ) -> Self {
        Self {
            name: name.into(),
            alliance: alliance.into(),
            starting_ipc,
        }
    }
}
