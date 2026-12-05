//! Persisted remote Server mode settings (`server.address`, `server.script`,
//! `server.tidy_with_gemini`). Secret keys live only in Windows Credential
//! Manager (`crate::server_transcription`).

use serde::{Deserialize, Serialize};

/// Which script mode Sarvam returns when Server mode transcribes speech.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum ServerScript {
    #[default]
    Latin = 0,
    Mixed = 1,
    Native = 2,
}

impl ServerScript {
    pub const ALL: [Self; 3] = [Self::Latin, Self::Mixed, Self::Native];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Latin => "Latin",
            Self::Mixed => "Mixed",
            Self::Native => "Native",
        }
    }

    pub const fn api_value(self) -> &'static str {
        match self {
            Self::Latin => "latin",
            Self::Mixed => "mixed",
            Self::Native => "native",
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Mixed,
            2 => Self::Native,
            _ => Self::Latin,
        }
    }

    pub fn from_api(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "latin" => Some(Self::Latin),
            "mixed" => Some(Self::Mixed),
            "native" => Some(Self::Native),
            _ => None,
        }
    }
}

/// Persisted remote transcription settings stored in `settings.json`.
///
/// Secret keys (`Access key`, `Sarvam API key`, `Gemini API key`) are never
/// placed here; they live exclusively in Windows Credential Manager.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct ServerSettings {
    pub address: String,
    pub script: ServerScript,
    pub tidy_with_gemini: bool,
}
