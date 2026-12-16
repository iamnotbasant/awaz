//! Groq Whisper speech-to-text and `openai/gpt-oss-120b` AI Cleanup client.
//!
//! All outbound HTTPS goes through [`crate::net`] so system roots and proxies
//! work without spawning `curl`. Secret keys never touch `settings.json`; they
//! live in Windows Credential Manager (`CredentialSlot::GroqApiKey`).

use std::time::Duration;

use serde::{Deserialize, Serialize};
use ureq::http::{HeaderMap, StatusCode};

use crate::app_settings::GroqModel;
use crate::server_transcription::{
    bounded_keyterms, build_pcm_wav, current_settings, load_credentials, record_groq_usage,
    segment_samples_at_pauses,
};

pub(crate) const MODEL_LABEL_TURBO: &str = "groq (whisper-large-v3-turbo)";
pub(crate) const MODEL_LABEL_V3: &str = "groq (whisper-large-v3)";

const GROQ_MODELS_URL: &str = "https://api.groq.com/openai/v1/models";
const GROQ_TRANSCRIPTIONS_URL: &str = "https://api.groq.com/openai/v1/audio/transcriptions";
const GROQ_CHAT_URL: &str = "https://api.groq.com/openai/v1/chat/completions";
pub(crate) const GROQ_CLEANUP_MODEL: &str = "openai/gpt-oss-120b";

/// Groq Whisper free tier caps audio uploads at 25 MB per request.
const MAX_AUDIO_BYTES: usize = 25 * 1024 * 1024;
const MAX_TRANSCRIBE_ATTEMPTS: usize = 3;
const RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(800), Duration::from_millis(2_500)];
const MAX_RETRY_AFTER: Duration = Duration::from_secs(30);

pub(crate) const NOT_CONFIGURED_ERROR: &str = "Groq not configured — add your API key in Models";
pub(crate) const INVALID_GROQ_KEY_ERROR: &str =
    "Groq did not accept your API key. Check it in Models.";
pub(crate) const RATE_LIMITED_ERROR: &str = "Groq rate limit reached. Try again in a moment.";
pub(crate) const TRANSCRIPTION_FAILED_ERROR: &str = "Groq transcription returned an error.";

pub(crate) fn model_label() -> &'static str {
    match current_settings().groq_model {
        GroqModel::WhisperLargeV3Turbo => MODEL_LABEL_TURBO,
        GroqModel::WhisperLargeV3 => MODEL_LABEL_V3,
    }
}

pub(crate) fn is_configured() -> bool {
    load_credentials().has_groq()
}

fn groq_agent(url: &str, timeout: Duration) -> ureq::Agent {
    crate::net::agent(url, |config| {
        config
            .http_status_as_error(false)
            .timeout_global(Some(timeout))
    })
}

/// Extract `x-ratelimit-remaining-requests` and `x-ratelimit-remaining-tokens`
/// from any Groq HTTP response headers.
pub(crate) fn parse_rate_limit_headers(headers: &HeaderMap) -> (Option<u64>, Option<u64>) {
    let parse_u64 = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .and_then(|text| text.trim().parse::<u64>().ok())
    };
    (
        parse_u64("x-ratelimit-remaining-requests"),
        parse_u64("x-ratelimit-remaining-tokens"),
    )
}

/// Parse `Retry-After` (integer or fractional seconds), clamped to `1..=30s`.
pub(crate) fn parse_retry_after(headers: &HeaderMap) -> Option<Duration> {
    let raw = headers.get("retry-after")?.to_str().ok()?.trim();
    let secs = raw.parse::<f64>().ok()?;
    if !secs.is_finite() || secs <= 0.0 {
        return None;
    }
    Some(Duration::from_secs_f64(secs).clamp(Duration::from_secs(1), MAX_RETRY_AFTER))
}

/// Probe `GET https://api.groq.com/openai/v1/models` with `Authorization: Bearer <key>`.
pub(crate) fn check_connection(api_key: &str) -> Result<String, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Enter a Groq API key before checking the connection.".to_owned());
    }
    let auth = format!("Bearer {key}");
    let mut response = groq_agent(GROQ_MODELS_URL, Duration::from_secs(15))
        .get(GROQ_MODELS_URL)
        .header("Authorization", &auth)
        .call()
        .map_err(|error| crate::net::unreachable(GROQ_MODELS_URL, &error))?;
    let (rem_req, rem_tok) = parse_rate_limit_headers(response.headers());
    if rem_req.is_some() || rem_tok.is_some() {
        record_groq_usage(0, rem_req, rem_tok);
    }
    let status = response.status();
    let _ = response.body_mut().read_to_string();
    match status {
        StatusCode::OK => Ok("Connected".to_owned()),
        StatusCode::UNAUTHORIZED => Err(INVALID_GROQ_KEY_ERROR.to_owned()),
        StatusCode::TOO_MANY_REQUESTS => Err(RATE_LIMITED_ERROR.to_owned()),
        other => Err(format!("Groq returned HTTP {}", other.as_u16())),
    }
}

/// Map a Hex language selection (`"auto"`, `"hi"`, `"hi-IN"`, `"en-IN"`, ...)
/// to the ISO-639-1 code Whisper accepts, or `None` for auto-detect.
pub(crate) fn groq_language_code(hex_language: &str) -> Option<&'static str> {
    let normalized = hex_language.trim().to_ascii_lowercase();
    let base = normalized.split(['-', '_']).next().unwrap_or("");
    match base {
        "" | "auto" | "unknown" => None,
        "en" => Some("en"),
        "hi" => Some("hi"),
        "bn" => Some("bn"),
        "kn" => Some("kn"),
        "ml" => Some("ml"),
        "mr" => Some("mr"),
        "or" | "od" => Some("or"),
        "pa" => Some("pa"),
        "ta" => Some("ta"),
        "te" => Some("te"),
        "gu" => Some("gu"),
        "as" => Some("as"),
        "ur" => Some("ur"),
        "ne" => Some("ne"),
        "sd" => Some("sd"),
        "sa" => Some("sa"),
        "pl" => Some("pl"),
        "zh" => Some("zh"),
        "ja" => Some("ja"),
        "de" => Some("de"),
        "es" => Some("es"),
        "uk" => Some("uk"),
        "pt" => Some("pt"),
        "fr" => Some("fr"),
        "ru" => Some("ru"),
        "hu" => Some("hu"),
        "tr" => Some("tr"),
        _ => None,
    }
}

/// Build a `multipart/form-data` request body for `/openai/v1/audio/transcriptions`.
pub(crate) fn build_multipart_body(
    boundary: &str,
    wav_bytes: &[u8],
    model: &str,
    language: Option<&str>,
) -> Vec<u8> {
    let mut body = Vec::with_capacity(wav_bytes.len() + 512);
    let push_field = |buf: &mut Vec<u8>, name: &str, value: &str| {
        buf.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        buf.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                .as_bytes(),
        );
    };
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n",
    );
    body.extend_from_slice(wav_bytes);
    body.extend_from_slice(b"\r\n");
    push_field(&mut body, "model", model);
    if let Some(language) = language {
        push_field(&mut body, "language", language);
    }
    push_field(&mut body, "response_format", "json");
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

#[derive(Deserialize)]
struct GroqTranscribeResponse {
    text: String,
}

#[derive(Deserialize)]
struct GroqErrorEnvelope {
    #[serde(default)]
    error: Option<GroqErrorDetail>,
}

#[derive(Deserialize)]
struct GroqErrorDetail {
    #[serde(default)]
    message: Option<String>,
}

enum AttemptError {
    Retryable {
        message: String,
        delay: Option<Duration>,
    },
    Fatal(String),
}

fn map_groq_error(status: u16, body: &str, retry_after: Option<Duration>) -> AttemptError {
    let detail = serde_json::from_str::<GroqErrorEnvelope>(body)
        .ok()
        .and_then(|env| env.error)
        .and_then(|err| err.message)
        .map(|m| m.trim().to_owned())
        .filter(|m| !m.is_empty());
    match status {
        401 => AttemptError::Fatal(INVALID_GROQ_KEY_ERROR.to_owned()),
        413 => AttemptError::Fatal("Audio segment exceeds Groq's 25 MB upload limit.".to_owned()),
        429 => {
            let msg = detail
                .map(|m| format!("Groq rate limited: {m}"))
                .unwrap_or_else(|| RATE_LIMITED_ERROR.to_owned());
            AttemptError::Retryable {
                message: msg,
                delay: retry_after,
            }
        }
        500..=599 => {
            let msg = detail
                .map(|m| format!("Groq returned HTTP {status}: {m}"))
                .unwrap_or_else(|| format!("Groq returned HTTP {status}"));
            AttemptError::Retryable {
                message: msg,
                delay: None,
            }
        }
        _ => {
            let suffix = detail.map(|m| format!(": {m}")).unwrap_or_default();
            AttemptError::Fatal(format!("Groq returned HTTP {status}{suffix}"))
        }
    }
}

/// Transcribe an entire clip sequentially in `<= 28 s` pause-cut chunks using
/// Groq Whisper, returning the raw joined transcript (before AI Cleanup).
pub(crate) fn transcribe_clip_samples_raw(
    samples: &[f32],
    language: &str,
) -> Result<String, String> {
    let creds = load_credentials();
    if !creds.has_groq() {
        return Err(NOT_CONFIGURED_ERROR.to_owned());
    }
    if samples.is_empty() {
        return Ok(String::new());
    }
    let settings = current_settings();
    let model = settings.groq_model.api_value();
    let lang = groq_language_code(language);
    let keyterms = bounded_keyterms(crate::dictation::vocabulary::terms());
    let chunks = segment_samples_at_pauses(samples);
    let mut parts = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        if chunk.is_empty() {
            continue;
        }
        let audio_ms = ((chunk.len() as u64) * 1_000) / 16_000;
        let wav = build_pcm_wav(&chunk);
        if wav.len() > MAX_AUDIO_BYTES {
            return Err("Audio segment exceeds Groq's 25 MB upload limit.".to_owned());
        }
        let part = transcribe_wav_chunk(
            creds.groq_api_key.trim(),
            &wav,
            audio_ms,
            model,
            lang,
            std::thread::sleep,
        )?;
        if !part.trim().is_empty() {
            parts.push(part);
        }
    }
    Ok(crate::transcription::engine::join_chunk_transcripts(
        &parts, &keyterms,
    ))
}

fn transcribe_wav_chunk(
    api_key: &str,
    wav: &[u8],
    audio_ms: u64,
    model: &str,
    language: Option<&str>,
    mut sleep: impl FnMut(Duration),
) -> Result<String, String> {
    let boundary = "----awaz-groq-boundary-9f3a2c1d";
    let body = build_multipart_body(boundary, wav, model, language);
    let content_type = format!("multipart/form-data; boundary={boundary}");
    let auth = format!("Bearer {api_key}");

    for attempt in 0..MAX_TRANSCRIBE_ATTEMPTS {
        let result = send_transcribe_once(&auth, &content_type, &body, audio_ms);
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
                        "retrying Groq transcription segment"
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
    auth: &str,
    content_type: &str,
    body: &[u8],
    audio_ms: u64,
) -> Result<String, AttemptError> {
    let mut response = groq_agent(GROQ_TRANSCRIPTIONS_URL, Duration::from_secs(45))
        .post(GROQ_TRANSCRIPTIONS_URL)
        .header("Authorization", auth)
        .header("Content-Type", content_type)
        .send(body)
        .map_err(|error| AttemptError::Retryable {
            message: crate::net::unreachable(GROQ_TRANSCRIPTIONS_URL, &error),
            delay: None,
        })?;
    let (rem_req, rem_tok) = parse_rate_limit_headers(response.headers());
    let retry_after = parse_retry_after(response.headers());
    let status = response.status();
    let response_body = response.body_mut().read_to_string().unwrap_or_default();
    if status != StatusCode::OK {
        if rem_req.is_some() || rem_tok.is_some() {
            record_groq_usage(0, rem_req, rem_tok);
        }
        return Err(map_groq_error(status.as_u16(), &response_body, retry_after));
    }
    let parsed: GroqTranscribeResponse =
        serde_json::from_str(&response_body).map_err(|_| AttemptError::Retryable {
            message: TRANSCRIPTION_FAILED_ERROR.to_owned(),
            delay: None,
        })?;
    record_groq_usage(audio_ms, rem_req, rem_tok);
    Ok(parsed.text)
}

#[derive(Serialize)]
struct GroqChatRequest<'a> {
    model: &'a str,
    messages: [GroqChatMessage<'a>; 2],
    temperature: f32,
    #[serde(rename = "max_tokens", skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
}

#[derive(Serialize)]
struct GroqChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct GroqChatResponse {
    #[serde(default)]
    choices: Vec<GroqChatChoice>,
}

#[derive(Deserialize)]
struct GroqChatChoice {
    message: GroqChatReplyMessage,
}

#[derive(Deserialize)]
struct GroqChatReplyMessage {
    #[serde(default)]
    content: Option<String>,
}

/// Polish `raw` transcript using Groq's `openai/gpt-oss-120b`.
/// `custom_prompt` is the user's edited cleanup prompt when one is saved;
/// `None` uses the built-in smart default prompt.
/// Returns `Ok(cleaned)` on success or `Err(reason)` on failure.
pub(crate) fn polish_with_groq_detailed(
    api_key: &str,
    raw: &str,
    custom_prompt: Option<&str>,
) -> Result<String, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Missing Groq API key".to_owned());
    }
    if raw.trim().is_empty() {
        return Ok(raw.to_owned());
    }
    let auth = format!("Bearer {key}");
    let payload = GroqChatRequest {
        model: GROQ_CLEANUP_MODEL,
        messages: [
            GroqChatMessage {
                role: "system",
                content: custom_prompt
                    .unwrap_or(crate::custom_transcription::CLEANUP_SYSTEM_PROMPT),
            },
            GroqChatMessage {
                role: "user",
                content: raw,
            },
        ],
        temperature: 0.0,
        max_tokens: Some(crate::custom_transcription::cleanup_max_tokens(raw)),
    };
    crate::server_transcription::retry_cleanup_once(
        || polish_groq_once(&auth, &payload),
        std::thread::sleep,
    )
}

fn polish_groq_once(
    auth: &str,
    payload: &GroqChatRequest<'_>,
) -> Result<String, crate::server_transcription::CleanupAttempt> {
    use crate::server_transcription::CleanupAttempt;

    let mut response = groq_agent(GROQ_CHAT_URL, Duration::from_secs(20))
        .post(GROQ_CHAT_URL)
        .header("Authorization", auth)
        .send_json(payload)
        .map_err(|error| {
            CleanupAttempt::Retryable(crate::net::unreachable(GROQ_CHAT_URL, &error))
        })?;
    let (rem_req, rem_tok) = parse_rate_limit_headers(response.headers());
    if rem_req.is_some() || rem_tok.is_some() {
        record_groq_usage(0, rem_req, rem_tok);
    }
    let status = response.status();
    let body = response.body_mut().read_to_string().unwrap_or_default();
    if status != StatusCode::OK {
        let message = format!("Groq returned HTTP {}", status.as_u16());
        return Err(if matches!(status.as_u16(), 429 | 500..=599) {
            CleanupAttempt::Retryable(message)
        } else {
            CleanupAttempt::Fatal(message)
        });
    }
    let parsed = serde_json::from_str::<GroqChatResponse>(&body)
        .map_err(|_| CleanupAttempt::Retryable("Invalid Groq cleanup response".to_owned()))?;
    parsed
        .choices
        .into_iter()
        .next()
        .and_then(|choice| choice.message.content)
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .ok_or_else(|| {
            CleanupAttempt::Retryable("Groq returned an empty cleanup response".to_owned())
        })
}

/// Polish `raw` transcript using Groq's `openai/gpt-oss-120b`. Always fails
/// open to `raw` on missing key, rate limits, network errors, or bad payloads.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn polish_with_groq(api_key: &str, raw: String) -> String {
    if raw.trim().is_empty() {
        return raw;
    }
    polish_with_groq_detailed(api_key, &raw, None).unwrap_or(raw)
}

#[cfg(test)]
mod tests;
