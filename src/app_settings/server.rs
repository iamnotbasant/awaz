//! Persisted remote Server, Groq, AI Cleanup, and daily usage settings.
//! Secret keys live only in Windows Credential Manager
//! (`crate::server_transcription`).

use serde::{Deserialize, Serialize};

/// Which dictation provider runs speech-to-text.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum DictationProvider {
    #[default]
    Local = 0,
    Server = 1,
    Groq = 2,
    /// Gemini API dictation (`gemini-2.5-flash`, direct, no Awaz server).
    Gemini = 3,
    /// Whisper dictation via the Groq Whisper API (same key/model as Groq).
    Whisper = 4,
}

impl DictationProvider {
    #[cfg(test)]
    pub const ALL: [Self; 5] = [
        Self::Local,
        Self::Server,
        Self::Groq,
        Self::Gemini,
        Self::Whisper,
    ];

    pub const fn is_remote(self) -> bool {
        !matches!(self, Self::Local)
    }
}

/// Which Groq Whisper model transcribes speech when `provider == Groq`.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[repr(u8)]
pub enum GroqModel {
    #[default]
    #[serde(rename = "whisper-large-v3-turbo")]
    WhisperLargeV3Turbo = 0,
    #[serde(rename = "whisper-large-v3")]
    WhisperLargeV3 = 1,
}

impl GroqModel {
    pub const ALL: [Self; 2] = [Self::WhisperLargeV3Turbo, Self::WhisperLargeV3];

    pub const fn api_value(self) -> &'static str {
        match self {
            Self::WhisperLargeV3Turbo => "whisper-large-v3-turbo",
            Self::WhisperLargeV3 => "whisper-large-v3",
        }
    }

    pub const fn label(self) -> &'static str {
        self.api_value()
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_index(index: usize) -> Self {
        match index {
            1 => Self::WhisperLargeV3,
            _ => Self::WhisperLargeV3Turbo,
        }
    }
}

/// Which AI Cleanup provider polishes transcripts after dictation.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum CleanupProvider {
    #[default]
    Off = 0,
    Gemini = 1,
    Groq = 2,
}

impl CleanupProvider {
    pub const ALL: [Self; 3] = [Self::Off, Self::Gemini, Self::Groq];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Gemini => "Gemini",
            Self::Groq => "Groq",
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Gemini,
            2 => Self::Groq,
            _ => Self::Off,
        }
    }
}

/// Daily local usage counters stored in `settings.json` (reset when the local
/// calendar day changes).
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct ProviderUsage {
    pub day: i64,
    pub sarvam_audio_ms: u64,
    pub groq_audio_ms: u64,
    pub groq_remaining_requests: Option<u64>,
    pub groq_remaining_tokens: Option<u64>,
    pub gemini_tokens: u64,
}

impl ProviderUsage {
    /// Returns a copy normalized for `today`, resetting daily counters if the
    /// calendar day has rolled over.
    pub fn for_day(&self, today: i64) -> Self {
        if self.day == today {
            self.clone()
        } else {
            Self {
                day: today,
                ..Self::default()
            }
        }
    }
}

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
}

/// Persisted remote transcription, AI cleanup, and daily usage settings stored
/// in `settings.json`.
///
/// Secret keys (`Access key`, `Sarvam API key`, `Gemini API key`, `Groq API key`)
/// are never placed here; they live exclusively in Windows Credential Manager.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct ServerSettings {
    pub provider: DictationProvider,
    pub address: String,
    pub script: ServerScript,
    pub groq_model: GroqModel,
    pub groq_added: bool,
    pub gemini_added: bool,
    pub whisper_added: bool,
    pub cleanup_provider: CleanupProvider,
    pub cleanup_enabled: bool,
    /// Set once the one-time Gemini auto-select has run (or was skipped
    /// because no Gemini key was saved): the user can turn cleanup Off
    /// afterwards without it switching back on.
    pub cleanup_auto_select_done: bool,
    pub usage: ProviderUsage,
    /// Retired in 1.1.1: migrated once to `cleanup_provider` / `cleanup_enabled`.
    #[serde(default, skip_serializing)]
    pub tidy_with_gemini: bool,
}

pub(super) const SERVER_SETTINGS_MIGRATION: &str = "server-provider-and-cleanup";

impl super::AppSettings {
    /// Active dictation provider, preserving backward compatibility if only
    /// `labs.server_mode` was toggled.
    pub fn effective_dictation_provider(&self) -> DictationProvider {
        if self.server.provider != DictationProvider::Local {
            self.server.provider
        } else if crate::labs::Feature::ServerMode.on(self) {
            DictationProvider::Server
        } else {
            DictationProvider::Local
        }
    }

    /// Sets the active dictation provider and keeps `labs.server_mode` in sync.
    pub fn set_dictation_provider(&mut self, provider: DictationProvider) {
        self.server.provider = provider;
        if provider == DictationProvider::Groq {
            self.server.groq_added = true;
        }
        if provider == DictationProvider::Gemini {
            self.server.gemini_added = true;
        }
        if provider == DictationProvider::Whisper {
            self.server.whisper_added = true;
        }
        crate::labs::Feature::ServerMode.set_field(self, provider == DictationProvider::Server);
    }

    /// Migrates pre-1.1.1 `labs.server_mode` and `server.tidy_with_gemini`
    /// into `server.provider` and `server.cleanup_*` once.
    pub(super) fn migrate_server_settings(&mut self) {
        if !self.has_migration(SERVER_SETTINGS_MIGRATION) {
            if self.labs.server_mode && self.server.provider == DictationProvider::Local {
                self.server.provider = DictationProvider::Server;
            }
            if self.server.tidy_with_gemini {
                self.server.cleanup_provider = CleanupProvider::Gemini;
                self.server.cleanup_enabled = true;
            }
            self.migrations.push(SERVER_SETTINGS_MIGRATION.into());
        }
        self.server.tidy_with_gemini = false;
    }

    #[cfg(test)]
    pub(crate) fn migrate_server_settings_for_test(&mut self) {
        self.migrate_server_settings();
    }
}
