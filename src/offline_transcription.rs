//! Fully offline Hindi dictation using Telegram's TinyASR (`hi-mr-ur.tzf` +
//! `silero_vad.onnx`) with local deterministic Devanagari → Roman Hinglish
//! transliteration.
//!
//! No internet request is ever made during dictation (only the explicit model
//! download triggered by the user in Models touches the network). No API key
//! and no AI Cleanup run on this path.

pub(crate) mod download;
pub(crate) mod engine;
pub(crate) mod local_cleanup;
pub(crate) mod transliterate;

/// Label written into History and shown on the Models card for Offline mode.
pub(crate) const MODEL_LABEL: &str = "Offline — TinyASR Hindi";

/// Honest user-facing error when dictation runs before the model files are
/// downloaded.
pub(crate) const NOT_DOWNLOADED_ERROR: &str =
    "Offline model not downloaded — download it in Models first.";

/// Whether both offline model files are installed on disk.
pub(crate) fn is_downloaded() -> bool {
    download::is_downloaded()
}

/// Transcribes a complete 16 kHz mono `f32` clip locally into Roman Hinglish.
pub(crate) fn transcribe_clip_samples(samples: &[f32]) -> Result<String, String> {
    engine::transcribe_clip_samples(samples)
}

#[cfg(test)]
mod tests {
    use crate::app_settings::{AppSettings, DictationProvider};

    #[test]
    fn offline_provider_round_trips_through_settings_json() {
        let mut settings = AppSettings::default();
        settings.set_dictation_provider(DictationProvider::Offline);
        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"provider\":\"offline\""), "{json}");
        let loaded: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.server.provider, DictationProvider::Offline);
        assert_eq!(
            loaded.effective_dictation_provider(),
            DictationProvider::Offline
        );
        assert!(!loaded.labs.server_mode);
    }
}
