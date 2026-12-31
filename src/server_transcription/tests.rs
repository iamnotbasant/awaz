//! Unit tests for the Server mode client. None of these touch the network
//! or the OS credential store: the request functions take their settings and
//! credentials as arguments, and the network paths are only reached when a
//! server is configured.

use zeroize::Zeroizing;

use super::*;
use crate::custom_transcription::CLEANUP_SYSTEM_PROMPT;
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
fn migrate_gemini_live_visible_sets_added_once_for_existing_settings() {
    use crate::app_settings::{AppSettings, ServerSettings};

    assert!(AppSettings::default().server.gemini_live_added);
    assert!(ServerSettings::default().gemini_live_added);

    let json = serde_json::json!({
        "server": { "gemini_live_added": false }
    });
    let mut settings: AppSettings = serde_json::from_value(json).unwrap();
    assert!(!settings.server.gemini_live_added);
    settings.migrations.clear();
    settings.migrate_server_settings_for_test();
    assert!(
        settings.server.gemini_live_added,
        "existing installs with gemini_live_added=false migrate to visible"
    );

    // If a user explicitly deletes the card afterwards, re-running migrations preserves that choice.
    settings.server.gemini_live_added = false;
    settings.migrate_server_settings_for_test();
    assert!(!settings.server.gemini_live_added);
}

#[test]
fn breakdown_summary_names_each_sarvam_call() {
    let one = TranscriptionBreakdown {
        calls: vec![TranscriptionCall {
            mode: "translit".into(),
            ms: 3_701,
        }],
        detailed: true,
    };
    assert_eq!(one.summary(), "1 Sarvam call · translit 3701 ms");
    let two = TranscriptionBreakdown {
        calls: vec![
            TranscriptionCall {
                mode: "transcribe".into(),
                ms: 3_612,
            },
            TranscriptionCall {
                mode: "translit".into(),
                ms: 3_840,
            },
        ],
        detailed: true,
    };
    assert_eq!(
        two.summary(),
        "2 Sarvam calls · transcribe 3612 ms + translit 3840 ms"
    );
    // An older server's round trip is labelled as one, never split into
    // calls it never reported.
    let round_trip = TranscriptionBreakdown {
        calls: vec![TranscriptionCall {
            mode: "latin".into(),
            ms: 7_452,
        }],
        detailed: false,
    };
    assert_eq!(round_trip.summary(), "Worker round-trip 7452 ms");
    assert_eq!(TranscriptionBreakdown::default().summary(), "—");
}

#[test]
fn breakdown_accumulator_drains_once_and_drops_stale_generations() {
    begin_transcription_breakdown();
    let generation = transcription_breakdown_generation();
    record_segment_calls(
        generation,
        vec![TranscriptionCall {
            mode: "translit".into(),
            ms: 3_701,
        }],
        true,
    );
    // A straggler from the previous dictation records under the old
    // generation and never lands in this one.
    record_segment_calls(
        generation.wrapping_sub(1),
        vec![TranscriptionCall {
            mode: "transcribe".into(),
            ms: 9_999,
        }],
        true,
    );
    let drained = take_transcription_breakdown().expect("calls were recorded");
    assert_eq!(drained.calls.len(), 1);
    assert_eq!(drained.calls[0].mode, "translit");
    assert!(drained.detailed);
    assert!(take_transcription_breakdown().is_none());
}

#[test]
fn worker_response_parses_per_call_breakdown_and_tolerates_its_absence() {
    let with_calls: TranscribeResponse = serde_json::from_str(
        r#"{"transcript":"Game ko kaise install karoon?","calls":[{"mode":"translit","ms":3701}]}"#,
    )
    .unwrap();
    assert_eq!(with_calls.transcript, "Game ko kaise install karoon?");
    let calls = with_calls.calls.expect("calls present");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].mode, "translit");
    assert_eq!(calls[0].ms, 3_701);
    let without_calls: TranscribeResponse =
        serde_json::from_str(r#"{"transcript":"hello"}"#).unwrap();
    assert!(without_calls.calls.is_none());
}

#[test]
fn effective_cleanup_prompt_prefers_the_edited_prompt() {
    let mut settings = ServerSettings::default();
    let (label, text) = effective_cleanup_prompt(&settings);
    assert_eq!(label, "Default cleanup prompt");
    assert_eq!(text, CLEANUP_SYSTEM_PROMPT);
    settings.cleanup_prompt = Some("  Keep every word.  ".into());
    let (label, text) = effective_cleanup_prompt(&settings);
    assert_eq!(label, "Custom cleanup prompt");
    assert_eq!(text, "Keep every word.");
    settings.cleanup_prompt = Some("   ".into());
    let (label, _) = effective_cleanup_prompt(&settings);
    assert_eq!(label, "Default cleanup prompt");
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

#[test]
fn cleanup_retries_once_on_transient_error_and_stops_on_fatal() {
    let mut attempts = 0usize;
    let mut sleeps = Vec::new();
    let ok = retry_cleanup_once(
        || {
            attempts += 1;
            if attempts == 1 {
                Err(CleanupAttempt::Retryable("timeout".into()))
            } else {
                Ok("Basant Kumar ko call karo.".into())
            }
        },
        |delay| sleeps.push(delay),
    );
    assert_eq!(ok.unwrap(), "Basant Kumar ko call karo.");
    assert_eq!(attempts, 2);
    assert_eq!(sleeps, vec![CLEANUP_RETRY_DELAY]);

    let mut fatal_attempts = 0usize;
    let fatal = retry_cleanup_once(
        || {
            fatal_attempts += 1;
            Err(CleanupAttempt::Fatal("HTTP 401".into()))
        },
        |_| panic!("fatal error must not sleep/retry"),
    );
    assert_eq!(fatal.unwrap_err(), "HTTP 401");
    assert_eq!(fatal_attempts, 1);

    // Exhausted retries return the second error so callers fail open to raw text.
    let mut both_fail = 0usize;
    let err = retry_cleanup_once(
        || {
            both_fail += 1;
            Err(CleanupAttempt::Retryable(format!("err-{both_fail}")))
        },
        |_| {},
    );
    assert_eq!(err.unwrap_err(), "err-2");
    assert_eq!(both_fail, 2);
}

#[test]
fn default_cleanup_prompt_allows_contextual_asr_fixes_and_stays_short() {
    assert!(!CLEANUP_SYSTEM_PROMPT.contains("Do not change, add, or remove words"));
    assert!(CLEANUP_SYSTEM_PROMPT.contains("Roman script"));
    assert!(CLEANUP_SYSTEM_PROMPT.len() < 320);
    assert_eq!(crate::custom_transcription::cleanup_max_tokens("hi"), 129);
    assert_eq!(
        crate::custom_transcription::cleanup_max_tokens(&"a".repeat(500)),
        378
    );
}

#[test]
fn contains_devanagari_detects_devanagari_and_passes_roman_hinglish() {
    assert!(contains_devanagari("मेरा नाम बसंत कुमार है"));
    assert!(contains_devanagari("Hello मेरा नाम Basant है"));
    assert!(!contains_devanagari("mera naam Basant Kumar hai"));
    assert!(!contains_devanagari(
        "Main Dhadhariya se Awaz test kar raha hoon."
    ));
    assert!(!contains_devanagari(""));
}

#[test]
fn devanagari_guard_accepts_roman_retry_result() {
    let mut calls = Vec::new();
    let result = polish_with_devanagari_guard(
        "मेरा नाम बसंत कुमार है",
        "initial prompt",
        "transliterate prompt",
        |text, prompt| {
            calls.push((text.to_owned(), prompt.to_owned()));
            if prompt == "initial prompt" {
                Ok("मेरा नाम Basant Kumar है।".to_owned())
            } else {
                Ok("Mera naam Basant Kumar hai.".to_owned())
            }
        },
    )
    .unwrap();
    assert_eq!(result, "Mera naam Basant Kumar hai.");
    assert!(!contains_devanagari(&result));
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1].0, "मेरा नाम Basant Kumar है।");
    assert_eq!(calls[1].1, "transliterate prompt");
}

#[test]
fn devanagari_guard_keeps_first_text_on_devanagari_or_retry_error() {
    // Retry still contains Devanagari -> keeps first cleaned text.
    let still_devanagari = polish_with_devanagari_guard("raw", "init", "translit", |_, prompt| {
        if prompt == "init" {
            Ok("First: मेरा नाम".to_owned())
        } else {
            Ok("Still: मेरा".to_owned())
        }
    })
    .unwrap();
    assert_eq!(still_devanagari, "First: मेरा नाम");

    // Retry errors -> keeps first cleaned text (fail open, never lose text).
    let retry_err = polish_with_devanagari_guard("raw", "init", "translit", |_, prompt| {
        if prompt == "init" {
            Ok("First: मेरा नाम".to_owned())
        } else {
            Err("HTTP 503".to_owned())
        }
    })
    .unwrap();
    assert_eq!(retry_err, "First: मेरा नाम");

    // Initial Roman Hinglish output makes only one call.
    let mut count = 0usize;
    let roman_ok = polish_with_devanagari_guard("raw", "init", "translit", |_, _| {
        count += 1;
        Ok("Mera naam Basant Kumar hai.".to_owned())
    })
    .unwrap();
    assert_eq!(roman_ok, "Mera naam Basant Kumar hai.");
    assert_eq!(count, 1);
}

#[test]
fn build_cleanup_prompt_preserves_edited_base_and_appends_vocab_and_hinglish_rule() {
    let vocab = vec!["Basant Kumar".to_owned(), "Dhadhariya".to_owned()];
    let custom_base = "Keep casual tone and short sentences.";
    let full = build_cleanup_prompt(custom_base, &vocab);
    assert!(full.starts_with(custom_base));
    assert!(full.contains("Roman Hinglish"));
    assert!(full.contains("never Devanagari"));
    assert!(full.contains("transliterate"));
    assert!(full.contains("mera naam Basant Kumar hai"));
    assert!(full.contains("Basant Kumar, Dhadhariya"));

    let mut settings = ServerSettings {
        cleanup_enabled: true,
        cleanup_provider: CleanupProvider::Gemini,
        cleanup_prompt: Some(format!("  {custom_base}  ")),
        ..ServerSettings::default()
    };
    let creds = ServerCredentials::default();
    let outcome = maybe_polish_detailed_with(
        &settings,
        &creds,
        "mera naam basav kumar hai".to_owned(),
        &vocab,
        |provider, _text, prompt| {
            assert_eq!(provider, CleanupProvider::Gemini);
            assert!(prompt.starts_with(custom_base));
            assert!(prompt.contains("Basant Kumar, Dhadhariya"));
            Ok("Mera naam Basant Kumar hai.".to_owned())
        },
    );
    assert_eq!(outcome.text, "Mera naam Basant Kumar hai.");
    assert!(!contains_devanagari(&outcome.text));
    assert_eq!(outcome.vocabulary_terms, Some(2));
    assert_eq!(
        outcome.record.prompt_label.as_deref(),
        Some("Custom cleanup prompt")
    );
    assert_eq!(outcome.record.prompt_text.as_deref(), Some(full.as_str()));
    assert!(!outcome.script_converted);

    // Roman input with Cleanup OFF makes zero provider calls and leaves text unchanged.
    settings.cleanup_enabled = false;
    let roman_off = maybe_polish_detailed_with(
        &settings,
        &creds,
        "mera naam Basant Kumar hai".to_owned(),
        &vocab,
        |_, _, _| panic!("non-Devanagari text must not invoke provider when cleanup is Off"),
    );
    assert_eq!(roman_off.text, "mera naam Basant Kumar hai");
    assert!(!roman_off.script_converted);
    assert_eq!(
        roman_off.record.kind,
        crate::history::CleanupOutcomeKind::Off
    );
}

#[test]
fn cleanup_will_run_covers_full_toggle_provider_and_dictation_matrix() {
    let cases = [
        (
            false,
            CleanupProvider::Off,
            DictationProvider::Offline,
            false,
        ),
        (
            false,
            CleanupProvider::Off,
            DictationProvider::Server,
            false,
        ),
        (
            false,
            CleanupProvider::Gemini,
            DictationProvider::Offline,
            false,
        ),
        (
            false,
            CleanupProvider::Gemini,
            DictationProvider::Server,
            false,
        ),
        (
            true,
            CleanupProvider::Off,
            DictationProvider::Offline,
            false,
        ),
        (true, CleanupProvider::Off, DictationProvider::Server, false),
        (
            true,
            CleanupProvider::Gemini,
            DictationProvider::Offline,
            false,
        ),
        (
            true,
            CleanupProvider::Gemini,
            DictationProvider::Server,
            true,
        ),
    ];
    for (enabled, cleanup, dictation, expected) in cases {
        assert_eq!(
            cleanup_will_run(enabled, cleanup, dictation),
            expected,
            "enabled={enabled}, cleanup={cleanup:?}, dictation={dictation:?}"
        );
    }
}

#[test]
fn maybe_polish_detailed_records_cleaned_when_enabled_and_off_otherwise() {
    let creds = ServerCredentials::default();

    // Enabled + Gemini invokes the provider and records Cleaned.
    let enabled = ServerSettings {
        cleanup_enabled: true,
        cleanup_provider: CleanupProvider::Gemini,
        ..ServerSettings::default()
    };
    let mut called = 0usize;
    let cleaned = maybe_polish_detailed_with(
        &enabled,
        &creds,
        "hello world".to_owned(),
        &[],
        |provider, text, _| {
            called += 1;
            assert_eq!(provider, CleanupProvider::Gemini);
            assert_eq!(text, "hello world");
            Ok("Hello world.".to_owned())
        },
    );
    assert_eq!(called, 1);
    assert_eq!(cleaned.text, "Hello world.");
    assert_eq!(
        cleaned.record.kind,
        crate::history::CleanupOutcomeKind::Cleaned
    );
    assert_eq!(cleaned.record.provider.as_deref(), Some("Gemini"));

    // Disabled + Gemini skips the provider and records Off.
    let disabled = ServerSettings {
        cleanup_enabled: false,
        cleanup_provider: CleanupProvider::Gemini,
        ..ServerSettings::default()
    };
    let off_disabled = maybe_polish_detailed_with(
        &disabled,
        &creds,
        "hello world".to_owned(),
        &[],
        |_, _, _| panic!("disabled cleanup must not call provider for Roman text"),
    );
    assert_eq!(off_disabled.text, "hello world");
    assert_eq!(
        off_disabled.record.kind,
        crate::history::CleanupOutcomeKind::Off
    );

    // Enabled + provider Off skips the provider and records Off.
    let provider_off = ServerSettings {
        cleanup_enabled: true,
        cleanup_provider: CleanupProvider::Off,
        ..ServerSettings::default()
    };
    let off_provider = maybe_polish_detailed_with(
        &provider_off,
        &creds,
        "hello world".to_owned(),
        &[],
        |_, _, _| panic!("provider Off must not call provider for Roman text"),
    );
    assert_eq!(off_provider.text, "hello world");
    assert_eq!(
        off_provider.record.kind,
        crate::history::CleanupOutcomeKind::Off
    );
}

#[test]
fn devanagari_transliteration_runs_independently_of_cleanup_toggle() {
    let vocab = vec!["Basant Kumar".to_owned()];

    // 1) Cleanup ON + Devanagari: cleanup runs, then transliteration converts any surviving Devanagari.
    let settings_on = ServerSettings {
        cleanup_enabled: true,
        cleanup_provider: CleanupProvider::Gemini,
        ..ServerSettings::default()
    };
    let mut calls_on = Vec::new();
    let on_outcome = maybe_polish_detailed_with(
        &settings_on,
        &ServerCredentials::default(),
        "मेरा नाम बसंत कुमार है".to_owned(),
        &vocab,
        |provider, text, prompt| {
            calls_on.push((provider, text.to_owned(), prompt.to_owned()));
            if calls_on.len() == 1 {
                Ok("मेरा नाम Basant Kumar है।".to_owned())
            } else {
                Ok("Mera naam Basant Kumar hai.".to_owned())
            }
        },
    );
    assert_eq!(on_outcome.text, "Mera naam Basant Kumar hai.");
    assert!(on_outcome.script_converted);
    assert_eq!(
        on_outcome.record.kind,
        crate::history::CleanupOutcomeKind::Cleaned
    );
    assert_eq!(calls_on.len(), 2);

    // 2) Cleanup OFF (toggle false, provider Gemini) + Devanagari: cleanup stays Off, transliterate runs.
    let settings_off = ServerSettings {
        cleanup_enabled: false,
        cleanup_provider: CleanupProvider::Gemini,
        ..ServerSettings::default()
    };
    let mut calls_off = Vec::new();
    let off_outcome = maybe_polish_detailed_with(
        &settings_off,
        &ServerCredentials::default(),
        "मेरा नाम बसंत कुमार है".to_owned(),
        &vocab,
        |provider, text, prompt| {
            calls_off.push((provider, text.to_owned(), prompt.to_owned()));
            Ok("Mera naam Basant Kumar hai.".to_owned())
        },
    );
    assert_eq!(off_outcome.text, "Mera naam Basant Kumar hai.");
    assert!(off_outcome.script_converted);
    assert_eq!(
        off_outcome.record.kind,
        crate::history::CleanupOutcomeKind::Off
    );
    assert_eq!(calls_off.len(), 1);
    assert_eq!(calls_off[0].0, CleanupProvider::Gemini);
    assert!(
        calls_off[0]
            .2
            .contains("Transliterate every Devanagari Hindi word")
    );

    // 3) Cleanup Provider Off with configured credentials + mixed script: converts mixed script.
    let settings_provider_off = ServerSettings {
        cleanup_enabled: false,
        cleanup_provider: CleanupProvider::Off,
        address: "https://awaz.example.workers.dev".to_owned(),
        ..ServerSettings::default()
    };
    let creds = ServerCredentials {
        access_key: "access".to_owned().into(),
        gemini_api_key: "gemini".to_owned().into(),
        ..ServerCredentials::default()
    };
    let mixed = maybe_polish_detailed_with(
        &settings_provider_off,
        &creds,
        "Hello मेरा नाम Basant है".to_owned(),
        &vocab,
        |provider, _, _| {
            assert_eq!(provider, CleanupProvider::Gemini);
            Ok("Hello mera naam Basant hai".to_owned())
        },
    );
    assert_eq!(mixed.text, "Hello mera naam Basant hai");
    assert!(mixed.script_converted);
    assert_eq!(mixed.record.kind, crate::history::CleanupOutcomeKind::Off);

    // 4) Cleanup OFF + transliteration error: fails open to original text so words are never lost.
    let fail_open = maybe_polish_detailed_with(
        &settings_off,
        &ServerCredentials::default(),
        "मेरा नाम बसंत है".to_owned(),
        &vocab,
        |_, _, _| Err("HTTP 503".to_owned()),
    );
    assert_eq!(fail_open.text, "मेरा नाम बसंत है");
    assert!(!fail_open.script_converted);
    assert_eq!(
        fail_open.record.kind,
        crate::history::CleanupOutcomeKind::Off
    );
}
