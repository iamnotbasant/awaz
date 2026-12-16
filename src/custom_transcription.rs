//! User-added OpenAI-compatible providers (custom connectors).
//!
//! Transcription posts multipart audio to `{base}/audio/transcriptions`
//! and cleanup posts `{base}/chat/completions`, like any OpenAI-compatible
//! server. Keys live in Windows Credential Manager (`Awaz/custom/<id>`)
//! and never in `settings.json`. All outbound HTTPS goes through
//! [`crate::net`] so system roots and proxies work without spawning `curl`.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ureq::http::StatusCode;
use zeroize::Zeroizing;

use crate::app_settings::{ConnectorKind, CustomConnector};
use crate::server_transcription::{
    bounded_keyterms, build_pcm_wav, current_settings, read_custom_key, segment_samples_at_pauses,
    write_custom_key,
};

/// The transcription prompt's language hint for a Hex language selection is
/// not needed here: OpenAI-compatible servers take an ISO 639-1 `language`.
pub(crate) const NOT_CONFIGURED_ERROR: &str =
    "Custom connector not configured — add its API key in Models";
pub(crate) const INVALID_KEY_ERROR: &str =
    "The connector did not accept your API key. Check it in Models.";
pub(crate) const RATE_LIMITED_ERROR: &str =
    "The connector rate limit was reached. Try again in a moment.";
pub(crate) const TRANSCRIPTION_FAILED_ERROR: &str =
    "Custom connector transcription returned an error.";

const MAX_TRANSCRIBE_ATTEMPTS: usize = 3;
const RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(800), Duration::from_millis(2_500)];

/// An owned copy of a connector's settings, so connection checks can run on
/// a worker thread without borrowing live settings.
#[derive(Clone, Debug)]
pub(crate) struct ConnectorSnapshot {
    pub kind: ConnectorKind,
    pub base_url: String,
    pub model: String,
}

impl From<&CustomConnector> for ConnectorSnapshot {
    fn from(connector: &CustomConnector) -> Self {
        Self {
            kind: connector.kind,
            base_url: connector.base_url.clone(),
            model: connector.model.clone(),
        }
    }
}

/// Today's local usage counters for one custom connector.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CustomUsage {
    pub day: i64,
    pub audio_ms: u64,
    pub cleanup_calls: u64,
}

static CUSTOM_USAGE_STATE: OnceLock<RwLock<HashMap<String, CustomUsage>>> = OnceLock::new();

fn custom_usage_lock() -> &'static RwLock<HashMap<String, CustomUsage>> {
    CUSTOM_USAGE_STATE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn today_day() -> i64 {
    crate::history::stats::local_day(crate::history::now_ms())
}

/// This app's usage counters for a connector today (live counters win over
/// the saved ones, which only update when settings save).
pub(crate) fn custom_usage_snapshot(id: &str) -> CustomUsage {
    let today = today_day();
    let live = custom_usage_lock()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .get(id)
        .copied()
        .unwrap_or_default();
    if live.day == today {
        return live;
    }
    let settings = current_settings();
    settings
        .custom_connectors
        .iter()
        .find(|connector| connector.id == id)
        .map(|connector| connector.for_day(today))
        .map(|connector| CustomUsage {
            day: connector.day,
            audio_ms: connector.audio_ms,
            cleanup_calls: connector.cleanup_calls,
        })
        .unwrap_or_default()
}

fn record_custom_usage(id: &str, audio_ms: u64, cleanup_calls: u64) {
    let today = today_day();
    let updated = {
        let mut guard = custom_usage_lock()
            .write()
            .unwrap_or_else(|error| error.into_inner());
        let entry = guard.entry(id.to_owned()).or_default();
        if entry.day != today {
            *entry = CustomUsage {
                day: today,
                ..Default::default()
            };
        }
        entry.audio_ms = entry.audio_ms.saturating_add(audio_ms);
        entry.cleanup_calls = entry.cleanup_calls.saturating_add(cleanup_calls);
        *entry
    };
    #[cfg(not(test))]
    persist_custom_usage(id, updated);
    #[cfg(test)]
    let _ = updated;
}

#[cfg(not(test))]
fn persist_custom_usage(id: &str, usage: CustomUsage) {
    let id = id.to_owned();
    let _ = std::thread::Builder::new()
        .name("awaz-custom-usage-save".to_owned())
        .spawn(move || {
            if let Ok(mut settings) = crate::app_settings::AppSettings::load() {
                let base = settings.clone();
                if let Some(connector) = settings
                    .server
                    .custom_connectors
                    .iter_mut()
                    .find(|connector| connector.id == id)
                {
                    let saved = connector.for_day(usage.day);
                    if saved.audio_ms != usage.audio_ms
                        || saved.cleanup_calls != usage.cleanup_calls
                    {
                        connector.day = usage.day;
                        connector.audio_ms = usage.audio_ms;
                        connector.cleanup_calls = usage.cleanup_calls;
                        let _ = base.update(&settings);
                    }
                }
            }
        });
}

/// Trim whitespace and trailing `/` off a base URL. Fails when the result is
/// not an `http(s)` URL.
pub(crate) fn normalize_base_url(raw: &str) -> Result<String, String> {
    let base = raw.trim().trim_end_matches('/');
    if base.starts_with("http://") || base.starts_with("https://") {
        Ok(base.to_owned())
    } else {
        Err("Enter a base URL starting with https://".to_owned())
    }
}

fn custom_agent(url: &str, timeout: Duration) -> ureq::Agent {
    crate::net::agent(url, |config| {
        config
            .http_status_as_error(false)
            .timeout_global(Some(timeout))
    })
}

/// Map a Hex language selection (`"auto"`, `"hi"`, `"hi-IN"`, `"en-IN"`,
/// ...) to the ISO 639-1 code OpenAI-compatible transcription expects.
fn transcription_language(hex_language: &str) -> Option<&'static str> {
    let normalized = hex_language.trim().to_ascii_lowercase();
    let base = normalized.split(['-', '_']).next().unwrap_or("");
    match base {
        "hi" => Some("hi"),
        "en" => Some("en"),
        _ => None,
    }
}

#[derive(Deserialize)]
struct OpenAiErrorEnvelope {
    #[serde(default)]
    error: Option<OpenAiErrorDetail>,
}

#[derive(Deserialize)]
struct OpenAiErrorDetail {
    #[serde(default)]
    message: Option<String>,
}

fn map_error_detail(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<OpenAiErrorEnvelope>(body)
        .ok()
        .and_then(|env| env.error)
        .and_then(|err| err.message)
        .map(|m| m.trim().to_owned())
        .filter(|m| !m.is_empty());
    match detail {
        Some(m) => format!("The connector returned HTTP {status}: {m}"),
        None => format!("The connector returned HTTP {status}"),
    }
}

enum AttemptError {
    Retryable {
        message: String,
        delay: Option<Duration>,
    },
    Fatal(String),
}

fn map_http_error(status: u16, body: &str) -> AttemptError {
    match status {
        400 | 401 | 403 => AttemptError::Fatal(INVALID_KEY_ERROR.to_owned()),
        429 => AttemptError::Retryable {
            message: RATE_LIMITED_ERROR.to_owned(),
            delay: None,
        },
        500..=599 => AttemptError::Retryable {
            message: map_error_detail(status, body),
            delay: None,
        },
        _ => AttemptError::Fatal(map_error_detail(status, body)),
    }
}

fn parse_retry_after(headers: &ureq::http::HeaderMap) -> Option<Duration> {
    headers
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map(Duration::from_secs)
}

/// Probe a connector's snapshot with its saved key: transcription connectors
/// ask `GET {base}/models`, cleanup-only connectors make one tiny chat call.
pub(crate) fn check_connection_snapshot(
    snapshot: &ConnectorSnapshot,
    api_key: &str,
) -> Result<String, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Enter an API key before checking the connection.".to_owned());
    }
    let base = normalize_base_url(&snapshot.base_url)?;
    if snapshot.kind.is_transcription() {
        let url = format!("{base}/models");
        let mut response = custom_agent(&url, Duration::from_secs(15))
            .get(&url)
            .header("Authorization", format!("Bearer {key}"))
            .call()
            .map_err(|error| crate::net::unreachable(&url, &error))?;
        let status = response.status();
        let body = response.body_mut().read_to_string().unwrap_or_default();
        match status {
            StatusCode::OK => Ok("Connected".to_owned()),
            StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                Err(INVALID_KEY_ERROR.to_owned())
            }
            StatusCode::TOO_MANY_REQUESTS => Err(RATE_LIMITED_ERROR.to_owned()),
            other => Err(map_error_detail(other.as_u16(), &body)),
        }
    } else {
        check_chat_connection(&base, key, &snapshot.model)
    }
}

fn check_chat_connection(base: &str, api_key: &str, model: &str) -> Result<String, String> {
    let url = format!("{base}/chat/completions");
    let payload = ChatRequest {
        model,
        messages: vec![ChatMessage {
            role: "user",
            content: "Reply with OK.",
        }],
        temperature: 0.0,
        max_tokens: Some(8),
    };
    let mut response = custom_agent(&url, Duration::from_secs(30))
        .post(&url)
        .header("Authorization", format!("Bearer {api_key}"))
        .send_json(&payload)
        .map_err(|error| crate::net::unreachable(&url, &error))?;
    let status = response.status();
    let body = response.body_mut().read_to_string().unwrap_or_default();
    match status {
        StatusCode::OK => Ok("Connected".to_owned()),
        StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            Err(INVALID_KEY_ERROR.to_owned())
        }
        StatusCode::TOO_MANY_REQUESTS => Err(RATE_LIMITED_ERROR.to_owned()),
        other => Err(map_error_detail(other.as_u16(), &body)),
    }
}

/// Probe a saved connector with its stored key.
pub(crate) fn check_connection(connector: &CustomConnector) -> Result<String, String> {
    let snapshot = ConnectorSnapshot::from(connector);
    let key = read_custom_key(&connector.id);
    check_connection_snapshot(&snapshot, &key)
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: Vec<ChatMessage<'a>>,
    temperature: f32,
    #[serde(rename = "max_tokens", skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
}

#[derive(Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct ChatResponse {
    #[serde(default)]
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatReplyMessage,
}

#[derive(Deserialize)]
struct ChatReplyMessage {
    #[serde(default)]
    content: Option<String>,
}

/// Default smart cleanup prompt shared across providers when the user has not
/// edited their own prompt: fixes obvious recognition/name errors from
/// context, keeps Hinglish in Roman script, trims fillers and trailing
/// incomplete fragments, and preserves meaning/voice without inventing words.
pub(crate) const CLEANUP_SYSTEM_PROMPT: &str = "Clean this dictated transcript: fix punctuation, capitalization, and obvious speech-to-text or name errors from context. Keep Hinglish in Roman script, remove fillers and trailing incomplete fragments, and preserve the speaker's meaning and voice without inventing words. Return only the cleaned text.";

/// Caps cleanup output tokens tightly to input length so providers stop quickly
/// without truncating legitimate rewrites.
pub(crate) fn cleanup_max_tokens(raw: &str) -> u32 {
    let estimated = raw.len().saturating_div(2).saturating_add(128);
    estimated.clamp(128, 4096) as u32
}

#[derive(Deserialize)]
struct TranscribeResponse {
    #[serde(default)]
    text: String,
}

/// Transcribe an entire clip sequentially in pause-cut chunks with a custom
/// connector, returning the raw joined transcript (before AI Cleanup).
pub(crate) fn transcribe_clip_samples_raw(
    connector_id: &str,
    samples: &[f32],
    language: &str,
) -> Result<String, String> {
    let settings = current_settings();
    let Some(connector) = settings
        .custom_connectors
        .iter()
        .find(|connector| connector.id == connector_id)
    else {
        return Err("Custom connector not found — it may have been deleted.".to_owned());
    };
    if !connector.kind.is_transcription() {
        return Err("This connector is cleanup-only and cannot transcribe.".to_owned());
    }
    let key = read_custom_key(&connector.id);
    if key.trim().is_empty() {
        return Err(NOT_CONFIGURED_ERROR.to_owned());
    }
    if samples.is_empty() {
        return Ok(String::new());
    }
    let base = normalize_base_url(&connector.base_url)?;
    let url = format!("{base}/audio/transcriptions");
    let model = connector.model.clone();
    let lang = transcription_language(language);
    let keyterms = bounded_keyterms(crate::dictation::vocabulary::terms());
    let chunks = segment_samples_at_pauses(samples);
    let mut parts = Vec::with_capacity(chunks.len());
    let mut total_ms = 0u64;
    for chunk in chunks {
        if chunk.is_empty() {
            continue;
        }
        let wav = build_pcm_wav(&chunk);
        let audio_ms = (chunk.len() as u64 * 1_000) / 16_000;
        let part = transcribe_wav_chunk(&url, key.trim(), &wav, &model, lang, std::thread::sleep)?;
        total_ms = total_ms.saturating_add(audio_ms);
        if !part.trim().is_empty() {
            parts.push(part);
        }
    }
    record_custom_usage(&connector.id, total_ms, 0);
    Ok(crate::transcription::engine::join_chunk_transcripts(
        &parts, &keyterms,
    ))
}

fn transcribe_wav_chunk(
    url: &str,
    api_key: &str,
    wav: &[u8],
    model: &str,
    language: Option<&str>,
    mut sleep: impl FnMut(Duration),
) -> Result<String, String> {
    let boundary = "----awaz-custom-boundary-4d8e1b7a";
    let body = crate::groq_transcription::build_multipart_body(boundary, wav, model, language);
    let content_type = format!("multipart/form-data; boundary={boundary}");
    let auth = format!("Bearer {api_key}");
    for attempt in 0..MAX_TRANSCRIBE_ATTEMPTS {
        let result = send_transcribe_once(url, &auth, &content_type, &body);
        match result {
            Ok(text) => return Ok(text),
            Err(AttemptError::Fatal(error)) => return Err(error),
            Err(AttemptError::Retryable { message, delay }) => {
                if let Some(&default_delay) = RETRY_DELAYS.get(attempt) {
                    let wait = delay.unwrap_or(default_delay);
                    tracing::warn!(
                        attempt = attempt + 1,
                        delay_ms = wait.as_millis() as u64,
                        %message,
                        "retrying custom connector transcription segment"
                    );
                    sleep(wait);
                } else {
                    return Err(message);
                }
            }
        }
    }
    Err(TRANSCRIPTION_FAILED_ERROR.to_owned())
}

fn send_transcribe_once(
    url: &str,
    auth: &str,
    content_type: &str,
    body: &[u8],
) -> Result<String, AttemptError> {
    let mut response = custom_agent(url, Duration::from_secs(45))
        .post(url)
        .header("Authorization", auth)
        .header("Content-Type", content_type)
        .send(body)
        .map_err(|error| AttemptError::Retryable {
            message: crate::net::unreachable(url, &error),
            delay: None,
        })?;
    let retry_after = parse_retry_after(response.headers());
    let status = response.status();
    let response_body = response.body_mut().read_to_string().unwrap_or_default();
    if status != StatusCode::OK {
        return Err(match map_http_error(status.as_u16(), &response_body) {
            AttemptError::Retryable { message, delay } => AttemptError::Retryable {
                message,
                delay: delay.or(retry_after),
            },
            fatal => fatal,
        });
    }
    let parsed: TranscribeResponse =
        serde_json::from_str(&response_body).map_err(|_| AttemptError::Retryable {
            message: TRANSCRIPTION_FAILED_ERROR.to_owned(),
            delay: None,
        })?;
    Ok(parsed.text)
}

/// Polish `raw` transcript with a custom connector's chat model.
/// `custom_prompt` is the user's edited cleanup prompt when one is saved;
/// `None` uses the built-in default. Returns `Ok(cleaned)` on success or
/// `Err(reason)` on failure.
pub(crate) fn polish_with_custom_detailed(
    connector: &CustomConnector,
    raw: &str,
    custom_prompt: Option<&str>,
) -> Result<String, String> {
    if raw.trim().is_empty() {
        return Ok(raw.to_owned());
    }
    let key = read_custom_key(&connector.id);
    if key.trim().is_empty() {
        return Err("Missing custom connector API key".to_owned());
    }
    let base = normalize_base_url(&connector.base_url)?;
    let url = format!("{base}/chat/completions");
    let payload = ChatRequest {
        model: &connector.model,
        messages: vec![
            ChatMessage {
                role: "system",
                content: custom_prompt.unwrap_or(CLEANUP_SYSTEM_PROMPT),
            },
            ChatMessage {
                role: "user",
                content: raw,
            },
        ],
        temperature: 0.0,
        max_tokens: Some(cleanup_max_tokens(raw)),
    };
    let auth = format!("Bearer {}", key.trim());
    let cleaned = crate::server_transcription::retry_cleanup_once(
        || polish_custom_once(&url, &auth, &payload),
        std::thread::sleep,
    )?;
    record_custom_usage(&connector.id, 0, 1);
    Ok(cleaned)
}

fn polish_custom_once(
    url: &str,
    auth: &str,
    payload: &ChatRequest<'_>,
) -> Result<String, crate::server_transcription::CleanupAttempt> {
    use crate::server_transcription::CleanupAttempt;

    let mut response = custom_agent(url, Duration::from_secs(20))
        .post(url)
        .header("Authorization", auth)
        .send_json(payload)
        .map_err(|error| CleanupAttempt::Retryable(crate::net::unreachable(url, &error)))?;
    let status = response.status();
    let body = response.body_mut().read_to_string().unwrap_or_default();
    if status != StatusCode::OK {
        let message = format!("Connector returned HTTP {}", status.as_u16());
        return Err(if matches!(status.as_u16(), 429 | 500..=599) {
            CleanupAttempt::Retryable(message)
        } else {
            CleanupAttempt::Fatal(message)
        });
    }
    let parsed = serde_json::from_str::<ChatResponse>(&body)
        .map_err(|_| CleanupAttempt::Retryable("Invalid connector cleanup response".to_owned()))?;
    parsed
        .choices
        .into_iter()
        .filter_map(|choice| choice.message.content)
        .next()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .ok_or_else(|| {
            CleanupAttempt::Retryable("Connector returned an empty cleanup response".to_owned())
        })
}

/// The saved key for a connector (empty when none is saved). Kept here so
/// the UI reads keys through one place.
pub(crate) fn connector_key(id: &str) -> Zeroizing<String> {
    read_custom_key(id)
}

/// Save (or delete, when empty) a connector's key.
pub(crate) fn save_connector_key(id: &str, value: &str) -> Result<(), String> {
    write_custom_key(id, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_url_normalizes_and_rejects_non_http() {
        assert_eq!(
            normalize_base_url("https://api.example.com/openai/v1///").unwrap(),
            "https://api.example.com/openai/v1"
        );
        assert_eq!(
            normalize_base_url("  http://localhost:8080/v1 ").unwrap(),
            "http://localhost:8080/v1"
        );
        assert!(normalize_base_url("api.example.com/v1").is_err());
        assert!(normalize_base_url("").is_err());
    }

    #[test]
    fn language_maps_hindi_and_english_only() {
        assert_eq!(transcription_language("hi"), Some("hi"));
        assert_eq!(transcription_language("hi-IN"), Some("hi"));
        assert_eq!(transcription_language("en"), Some("en"));
        assert_eq!(transcription_language("en-IN"), Some("en"));
        assert_eq!(transcription_language("auto"), None);
        assert_eq!(transcription_language(""), None);
    }

    #[test]
    fn error_mapping_rejects_bad_keys_and_retries_rate_limits() {
        assert!(matches!(map_http_error(401, "{}"), AttemptError::Fatal(_)));
        assert!(matches!(
            map_http_error(429, "{}"),
            AttemptError::Retryable { .. }
        ));
        assert!(matches!(
            map_http_error(500, "{}"),
            AttemptError::Retryable { .. }
        ));
        let detail = map_error_detail(400, r#"{"error":{"message":"Incorrect API key provided"}}"#);
        assert!(detail.contains("Incorrect API key provided"), "{detail}");
    }

    #[test]
    fn chat_response_parses_first_choice_content() {
        let body = r#"{"choices":[{"message":{"role":"assistant","content":"Cleaned text."}}]}"#;
        let parsed: ChatResponse = serde_json::from_str(body).unwrap();
        let content = parsed
            .choices
            .into_iter()
            .filter_map(|choice| choice.message.content)
            .next()
            .unwrap();
        assert_eq!(content, "Cleaned text.");
    }

    #[test]
    fn transcribe_response_parses_text() {
        let parsed: TranscribeResponse = serde_json::from_str(r#"{"text":"hello world"}"#).unwrap();
        assert_eq!(parsed.text, "hello world");
    }
}
