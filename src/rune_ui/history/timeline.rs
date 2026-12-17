//! Animated vertical lifecycle timeline for one History entry (§7, 1.3.8;
//! black-and-white redesign §4, 1.4.3).
//!
//! Opening a transcription shows its whole lifecycle as a vertical
//! timeline — Recording started, Speech captured, Transcription done, AI
//! cleanup done, Saved (and Exported, when this session exported the
//! entry) — instead of the old plain pipeline card. Every step comes from
//! real stored data: a step with nothing recorded gets a hollow pending
//! node with "—", never a fake value. The line draws top to bottom, nodes
//! pop in one after another, and entries fade in.
//!
//! The look is monochrome (1.4.3): a filled node means done, a hollow
//! node means pending, a hollow node with × means failed; the line and
//! text are black/white/grey only, so the timeline reads in both light
//! and dark themes. The Transcription step shows the raw transcript and
//! the Sarvam call breakdown, the Cleanup step the cleaned transcript —
//! the timeline IS the detail, no hunting elsewhere.

use rune::{El, Transition, col, el, icon, row, text};

use super::super::Ui;
use super::super::controls::Paint;
use super::super::icons::CLOCK;
use super::super::lists::section_label;
use super::details::{
    cleanup_detail_body, entry_cleanup_record, format_local_datetime, row_title, word_count,
};
use crate::desktop::i18n::{tr, tr_fill, tr_named};
use crate::history::{
    CleanupOutcomeKind, CleanupRecord, HistoryEntry, HistoryKind, cleanup_summary,
    format_cleanup_duration,
};
use crate::server_transcription::MODEL_LABEL;

/// One step's state: done (filled node), pending (hollow node — nothing
/// recorded yet, or the step was skipped), failed (hollow node with ×).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum StepStatus {
    Done,
    Pending,
    Failed,
}

/// One timeline step, built from real stored data only. `extra` holds the
/// labelled lines under the detail — the raw transcript and the Sarvam
/// call breakdown on the Transcription step, the cleaned transcript on
/// the Cleanup step. An empty label renders the line without a label.
pub(super) struct LifecycleStep {
    title: String,
    meta: String,
    detail: String,
    status: StepStatus,
    extra: Vec<(String, String)>,
}

/// The lifecycle steps for an entry, oldest first. `exported` is the
/// "Exported …" feedback message when this session exported the entry;
/// `expanded` shows full texts instead of first lines.
pub(super) fn lifecycle_steps(
    entry: &HistoryEntry,
    exported: Option<&str>,
    expanded: bool,
) -> Vec<LifecycleStep> {
    let record = entry_cleanup_record(entry);
    let datetime = format_local_datetime(entry.timestamp_ms);
    let time = datetime.split(" · ").nth(1).unwrap_or("—").to_owned();
    let audio_secs = entry.audio_ms as f64 / 1000.0;
    let words = word_count(&entry.final_text);
    let wpm = if entry.audio_ms > 0 {
        ((words as f64 / (entry.audio_ms as f64 / 60_000.0)).round() as u64).min(999)
    } else {
        0
    };

    let recording = LifecycleStep {
        title: tr("Recording started").to_owned(),
        meta: time.clone(),
        detail: entry.application.clone().unwrap_or_else(|| "—".to_owned()),
        status: StepStatus::Done,
        extra: Vec::new(),
    };

    let speech = if entry.audio_ms > 0 {
        LifecycleStep {
            title: tr("Speech captured").to_owned(),
            meta: format!("{audio_secs:.1}s"),
            detail: tr_named(
                "{secs}s audio · {words} words · {wpm} WPM",
                &[
                    ("secs", &format!("{audio_secs:.1}")),
                    ("words", &words.to_string()),
                    ("wpm", &wpm.to_string()),
                ],
            ),
            status: StepStatus::Done,
            extra: Vec::new(),
        }
    } else {
        LifecycleStep {
            title: tr("Speech captured").to_owned(),
            meta: "—".to_owned(),
            detail: "—".to_owned(),
            status: StepStatus::Pending,
            extra: Vec::new(),
        }
    };

    let transcription = if !entry.final_text.trim().is_empty() {
        let detail = match entry.model.as_deref() {
            Some(model) => tr_named(
                "{model} · {ms} ms inference",
                &[("model", model), ("ms", &entry.inference_ms.to_string())],
            ),
            None => tr_fill("{} ms inference", &entry.inference_ms.to_string()),
        };
        // The raw transcript: first line at a glance, the whole text when
        // details are expanded. An entry with no raw text shows "—".
        let raw = if entry.raw_text.trim().is_empty() {
            "—".to_owned()
        } else if expanded {
            entry.raw_text.clone()
        } else {
            row_title(&entry.raw_text)
        };
        let mut extra = vec![(tr("Raw transcript").to_owned(), raw)];
        // Server entries show what the transcription cost in Sarvam calls;
        // other providers never call the server, and an entry stored before
        // 1.4.3 never recorded the split — both show "—", never a fake.
        if entry.model.as_deref() == Some(MODEL_LABEL) {
            let breakdown = match &entry.transcription_breakdown {
                Some(breakdown) => breakdown.summary(),
                None => "Sarvam calls: —".to_owned(),
            };
            extra.push((String::new(), breakdown));
        }
        if let Some(vocab_note) = super::details::vocabulary_note(entry.vocabulary_terms) {
            extra.push((String::new(), vocab_note));
        }
        LifecycleStep {
            title: tr("Transcription done").to_owned(),
            meta: if entry.inference_ms > 0 {
                format!("{} ms", entry.inference_ms)
            } else {
                "—".to_owned()
            },
            detail,
            status: StepStatus::Done,
            extra,
        }
    } else if entry.kind == HistoryKind::Failed || record.kind == CleanupOutcomeKind::Failed {
        LifecycleStep {
            title: tr("Transcription done").to_owned(),
            meta: "—".to_owned(),
            detail: entry
                .error
                .clone()
                .or(record.error.clone())
                .unwrap_or_else(|| "—".to_owned()),
            status: StepStatus::Failed,
            extra: Vec::new(),
        }
    } else {
        LifecycleStep {
            title: tr("Transcription done").to_owned(),
            meta: "—".to_owned(),
            detail: "—".to_owned(),
            status: StepStatus::Pending,
            extra: Vec::new(),
        }
    };

    // The cleaned transcript, first line at a glance — only when cleanup
    // actually ran, so an untouched dictation doesn't repeat its own text
    // in this step. The expanded body already shows the full Before/After
    // diff, so the line is skipped there.
    let mut cleanup_extra = Vec::new();
    if record.kind == CleanupOutcomeKind::Cleaned && !expanded {
        cleanup_extra.push((
            tr("After (cleaned)").to_owned(),
            row_title(&entry.final_text),
        ));
    }
    if let Some(script_note) = super::details::script_conversion_note(entry.script_converted) {
        cleanup_extra.push((String::new(), script_note));
    }
    let cleanup = LifecycleStep {
        title: tr("AI cleanup done").to_owned(),
        meta: format_cleanup_duration(record.duration_ms),
        detail: cleanup_summary(&record),
        status: match record.kind {
            CleanupOutcomeKind::Cleaned => StepStatus::Done,
            CleanupOutcomeKind::Failed => StepStatus::Failed,
            CleanupOutcomeKind::Off => StepStatus::Pending,
        },
        extra: cleanup_extra,
    };

    let saved_detail = match exported {
        Some(message) => format!("{message} · {} ms total", entry.total_ms),
        None => format!("{} ms total", entry.total_ms),
    };
    let saved = LifecycleStep {
        title: tr("Saved").to_owned(),
        meta: time,
        detail: saved_detail,
        status: StepStatus::Done,
        extra: Vec::new(),
    };

    vec![recording, speech, transcription, cleanup, saved]
}

/// The timeline for one entry: a grey line with a monochrome status node
/// per step. The cleanup step shows its one-line summary, and expands to the
/// full Before/After diff and prompt text when details are expanded.
pub(super) fn lifecycle_timeline(ui: &Ui, p: Paint, entry: &HistoryEntry) -> El {
    let exported = ui
        .history
        .export_feedback
        .as_ref()
        .filter(|(ids, _)| ids.contains(&entry.id))
        .map(|(_, message)| message.as_str());
    let expanded = ui.history.details_expanded;
    let steps = lifecycle_steps(entry, exported, expanded);
    let record = entry_cleanup_record(entry);

    let mut rows = col().key("timeline-steps").gap(0.0);
    for (index, step) in steps.iter().enumerate() {
        rows = rows.child(step_row(p, index, step, entry, &record, expanded));
    }

    let head = row()
        .key("timeline-head")
        .gap(8.0)
        .center_y()
        .child(section_label(p, "timeline-label", tr("Transcription timeline")).grow(1.0))
        .children(super::super::ai_cleanup::cleanup_badge(
            p,
            "detail-cleanup-badge",
            &record,
        ));

    col()
        .key("history-lifecycle-timeline")
        .gap(6.0)
        .child(head)
        .child(rows)
}

/// One step: a monochrome status node on the grey line, the time above a
/// bold title, the detail line below it, and the step's extra lines (raw
/// transcript, Sarvam calls, cleaned text). The line draws top to bottom
/// and each step fades/slides in staggered (plain transitions, so the
/// first rendered frame already shows the finished timeline).
fn step_row(
    p: Paint,
    index: usize,
    step: &LifecycleStep,
    entry: &HistoryEntry,
    record: &CleanupRecord,
    expanded: bool,
) -> El {
    const STAGGER: f32 = 0.08;
    const NODE: f32 = 28.0;

    // Filled node = done (check in the page background colour, so it reads
    // on the filled node in both themes); hollow node = pending; hollow
    // node with × = failed. Black/white/grey only — no green, no blue.
    let node = match step.status {
        StepStatus::Done => el()
            .key(format!("timeline-node-{index}"))
            .size(NODE, NODE)
            .radius(NODE / 2.0)
            .fill(p.text())
            .center()
            .child(icon(p.k.glyph.check_small, 14.0).color(p.k.c.bg_base)),
        StepStatus::Pending => el()
            .key(format!("timeline-node-{index}"))
            .size(NODE, NODE)
            .radius(NODE / 2.0)
            .border(2.0, p.muted())
            .fill(p.k.c.layer_02)
            .center()
            .child(icon(&CLOCK, 14.0).color(p.muted())),
        StepStatus::Failed => el()
            .key(format!("timeline-node-{index}"))
            .size(NODE, NODE)
            .radius(NODE / 2.0)
            .border(2.0, p.text())
            .fill(p.k.c.layer_02)
            .center()
            .child(icon(p.k.glyph.circle_x, 14.0).color(p.text())),
    };

    // The connector to the next step is the same grey the whole way down:
    // the timeline is one line, not a progress bar.
    let mut rail = col()
        .key(format!("timeline-rail-{index}"))
        .w(NODE)
        .child(node);
    if index < 4 {
        rail = rail.child(
            el().key(format!("timeline-line-{index}"))
                .w(2.0)
                .mx((NODE - 2.0) / 2.0)
                .grow(1.0)
                .fill(p.muted())
                .transition(Transition::reveal(rune::Edge::Top))
                .enter_delay(index as f32 * STAGGER),
        );
    }

    let mut content = col()
        .key(format!("timeline-step-{index}-content"))
        .gap(2.0)
        .grow(1.0)
        .pb(if index < 4 { 18.0 } else { 0.0 })
        .child(
            text(step.meta.clone())
                .key(format!("timeline-step-{index}-time"))
                .font(p.tabular(p.meta()))
                .color(p.muted()),
        )
        .child(
            text(step.title.clone())
                .key(format!("timeline-step-{index}-title"))
                .font(p.k.ty.ui_medium)
                .color(p.text()),
        );

    content = content.child(
        text(step.detail.clone())
            .key(format!("timeline-step-{index}-detail"))
            .font(p.k.ty.small)
            .color(p.muted())
            .wrap(),
    );
    // Step 4 (index 3) is the cleanup step: show the full Before/After diff
    // and prompt text below its summary when details are expanded.
    if index == 3 && expanded && record.kind != CleanupOutcomeKind::Off {
        content = content.child(cleanup_detail_body(p, entry, record));
    }

    // The step's extra lines: a small muted label over the text itself
    // (raw transcript, cleaned transcript), or a bare meta line (the
    // Sarvam call breakdown, which names itself).
    for (extra_index, (label, line)) in step.extra.iter().enumerate() {
        let mut line_col = col()
            .key(format!("timeline-step-{index}-extra-{extra_index}"))
            .gap(2.0);
        if !label.is_empty() {
            line_col = line_col.child(
                text(label.clone())
                    .key(format!("timeline-step-{index}-extra-{extra_index}-label"))
                    .font(p.k.ty.small)
                    .color(p.muted()),
            );
        }
        line_col = line_col.child(
            text(line.clone())
                .key(format!("timeline-step-{index}-extra-{extra_index}-text"))
                .font(p.k.ty.small)
                .color(if label.is_empty() {
                    p.muted()
                } else {
                    p.text()
                })
                .wrap(),
        );
        content = content.child(line_col);
    }

    row()
        .key(format!("timeline-step-{index}"))
        .gap(12.0)
        .child(rail)
        .child(content)
        .transition(Transition::asymmetric(
            Transition::offset(0.0, 8.0).combined(Transition::opacity()),
            Transition::opacity(),
        ))
        .enter_delay(index as f32 * STAGGER)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::HistoryKind;

    /// The step titles go through `tr()`, so pin English before
    /// asserting on them (CI runners are English, but don't rely on it).
    fn english() {
        crate::desktop::i18n::apply(Some("en"));
    }

    fn sample_entry() -> HistoryEntry {
        HistoryEntry {
            cancelled: false,
            id: 7,
            timestamp_ms: 1_765_000_000_000,
            kind: HistoryKind::Dictation,
            application: Some("Notes".into()),
            raw_text: "um hello world".into(),
            final_text: "Hello, world.".into(),
            processing: None,
            audio_ms: 3_000,
            inference_ms: 210,
            total_ms: 420,
            recording_bytes: 0,
            model: Some("Gemini".into()),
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
                prompt_text: Some("Fix punctuation.".into()),
            }),
            transcription_breakdown: None,
            vocabulary_terms: None,
            script_converted: false,
        }
    }

    #[test]
    fn cleaned_entry_has_five_done_steps_with_measured_cleanup() {
        english();
        let steps = lifecycle_steps(&sample_entry(), None, false);
        assert_eq!(steps.len(), 5);
        assert!(steps.iter().all(|step| step.status == StepStatus::Done));
        assert_eq!(steps[0].title, "Recording started");
        assert_eq!(steps[0].detail, "Notes");
        assert_eq!(steps[1].title, "Speech captured");
        assert!(steps[1].meta.contains('s'));
        assert_eq!(steps[2].title, "Transcription done");
        assert!(steps[2].detail.contains("Gemini"));
        // The raw transcript rides on the Transcription step, first line at
        // a glance; a non-server entry carries no call breakdown.
        assert_eq!(steps[2].extra.len(), 1);
        assert_eq!(steps[2].extra[0].0, "Raw transcript");
        assert_eq!(steps[2].extra[0].1, "um hello world");
        assert_eq!(steps[3].title, "AI cleanup done");
        assert_eq!(steps[3].meta, "2.3s");
        assert_eq!(steps[3].detail, "Cleanup: Gemini · 2.3s · 6 word changes");
        // The cleaned transcript rides on the Cleanup step.
        assert_eq!(steps[3].extra.len(), 1);
        assert_eq!(steps[3].extra[0].0, "After (cleaned)");
        assert_eq!(steps[3].extra[0].1, "Hello, world.");
        assert_eq!(steps[4].title, "Saved");
    }

    #[test]
    fn expanded_steps_show_full_texts_not_first_lines() {
        english();
        let mut entry = sample_entry();
        entry.raw_text = "one\ntwo\nthree".into();
        entry.final_text = "One two three.".into();
        let steps = lifecycle_steps(&entry, None, true);
        assert_eq!(steps[2].extra[0].1, "one\ntwo\nthree");
        // Expanded, the full Before/After diff carries the cleaned text,
        // so the Cleanup step drops its one-line repeat.
        assert!(steps[3].extra.is_empty());
    }

    fn server_entry() -> HistoryEntry {
        use crate::server_transcription::{TranscriptionBreakdown, TranscriptionCall};
        let mut entry = sample_entry();
        entry.model = Some(MODEL_LABEL.to_owned());
        entry.raw_text = "Game ko kaise install karoon".into();
        entry.final_text = "Game ko kaise install karoon?".into();
        entry.inference_ms = 3_701;
        entry.cleanup = Some(CleanupRecord {
            kind: CleanupOutcomeKind::Off,
            provider: None,
            error: None,
            duration_ms: None,
            word_changes: None,
            prompt_label: None,
            prompt_text: None,
        });
        entry.transcription_breakdown = Some(TranscriptionBreakdown {
            calls: vec![TranscriptionCall {
                mode: "translit".into(),
                ms: 3_701,
            }],
            detailed: true,
        });
        entry
    }

    #[test]
    fn server_entry_shows_the_sarvam_call_breakdown() {
        english();
        let steps = lifecycle_steps(&server_entry(), None, false);
        assert_eq!(steps[2].extra.len(), 2);
        assert_eq!(steps[2].extra[0].1, "Game ko kaise install karoon");
        assert_eq!(steps[2].extra[1].1, "1 Sarvam call · translit 3701 ms");
    }

    #[test]
    fn double_call_breakdown_lists_both_modes() {
        english();
        use crate::server_transcription::{TranscriptionBreakdown, TranscriptionCall};
        let mut entry = server_entry();
        entry.transcription_breakdown = Some(TranscriptionBreakdown {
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
        });
        let steps = lifecycle_steps(&entry, None, false);
        assert_eq!(
            steps[2].extra[1].1,
            "2 Sarvam calls · transcribe 3612 ms + translit 3840 ms"
        );
    }

    #[test]
    fn old_server_entry_without_a_breakdown_shows_a_dash() {
        english();
        let mut entry = server_entry();
        entry.transcription_breakdown = None;
        let steps = lifecycle_steps(&entry, None, false);
        assert_eq!(steps[2].extra[1].1, "Sarvam calls: —");
    }

    #[test]
    fn round_trip_breakdown_says_so_instead_of_faking_calls() {
        english();
        use crate::server_transcription::{TranscriptionBreakdown, TranscriptionCall};
        let mut entry = server_entry();
        entry.transcription_breakdown = Some(TranscriptionBreakdown {
            calls: vec![TranscriptionCall {
                mode: "latin".into(),
                ms: 7_452,
            }],
            detailed: false,
        });
        let steps = lifecycle_steps(&entry, None, false);
        assert_eq!(steps[2].extra[1].1, "Worker round-trip 7452 ms");
    }

    #[test]
    fn exported_entry_shows_the_export_in_its_saved_step() {
        english();
        let steps = lifecycle_steps(&sample_entry(), Some("Exported TXT"), false);
        assert_eq!(steps[4].detail, "Exported TXT · 420 ms total");
    }

    #[test]
    fn cleanup_off_entry_shows_a_pending_cleanup_step() {
        english();
        let mut entry = sample_entry();
        entry.cleanup = Some(CleanupRecord {
            kind: CleanupOutcomeKind::Off,
            provider: None,
            error: None,
            duration_ms: None,
            word_changes: None,
            prompt_label: None,
            prompt_text: None,
        });
        let steps = lifecycle_steps(&entry, None, false);
        assert_eq!(steps[3].status, StepStatus::Pending);
        assert_eq!(steps[3].meta, "—");
        assert_eq!(steps[3].detail, "Cleanup off");
    }

    #[test]
    fn failed_entry_shows_failed_transcription_and_cleanup_steps() {
        english();
        let mut entry = sample_entry();
        entry.kind = HistoryKind::Failed;
        entry.final_text = String::new();
        entry.error = Some("transcription failed".into());
        entry.cleanup = Some(CleanupRecord {
            kind: CleanupOutcomeKind::Failed,
            provider: Some("Gemini".into()),
            error: Some("cleanup failed".into()),
            duration_ms: Some(1_400),
            word_changes: None,
            prompt_label: None,
            prompt_text: None,
        });
        let steps = lifecycle_steps(&entry, None, false);
        assert_eq!(steps[2].status, StepStatus::Failed);
        assert_eq!(steps[2].detail, "transcription failed");
        assert_eq!(steps[3].status, StepStatus::Failed);
        assert_eq!(steps[3].detail, "Cleanup failed — raw text shown");
    }

    #[test]
    fn legacy_entry_without_cleanup_data_shows_dashes_not_fakes() {
        english();
        let mut entry = sample_entry();
        entry.cleanup = None;
        entry.raw_text = "Hello, world.".into();
        let steps = lifecycle_steps(&entry, None, false);
        assert_eq!(steps[3].status, StepStatus::Pending);
        assert_eq!(steps[3].meta, "—");
        assert_eq!(steps[3].detail, "Cleanup off");
    }

    #[test]
    fn timeline_shows_vocabulary_note_only_when_recorded() {
        english();
        let mut entry = sample_entry();
        entry.vocabulary_terms = Some(4);
        let steps = lifecycle_steps(&entry, None, false);
        assert!(
            steps[2]
                .extra
                .iter()
                .any(|(_, line)| line == "Vocabulary: 4 words")
        );

        entry.vocabulary_terms = Some(0);
        let steps = lifecycle_steps(&entry, None, false);
        assert!(
            steps[2]
                .extra
                .iter()
                .any(|(_, line)| line == "Vocabulary: not used")
        );

        entry.vocabulary_terms = None;
        let steps = lifecycle_steps(&entry, None, false);
        assert!(
            !steps[2]
                .extra
                .iter()
                .any(|(_, line)| line.contains("Vocabulary"))
        );
    }

    #[test]
    fn timeline_shows_script_conversion_note_only_when_converted() {
        english();
        let mut entry = sample_entry();
        let steps = lifecycle_steps(&entry, None, false);
        assert!(
            !steps[3]
                .extra
                .iter()
                .any(|(_, line)| line.contains("Script:")),
            "legacy or unconverted entries show no script conversion note"
        );

        entry.script_converted = true;
        entry.cleanup = Some(CleanupRecord {
            kind: CleanupOutcomeKind::Off,
            provider: None,
            error: None,
            duration_ms: None,
            word_changes: None,
            prompt_label: None,
            prompt_text: None,
        });
        let steps = lifecycle_steps(&entry, None, true);
        assert!(
            steps[3]
                .extra
                .iter()
                .any(|(_, line)| line == "Script: Devanagari → Roman Hinglish"),
            "converted entries show script note even when AI Cleanup is Off"
        );
    }
}
