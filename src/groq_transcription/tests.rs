//! Unit tests for Groq Whisper transcription and Groq AI Cleanup. None of
//! these touch the network or the OS credential store.

use ureq::http::HeaderMap;

use super::*;

#[test]
fn groq_language_code_maps_hex_selections() {
    assert_eq!(groq_language_code("auto"), None);
    assert_eq!(groq_language_code(""), None);
    assert_eq!(groq_language_code("unknown"), None);
    assert_eq!(groq_language_code("hi"), Some("hi"));
    assert_eq!(groq_language_code("hi-IN"), Some("hi"));
    assert_eq!(groq_language_code("en-IN"), Some("en"));
    assert_eq!(groq_language_code("en"), Some("en"));
    assert_eq!(groq_language_code("mr-IN"), Some("mr"));
}

#[test]
fn build_multipart_body_includes_file_model_and_optional_language() {
    let wav = b"RIFFtestWAVE";
    let body = build_multipart_body("BOUND", wav, "whisper-large-v3-turbo", Some("hi"));
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("--BOUND\r\n"));
    assert!(text.contains("name=\"file\"; filename=\"audio.wav\""));
    assert!(text.contains("Content-Type: audio/wav"));
    assert!(text.contains("RIFFtestWAVE"));
    assert!(text.contains("name=\"model\"\r\n\r\nwhisper-large-v3-turbo"));
    assert!(text.contains("name=\"language\"\r\n\r\nhi"));
    assert!(text.contains("name=\"response_format\"\r\n\r\njson"));
    assert!(text.ends_with("--BOUND--\r\n"));

    let no_lang = build_multipart_body("BOUND", wav, "whisper-large-v3", None);
    assert!(!String::from_utf8_lossy(&no_lang).contains("name=\"language\""));
}

#[test]
fn parse_rate_limit_and_retry_after_headers() {
    let mut headers = HeaderMap::new();
    headers.insert("x-ratelimit-remaining-requests", "97".parse().unwrap());
    headers.insert("x-ratelimit-remaining-tokens", "14200".parse().unwrap());
    headers.insert("retry-after", "4".parse().unwrap());
    assert_eq!(parse_rate_limit_headers(&headers), (Some(97), Some(14_200)));
    assert_eq!(parse_retry_after(&headers), Some(Duration::from_secs(4)));

    // Huge Retry-After clamps cleanly to 30 s.
    headers.insert("retry-after", "120".parse().unwrap());
    assert_eq!(parse_retry_after(&headers), Some(Duration::from_secs(30)));
}

#[test]
fn map_groq_error_handles_401_429_and_5xx() {
    assert!(matches!(
        map_groq_error(401, "", None),
        AttemptError::Fatal(msg) if msg == INVALID_GROQ_KEY_ERROR
    ));
    assert!(matches!(
        map_groq_error(429, r#"{"error":{"message":"slow down"}}"#, Some(Duration::from_secs(5))),
        AttemptError::Retryable { delay: Some(d), .. } if d == Duration::from_secs(5)
    ));
    assert!(matches!(
        map_groq_error(503, "", None),
        AttemptError::Retryable { delay: None, .. }
    ));
}

#[test]
fn polish_with_groq_fails_open_without_key() {
    assert_eq!(polish_with_groq("", "raw text".into()), "raw text");
    assert_eq!(polish_with_groq("   ", "raw text".into()), "raw text");
    assert_eq!(polish_with_groq("gsk_dummy", "   ".into()), "   ");
}

#[test]
fn check_connection_requires_non_empty_key() {
    assert!(check_connection("   ").is_err());
}
