//! How long a dictation may sit silent before it ends itself and
//! transcribes: OFF by default, so mid-sentence pauses never cut one.

use serde::{Deserialize, Serialize};

/// How long a dictation may sit silent before it ends itself and
/// transcribes: OFF by default, so mid-sentence pauses never cut one.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum SilenceAutoStop {
    #[default]
    #[serde(rename = "off")]
    Off,
    #[serde(rename = "3s")]
    Secs3,
    #[serde(rename = "5s")]
    Secs5,
    #[serde(rename = "10s")]
    Secs10,
}

impl SilenceAutoStop {
    pub const ALL: [Self; 4] = [Self::Off, Self::Secs3, Self::Secs5, Self::Secs10];

    /// The silence, in whole seconds, that ends a dictation; `None` is OFF.
    /// Only the Windows and Linux dictation loops read this; macOS has no
    /// chunk hook to feed a silence watch.
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pub const fn seconds(self) -> Option<u64> {
        match self {
            Self::Off => None,
            Self::Secs3 => Some(3),
            Self::Secs5 => Some(5),
            Self::Secs10 => Some(10),
        }
    }

    /// The pick-row label: OFF/3s/5s/10s, translated through `tr`.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Secs3 => "3s",
            Self::Secs5 => "5s",
            Self::Secs10 => "10s",
        }
    }
}
