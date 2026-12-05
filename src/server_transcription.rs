//! Remote Server mode HTTPS client (Koto / Sarvam + optional Gemini polish).
//!
//! All outbound HTTPS goes through [`crate::net`] so system roots and proxies
//! work without spawning `curl`. Secret keys never touch `settings.json`; they
//! live in [`credentials`] (Windows Credential Manager).

mod credentials;

use std::sync::{OnceLock, RwLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ureq::http::StatusCode;

use crate::app_settings::{ServerScript, ServerSettings};

pub(crate) use credentials::{
    CredentialSlot, ServerCredentials, load_credentials, save_credential,
};

/// Model label written into History for Server-mode dictations.
pub(crate) const MODEL_LABEL: &str = "server (saaras:v4)";

/// Maximum audio chunk length sent per `/v1/transcriptions` call (under the
/// Worker's 30 s hard limit, cut at pauses where possible).
pub(crate) const MAX_SEGMENT_SAMPLES: usize = 28 * 16_000;
const SAMPLE_RATE_HZ: u32 = 16_000;
const MAX_KEYTERMS: usize = 50;
const MAX_KEYTERM_CHARS: usize = 64;
const MAX_TRANSCRIBE_ATTEMPTS: usize = 3;
const RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(800), Duration::from_millis(2_500)];

pub(crate) const NOT_CONFIGURED_ERROR: &str = "Server not configured — fill in Settings";
pub(crate) const UNAUTHENTICATED_ERROR: &str =
    "The access key does not match your Awaz server. Check it in Settings.";
pub(crate) const INVALID_SARVAM_KEY_ERROR: &str =
    "Sarvam did not accept your API key. Check it in Settings.";
pub(crate) const RATE_LIMITED_ERROR: &str = "Transcription is rate limited. Try again in a moment.";
pub(crate) const TRANSCRIPTION_FAILED_ERROR: &str = "Transcription service returned an error.";

static RUNTIME_SETTINGS: OnceLock<RwLock<ServerSettings>> = OnceLock::new();

fn runtime_lock() -> &'static RwLock<ServerSettings> {
    RUNTIME_SETTINGS.get_or_init(|| RwLock::new(ServerSettings::default()))
}

pub(crate) fn apply_settings(settings: &ServerSettings) {
    *runtime_lock()
        .write()
        .unwrap_or_else(|error| error.into_inner()) = settings.clone();
}

pub(crate) fn current_settings() -> ServerSettings {
    runtime_lock()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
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

/// Truncate Vocabulary terms to at most 50 entries of at most 64 characters.
pub(crate) fn bounded_keyterms(terms: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out = Vec::new();
    for term in terms {
        let trimmed = term.trim();
        if trimmed.is_empty() {
            continue;
        }
        let capped: String = trimmed.chars().take(MAX_KEYTERM_CHARS).collect();
        if !capped.is_empty() {
            out.push(capped);
            if out.len() >= MAX_KEYTERMS {
                break;
            }
        }
    }
    out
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranscribeResponse {
    transcript: String,
    #[serde(default)]
    #[allow(dead_code)]
    language_code: Option<String>,
}

/// An encoded WAV segment ready to POST to `/v1/transcriptions`.
pub(crate) struct PreparedSegment {
    audio_b64: String,
}

impl PreparedSegment {
    pub(crate) fn from_samples(samples: &[f32]) -> Self {
        let wav = build_pcm_wav(samples);
        Self {
            audio_b64: encode_base64(&wav),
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
        let attempt_result = send_transcribe_once(&url, &auth, sarvam_key, &payload);
        match attempt_result {
            Ok(transcript) => return Ok(transcript),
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

fn send_transcribe_once(
    url: &str,
    auth: &str,
    sarvam_key: &str,
    payload: &TranscribeRequest<'_>,
) -> Result<String, RequestFailure> {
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
    Ok(parsed.transcript)
}

#[derive(Serialize)]
struct PolishRequest<'a> {
    text: &'a str,
    style: &'a str,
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
}

/// Optionally polish the finished transcript with Gemini via `POST /v1/polish`.
/// Returns raw text if Tidy with Gemini is off, Gemini key is unset, the call
/// fails, or the Worker responds `isPolished: false`.
pub(crate) fn maybe_polish_transcript(raw: String) -> String {
    let settings = current_settings();
    let creds = load_credentials();
    maybe_polish_with(&settings, &creds, raw)
}

fn maybe_polish_with(settings: &ServerSettings, creds: &ServerCredentials, raw: String) -> String {
    if !settings.tidy_with_gemini || raw.trim().is_empty() {
        return raw;
    }
    let gemini_key = creds.gemini_api_key.trim();
    if gemini_key.is_empty() || !configured_for(settings, creds) {
        return raw;
    }
    let Ok(base) = normalize_base_url(&settings.address) else {
        return raw;
    };
    let url = format!("{base}/v1/polish");
    let auth = format!("Bearer {}", creds.access_key.trim());
    let payload = PolishRequest {
        text: &raw,
        style: "neutral",
    };
    let Ok(mut response) = status_agent(&url, Duration::from_secs(20))
        .post(&url)
        .header("Authorization", &auth)
        .header("x-gemini-api-key", gemini_key)
        .send_json(&payload)
    else {
        return raw;
    };
    if response.status() != StatusCode::OK {
        return raw;
    }
    let body = response.body_mut().read_to_string().unwrap_or_default();
    match serde_json::from_str::<PolishResponse>(&body) {
        Ok(resp) if resp.is_polished && !resp.text.is_empty() => resp.text,
        _ => raw,
    }
}

/// Warm the Worker's Gemini connection in the background while speaking when
/// Labs › Server mode and Tidy with Gemini are on and a Gemini key is saved.
pub(crate) fn warm_polish_if_enabled() {
    if !crate::labs::server_mode() {
        return;
    }
    let settings = current_settings();
    if !settings.tidy_with_gemini {
        return;
    }
    let creds = load_credentials();
    if creds.gemini_api_key.trim().is_empty() || !configured_for(&settings, &creds) {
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
/// invoked synchronously (non-streaming `transcribe_clip` or History retry).
pub(crate) fn transcribe_clip_samples(samples: &[f32], language: &str) -> Result<String, String> {
    if !is_configured() {
        return Err(NOT_CONFIGURED_ERROR.to_owned());
    }
    if samples.is_empty() {
        return Ok(String::new());
    }
    let settings = current_settings();
    let keyterms = bounded_keyterms(crate::dictation::vocabulary::terms());
    let chunks = segment_samples_at_pauses(samples);
    let mut parts = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        if chunk.is_empty() {
            continue;
        }
        let prepared = PreparedSegment::from_samples(&chunk);
        let part = transcribe_segment(&prepared, language, &keyterms, settings.script)?;
        if !part.trim().is_empty() {
            parts.push(part);
        }
    }
    let raw = crate::transcription::engine::join_chunk_transcripts(&parts, &keyterms);
    Ok(maybe_polish_transcript(raw))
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
