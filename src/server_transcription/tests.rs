//! Unit tests for the Server mode client. None of these touch the network
//! or the OS credential store: the request functions take their settings and
//! credentials as arguments, and the network paths are only reached when a
//! server is configured.

use zeroize::Zeroizing;

use super::*;
use crate::transcription::pause_segmenter::tests::utterance;

#[test]
fn normalize_base_url_trims_and_validates() {
    assert_eq!(
        normalize_base_url("  https://koto-server.httpbasant2.workers.dev/  ").unwrap(),
        "https://koto-server.httpbasant2.workers.dev"
    );
    assert_eq!(
        normalize_base_url("http://localhost:8787///").unwrap(),
        "http://localhost:8787"
    );
    assert_eq!(
        normalize_base_url("").unwrap_err(),
        NOT_CONFIGURED_ERROR.to_owned()
    );
    assert!(normalize_base_url("not a url").is_err());
    assert!(normalize_base_url("ftp://example.com").is_err());
    assert!(normalize_base_url("https://").is_err());
}

#[test]
fn sarvam_language_code_maps_hex_languages() {
    assert_eq!(sarvam_language_code("hi-IN"), "hi-IN");
    assert_eq!(sarvam_language_code("hi"), "hi-IN");
    assert_eq!(sarvam_language_code("en"), "en-IN");
    assert_eq!(sarvam_language_code("en-IN"), "en-IN");
    assert_eq!(sarvam_language_code("auto"), "unknown");
    assert_eq!(sarvam_language_code(""), "unknown");
    assert_eq!(sarvam_language_code("fr"), "unknown");
    assert_eq!(sarvam_language_code("or-IN"), "od-IN");
    assert_eq!(sarvam_language_code("kok"), "kok-IN");
}

#[test]
fn bounded_keyterms_caps_count_and_length() {
    let terms: Vec<String> = (0..60).map(|i| format!("term{i}")).collect();
    let bounded = bounded_keyterms(terms);
    assert_eq!(bounded.len(), 50);
    assert_eq!(bounded[0], "term0");

    let long = "x".repeat(100);
    let bounded = bounded_keyterms([long, "  ".into(), "ok".into()]);
    assert_eq!(bounded, vec!["x".repeat(64), "ok".to_string()]);
}

#[test]
fn build_pcm_wav_writes_a_16khz_mono_header() {
    let wav = build_pcm_wav(&[1.0, -1.0, 2.0, 0.0]);
    assert_eq!(wav.len(), 44 + 8);
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(&wav[12..16], b"fmt ");
    assert_eq!(u16::from_le_bytes(wav[20..22].try_into().unwrap()), 1);
    assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1);
    assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
    assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
    assert_eq!(&wav[36..40], b"data");
    assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 8);
    assert_eq!(&wav[44..46], &[0xFF, 0x7F]);
    assert_eq!(&wav[46..48], &[0x01, 0x80]);
    assert_eq!(&wav[48..50], &[0xFF, 0x7F]);
    assert_eq!(&wav[50..52], &[0x00, 0x00]);
}

#[test]
fn encode_base64_matches_rfc4648() {
    assert_eq!(encode_base64(b""), "");
    assert_eq!(encode_base64(b"M"), "TQ==");
    assert_eq!(encode_base64(b"Ma"), "TWE=");
    assert_eq!(encode_base64(b"Man"), "TWFu");
    assert_eq!(encode_base64(b"Hello"), "SGVsbG8=");
}

#[test]
fn segment_samples_short_clip_is_one_segment() {
    let samples = vec![0.2; 10 * 16_000];
    let segments = segment_samples_at_pauses(&samples);
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].len(), 10 * 16_000);
}

#[test]
fn segment_samples_without_pauses_splits_at_the_cap() {
    let samples = utterance(&[(60_000, 0)], f32::INFINITY);
    assert_eq!(samples.len(), 60 * 16_000);
    let segments = segment_samples_at_pauses(&samples);
    assert_eq!(
        segments.iter().map(Vec::len).collect::<Vec<_>>(),
        vec![28 * 16_000, 28 * 16_000, 4 * 16_000]
    );
}

#[test]
fn segment_samples_cuts_at_a_pause() {
    let samples = utterance(&[(19_000, 1_000), (19_000, 0)], f32::INFINITY);
    assert_eq!(samples.len(), 39 * 16_000);
    let segments = segment_samples_at_pauses(&samples);
    assert_eq!(segments.len(), 2);
    assert_eq!(segments.iter().map(Vec::len).sum::<usize>(), samples.len());
    // The cut lands in the pause after the first utterance, not at the cap.
    assert!(segments[0].len() > 18 * 16_000 && segments[0].len() < 21 * 16_000);
    assert!(segments[1].len() < MAX_SEGMENT_SAMPLES);
}

#[test]
fn map_error_response_maps_worker_errors() {
    assert_eq!(
        map_error_response(401, r#"{"error":"invalid_sarvam_key"}"#).message(),
        INVALID_SARVAM_KEY_ERROR
    );
    assert_eq!(
        map_error_response(401, r#"{"error":"unauthenticated"}"#).message(),
        UNAUTHENTICATED_ERROR
    );
    assert_eq!(map_error_response(429, "").message(), RATE_LIMITED_ERROR);
    assert_eq!(
        map_error_response(502, "").message(),
        TRANSCRIPTION_FAILED_ERROR
    );
    assert_eq!(
        map_error_response(400, r#"{"error":"missing_sarvam_key"}"#).message(),
        "Sarvam API key is missing. Check it in Settings."
    );
    assert_eq!(
        map_error_response(400, r#"{"error":"unsupported_language"}"#).message(),
        "The selected language isn't supported by the transcription server."
    );
    assert_eq!(
        map_error_response(413, "").message(),
        "Audio segment is too long for the transcription server."
    );
    assert_eq!(
        map_error_response(500, r#"{"message":"boom"}"#).message(),
        "Server returned HTTP 500: boom"
    );
}

#[test]
fn transcribe_segment_refuses_when_not_configured() {
    let segment = PreparedSegment::from_samples(&[0.0; 160]);
    let result = transcribe_segment_with(
        &ServerSettings::default(),
        &ServerCredentials::default(),
        &segment,
        "hi-IN",
        &[],
        ServerScript::Latin,
        |_| {},
    );
    assert_eq!(result.unwrap_err(), NOT_CONFIGURED_ERROR);
}

#[test]
fn maybe_polish_returns_raw_when_tidy_is_off() {
    let settings = ServerSettings {
        cleanup_enabled: false,
        cleanup_provider: crate::app_settings::CleanupProvider::Gemini,
        ..ServerSettings::default()
    };
    assert_eq!(
        maybe_polish_with(&settings, &ServerCredentials::default(), "hello".into()),
        "hello"
    );
}

#[test]
fn configured_for_requires_address_and_keys() {
    let settings = ServerSettings {
        address: "https://example.com".into(),
        ..ServerSettings::default()
    };
    let creds = ServerCredentials {
        access_key: Zeroizing::new("access".into()),
        sarvam_api_key: Zeroizing::new("sarvam".into()),
        gemini_api_key: Zeroizing::new(String::new()),
        groq_api_key: Zeroizing::new(String::new()),
    };
    assert!(configured_for(&settings, &creds));
    assert!(!configured_for(&ServerSettings::default(), &creds,));
    assert!(!configured_for(
        &settings,
        &ServerCredentials {
            sarvam_api_key: Zeroizing::new("sarvam".into()),
            ..ServerCredentials::default()
        },
    ));
}

#[test]
fn join_chunk_transcripts_joins_in_order() {
    assert_eq!(
        crate::transcription::engine::join_chunk_transcripts(
            &["First sentence.".into(), "Second sentence.".into()],
            &[]
        ),
        "First sentence. Second sentence."
    );
    assert_eq!(
        crate::transcription::engine::join_chunk_transcripts(&[], &[]),
        ""
    );
    assert_eq!(
        crate::transcription::engine::join_chunk_transcripts(&["Only one.".into()], &[]),
        "Only one."
    );
}

#[test]
fn migrate_server_settings_carries_tidy_with_gemini_and_server_mode_once() {
    use crate::app_settings::{AppSettings, CleanupProvider, DictationProvider};

    let json = serde_json::json!({
        "labs": { "server_mode": true },
        "server": { "tidy_with_gemini": true, "address": "https://example.com" }
    });
    let mut settings: AppSettings = serde_json::from_value(json).unwrap();
    settings.migrations.clear();
    settings.migrate_server_settings_for_test();
    assert_eq!(settings.server.provider, DictationProvider::Server);
    assert_eq!(settings.server.cleanup_provider, CleanupProvider::Gemini);
    assert!(settings.server.cleanup_enabled);
    assert!(!settings.server.tidy_with_gemini);
}

#[test]
fn map_error_402_marks_sarvam_credits_exhausted() {
    let err = map_error_response(402, "").message();
    assert_eq!(err, SARVAM_CREDITS_EXHAUSTED_ERROR);
    assert!(sarvam_credits_exhausted());
    record_sarvam_audio_ms(1_500);
    assert!(!sarvam_credits_exhausted());
    assert!(usage_snapshot().sarvam_audio_ms >= 1_500);
}
