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
    /// Gemini API dictation (`gemini-transcribe-1`, direct, no Awaz server).
    Gemini = 3,
    /// Whisper dictation via the Groq Whisper API (same key/model as Groq).
    Whisper = 4,
    /// A user-added custom connector (`custom_provider_id` names it).
    Custom = 5,
    /// Gemini 4 Live WebSocket dictation (`gemini-4-live`, direct, no Awaz server).
    GeminiLive = 6,
    /// Offline Hindi dictation (Telegram TinyASR on-device + local Roman Hinglish).
    Offline = 7,
}

impl DictationProvider {
    #[cfg(test)]
    pub const ALL: [Self; 8] = [
        Self::Local,
        Self::Server,
        Self::Groq,
        Self::Gemini,
        Self::GeminiLive,
        Self::Whisper,
        Self::Custom,
        Self::Offline,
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
    /// A user-added custom connector (`cleanup_custom_id` names it).
    Custom = 3,
}

impl CleanupProvider {
    #[cfg(test)]
    pub const ALL: [Self; 4] = [Self::Off, Self::Gemini, Self::Groq, Self::Custom];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Gemini => "Gemini",
            Self::Groq => "Groq",
            Self::Custom => "Custom",
        }
    }
}

/// What a user-added custom connector is used for.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorKind {
    #[default]
    Transcription,
    Cleanup,
    Both,
}

impl ConnectorKind {
    pub const fn is_transcription(self) -> bool {
        matches!(self, Self::Transcription | Self::Both)
    }

    pub const fn is_cleanup(self) -> bool {
        matches!(self, Self::Cleanup | Self::Both)
    }
}

/// A user-added OpenAI-compatible provider (SayIt-style): name, kind, base
/// URL, and model id live here; the API key lives in Windows Credential
/// Manager under `Awaz/custom/<id>` and never in `settings.json`.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct CustomConnector {
    pub id: String,
    pub name: String,
    pub kind: ConnectorKind,
    pub base_url: String,
    pub model: String,
    /// Local calendar day these counters belong to (reset on day change).
    pub day: i64,
    pub audio_ms: u64,
    pub cleanup_calls: u64,
}

impl CustomConnector {
    pub(crate) fn for_day(&self, day: i64) -> Self {
        if self.day == day {
            self.clone()
        } else {
            Self {
                id: self.id.clone(),
                name: self.name.clone(),
                kind: self.kind,
                base_url: self.base_url.clone(),
                model: self.model.clone(),
                day,
                ..Default::default()
            }
        }
    }
}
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

const fn default_true() -> bool {
    true
}

/// Persisted remote transcription, AI cleanup, and daily usage settings stored
/// in `settings.json`.
///
/// Secret keys (`Access key`, `Sarvam API key`, `Gemini API key`, `Groq API key`)
/// are never placed here; they live exclusively in Windows Credential Manager.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct ServerSettings {
    pub provider: DictationProvider,
    pub address: String,
    pub script: ServerScript,
    pub groq_model: GroqModel,
    pub groq_added: bool,
    pub gemini_added: bool,
    #[serde(default = "default_true")]
    pub gemini_live_added: bool,
    pub whisper_added: bool,
    pub cleanup_provider: CleanupProvider,
    pub cleanup_enabled: bool,
    /// The user's edited cleanup prompt, when one is saved; `None` means the
    /// built-in default. Only the prompt text — never a key or secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cleanup_prompt: Option<String>,
    /// Set once the one-time Gemini auto-select has run (or was skipped
    /// because no Gemini key was saved): the user can turn cleanup Off
    /// afterwards without it switching back on.
    pub cleanup_auto_select_done: bool,
    /// User-added OpenAI-compatible providers.
    pub custom_connectors: Vec<CustomConnector>,
    /// The active dictation connector when `provider` is Custom.
    pub custom_provider_id: Option<String>,
    /// The active cleanup connector when `cleanup_provider` is Custom.
    pub cleanup_custom_id: Option<String>,
    pub usage: ProviderUsage,
    /// Retired in 1.1.1: migrated once to `cleanup_provider` / `cleanup_enabled`.
    #[serde(default, skip_serializing)]
    pub tidy_with_gemini: bool,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            provider: DictationProvider::default(),
            address: String::new(),
            script: ServerScript::default(),
            groq_model: GroqModel::default(),
            groq_added: false,
            gemini_added: false,
            gemini_live_added: true,
            whisper_added: false,
            cleanup_provider: CleanupProvider::default(),
            cleanup_enabled: false,
            cleanup_prompt: None,
            cleanup_auto_select_done: false,
            custom_connectors: Vec::new(),
            custom_provider_id: None,
            cleanup_custom_id: None,
            usage: ProviderUsage::default(),
            tidy_with_gemini: false,
        }
    }
}

pub(super) const SERVER_SETTINGS_MIGRATION: &str = "server-provider-and-cleanup";
pub(super) const GEMINI_LIVE_VISIBLE_MIGRATION: &str = "gemini-live-default-visible";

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
        if provider == DictationProvider::GeminiLive {
            self.server.gemini_live_added = true;
        }
        if provider == DictationProvider::Whisper {
            self.server.whisper_added = true;
        }
        crate::labs::Feature::ServerMode.set_field(self, provider == DictationProvider::Server);
    }

    /// Selects a custom connector for dictation.
    pub fn set_custom_dictation_provider(&mut self, id: &str) {
        self.set_dictation_provider(DictationProvider::Custom);
        self.server.custom_provider_id = Some(id.to_owned());
    }

    /// Selects a custom connector for AI Cleanup.
    pub fn set_custom_cleanup_provider(&mut self, id: &str) {
        self.server.cleanup_provider = CleanupProvider::Custom;
        self.server.cleanup_custom_id = Some(id.to_owned());
    }

    /// The next unused `custom-N` id for a new custom connector.
    pub fn next_custom_id(&self) -> String {
        let max = self
            .server
            .custom_connectors
            .iter()
            .filter_map(|connector| connector.id.strip_prefix("custom-"))
            .filter_map(|n| n.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        format!("custom-{}", max + 1)
    }

    /// The custom connector with this id, if one is saved.
    pub fn custom_connector(&self, id: &str) -> Option<&CustomConnector> {
        self.server.custom_connectors.iter().find(|c| c.id == id)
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
        if !self.has_migration(GEMINI_LIVE_VISIBLE_MIGRATION) {
            self.server.gemini_live_added = true;
            self.migrations.push(GEMINI_LIVE_VISIBLE_MIGRATION.into());
        }
        self.server.tidy_with_gemini = false;
    }

    #[cfg(test)]
    pub(crate) fn migrate_server_settings_for_test(&mut self) {
        self.migrate_server_settings();
    }
}
