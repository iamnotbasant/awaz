//! Gemini API speech-to-text (`gemini-transcribe-1`) and connection probing.
//!
//! Transcription goes directly to Google's `generateContent` endpoint with
//! the audio as an inline WAV part — no Awaz server involved. The Gemini API
//! key lives in Windows Credential Manager (`CredentialSlot::GeminiApiKey`),
//! the same key AI Cleanup reuses. All outbound HTTPS goes through
//! [`crate::net`] so system roots and proxies work without spawning `curl`.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use ureq::http::StatusCode;

use crate::server_transcription::{
    bounded_keyterms_with_cap, build_pcm_wav, encode_base64, load_credentials,
    record_gemini_tokens, segment_samples_at_pauses,
};

/// The Gemini model that transcribes speech: Google's dedicated
/// speech-to-text model (released 10 Dec 2026), audio in, transcript out
/// via `generateContent` with `audioTranscriptionConfig`. It takes no
/// prompt/system instruction, so language hints and the user's vocabulary
/// go in the transcription config instead. Free tier (Dec 2026): 30 RPM,
/// 100k TPM, 300 requests/day; audio bills at 25 tokens/second.
pub(crate) const GEMINI_TRANSCRIBE_MODEL: &str = "gemini-transcribe-1";
pub(crate) const MODEL_LABEL: &str = "gemini (gemini-transcribe-1)";

const GEMINI_GENERATE_URL: &str =
    "https://generativelanguage.googleapis.com/v1beta/models/gemini-transcribe-1:generateContent";
const GEMINI_MODEL_URL: &str =
    "https://generativelanguage.googleapis.com/v1beta/models/gemini-transcribe-1";

/// Gemini `audioTranscriptionConfig.customVocabulary` accepts up to 1,000 terms.
pub(crate) const MAX_CUSTOM_VOCABULARY_TERMS: usize = 1_000;
const MAX_CUSTOM_VOCABULARY_CHARS: usize = 64;

/// Gemini inline audio parts cap at 20 MB per request; a 28 s 16 kHz mono
/// WAV is under 1 MB, so pause-cut chunks never approach it.
const MAX_AUDIO_BYTES: usize = 20 * 1024 * 1024;
const MAX_TRANSCRIBE_ATTEMPTS: usize = 3;
const RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(800), Duration::from_millis(2_500)];

pub(crate) const NOT_CONFIGURED_ERROR: &str = "Gemini not configured — add your API key in Models";
pub(crate) const INVALID_KEY_ERROR: &str =
    "Gemini did not accept your API key. Check it in Models.";
pub(crate) const RATE_LIMITED_ERROR: &str = "Gemini rate limit reached. Try again in a moment.";
pub(crate) const TRANSCRIPTION_FAILED_ERROR: &str = "Gemini transcription returned an error.";

pub(crate) fn model_label() -> &'static str {
    MODEL_LABEL
}

pub(crate) fn is_configured() -> bool {
    load_credentials().has_gemini()
}

fn gemini_agent(url: &str, timeout: Duration) -> ureq::Agent {
    crate::net::agent(url, |config| {
        config
            .http_status_as_error(false)
            .timeout_global(Some(timeout))
    })
}

/// Probe `GET /v1beta/models/gemini-transcribe-1` with the typed Gemini key.
pub(crate) fn check_connection(api_key: &str) -> Result<String, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Enter a Gemini API key before checking the connection.".to_owned());
    }
    let mut response = gemini_agent(GEMINI_MODEL_URL, Duration::from_secs(15))
        .get(GEMINI_MODEL_URL)
        .header("x-goog-api-key", key)
        .call()
        .map_err(|error| crate::net::unreachable(GEMINI_MODEL_URL, &error))?;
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

#[derive(Serialize)]
struct GenerateRequest<'a> {
    contents: [GenerateContent<'a>; 1],
    #[serde(rename = "generationConfig")]
    generation_config: GenerationConfig<'a>,
}

#[derive(Serialize)]
struct GenerateContent<'a> {
    parts: [GeneratePart<'a>; 1],
}

#[derive(Serialize)]
struct GeneratePart<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<&'a str>,
    #[serde(rename = "inlineData", skip_serializing_if = "Option::is_none")]
    inline_data: Option<InlineData<'a>>,
}

#[derive(Serialize)]
struct InlineData<'a> {
    #[serde(rename = "mimeType")]
    mime_type: &'a str,
    data: String,
}

#[derive(Serialize)]
struct GenerationConfig<'a> {
    #[serde(rename = "audioTranscriptionConfig")]
    audio_transcription_config: AudioTranscriptionConfig<'a>,
}

#[derive(Serialize)]
struct AudioTranscriptionConfig<'a> {
    #[serde(rename = "languageCodes")]
    language_codes: &'a [&'a str],
    #[serde(
        rename = "customVocabulary",
        skip_serializing_if = "<[String]>::is_empty"
    )]
    custom_vocabulary: &'a [String],
}

#[derive(Deserialize)]
struct GenerateResponse {
    #[serde(default)]
    candidates: Vec<GenerateCandidate>,
    #[serde(default, rename = "usageMetadata")]
    usage_metadata: Option<UsageMetadata>,
}

#[derive(Deserialize)]
struct GenerateCandidate {
    #[serde(default)]
    content: Option<GenerateContentOut>,
}

#[derive(Deserialize)]
struct GenerateContentOut {
    #[serde(default)]
    parts: Vec<GeneratePartOut>,
}

#[derive(Deserialize)]
struct GeneratePartOut {
    #[serde(default)]
    text: Option<String>,
}

#[derive(Deserialize)]
struct UsageMetadata {
    #[serde(default, rename = "totalTokenCount")]
    total_token_count: Option<u64>,
}

#[derive(Deserialize)]
struct GeminiErrorEnvelope {
    #[serde(default)]
    error: Option<GeminiErrorDetail>,
}

#[derive(Deserialize)]
struct GeminiErrorDetail {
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

fn map_error_detail(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<GeminiErrorEnvelope>(body)
        .ok()
        .and_then(|env| env.error)
        .and_then(|err| err.message)
        .map(|m| m.trim().to_owned())
        .filter(|m| !m.is_empty());
    match detail {
        Some(m) => format!("Gemini returned HTTP {status}: {m}"),
        None => format!("Gemini returned HTTP {status}"),
    }
}

fn map_transcribe_error(status: u16, body: &str) -> AttemptError {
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

/// BCP-47 language hints for a Hex language selection (`"auto"`, `"hi"`,
/// `"hi-IN"`, `"en-IN"`, ...). Hindi dictation mixes English, so both
/// codes are hinted; the model code-switches between them.
fn language_codes(hex_language: &str) -> &'static [&'static str] {
    let normalized = hex_language.trim().to_ascii_lowercase();
    let base = normalized.split(['-', '_']).next().unwrap_or("");
    match base {
        "en" => &["en-IN"],
        _ => &["hi-IN", "en-IN"],
    }
}

/// Transcribe an entire clip sequentially in pause-cut chunks using the
/// Gemini API, returning `(raw_joined_transcript, custom_vocabulary_count)`
/// (before AI Cleanup).
pub(crate) fn transcribe_clip_samples_raw_with_vocab(
    samples: &[f32],
    language: &str,
) -> Result<(String, usize), String> {
    let creds = load_credentials();
    if !creds.has_gemini() {
        return Err(NOT_CONFIGURED_ERROR.to_owned());
    }
    let keyterms = bounded_keyterms_with_cap(
        crate::dictation::vocabulary::terms(),
        MAX_CUSTOM_VOCABULARY_TERMS,
        MAX_CUSTOM_VOCABULARY_CHARS,
    );
    let vocab_count = keyterms.len();
    if samples.is_empty() {
        return Ok((String::new(), vocab_count));
    }
    let chunks = segment_samples_at_pauses(samples);
    let codes = language_codes(language);
    let mut parts = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        if chunk.is_empty() {
            continue;
        }
        let wav = build_pcm_wav(&chunk);
        if wav.len() > MAX_AUDIO_BYTES {
            return Err("Audio segment exceeds Gemini's 20 MB inline limit.".to_owned());
        }
        let part = transcribe_wav_chunk(
            creds.gemini_api_key.trim(),
            &wav,
            codes,
            &keyterms,
            std::thread::sleep,
        )?;
        if !part.trim().is_empty() {
            parts.push(part);
        }
    }
    Ok((
        crate::transcription::engine::join_chunk_transcripts(&parts, &keyterms),
        vocab_count,
    ))
}

fn transcribe_wav_chunk(
    api_key: &str,
    wav: &[u8],
    codes: &[&str],
    keyterms: &[String],
    mut sleep: impl FnMut(Duration),
) -> Result<String, String> {
    let payload = GenerateRequest {
        contents: [GenerateContent {
            parts: [GeneratePart {
                text: None,
                inline_data: Some(InlineData {
                    mime_type: "audio/wav",
                    data: encode_base64(wav),
                }),
            }],
        }],
        generation_config: GenerationConfig {
            audio_transcription_config: AudioTranscriptionConfig {
                language_codes: codes,
                custom_vocabulary: keyterms,
            },
        },
    };
    for attempt in 0..MAX_TRANSCRIBE_ATTEMPTS {
        let result = send_transcribe_once(api_key, &payload);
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
                        "retrying Gemini transcription segment"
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
    api_key: &str,
    payload: &GenerateRequest<'_>,
) -> Result<String, AttemptError> {
    let mut response = gemini_agent(GEMINI_GENERATE_URL, Duration::from_secs(45))
        .post(GEMINI_GENERATE_URL)
        .header("x-goog-api-key", api_key)
        .send_json(payload)
        .map_err(|error| AttemptError::Retryable {
            message: crate::net::unreachable(GEMINI_GENERATE_URL, &error),
            delay: None,
        })?;
    let status = response.status();
    let body = response.body_mut().read_to_string().unwrap_or_default();
    if status != StatusCode::OK {
        return Err(map_transcribe_error(status.as_u16(), &body));
    }
    let parsed: GenerateResponse =
        serde_json::from_str(&body).map_err(|_| AttemptError::Retryable {
            message: TRANSCRIPTION_FAILED_ERROR.to_owned(),
            delay: None,
        })?;
    if let Some(tokens) = parsed
        .usage_metadata
        .as_ref()
        .and_then(|meta| meta.total_token_count)
    {
        record_gemini_tokens(tokens);
    }
    let text = parsed
        .candidates
        .into_iter()
        .filter_map(|candidate| candidate.content)
        .flat_map(|content| content.parts)
        .filter_map(|part| part.text)
        .collect::<Vec<_>>()
        .join("");
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_codes_hint_hindi_and_english_for_hinglish() {
        assert_eq!(language_codes("hi"), ["hi-IN", "en-IN"]);
        assert_eq!(language_codes("hi-IN"), ["hi-IN", "en-IN"]);
        assert_eq!(language_codes("en"), ["en-IN"]);
        assert_eq!(language_codes("auto"), ["hi-IN", "en-IN"]);
        assert_eq!(GEMINI_TRANSCRIBE_MODEL, "gemini-transcribe-1");
    }

    #[test]
    fn response_text_joins_every_part_and_records_tokens() {
        let body = r#"{"candidates":[{"content":{"parts":[{"text":"hello "},{"text":"world"}]}}],"usageMetadata":{"totalTokenCount":123}}"#;
        let parsed: GenerateResponse = serde_json::from_str(body).unwrap();
        let text = parsed
            .candidates
            .into_iter()
            .filter_map(|candidate| candidate.content)
            .flat_map(|content| content.parts)
            .filter_map(|part| part.text)
            .collect::<Vec<_>>()
            .join("");
        assert_eq!(text, "hello world");
        assert_eq!(
            parsed
                .usage_metadata
                .and_then(|meta| meta.total_token_count),
            Some(123)
        );
    }

    #[test]
    fn error_mapping_rejects_bad_keys_and_retries_rate_limits() {
        assert!(matches!(
            map_transcribe_error(401, "{}"),
            AttemptError::Fatal(_)
        ));
        assert!(matches!(
            map_transcribe_error(429, "{}"),
            AttemptError::Retryable { .. }
        ));
        assert!(matches!(
            map_transcribe_error(500, "{}"),
            AttemptError::Retryable { .. }
        ));
        let detail = map_error_detail(
            400,
            r#"{"error":{"message":"API key not valid. Please pass a valid API key."}}"#,
        );
        assert!(detail.contains("API key not valid"), "{detail}");
    }

    #[test]
    fn custom_vocabulary_allows_up_to_1000_terms_while_sarvam_caps_at_50() {
        let terms: Vec<String> = (0..1_200).map(|i| format!("Term{i}")).collect();
        let gemini_vocab = bounded_keyterms_with_cap(
            terms.clone(),
            MAX_CUSTOM_VOCABULARY_TERMS,
            MAX_CUSTOM_VOCABULARY_CHARS,
        );
        assert_eq!(gemini_vocab.len(), 1_000);
        let sarvam_vocab = crate::server_transcription::bounded_keyterms(terms);
        assert_eq!(sarvam_vocab.len(), 50);

        let payload = GenerateRequest {
            contents: [GenerateContent {
                parts: [GeneratePart {
                    text: None,
                    inline_data: Some(InlineData {
                        mime_type: "audio/wav",
                        data: "AAAA".into(),
                    }),
                }],
            }],
            generation_config: GenerationConfig {
                audio_transcription_config: AudioTranscriptionConfig {
                    language_codes: &["hi-IN", "en-IN"],
                    custom_vocabulary: &gemini_vocab,
                },
            },
        };
        let json = serde_json::to_value(&payload).unwrap();
        assert_eq!(
            json["generationConfig"]["audioTranscriptionConfig"]["languageCodes"],
            serde_json::json!(["hi-IN", "en-IN"])
        );
        assert_eq!(
            json["generationConfig"]["audioTranscriptionConfig"]["customVocabulary"]
                .as_array()
                .unwrap()
                .len(),
            1_000
        );
    }
}
