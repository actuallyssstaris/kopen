#![allow(non_snake_case)]
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct SyncToken {
    pub version: u32,
    pub library: u64,
    #[serde(default)]
    pub state: u64,
    // Kobo's own sync token, kept so the store side syncs from where it left off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kobo: Option<String>,
    #[serde(default)]
    pub tags: u64,
}

impl SyncToken {
    pub fn new(library: u64, state: u64) -> Self {
        Self {
            version: 2,
            library,
            state,
            kobo: None,
            tags: 0,
        }
    }

    pub fn current(&self, library: u64, state: u64) -> bool {
        self.version == 2 && self.library == library && self.state == state
    }

    pub fn encode(&self) -> String {
        STANDARD.encode(serde_json::to_vec(self).unwrap_or_default())
    }

    pub fn decode(value: &str) -> Option<Self> {
        serde_json::from_slice(&STANDARD.decode(value).ok()?).ok()
    }
}

