//! Headless screenshot fixtures for Awaz 1.3.9 verification (`--snap`).

use super::*;
use crate::app_settings::{CleanupProvider, DictationProvider, SilenceAutoStop};
use crate::crash_report::{CrashReport, ReportCategory};
use crate::history::{
    CleanupOutcomeKind, CleanupRecord, HistoryEntry, HistoryKind, HistoryRetention, now_ms,
};

fn sample_entries() -> Vec<HistoryEntry> {
    let now = now_ms();
    let day = 86_400_000u64;
    vec![
        HistoryEntry {
            cancelled: false,
            id: 103,
            timestamp_ms: now.saturating_sub(120_000),
            kind: HistoryKind::Dictation,
            application: Some("Notes".into()),
            raw_text: "um please schedule the design review for tomorrow at ten".into(),
            final_text: "Please schedule the design review for tomorrow at 10:00 AM.".into(),
            processing: None,
            audio_ms: 5_200,
            inference_ms: 190,
            total_ms: 610,
            recording_bytes: 0,
            model: Some("Gemini — gemini-transcribe-1".into()),
            error: None,
            language: Some("en".into()),
            text_ms: None,
            versions: Vec::new(),
            cleanup: Some(CleanupRecord {
                kind: CleanupOutcomeKind::Cleaned,
                provider: Some("Gemini".into()),
                error: None,
                duration_ms: Some(2_300),
                word_changes: Some(6),
                prompt_label: Some("Default cleanup prompt".into()),
                prompt_text: Some(crate::custom_transcription::CLEANUP_SYSTEM_PROMPT.to_owned()),
            }),
            transcription_breakdown: None,
            vocabulary_terms: None,
            script_converted: false,
        },
        HistoryEntry {
            cancelled: false,
            id: 102,
            timestamp_ms: now.saturating_sub(day + 600_000),
            kind: HistoryKind::Dictation,
            application: Some("Terminal".into()),
            raw_text: "cargo test locked bin awaz".into(),
            final_text: "cargo test locked bin awaz".into(),
            processing: None,
            audio_ms: 3_100,
            inference_ms: 140,
            total_ms: 480,
            recording_bytes: 0,
            model: Some("Grok — Whisper".into()),
            error: None,
            language: Some("en".into()),
            text_ms: None,
            versions: Vec::new(),
            cleanup: Some(CleanupRecord {
                kind: CleanupOutcomeKind::Failed,
                provider: Some("Groq".into()),
                error: Some("Rate limit reached — returned raw transcript".into()),
                duration_ms: Some(1_400),
                word_changes: None,
                prompt_label: Some("Default cleanup prompt".into()),
                prompt_text: Some(crate::custom_transcription::CLEANUP_SYSTEM_PROMPT.to_owned()),
            }),
            transcription_breakdown: None,
            vocabulary_terms: None,
            script_converted: false,
        },
        HistoryEntry {
            cancelled: false,
            id: 101,
            timestamp_ms: now.saturating_sub(2 * day + 900_000),
            kind: HistoryKind::Dictation,
            application: Some("Editor".into()),
            raw_text: "ship release notes and checksums after ci passes".into(),
            final_text: "Ship release notes and checksums after CI passes.".into(),
            processing: None,
            audio_ms: 4_400,
            inference_ms: 165,
            total_ms: 530,
            recording_bytes: 0,
            model: Some("Gemini — gemini-transcribe-1".into()),
            error: None,
            language: Some("en".into()),
            text_ms: None,
            versions: Vec::new(),
            cleanup: Some(CleanupRecord {
                kind: CleanupOutcomeKind::Cleaned,
                provider: Some("Gemini".into()),
                error: None,
                duration_ms: Some(1_900),
                word_changes: Some(6),
                prompt_label: Some("Default cleanup prompt".into()),
                prompt_text: Some(crate::custom_transcription::CLEANUP_SYSTEM_PROMPT.to_owned()),
            }),
            transcription_breakdown: None,
            vocabulary_terms: None,
            script_converted: false,
        },
    ]
}

fn base_awaz_ui(ui: &mut Ui) {
    *ui = super::scenes::mac_fixture_pub();
    ui.settings.profile_name = "Basant".into();
    ui.profile_name = rune::TextEdit::new("Basant");
    ui.settings.save_transcripts = true;
    ui.settings.save_recordings = true;
    ui.settings.history_retention = HistoryRetention::Quarter;
    ui.settings.recording_retention = HistoryRetention::Month;
    ui.history.entries = sample_entries();
    ui.history.selected = Some(103);
    ui.history.details_expanded = true;
}

pub(super) fn models(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::Models;
    ui.settings
        .set_dictation_provider(DictationProvider::GeminiLive);
    ui.settings.server.groq_added = true;
    ui.settings.server.gemini_added = true;
    // Gemini 4 Live card shows by default (1.5.3) — no Add model needed.
    ui.server.address = rune::TextEdit::new("https://awaz.example.workers.dev");
    ui.server.groq_api_key = rune::TextEdit::new("gsk_masked_fixture_key");
    ui.server.local_probe = general::server::ProbeDot::Ok;
    ui.server.server_probe = general::server::ProbeDot::Ok;
    ui.server.groq_probe = general::server::ProbeDot::Ok;
    ui.server.gemini_api_key = rune::TextEdit::new("fixture-gemini-key");
    ui.server.gemini_probe = general::server::ProbeDot::Ok;
    ui.server.gemini_live_probe = general::server::ProbeDot::Ok;
    ui.server.gemini_probed_once = true;
    ui.server.gemini_live_probed_once = true;
    ui.server.offline_installed = Some(false);
    ui.server.expanded = Some(general::server::ModelCard::GeminiLive);
}

/// Models pane showing the Offline TinyASR Hindi card selected and expanded.
pub(super) fn models_offline(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::Models;
    ui.settings
        .set_dictation_provider(DictationProvider::Offline);
    ui.server.local_probe = general::server::ProbeDot::Ok;
    ui.server.offline_installed = Some(true);
    ui.server.expanded = Some(general::server::ModelCard::Offline);
}

/// History pane showing an Offline TinyASR Hindi entry with the local Roman
/// Hinglish script note and AI Cleanup off.
pub(super) fn history_offline(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::History;
    let now = now_ms();
    let mut entries = vec![HistoryEntry {
        cancelled: false,
        id: 206,
        timestamp_ms: now.saturating_sub(30_000),
        kind: HistoryKind::Dictation,
        application: Some("Notes".into()),
        raw_text: "kal subah mujhe market jana hai".into(),
        final_text: "kal subah mujhe market jana hai".into(),
        processing: None,
        audio_ms: 3_400,
        inference_ms: 210,
        total_ms: 360,
        recording_bytes: 0,
        model: Some(crate::offline_transcription::MODEL_LABEL.to_owned()),
        error: None,
        language: Some("hi".into()),
        text_ms: None,
        versions: Vec::new(),
        cleanup: Some(CleanupRecord {
            kind: CleanupOutcomeKind::Off,
            provider: None,
            error: None,
            duration_ms: None,
            word_changes: None,
            prompt_label: None,
            prompt_text: None,
        }),
        transcription_breakdown: None,
        vocabulary_terms: None,
        script_converted: true,
    }];
    entries.extend(sample_entries());
    ui.history.entries = entries;
    ui.history.selected = Some(206);
    ui.history.details_expanded = true;
}

pub(super) fn cleanup(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::AiCleanup;
    ui.settings
        .set_dictation_provider(DictationProvider::GeminiLive);
    ui.settings.server.cleanup_enabled = true;
    ui.settings.server.cleanup_provider = CleanupProvider::Gemini;
    for entry in &mut ui.history.entries {
        entry.cleanup = None;
    }
    ui.server.gemini_api_key = rune::TextEdit::new("AIza_masked_fixture");
    // Unedited: the editor shows the smart default prompt (1.4.8 §2).
    ui.settings.server.cleanup_prompt = None;
    ui.server.cleanup_prompt =
        rune::TextEdit::new(crate::custom_transcription::CLEANUP_SYSTEM_PROMPT);
}

pub(super) fn cleanup_offline(ui: &mut Ui) {
    cleanup(ui);
    ui.settings
        .set_dictation_provider(DictationProvider::Offline);
}

pub(super) fn history(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::History;
    let now = now_ms();
    let mut entries = vec![HistoryEntry {
        cancelled: false,
        id: 105,
        timestamp_ms: now.saturating_sub(45_000),
        kind: HistoryKind::Dictation,
        application: Some("Notes".into()),
        raw_text: "मेरा नाम बसंत कुमार है".into(),
        final_text: "Mera naam Basant Kumar hai.".into(),
        processing: None,
        audio_ms: 3_200,
        inference_ms: 310,
        total_ms: 740,
        recording_bytes: 0,
        model: Some(crate::gemini_transcription::MODEL_LABEL.to_owned()),
        error: None,
        language: Some("hi".into()),
        text_ms: None,
        versions: Vec::new(),
        cleanup: Some(CleanupRecord {
            kind: CleanupOutcomeKind::Off,
            provider: None,
            error: None,
            duration_ms: None,
            word_changes: None,
            prompt_label: None,
            prompt_text: None,
        }),
        transcription_breakdown: None,
        vocabulary_terms: Some(1),
        script_converted: true,
    }];
    entries.extend(sample_entries());
    ui.history.entries = entries;
    ui.history.selected = Some(105);
    ui.history.details_expanded = true;
}

/// History with two entries selected: the multi-select card and its
/// Export TXT / SRT / MD buttons.
pub(super) fn history_export(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::History;
    ui.history.selection.select(&[103, 102]);
}

/// History with a long Server dictation selected (1.3.9): 48 s of audio,
/// but only 1.9 s of inference after release — the sealed chunks were
/// already transcribed while speaking, so the timeline shows the streamed
/// work overlapping the recording instead of waiting for it.
pub(super) fn history_streaming(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::History;
    let now = now_ms();
    let mut entries = vec![HistoryEntry {
        cancelled: false,
        id: 104,
        timestamp_ms: now.saturating_sub(60_000),
        kind: HistoryKind::Dictation,
        application: Some("Notes".into()),
        raw_text: "hello mera naam basant kumar hai main churu rajasthan se hoon aur aaj main awaz ki streaming transcription test kar raha hoon pehle lambi dictation me text key chhodne ke baad aata tha ab bolte hue hi aane lagta hai".into(),
        final_text: "Hello, mera naam Basant Kumar hai. Main Churu, Rajasthan se hoon, aur aaj main Awaz ki streaming transcription test kar raha hoon. Pehle lambi dictation me text key chhodne ke baad aata tha, ab bolte hue hi aane lagta hai.".into(),
        processing: None,
        audio_ms: 48_300,
        inference_ms: 1_900,
        total_ms: 50_400,
        recording_bytes: 0,
        model: Some(crate::server_transcription::MODEL_LABEL.to_owned()),
        error: None,
        language: Some("hi".into()),
        text_ms: None,
        versions: Vec::new(),
        cleanup: Some(CleanupRecord {
            kind: CleanupOutcomeKind::Off,
            provider: None,
            error: None,
            duration_ms: None,
            word_changes: None,
            prompt_label: None,
            prompt_text: None,
        }),
        // Two sealed chunks, each one direct 'translit' Sarvam call while
        // speaking; the 1,900 ms inference above is the release-onward tail
        // only, so the calls sum past it.
        transcription_breakdown: Some(
            crate::server_transcription::TranscriptionBreakdown {
                calls: vec![
                    crate::server_transcription::TranscriptionCall {
                        mode: "translit".into(),
                        ms: 3_200,
                    },
                    crate::server_transcription::TranscriptionCall {
                        mode: "translit".into(),
                        ms: 2_900,
                    },
                ],
                detailed: true,
            },
        ),
        vocabulary_terms: None,
        script_converted: false,
    }];
    entries.extend(sample_entries());
    ui.history.entries = entries;
    ui.history.selected = Some(104);
    ui.history.details_expanded = true;
}

/// General with Advanced open: the Floating mic toggle, the Silence
/// auto-stop pick, and the Settings backup section.
pub(super) fn floating_mic(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::General;
    ui.advanced = vec![Pane::General];
    ui.settings.floating_mic_hud = true;
    ui.settings.silence_auto_stop = SilenceAutoStop::Secs5;
}

pub(super) fn storage(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::General;
    ui.settings.set_dictation_provider(DictationProvider::Groq);
    ui.settings.server.cleanup_enabled = true;
    ui.settings.server.cleanup_provider = CleanupProvider::Gemini;
}

pub(super) fn updates(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::Updates;
    if let Some(view) = &mut ui.view {
        view.update_status = DesktopUpdateStatus::Available;
        view.update_notes = Some(crate::desktop::host::UpdateNotes {
            items: vec![
                "Selected model card border & status badge".into(),
                "AI cleanup outcome badge + raw/cleaned diff".into(),
                "Statistics, Profile, and GitHub crash reporting".into(),
            ],
            url: "https://github.com/iamnotbasant/awaz/releases/latest".into(),
            version: Some("1.2.8".into()),
        });
    }
}

pub(super) fn updates_downloading(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::Updates;
    if let Some(view) = &mut ui.view {
        view.update_status = DesktopUpdateStatus::Downloading;
        view.update_percent = Some(42);
        view.update_notes = Some(crate::desktop::host::UpdateNotes {
            items: vec![
                "In-app installer download with progress".into(),
                "SHA-256 verification before install".into(),
            ],
            url: "https://github.com/iamnotbasant/awaz/releases/latest".into(),
            version: Some("1.5.9".into()),
        });
    }
}

/// Output pane showing the Real-time typing toggle enabled.
pub(super) fn output(ui: &mut Ui) {
    base_awaz_ui(ui);
    output::fixture(ui);
    ui.pane = Pane::Output;
    ui.settings.realtime_typing = true;
}

pub(super) fn statistics(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::Statistics;
}

pub(super) fn profile(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::Profile;
    ui.server.access_key = rune::TextEdit::new("masked_access_key");
    ui.server.groq_api_key = rune::TextEdit::new("gsk_masked_fixture_key");
    ui.server.gemini_api_key = rune::TextEdit::new("AIza_masked_fixture");
    ui.report_category = ReportCategory::Crash;
    ui.crash_report = Some(CrashReport {
        version: "1.1.7".into(),
        os: "windows".into(),
        arch: "x86_64".into(),
        timestamp_ms: now_ms().saturating_sub(3_600_000),
        thread: "main".into(),
        error: "sample panic recorded in crash-latest.json".into(),
        backtrace: String::new(),
        acknowledged: false,
    });
}

/// Vocabulary modal on Gemini Live with example names (`Basant Kumar`,
/// `Dhadhariya`, `Awaz`, `Morphe`) — fixture only, never seeded into settings.
pub(super) fn vocabulary(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::General;
    ui.settings
        .set_dictation_provider(DictationProvider::GeminiLive);
    let mut entries = Vec::new();
    for (term, sounds_like) in [
        ("Basant Kumar", "basav kumar"),
        ("Dhadhariya", "dadariya"),
        ("Awaz", "aawaz"),
        ("Morphe", "morphy"),
    ] {
        let _ = crate::dictation::vocabulary::add(
            &mut entries,
            term,
            &crate::dictation::vocabulary::parse_sounds_like(sounds_like),
        );
    }
    ui.settings.vocabulary = entries;
    ui.vocabulary = super::vocabulary::VocabularyEditor::new(&ui.settings.vocabulary);
    super::vocabulary::open(ui);
    super::vocabulary::blur(ui);
}

/// Vocabulary modal when empty: shows the hint text and bulk-add box.
pub(super) fn vocabulary_empty(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::General;
    ui.settings
        .set_dictation_provider(DictationProvider::GeminiLive);
    ui.settings.vocabulary.clear();
    ui.vocabulary = super::vocabulary::VocabularyEditor::new(&[]);
    super::vocabulary::open(ui);
}

/// History detail showing `Vocabulary: 4 words`, `Vocabulary: not used`, and
/// a legacy entry with nothing recorded.
pub(super) fn history_vocabulary(ui: &mut Ui) {
    base_awaz_ui(ui);
    ui.pane = Pane::History;
    let now = now_ms();
    let full_prompt = crate::server_transcription::build_cleanup_prompt(
        crate::custom_transcription::CLEANUP_SYSTEM_PROMPT,
        &[
            "Basant Kumar".into(),
            "Dhadhariya".into(),
            "Awaz".into(),
            "Morphe".into(),
        ],
    );
    let mut entries = vec![
        HistoryEntry {
            cancelled: false,
            id: 203,
            timestamp_ms: now.saturating_sub(60_000),
            kind: HistoryKind::Dictation,
            application: Some("Notes".into()),
            raw_text: "मेरा नाम बसंत कुमार है और मैं धधारिया से आवाज़ और मॉर्फी टेस्ट कर रहा हूँ".into(),
            final_text: "Mera naam Basant Kumar hai aur main Dhadhariya se Awaz aur Morphe test kar raha hoon.".into(),
            processing: None,
            audio_ms: 4_800,
            inference_ms: 420,
            total_ms: 1_250,
            recording_bytes: 0,
            model: Some(crate::gemini_live_transcription::MODEL_LABEL.to_owned()),
            error: None,
            language: Some("hi".into()),
            text_ms: None,
            versions: Vec::new(),
            cleanup: Some(CleanupRecord {
                kind: CleanupOutcomeKind::Cleaned,
                provider: Some("Gemini".into()),
                error: None,
                duration_ms: Some(810),
                word_changes: Some(15),
                prompt_label: Some(crate::history::DEFAULT_CLEANUP_PROMPT_LABEL.to_owned()),
                prompt_text: Some(full_prompt),
            }),
            transcription_breakdown: None,
            vocabulary_terms: Some(4),
            script_converted: true,
        },
        HistoryEntry {
            cancelled: false,
            id: 202,
            timestamp_ms: now.saturating_sub(3_600_000),
            kind: HistoryKind::Dictation,
            application: Some("Slack".into()),
            raw_text: "kal subah meeting rakhte hain".into(),
            final_text: "Kal subah meeting rakhte hain.".into(),
            processing: None,
            audio_ms: 2_400,
            inference_ms: 310,
            total_ms: 520,
            recording_bytes: 0,
            model: Some(crate::server_transcription::MODEL_LABEL.to_owned()),
            error: None,
            language: Some("hi".into()),
            text_ms: None,
            versions: Vec::new(),
            cleanup: Some(CleanupRecord {
                kind: CleanupOutcomeKind::Off,
                provider: None,
                error: None,
                duration_ms: None,
                word_changes: None,
                prompt_label: None,
                prompt_text: None,
            }),
            transcription_breakdown: None,
            vocabulary_terms: Some(0),
            script_converted: false,
        },
    ];
    entries.extend(sample_entries());
    ui.history.entries = entries;
    ui.history.selected = Some(203);
    ui.history.details_expanded = true;
}
