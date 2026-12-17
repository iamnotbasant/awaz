//! Remote Server mode HTTPS client (Koto / Sarvam + optional Gemini polish).
//!
//! All outbound HTTPS goes through [`crate::net`] so system roots and proxies
//! work without spawning `curl`. Secret keys never touch `settings.json`; they
//! live in [`credentials`] (Windows Credential Manager).

mod credentials;
pub(crate) mod streaming;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, RwLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ureq::http::StatusCode;

use crate::app_settings::{
    CleanupProvider, DictationProvider, ProviderUsage, ServerScript, ServerSettings,
};

pub(crate) use credentials::{
    CredentialSlot, ServerCredentials, delete_custom_key, load_credentials, read_custom_key,
    save_credential, write_custom_key,
};

/// Model label written into History for Server-mode dictations.
pub(crate) const MODEL_LABEL: &str = "server (saaras:v4)";

/// Maximum audio chunk length sent per `/v1/transcriptions` call (under the
/// Worker's 30 s hard limit, cut at pauses where possible).
pub(crate) const MAX_SEGMENT_SAMPLES: usize = 28 * 16_000;
const SAMPLE_RATE_HZ: u32 = 16_000;
pub(crate) const MAX_KEYTERMS: usize = 50;
const MAX_KEYTERM_CHARS: usize = 64;
const MAX_CLEANUP_VOCABULARY_TERMS: usize = crate::dictation::vocabulary::MAX_ENTRIES;
const MAX_TRANSCRIBE_ATTEMPTS: usize = 3;
const RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(800), Duration::from_millis(2_500)];

pub(crate) const NOT_CONFIGURED_ERROR: &str = "Server not configured — fill in Models";
pub(crate) const UNAUTHENTICATED_ERROR: &str =
    "The access key does not match your Awaz server. Check it in Models.";
pub(crate) const INVALID_SARVAM_KEY_ERROR: &str =
    "Sarvam did not accept your API key. Check it in Models.";
pub(crate) const SARVAM_CREDITS_EXHAUSTED_ERROR: &str =
    "Sarvam credits exhausted. Top up your balance in the Sarvam dashboard.";
pub(crate) const RATE_LIMITED_ERROR: &str = "Transcription is rate limited. Try again in a moment.";
pub(crate) const TRANSCRIPTION_FAILED_ERROR: &str = "Transcription service returned an error.";

static RUNTIME_SETTINGS: OnceLock<RwLock<ServerSettings>> = OnceLock::new();
static USAGE_STATE: OnceLock<RwLock<ProviderUsage>> = OnceLock::new();
static LAST_CLEANUP: OnceLock<RwLock<Option<crate::history::CleanupRecord>>> = OnceLock::new();
static SARVAM_CREDITS_EXHAUSTED: AtomicBool = AtomicBool::new(false);

/// One Sarvam call the Awaz server made for a segment: which mode ran and
/// how long Sarvam took, in milliseconds. The Worker reports these (1.4.3);
/// an older server reports nothing and the app records its own round trip
/// instead (see [`TranscriptionBreakdown::detailed`]).
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct TranscriptionCall {
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub ms: u64,
}

/// The Sarvam calls behind one dictation's transcription, for History's
/// "Transcription done" step: how many calls, each one's mode and ms.
/// `detailed` is false when the server predates per-call reporting and the
/// single call below is only the app's measured Worker round trip.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct TranscriptionBreakdown {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calls: Vec<TranscriptionCall>,
    #[serde(default)]
    pub detailed: bool,
}

impl TranscriptionBreakdown {
    /// One line for the timeline: "2 Sarvam calls · transcribe 3,612 ms +
    /// translit 3,840 ms", a single detailed call, or the measured Worker
    /// round trip when the server never reported per-call timings.
    pub(crate) fn summary(&self) -> String {
        if self.calls.is_empty() {
            return "—".to_owned();
        }
        if !self.detailed {
            let ms = self.calls.iter().map(|call| call.ms).sum::<u64>();
            return format!("Worker round-trip {ms} ms");
        }
        let parts: Vec<String> = self
            .calls
            .iter()
            .map(|call| format!("{} {} ms", call.mode, call.ms))
            .collect();
        let noun = if self.calls.len() == 1 {
            "Sarvam call"
        } else {
            "Sarvam calls"
        };
        format!("{} {noun} · {}", self.calls.len(), parts.join(" + "))
    }
}

/// The Sarvam calls of the dictation now transcribing, collected from every
/// segment job (streamed prefix + tail) and drained once when its History
/// entry is recorded. A generation tag drops stragglers: a cancelled
/// dictation's in-flight segment threads may finish after the next
/// dictation began, and their calls belong to the old generation.
static BREAKDOWN_STATE: OnceLock<RwLock<(u64, Vec<TranscriptionCall>, bool)>> = OnceLock::new();

fn breakdown_lock() -> &'static RwLock<(u64, Vec<TranscriptionCall>, bool)> {
    BREAKDOWN_STATE.get_or_init(|| RwLock::new((0, Vec::new(), true)))
}

/// Starts a fresh breakdown for a new dictation (or a whole-clip retry):
/// the next generation, no calls yet. The tail of a streamed dictation must
/// NOT call this — its prefix calls already belong to this dictation.
pub(crate) fn begin_transcription_breakdown() {
    let mut guard = breakdown_lock()
        .write()
        .unwrap_or_else(|error| error.into_inner());
    guard.0 = guard.0.wrapping_add(1);
    guard.1.clear();
    guard.2 = true;
}

/// The generation a segment job started under, so its calls land in the
/// right dictation even if it finishes late.
fn transcription_breakdown_generation() -> u64 {
    breakdown_lock()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .0
}

/// Records one segment's Sarvam calls under `generation` (dropped when the
/// dictation has moved on). A round-trip measurement poisons the whole
/// breakdown's detail flag: the server never reported per-call timings.
fn record_segment_calls(generation: u64, calls: Vec<TranscriptionCall>, detailed: bool) {
    let mut guard = breakdown_lock()
        .write()
        .unwrap_or_else(|error| error.into_inner());
    if guard.0 != generation || calls.is_empty() {
        return;
    }
    guard.1.extend(calls);
    guard.2 = guard.2 && detailed;
}

/// Drains the current dictation's breakdown for its History entry, or
/// `None` when no segment reported calls. Also called on the failed path so
/// a dead dictation's calls never leak into the next one.
pub(crate) fn take_transcription_breakdown() -> Option<TranscriptionBreakdown> {
    let mut guard = breakdown_lock()
        .write()
        .unwrap_or_else(|error| error.into_inner());
    if guard.1.is_empty() {
        return None;
    }
    let calls = std::mem::take(&mut guard.1);
    let detailed = guard.2;
    guard.2 = true;
    Some(TranscriptionBreakdown { calls, detailed })
}

fn runtime_lock() -> &'static RwLock<ServerSettings> {
    RUNTIME_SETTINGS.get_or_init(|| RwLock::new(ServerSettings::default()))
}

fn usage_lock() -> &'static RwLock<ProviderUsage> {
    USAGE_STATE.get_or_init(|| RwLock::new(ProviderUsage::default()))
}

fn today_day() -> i64 {
    crate::history::stats::local_day(crate::history::now_ms())
}

pub(crate) fn apply_settings(settings: &ServerSettings) {
    *runtime_lock()
        .write()
        .unwrap_or_else(|error| error.into_inner()) = settings.clone();
    let today = today_day();
    let mut guard = usage_lock()
        .write()
        .unwrap_or_else(|error| error.into_inner());
    let loaded = settings.usage.for_day(today);
    if guard.day != today {
        *guard = loaded;
    } else {
        guard.sarvam_audio_ms = guard.sarvam_audio_ms.max(loaded.sarvam_audio_ms);
        guard.groq_audio_ms = guard.groq_audio_ms.max(loaded.groq_audio_ms);
        guard.gemini_tokens = guard.gemini_tokens.max(loaded.gemini_tokens);
        if guard.groq_remaining_requests.is_none() {
            guard.groq_remaining_requests = loaded.groq_remaining_requests;
        }
        if guard.groq_remaining_tokens.is_none() {
            guard.groq_remaining_tokens = loaded.groq_remaining_tokens;
        }
    }
}

pub(crate) fn current_settings() -> ServerSettings {
    runtime_lock()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

/// Active dictation provider, preserving backward compatibility if only
/// `labs.server_mode` was toggled.
pub(crate) fn dictation_provider() -> DictationProvider {
    let settings = current_settings();
    if settings.provider != DictationProvider::Local {
        settings.provider
    } else if crate::labs::server_mode() {
        DictationProvider::Server
    } else {
        DictationProvider::Local
    }
}

pub(crate) fn is_remote_dictation() -> bool {
    dictation_provider().is_remote()
}

/// True only when dictation goes to the Awaz server (Sarvam) specifically
/// — the only provider with pause-chunk streaming (1.3.9). Groq, Gemini,
/// Whisper, and Custom keep their existing whole-clip path: their segment
/// calls live elsewhere, not in [`transcribe_segment`].
pub(crate) fn is_server_dictation() -> bool {
    dictation_provider() == DictationProvider::Server
}

pub(crate) fn remote_model_label() -> Option<String> {
    match dictation_provider() {
        DictationProvider::Local => None,
        DictationProvider::Server if is_configured() => Some(MODEL_LABEL.to_owned()),
        DictationProvider::Groq if crate::groq_transcription::is_configured() => {
            Some(crate::groq_transcription::model_label().to_owned())
        }
        DictationProvider::Gemini if crate::gemini_transcription::is_configured() => {
            Some(crate::gemini_transcription::model_label().to_owned())
        }
        DictationProvider::GeminiLive if crate::gemini_live_transcription::is_configured() => {
            Some(crate::gemini_live_transcription::model_label().to_owned())
        }
        DictationProvider::Whisper if crate::groq_transcription::is_configured() => {
            Some(crate::groq_transcription::model_label().to_owned())
        }
        DictationProvider::Custom => {
            let settings = current_settings();
            settings
                .custom_provider_id
                .as_deref()
                .and_then(|id| {
                    settings
                        .custom_connectors
                        .iter()
                        .find(|connector| connector.id == id)
                })
                .map(|connector| format!("{} (custom)", connector.name))
        }
        _ => None,
    }
}

/// Combines the vocabulary term count sent to transcription (if any) with the
/// count sent to AI cleanup (if any). Returns `None` only when neither route
/// records vocabulary usage.
// Only the Windows/Linux dictation output paths read this count; macOS does
// not record it yet.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn combined_vocabulary_terms(
    transcription: Option<usize>,
    cleanup: Option<usize>,
) -> Option<usize> {
    match (transcription, cleanup) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

/// Outcome of running post-dictation AI Cleanup (always fails open to raw).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PolishOutcome {
    pub raw: String,
    pub text: String,
    pub record: crate::history::CleanupRecord,
    /// Actual vocabulary terms count passed in the cleanup prompt (`None` when
    /// cleanup did not run or failed before calling a provider).
    pub vocabulary_terms: Option<usize>,
    /// True when Devanagari (`U+0900..=U+097F`) was converted to Roman Hinglish.
    pub script_converted: bool,
}

pub(crate) fn last_cleanup() -> Option<crate::history::CleanupRecord> {
    LAST_CLEANUP
        .get_or_init(|| RwLock::new(None))
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

fn record_last_cleanup(record: &crate::history::CleanupRecord) {
    *LAST_CLEANUP
        .get_or_init(|| RwLock::new(None))
        .write()
        .unwrap_or_else(|error| error.into_inner()) = Some(record.clone());
}

pub(crate) fn transcribe_remote_clip_samples_raw(
    samples: &[f32],
    language: &str,
) -> Result<String, String> {
    transcribe_remote_clip_samples_raw_with_vocab(samples, language).map(|(text, _)| text)
}

/// Like [`transcribe_remote_clip_samples_raw`], also returning the actual count
/// of vocabulary terms sent to providers that accept vocabulary (`Server`,
/// `Gemini`, `GeminiLive`), or `None` for providers that do not.
pub(crate) fn transcribe_remote_clip_samples_raw_with_vocab(
    samples: &[f32],
    language: &str,
) -> Result<(String, Option<usize>), String> {
    match dictation_provider() {
        DictationProvider::Server => transcribe_clip_samples_raw_with_vocab(samples, language)
            .map(|(text, count)| (text, Some(count))),
        DictationProvider::Groq => {
            crate::groq_transcription::transcribe_clip_samples_raw(samples, language)
                .map(|text| (text, None))
        }
        DictationProvider::Gemini => {
            crate::gemini_transcription::transcribe_clip_samples_raw_with_vocab(samples, language)
                .map(|(text, count)| (text, Some(count)))
        }
        DictationProvider::GeminiLive => {
            crate::gemini_live_transcription::transcribe_clip_samples_raw_with_vocab(
                samples, language,
            )
            .map(|(text, count)| (text, Some(count)))
        }
        // Whisper runs on the Groq Whisper API (same key and model as Groq).
        DictationProvider::Whisper => {
            crate::groq_transcription::transcribe_clip_samples_raw(samples, language)
                .map(|text| (text, None))
        }
        DictationProvider::Custom => {
            let id = current_settings()
                .custom_provider_id
                .clone()
                .unwrap_or_default();
            crate::custom_transcription::transcribe_clip_samples_raw(&id, samples, language)
                .map(|text| (text, None))
        }
        DictationProvider::Local => Err(NOT_CONFIGURED_ERROR.to_owned()),
    }
}

pub(crate) fn transcribe_remote_clip_samples(
    samples: &[f32],
    language: &str,
) -> Result<String, String> {
    transcribe_remote_clip_samples_raw(samples, language).map(maybe_polish_transcript)
}

pub(crate) fn usage_snapshot() -> ProviderUsage {
    let today = today_day();
    usage_lock()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .for_day(today)
}

pub(crate) fn sarvam_credits_exhausted() -> bool {
    SARVAM_CREDITS_EXHAUSTED.load(Ordering::Acquire)
}

fn update_usage(edit: impl FnOnce(&mut ProviderUsage)) {
    let today = today_day();
    let updated = {
        let mut guard = usage_lock()
            .write()
            .unwrap_or_else(|error| error.into_inner());
        if guard.day != today {
            *guard = ProviderUsage {
                day: today,
                ..ProviderUsage::default()
            };
        }
        edit(&mut guard);
        guard.clone()
    };
    #[cfg(not(test))]
    persist_usage(updated);
    #[cfg(test)]
    let _ = updated;
}

#[cfg(not(test))]
fn persist_usage(usage: ProviderUsage) {
    let _ = std::thread::Builder::new()
        .name("awaz-usage-save".to_owned())
        .spawn(move || {
            if let Ok(mut settings) = crate::app_settings::AppSettings::load() {
                let base = settings.clone();
                if settings.server.usage != usage {
                    settings.server.usage = usage;
                    let _ = base.update(&settings);
                }
            }
        });
}

pub(crate) fn record_sarvam_audio_ms(ms: u64) {
    SARVAM_CREDITS_EXHAUSTED.store(false, Ordering::Release);
    update_usage(|usage| {
        usage.sarvam_audio_ms = usage.sarvam_audio_ms.saturating_add(ms);
    });
}

pub(crate) fn record_groq_usage(
    audio_ms: u64,
    remaining_requests: Option<u64>,
    remaining_tokens: Option<u64>,
) {
    update_usage(|usage| {
        usage.groq_audio_ms = usage.groq_audio_ms.saturating_add(audio_ms);
        if let Some(req) = remaining_requests {
            usage.groq_remaining_requests = Some(req);
        }
        if let Some(tok) = remaining_tokens {
            usage.groq_remaining_tokens = Some(tok);
        }
    });
}

pub(crate) fn record_gemini_tokens(tokens: u64) {
    if tokens == 0 {
        return;
    }
    update_usage(|usage| {
        usage.gemini_tokens = usage.gemini_tokens.saturating_add(tokens);
    });
}

/// True when Labs › Server mode is on AND the Server address, Access key, and
/// Sarvam API key are all non-empty.
pub(crate) fn is_configured() -> bool {
    let settings = current_settings();
    let creds = load_credentials();
    configured_for(&settings, &creds)
}

pub(crate) fn configured_for(settings: &ServerSettings, creds: &ServerCredentials) -> bool {
    !settings.address.trim().is_empty() && creds.has_required()
}

/// Normalize the configured server base URL by trimming whitespace and
/// stripping any trailing `/` characters.
pub(crate) fn normalize_base_url(raw: &str) -> Result<String, String> {
    let mut trimmed = raw.trim().to_owned();
    while trimmed.ends_with('/') {
        trimmed.pop();
    }
    if trimmed.is_empty() {
        return Err(NOT_CONFIGURED_ERROR.to_owned());
    }
    let parsed = url::Url::parse(&trimmed).map_err(|_| {
        "Server address must be a valid URL starting with https:// (or http://).".to_owned()
    })?;
    match parsed.scheme() {
        "https" | "http" if parsed.host_str().is_some() => Ok(trimmed),
        _ => Err(
            "Server address must be a valid URL starting with https:// (or http://).".to_owned(),
        ),
    }
}

/// Map a Hex dictation language selection (or `"auto"`) to the Sarvam code
/// accepted by `POST /v1/transcriptions`.
pub(crate) fn sarvam_language_code(hex_language: &str) -> &'static str {
    match hex_language.trim().to_ascii_lowercase().as_str() {
        "" | "auto" | "unknown" => "unknown",
        "en" | "en-in" => "en-IN",
        "hi" | "hi-in" => "hi-IN",
        "bn" | "bn-in" => "bn-IN",
        "kn" | "kn-in" => "kn-IN",
        "ml" | "ml-in" => "ml-IN",
        "mr" | "mr-in" => "mr-IN",
        "od" | "or" | "od-in" | "or-in" => "od-IN",
        "pa" | "pa-in" => "pa-IN",
        "ta" | "ta-in" => "ta-IN",
        "te" | "te-in" => "te-IN",
        "gu" | "gu-in" => "gu-IN",
        "as" | "as-in" => "as-IN",
        "ur" | "ur-in" => "ur-IN",
        "ne" | "ne-in" => "ne-IN",
        "kok" | "kok-in" => "kok-IN",
        "ks" | "ks-in" => "ks-IN",
        "sd" | "sd-in" => "sd-IN",
        "sa" | "sa-in" => "sa-IN",
        "sat" | "sat-in" => "sat-IN",
        "mni" | "mni-in" => "mni-IN",
        "brx" | "brx-in" => "brx-IN",
        "mai" | "mai-in" => "mai-IN",
        "doi" | "doi-in" => "doi-IN",
        _ => "unknown",
    }
}

/// Truncate Vocabulary terms to at most `max_terms` entries of at most
/// `max_chars` characters.
pub(crate) fn bounded_keyterms_with_cap(
    terms: impl IntoIterator<Item = String>,
    max_terms: usize,
    max_chars: usize,
) -> Vec<String> {
    let mut out = Vec::new();
    for term in terms {
        let trimmed = term.trim();
        if trimmed.is_empty() {
            continue;
        }
        let capped: String = trimmed.chars().take(max_chars).collect();
        if !capped.is_empty() {
            out.push(capped);
            if out.len() >= max_terms {
                break;
            }
        }
    }
    out
}

/// Truncate Vocabulary terms to at most 50 entries of at most 64 characters
/// (Sarvam `saaras:v4` keyterms cap).
pub(crate) fn bounded_keyterms(terms: impl IntoIterator<Item = String>) -> Vec<String> {
    bounded_keyterms_with_cap(terms, MAX_KEYTERMS, MAX_KEYTERM_CHARS)
}

/// Encode mono 16 kHz `f32` audio into a standard 44-byte header 16-bit PCM WAV.
pub(crate) fn build_pcm_wav(samples: &[f32]) -> Vec<u8> {
    let data_len = samples.len().saturating_mul(2);
    let riff_len = 36_u32.saturating_add(u32::try_from(data_len).unwrap_or(u32::MAX - 36));
    let data_len_u32 = u32::try_from(data_len).unwrap_or(u32::MAX);
    let byte_rate = SAMPLE_RATE_HZ * 2;
    let mut wav = Vec::with_capacity(44 + data_len);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_len.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&SAMPLE_RATE_HZ.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len_u32.to_le_bytes());
    for &sample in samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let scaled = (clamped * 32_767.0).round() as i16;
        wav.extend_from_slice(&scaled.to_le_bytes());
    }
    wav
}

/// RFC 4648 base64 without line wrapping.
pub(crate) fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[derive(Deserialize)]
struct ErrorEnvelope {
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Debug)]
enum RequestFailure {
    Retryable(String),
    Fatal(String),
}

impl RequestFailure {
    fn message(self) -> String {
        match self {
            Self::Retryable(message) | Self::Fatal(message) => message,
        }
    }
}

fn map_error_response(status: u16, body: &str) -> RequestFailure {
    let parsed = serde_json::from_str::<ErrorEnvelope>(body).ok();
    let code = parsed
        .as_ref()
        .and_then(|env| env.error.as_deref().or(env.code.as_deref()))
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let detail = parsed
        .as_ref()
        .and_then(|env| env.message.as_deref())
        .map(str::trim)
        .filter(|msg| !msg.is_empty());

    match (status, code.as_str()) {
        (401, "invalid_sarvam_key") => RequestFailure::Fatal(INVALID_SARVAM_KEY_ERROR.to_owned()),
        (401, _) => RequestFailure::Fatal(UNAUTHENTICATED_ERROR.to_owned()),
        (402, _) => {
            SARVAM_CREDITS_EXHAUSTED.store(true, Ordering::Release);
            RequestFailure::Fatal(SARVAM_CREDITS_EXHAUSTED_ERROR.to_owned())
        }
        (429, _) => RequestFailure::Retryable(RATE_LIMITED_ERROR.to_owned()),
        (502, _) => RequestFailure::Retryable(TRANSCRIPTION_FAILED_ERROR.to_owned()),
        (400, "missing_sarvam_key") => {
            RequestFailure::Fatal("Sarvam API key is missing. Check it in Settings.".to_owned())
        }
        (400, "unsupported_language") => RequestFailure::Fatal(
            "The selected language isn't supported by the transcription server.".to_owned(),
        ),
        (413, _) => RequestFailure::Fatal(
            "Audio segment is too long for the transcription server.".to_owned(),
        ),
        (415, _) => RequestFailure::Fatal(
            "Audio format was rejected by the transcription server.".to_owned(),
        ),
        (500..=599, _) => {
            let msg = detail
                .map(|msg| format!("Server returned HTTP {status}: {msg}"))
                .unwrap_or_else(|| format!("Server returned HTTP {status}"));
            RequestFailure::Retryable(msg)
        }
        _ => {
            let suffix = detail
                .or((!code.is_empty()).then_some(code.as_str()))
                .map(|text| format!(": {text}"))
                .unwrap_or_default();
            RequestFailure::Fatal(format!("Server returned HTTP {status}{suffix}"))
        }
    }
}

fn status_agent(url: &str, timeout: Duration) -> ureq::Agent {
    crate::net::agent(url, |config| {
        config
            .http_status_as_error(false)
            .timeout_global(Some(timeout))
    })
}

/// Query `GET /v1/status` with `Authorization: Bearer <access_key>` and return
/// `"Connected"` or the exact user-facing error.
pub(crate) fn check_connection(address: &str, access_key: &str) -> Result<String, String> {
    let base = normalize_base_url(address)?;
    let access_key = access_key.trim();
    if access_key.is_empty() {
        return Err("Enter an access key before checking the connection.".to_owned());
    }
    let url = format!("{base}/v1/status");
    let auth = format!("Bearer {access_key}");
    let mut response = status_agent(&url, Duration::from_secs(15))
        .get(&url)
        .header("Authorization", &auth)
        .call()
        .map_err(|error| crate::net::unreachable(&url, &error))?;
    let status = response.status();
    let body = response.body_mut().read_to_string().unwrap_or_default();
    if status == StatusCode::OK {
        Ok("Connected".to_owned())
    } else {
        Err(map_error_response(status.as_u16(), &body).message())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TranscribeRequest<'a> {
    audio: &'a str,
    language_code: &'a str,
    keyterms: &'a [String],
    script: &'a str,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct SarvamUsage {
    #[serde(
        default,
        alias = "duration_seconds",
        alias = "audio_seconds",
        alias = "audioSeconds",
        alias = "duration",
        alias = "seconds"
    )]
    duration_seconds: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranscribeResponse {
    transcript: String,
    #[serde(default)]
    #[allow(dead_code)]
    language_code: Option<String>,
    #[serde(default)]
    usage: Option<SarvamUsage>,
    /// Per-Sarvam-call timings the Worker reports (1.4.3); absent from an
    /// older server, which the app then measures as one round trip.
    #[serde(default)]
    calls: Option<Vec<TranscriptionCall>>,
}

/// An encoded WAV segment ready to POST to `/v1/transcriptions`.
pub(crate) struct PreparedSegment {
    audio_b64: String,
    duration_ms: u64,
}

impl PreparedSegment {
    pub(crate) fn from_samples(samples: &[f32]) -> Self {
        let wav = build_pcm_wav(samples);
        let duration_ms = ((samples.len() as u64) * 1_000) / u64::from(SAMPLE_RATE_HZ);
        Self {
            audio_b64: encode_base64(&wav),
            duration_ms,
        }
    }
}

/// Transcribe a single WAV segment (`<= 30 s`) against `/v1/transcriptions`,
/// retrying twice after 0.8 s and 2.5 s on network or server errors.
pub(crate) fn transcribe_segment(
    segment: &PreparedSegment,
    language_code: &str,
    keyterms: &[String],
    script: ServerScript,
) -> Result<String, String> {
    let settings = current_settings();
    let creds = load_credentials();
    transcribe_segment_with(
        &settings,
        &creds,
        segment,
        language_code,
        keyterms,
        script,
        |delay| {
            std::thread::sleep(delay);
        },
    )
}

fn transcribe_segment_with(
    settings: &ServerSettings,
    creds: &ServerCredentials,
    segment: &PreparedSegment,
    language_code: &str,
    keyterms: &[String],
    script: ServerScript,
    mut sleep: impl FnMut(Duration),
) -> Result<String, String> {
    if !configured_for(settings, creds) {
        return Err(NOT_CONFIGURED_ERROR.to_owned());
    }
    let base = normalize_base_url(&settings.address)?;
    let url = format!("{base}/v1/transcriptions");
    let auth = format!("Bearer {}", creds.access_key.trim());
    let sarvam_key = creds.sarvam_api_key.trim();
    let mapped_language = sarvam_language_code(language_code);
    let payload = TranscribeRequest {
        audio: &segment.audio_b64,
        language_code: mapped_language,
        keyterms,
        script: script.api_value(),
    };

    for attempt in 0..MAX_TRANSCRIBE_ATTEMPTS {
        let generation = transcription_breakdown_generation();
        let attempt_started = std::time::Instant::now();
        let attempt_result = send_transcribe_once(&url, &auth, sarvam_key, &payload);
        let attempt_ms = attempt_started.elapsed().as_millis() as u64;
        match attempt_result {
            Ok(response) => {
                record_sarvam_audio_ms(response.reported_ms.unwrap_or(segment.duration_ms));
                match response.calls {
                    Some(calls) if !calls.is_empty() => {
                        record_segment_calls(generation, calls, true);
                    }
                    // An older server reports no per-call split: the one
                    // number the app honestly has is this request's measured
                    // round trip, labelled as such by `detailed: false`.
                    _ => record_segment_calls(
                        generation,
                        vec![TranscriptionCall {
                            mode: script.api_value().to_owned(),
                            ms: attempt_ms,
                        }],
                        false,
                    ),
                }
                return Ok(response.transcript);
            }
            Err(RequestFailure::Fatal(error)) => return Err(error),
            Err(RequestFailure::Retryable(error)) => {
                if let Some(&delay) = RETRY_DELAYS.get(attempt) {
                    tracing::warn!(
                        attempt = attempt + 1,
                        delay_ms = delay.as_millis() as u64,
                        %error,
                        "retrying server transcription segment"
                    );
                    sleep(delay);
                } else {
                    return Err(error);
                }
            }
        }
    }
    Err(TRANSCRIPTION_FAILED_ERROR.to_owned())
}

/// One successful `/v1/transcriptions` answer: the transcript, Sarvam's
/// reported audio seconds (when present), and the Worker's per-call
/// breakdown (when the server reports one).
struct SegmentResponse {
    transcript: String,
    reported_ms: Option<u64>,
    calls: Option<Vec<TranscriptionCall>>,
}

fn send_transcribe_once(
    url: &str,
    auth: &str,
    sarvam_key: &str,
    payload: &TranscribeRequest<'_>,
) -> Result<SegmentResponse, RequestFailure> {
    let mut response = status_agent(url, Duration::from_secs(45))
        .post(url)
        .header("Authorization", auth)
        .header("x-sarvam-api-key", sarvam_key)
        .send_json(payload)
        .map_err(|error| RequestFailure::Retryable(crate::net::unreachable(url, &error)))?;
    let status = response.status();
    let body = response.body_mut().read_to_string().unwrap_or_default();
    if status != StatusCode::OK {
        return Err(map_error_response(status.as_u16(), &body));
    }
    let parsed: TranscribeResponse = serde_json::from_str(&body)
        .map_err(|_| RequestFailure::Retryable(TRANSCRIPTION_FAILED_ERROR.to_owned()))?;
    let reported_ms = parsed
        .usage
        .and_then(|u| u.duration_seconds)
        .filter(|secs| secs.is_finite() && *secs > 0.0)
        .map(|secs| (secs * 1_000.0).round() as u64);
    Ok(SegmentResponse {
        transcript: parsed.transcript,
        reported_ms,
        calls: parsed.calls,
    })
}

#[derive(Serialize)]
struct PolishRequest<'a> {
    text: &'a str,
    style: &'a str,
    /// The user's edited cleanup prompt, when one is saved; absent means
    /// the Worker uses its built-in instructions. An older server ignores
    /// the field and keeps its built-in instructions.
    #[serde(skip_serializing_if = "Option::is_none")]
    prompt: Option<&'a str>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiUsageMetadata {
    #[serde(default, alias = "total_token_count")]
    total_token_count: Option<u64>,
    #[serde(default, alias = "prompt_token_count")]
    prompt_token_count: Option<u64>,
    #[serde(default, alias = "candidates_token_count")]
    candidates_token_count: Option<u64>,
}

impl GeminiUsageMetadata {
    fn tokens(&self) -> u64 {
        self.total_token_count.unwrap_or_else(|| {
            self.prompt_token_count
                .unwrap_or(0)
                .saturating_add(self.candidates_token_count.unwrap_or(0))
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PolishResponse {
    text: String,
    #[serde(default)]
    is_polished: bool,
    #[serde(default)]
    #[allow(dead_code)]
    reason: Option<String>,
    #[serde(default, alias = "usage_metadata")]
    usage_metadata: Option<GeminiUsageMetadata>,
}

/// Optionally polish the finished transcript using the selected AI Cleanup
/// provider (Off / Gemini / Groq / Custom). Always fails open to raw text and
/// returns the cleanup status record alongside raw + final text.
pub(crate) fn maybe_polish_with_status(raw: String) -> PolishOutcome {
    let settings = current_settings();
    let creds = load_credentials();
    let outcome = maybe_polish_detailed(&settings, &creds, raw);
    record_last_cleanup(&outcome.record);
    outcome
}

/// Optionally polish the finished transcript using the selected AI Cleanup
/// provider (Off / Gemini / Groq). Always fails open to raw text.
pub(crate) fn maybe_polish_transcript(raw: String) -> String {
    maybe_polish_with_status(raw).text
}

#[cfg_attr(not(test), allow(dead_code))]
fn maybe_polish_with(settings: &ServerSettings, creds: &ServerCredentials, raw: String) -> String {
    maybe_polish_detailed(settings, creds, raw).text
}

/// The cleanup prompt a dictation uses: the user's edited prompt when one
/// is saved, else the built-in default. Returns (label, text); the text
/// never carries a key or secret — only the prompt.
pub(crate) fn effective_cleanup_prompt(settings: &ServerSettings) -> (String, String) {
    use crate::history::{CUSTOM_CLEANUP_PROMPT_LABEL, DEFAULT_CLEANUP_PROMPT_LABEL};
    match settings
        .cleanup_prompt
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        Some(edited) => (CUSTOM_CLEANUP_PROMPT_LABEL.to_owned(), edited.to_owned()),
        None => (
            DEFAULT_CLEANUP_PROMPT_LABEL.to_owned(),
            crate::custom_transcription::CLEANUP_SYSTEM_PROMPT.to_owned(),
        ),
    }
}

const HINGLISH_CLEANUP_RULE: &str = "Script rule: Write Hindi ONLY in Roman Hinglish letters, never Devanagari script. If the transcript contains any Devanagari words, transliterate those Hindi words into Roman Hinglish letters; do not translate to English, do not change meaning or words, and keep English words as they are. Example: \"मेरा नाम बसंत कुमार है\" -> \"mera naam Basant Kumar hai\".";

const TRANSLITERATE_ONLY_PROMPT: &str = "Transliterate every Devanagari Hindi word in the text into Roman Hinglish letters. Do not translate to English, do not change meaning or words, keep English and Roman words as they are, and never output Devanagari script. Example: \"मेरा नाम बसंत कुमार है\" -> \"mera naam Basant Kumar hai\". Return only the transliterated text.";

/// True when `text` contains any code point in the Devanagari Unicode block
/// (`U+0900..=U+097F`).
pub(crate) fn contains_devanagari(text: &str) -> bool {
    text.chars().any(|ch| matches!(ch, '\u{0900}'..='\u{097F}'))
}

fn vocabulary_addendum(vocabulary_terms: &[String]) -> Option<String> {
    if vocabulary_terms.is_empty() {
        return None;
    }
    Some(format!(
        "Vocabulary (use these exact spellings when spoken or misheard, fixing similar-sounding mistakes to match): {}",
        vocabulary_terms.join(", ")
    ))
}

/// Builds the full cleanup prompt sent to every cleanup provider by preserving
/// `base_prompt` verbatim at the start and appending the Hinglish Roman-script
/// rule plus the saved exact-spelling vocabulary (when non-empty).
pub(crate) fn build_cleanup_prompt(base_prompt: &str, vocabulary_terms: &[String]) -> String {
    let mut prompt = base_prompt.to_owned();
    if !prompt.is_empty() {
        prompt.push_str("\n\n");
    }
    prompt.push_str(HINGLISH_CLEANUP_RULE);
    if let Some(vocab) = vocabulary_addendum(vocabulary_terms) {
        prompt.push_str("\n\n");
        prompt.push_str(&vocab);
    }
    prompt
}

/// Builds the single transliterate-only retry prompt used when the first
/// cleanup pass still contains Devanagari characters.
pub(crate) fn build_transliterate_only_prompt(vocabulary_terms: &[String]) -> String {
    match vocabulary_addendum(vocabulary_terms) {
        Some(vocab) => format!("{TRANSLITERATE_ONLY_PROMPT}\n\n{vocab}"),
        None => TRANSLITERATE_ONLY_PROMPT.to_owned(),
    }
}

/// Runs the initial cleanup pass and, if the output still contains Devanagari,
/// retries the same cleanup provider ONCE with `transliterate_prompt`. Uses the
/// retry output only if it is non-empty and contains no Devanagari; otherwise
/// fails open to the first cleaned output so text is never lost.
#[cfg(test)]
pub(crate) fn polish_with_devanagari_guard(
    raw: &str,
    initial_prompt: &str,
    transliterate_prompt: &str,
    mut run_provider: impl FnMut(&str, &str) -> Result<String, String>,
) -> Result<String, String> {
    let first = run_provider(raw, initial_prompt)?;
    if !contains_devanagari(&first) {
        return Ok(first);
    }
    tracing::info!(
        "AI cleanup result still contained Devanagari; retrying once with transliterate-only prompt"
    );
    match run_provider(&first, transliterate_prompt) {
        Ok(retried) if !retried.trim().is_empty() && !contains_devanagari(&retried) => Ok(retried),
        Ok(_) | Err(_) => Ok(first),
    }
}

pub(crate) fn maybe_polish_detailed(
    settings: &ServerSettings,
    creds: &ServerCredentials,
    raw: String,
) -> PolishOutcome {
    let vocabulary_terms = bounded_keyterms_with_cap(
        crate::dictation::vocabulary::terms(),
        MAX_CLEANUP_VOCABULARY_TERMS,
        MAX_KEYTERM_CHARS,
    );
    maybe_polish_detailed_with(
        settings,
        creds,
        raw,
        &vocabulary_terms,
        |provider, text, prompt| match provider {
            CleanupProvider::Off => unreachable!(),
            CleanupProvider::Groq => crate::groq_transcription::polish_with_groq_detailed(
                &creds.groq_api_key,
                text,
                Some(prompt),
            ),
            CleanupProvider::Gemini => {
                polish_with_gemini_detailed(settings, creds, text, Some(prompt))
            }
            CleanupProvider::Custom => {
                let connector = settings
                    .cleanup_custom_id
                    .as_deref()
                    .and_then(|id| {
                        settings
                            .custom_connectors
                            .iter()
                            .find(|connector| connector.id == id)
                    })
                    .ok_or_else(|| "Custom cleanup connector not found".to_owned())?;
                crate::custom_transcription::polish_with_custom_detailed(
                    connector,
                    text,
                    Some(prompt),
                )
            }
        },
    )
}

/// Resolves which provider should run the transliterate-only pass when text
/// still contains Devanagari. Reuses the configured cleanup provider even
/// when the AI Cleanup toggle is OFF, or falls back to any configured cleanup
/// credentials when `cleanup_provider` is `Off`.
pub(crate) fn resolve_transliterate_provider(
    settings: &ServerSettings,
    creds: &ServerCredentials,
) -> Option<CleanupProvider> {
    if settings.cleanup_provider != CleanupProvider::Off {
        return Some(settings.cleanup_provider);
    }
    if !creds.gemini_api_key.trim().is_empty()
        && !creds.access_key.trim().is_empty()
        && !settings.address.trim().is_empty()
    {
        return Some(CleanupProvider::Gemini);
    }
    if !creds.groq_api_key.trim().is_empty() {
        return Some(CleanupProvider::Groq);
    }
    settings
        .cleanup_custom_id
        .as_deref()
        .and_then(|id| {
            settings
                .custom_connectors
                .iter()
                .find(|c| c.id == id && c.kind.is_cleanup())
        })
        .map(|_| CleanupProvider::Custom)
}

/// Converts any remaining Devanagari (`U+0900..=U+097F`) to Roman Hinglish
/// using the transliterate-only prompt, independent of the AI Cleanup toggle.
/// Leaves non-Devanagari text untouched without calling any provider, and fails
/// open to `text` on any error or empty/still-Devanagari output.
fn transliterate_devanagari_if_needed(
    text: String,
    provider: Option<CleanupProvider>,
    vocabulary_terms: &[String],
    run_provider: &mut impl FnMut(CleanupProvider, &str, &str) -> Result<String, String>,
) -> (String, bool) {
    if !contains_devanagari(&text) {
        return (text, false);
    }
    let Some(provider) = provider else {
        return (text, false);
    };
    let transliterate_prompt = build_transliterate_only_prompt(vocabulary_terms);
    tracing::info!(
        ?provider,
        "Transcript contains Devanagari; running Roman Hinglish transliteration"
    );
    match run_provider(provider, &text, &transliterate_prompt) {
        Ok(converted) if !converted.trim().is_empty() && !contains_devanagari(&converted) => {
            (converted, true)
        }
        Ok(_) | Err(_) => (text, false),
    }
}

pub(crate) fn maybe_polish_detailed_with(
    settings: &ServerSettings,
    creds: &ServerCredentials,
    raw: String,
    vocabulary_terms: &[String],
    mut run_provider: impl FnMut(CleanupProvider, &str, &str) -> Result<String, String>,
) -> PolishOutcome {
    use crate::history::{CleanupOutcomeKind, CleanupRecord};
    if raw.trim().is_empty() {
        return PolishOutcome {
            text: raw.clone(),
            raw,
            record: CleanupRecord {
                kind: CleanupOutcomeKind::Off,
                provider: None,
                error: None,
                duration_ms: None,
                word_changes: None,
                prompt_label: None,
                prompt_text: None,
            },
            vocabulary_terms: None,
            script_converted: false,
        };
    }

    let translit_provider = resolve_transliterate_provider(settings, creds);

    // Step 1: AI Cleanup decision (only when AI Cleanup is ON and a provider is selected).
    if !settings.cleanup_enabled || settings.cleanup_provider == CleanupProvider::Off {
        let (text, script_converted) = transliterate_devanagari_if_needed(
            raw.clone(),
            translit_provider,
            vocabulary_terms,
            &mut run_provider,
        );
        return PolishOutcome {
            raw,
            text,
            record: CleanupRecord {
                kind: CleanupOutcomeKind::Off,
                provider: None,
                error: None,
                duration_ms: None,
                word_changes: None,
                prompt_label: None,
                prompt_text: None,
            },
            vocabulary_terms: None,
            script_converted,
        };
    }

    let provider_name = match settings.cleanup_provider {
        CleanupProvider::Off => unreachable!(),
        CleanupProvider::Groq => "Groq".to_owned(),
        CleanupProvider::Gemini => "Gemini".to_owned(),
        CleanupProvider::Custom => {
            let Some(connector) = settings.cleanup_custom_id.as_deref().and_then(|id| {
                settings
                    .custom_connectors
                    .iter()
                    .find(|connector| connector.id == id)
            }) else {
                let (text, script_converted) = transliterate_devanagari_if_needed(
                    raw.clone(),
                    None,
                    vocabulary_terms,
                    &mut run_provider,
                );
                return PolishOutcome {
                    raw,
                    text,
                    record: CleanupRecord {
                        kind: CleanupOutcomeKind::Failed,
                        provider: Some("Custom".to_owned()),
                        error: Some("Custom cleanup connector not found".to_owned()),
                        duration_ms: None,
                        word_changes: None,
                        prompt_label: None,
                        prompt_text: None,
                    },
                    vocabulary_terms: None,
                    script_converted,
                };
            };
            connector.name.clone()
        }
    };
    // Real measured cleanup duration: from the provider call's start to its
    // answer, so History shows what cleanup actually cost — never an estimate.
    let cleanup_started = std::time::Instant::now();
    // Preserve the user's base prompt verbatim at the start (or the built-in
    // default when unedited) and append the Hinglish script rule + vocabulary.
    let (prompt_label, base_prompt) = effective_cleanup_prompt(settings);
    let full_prompt = build_cleanup_prompt(&base_prompt, vocabulary_terms);
    let provider = settings.cleanup_provider;
    let cleanup_result = run_provider(provider, &raw, &full_prompt);
    let duration_ms = Some(cleanup_started.elapsed().as_millis() as u64);
    let prompt_label = Some(prompt_label);
    let prompt_text = Some(full_prompt);
    let vocabulary_terms_count = Some(vocabulary_terms.len());

    // Step 2: Script conversion runs as its own step after the cleanup decision
    // whenever Devanagari survives, failing open to the pre-conversion text.
    let (text, step2_converted, record) = match cleanup_result {
        Ok(cleaned) => {
            let (final_text, step2_converted) = transliterate_devanagari_if_needed(
                cleaned,
                translit_provider,
                vocabulary_terms,
                &mut run_provider,
            );
            let word_changes = Some(crate::history::cleanup_word_changes(&raw, &final_text));
            (
                final_text,
                step2_converted,
                CleanupRecord {
                    kind: CleanupOutcomeKind::Cleaned,
                    provider: Some(provider_name),
                    error: None,
                    duration_ms,
                    word_changes,
                    prompt_label,
                    prompt_text,
                },
            )
        }
        Err(error) => {
            let (final_text, step2_converted) = transliterate_devanagari_if_needed(
                raw.clone(),
                translit_provider,
                vocabulary_terms,
                &mut run_provider,
            );
            (
                final_text,
                step2_converted,
                CleanupRecord {
                    kind: CleanupOutcomeKind::Failed,
                    provider: Some(provider_name),
                    error: Some(error),
                    duration_ms,
                    word_changes: None,
                    prompt_label,
                    prompt_text,
                },
            )
        }
    };
    let script_converted =
        step2_converted || (contains_devanagari(&raw) && !contains_devanagari(&text));
    PolishOutcome {
        raw,
        text,
        record,
        vocabulary_terms: vocabulary_terms_count,
        script_converted,
    }
}

pub(crate) enum CleanupAttempt {
    Retryable(String),
    Fatal(String),
}

const CLEANUP_RETRY_DELAY: Duration = Duration::from_millis(300);

/// Retries an AI Cleanup request once when a transient error occurs (network
/// hiccup, 429/5xx, or Worker `"error"`), while returning permanent errors
/// immediately. Callers still fail open to raw text on `Err`.
pub(crate) fn retry_cleanup_once(
    mut attempt: impl FnMut() -> Result<String, CleanupAttempt>,
    mut sleep: impl FnMut(Duration),
) -> Result<String, String> {
    match attempt() {
        Ok(cleaned) => Ok(cleaned),
        Err(CleanupAttempt::Fatal(error)) => Err(error),
        Err(CleanupAttempt::Retryable(first_error)) => {
            tracing::warn!(error = %first_error, "retrying transient AI cleanup failure once");
            sleep(CLEANUP_RETRY_DELAY);
            match attempt() {
                Ok(cleaned) => Ok(cleaned),
                Err(CleanupAttempt::Fatal(error) | CleanupAttempt::Retryable(error)) => Err(error),
            }
        }
    }
}

fn polish_with_gemini_detailed(
    settings: &ServerSettings,
    creds: &ServerCredentials,
    raw: &str,
    custom_prompt: Option<&str>,
) -> Result<String, String> {
    let gemini_key = creds.gemini_api_key.trim();
    let access_key = creds.access_key.trim();
    if gemini_key.is_empty() {
        return Err("Missing Gemini API key".to_owned());
    }
    if access_key.is_empty() || settings.address.trim().is_empty() {
        return Err("Awaz server address or access key not configured".to_owned());
    }
    let base = normalize_base_url(&settings.address)?;
    let url = format!("{base}/v1/polish");
    let auth = format!("Bearer {access_key}");
    let prompt = custom_prompt.unwrap_or(crate::custom_transcription::CLEANUP_SYSTEM_PROMPT);
    let payload = PolishRequest {
        text: raw,
        style: "neutral",
        prompt: Some(prompt),
    };
    retry_cleanup_once(
        || polish_gemini_once(&url, &auth, gemini_key, &payload),
        std::thread::sleep,
    )
}

fn polish_gemini_once(
    url: &str,
    auth: &str,
    gemini_key: &str,
    payload: &PolishRequest<'_>,
) -> Result<String, CleanupAttempt> {
    let mut response = status_agent(url, Duration::from_secs(20))
        .post(url)
        .header("Authorization", auth)
        .header("x-gemini-api-key", gemini_key)
        .send_json(payload)
        .map_err(|error| CleanupAttempt::Retryable(crate::net::unreachable(url, &error)))?;
    let status = response.status();
    let body = response.body_mut().read_to_string().unwrap_or_default();
    if status != StatusCode::OK {
        let message = format!("Polish returned HTTP {}", status.as_u16());
        return Err(if matches!(status.as_u16(), 429 | 500..=599) {
            CleanupAttempt::Retryable(message)
        } else {
            CleanupAttempt::Fatal(message)
        });
    }
    let resp = serde_json::from_str::<PolishResponse>(&body)
        .map_err(|_| CleanupAttempt::Retryable("Invalid Gemini polish response".to_owned()))?;
    if let Some(tokens) = resp
        .usage_metadata
        .as_ref()
        .map(GeminiUsageMetadata::tokens)
    {
        record_gemini_tokens(tokens);
    }
    if resp.is_polished && !resp.text.is_empty() {
        Ok(resp.text)
    } else {
        let reason = resp
            .reason
            .unwrap_or_else(|| "Gemini returned unpolished text".to_owned());
        if reason == "error" {
            Err(CleanupAttempt::Retryable(
                "Gemini polish request failed or timed out".to_owned(),
            ))
        } else {
            Err(CleanupAttempt::Fatal(reason))
        }
    }
}

/// Warm the Worker's Gemini connection in the background while speaking when
/// AI Cleanup is enabled with Gemini and credentials are saved.
pub(crate) fn warm_polish_if_enabled() {
    let settings = current_settings();
    if !settings.cleanup_enabled || settings.cleanup_provider != CleanupProvider::Gemini {
        return;
    }
    let creds = load_credentials();
    if creds.gemini_api_key.trim().is_empty()
        || creds.access_key.trim().is_empty()
        || settings.address.trim().is_empty()
    {
        return;
    }
    let Ok(base) = normalize_base_url(&settings.address) else {
        return;
    };
    let url = format!("{base}/v1/polish/warm");
    let auth = format!("Bearer {}", creds.access_key.trim());
    let _ = std::thread::Builder::new()
        .name("awaz-polish-warm".to_owned())
        .spawn(move || {
            let _ = status_agent(&url, Duration::from_secs(10))
                .post(&url)
                .header("Authorization", &auth)
                .send_empty();
        });
}

/// Transcribe an entire clip sequentially in `<= 28 s` pause-cut chunks when
/// invoked synchronously (non-streaming `transcribe_clip` or History retry),
/// returning `(raw_joined_transcript, keyterms_sent)` before AI Cleanup.
/// Opens a fresh call breakdown for this dictation.
pub(crate) fn transcribe_clip_samples_raw_with_vocab(
    samples: &[f32],
    language: &str,
) -> Result<(String, usize), String> {
    begin_transcription_breakdown();
    transcribe_samples_raw_with_vocab(samples, language)
}

/// The unsealed tail of a streamed dictation: the same segment calls, but
/// the streamed prefix already opened this dictation's breakdown — no reset,
/// so the tail's calls join the prefix's instead of wiping them.
pub(crate) fn transcribe_tail_samples_raw(
    samples: &[f32],
    language: &str,
) -> Result<String, String> {
    transcribe_samples_raw_with_vocab(samples, language).map(|(text, _)| text)
}

fn transcribe_samples_raw_with_vocab(
    samples: &[f32],
    language: &str,
) -> Result<(String, usize), String> {
    if !is_configured() {
        return Err(NOT_CONFIGURED_ERROR.to_owned());
    }
    let settings = current_settings();
    let keyterms = bounded_keyterms(crate::dictation::vocabulary::terms());
    let vocab_count = keyterms.len();
    if samples.is_empty() {
        return Ok((String::new(), vocab_count));
    }
    let chunks = segment_samples_at_pauses(samples);
    let mut parts = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        if chunk.is_empty() {
            continue;
        }
        // Silence-only segments are never sent (streaming rule): the server
        // would answer them empty anyway.
        if !streaming::segment_holds_speech(&chunk) {
            continue;
        }
        let prepared = PreparedSegment::from_samples(&chunk);
        let part = transcribe_segment(&prepared, language, &keyterms, settings.script)?;
        if !part.trim().is_empty() {
            parts.push(part);
        }
    }
    Ok((
        crate::transcription::engine::join_chunk_transcripts(&parts, &keyterms),
        vocab_count,
    ))
}

/// Split `samples` into chunks of at most [`MAX_SEGMENT_SAMPLES`] (28 s),
/// cutting cleanly at natural pauses using [`PauseSegmenter`] — the same
/// pause detector the local chunked path builds on. A clip with no pause
/// long enough to cut at is split at the 28 s cap instead.
pub(crate) fn segment_samples_at_pauses(samples: &[f32]) -> Vec<Vec<f32>> {
    use crate::transcription::pause_segmenter::{FRAME_SAMPLES, PauseSegmenter};

    if samples.len() <= MAX_SEGMENT_SAMPLES {
        return vec![samples.to_vec()];
    }
    let mut segmenter = PauseSegmenter::for_dictation();
    let mut out = Vec::new();
    let mut current_start = 0usize;
    let mut cursor = 0usize;
    while cursor < samples.len() {
        let next = (cursor + FRAME_SAMPLES).min(samples.len());
        let frame = &samples[cursor..next];
        cursor = next;
        // Only full frames feed the segmenter: a short tail cannot hold a
        // pause the segmenter would cut at.
        let cut = if frame.len() == FRAME_SAMPLES {
            segmenter.push(frame)
        } else {
            None
        };
        let split_at = cut.filter(|&cut| cut > current_start).or_else(|| {
            if cursor.saturating_sub(current_start) >= MAX_SEGMENT_SAMPLES {
                Some(cursor)
            } else {
                None
            }
        });
        if let Some(split) = split_at {
            let bounded = split
                .min(current_start + MAX_SEGMENT_SAMPLES)
                .min(samples.len());
            if bounded > current_start {
                out.push(samples[current_start..bounded].to_vec());
                current_start = bounded;
                segmenter.set_piece_start(current_start);
            }
        }
    }
    if current_start < samples.len() {
        for piece in samples[current_start..].chunks(MAX_SEGMENT_SAMPLES) {
            out.push(piece.to_vec());
        }
    }
    out
}

#[cfg(test)]
mod tests;
