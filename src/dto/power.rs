use crate::ids::AllianceId;

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Alliance {
    pub name: String,
}

impl Alliance {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Power {
    pub name: String,
    pub alliance: AllianceId,
    pub starting_ipc: u16,
}

impl Power {
    pub fn new(
        name: impl Into<String>,
        alliance: impl Into<AllianceId>,
        starting_ipc: u16,
    ) -> Self {
        Self {
            name: name.into(),
            alliance: alliance.into(),
            starting_ipc,
        }
    }
}
