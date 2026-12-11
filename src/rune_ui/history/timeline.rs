//! Animated vertical lifecycle timeline for one History entry (§7, 1.3.8).
//!
//! Opening a transcription shows its whole lifecycle as a vertical
//! timeline on an accent line — Recording started, Speech captured,
//! Transcription done, AI cleanup done, Saved (and Exported, when this
//! session exported the entry) — instead of the old plain pipeline card.
//! Every step comes from real stored data: a step with nothing recorded
//! gets a grey pending node with "—", never a fake value. The line draws
//! top to bottom, nodes pop in one after another, and entries fade in.

use rune::{El, Transition, col, el, icon, row, text};

use super::super::Ui;
use super::super::controls::Paint;
use super::super::icons::CLOCK;
use super::super::lists::section_label;
use super::details::{
    cleanup_detail_body, cleanup_summary_head, entry_cleanup_record, format_local_datetime,
    word_count,
};
use crate::desktop::i18n::{tr, tr_fill, tr_named};
use crate::history::{
    CleanupOutcomeKind, CleanupRecord, HistoryEntry, HistoryKind, cleanup_summary,
    format_cleanup_duration,
};

/// One step's state: done (check node), pending (grey clock node —
/// nothing recorded yet, or the step was skipped), failed (warning node).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum StepStatus {
    Done,
    Pending,
    Failed,
}

/// One timeline step, built from real stored data only.
pub(super) struct LifecycleStep {
    title: String,
    meta: String,
    detail: String,
    status: StepStatus,
}

/// The lifecycle steps for an entry, oldest first. `exported` is the
/// "Exported …" feedback message when this session exported the entry.
pub(super) fn lifecycle_steps(entry: &HistoryEntry, exported: Option<&str>) -> Vec<LifecycleStep> {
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
        }
    } else {
        LifecycleStep {
            title: tr("Speech captured").to_owned(),
            meta: "—".to_owned(),
            detail: "—".to_owned(),
            status: StepStatus::Pending,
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
        LifecycleStep {
            title: tr("Transcription done").to_owned(),
            meta: if entry.inference_ms > 0 {
                format!("{} ms", entry.inference_ms)
            } else {
                "—".to_owned()
            },
            detail,
            status: StepStatus::Done,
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
        }
    } else {
        LifecycleStep {
            title: tr("Transcription done").to_owned(),
            meta: "—".to_owned(),
            detail: "—".to_owned(),
            status: StepStatus::Pending,
        }
    };

    let cleanup = LifecycleStep {
        title: tr("AI cleanup done").to_owned(),
        meta: format_cleanup_duration(record.duration_ms),
        detail: cleanup_summary(&record),
        status: match record.kind {
            CleanupOutcomeKind::Cleaned => StepStatus::Done,
            CleanupOutcomeKind::Failed => StepStatus::Failed,
            CleanupOutcomeKind::Off => StepStatus::Pending,
        },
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
    };

    vec![recording, speech, transcription, cleanup, saved]
}

/// The timeline for one entry: an accent line with a status node per step.
/// The cleanup step shows its badge + one-line summary, and expands to the
/// full Before/After diff and prompt text when details are expanded.
pub(super) fn lifecycle_timeline(ui: &Ui, p: Paint, entry: &HistoryEntry) -> El {
    let exported = ui
        .history
        .export_feedback
        .as_ref()
        .filter(|(ids, _)| ids.contains(&entry.id))
        .map(|(_, message)| message.as_str());
    let steps = lifecycle_steps(entry, exported);
    let record = entry_cleanup_record(entry);
    let expanded = ui.history.details_expanded;

    let mut rows = col().key("timeline-steps").gap(0.0);
    for (index, step) in steps.iter().enumerate() {
        rows = rows.child(step_row(p, index, step, entry, &record, expanded));
    }

    col()
        .key("history-lifecycle-timeline")
        .gap(6.0)
        .child(section_label(
            p,
            "timeline-label",
            tr("Transcription timeline"),
        ))
        .child(rows)
}

/// One step: a status node on the accent line, the time above a bold
/// title, and the detail line below it. The line draws top to bottom and
/// each step fades/slides in (plain transitions, so the first rendered
/// frame already shows the finished timeline).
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

    let (node_color, node_icon) = match step.status {
        StepStatus::Done => (
            p.success(),
            icon(p.k.glyph.check_small, 14.0).color(p.success()),
        ),
        StepStatus::Pending => (p.muted(), icon(&CLOCK, 14.0).color(p.muted())),
        StepStatus::Failed => (
            p.warning(),
            icon(p.k.glyph.circle_x, 14.0).color(p.warning()),
        ),
    };
    let node = el()
        .key(format!("timeline-node-{index}"))
        .size(NODE, NODE)
        .radius(NODE / 2.0)
        .border(2.0, node_color)
        .fill(p.k.c.layer_02)
        .center()
        .child(node_icon);

    // The connector to the next step takes the next step's colour: accent
    // while the timeline is done so far, muted past a pending step.
    let mut rail = col()
        .key(format!("timeline-rail-{index}"))
        .w(NODE)
        .child(node);
    if index < 4 {
        let next_done = matches!(step.status, StepStatus::Done);
        let line_color = if next_done { p.accent() } else { p.muted() };
        rail = rail.child(
            el().key(format!("timeline-line-{index}"))
                .w(2.0)
                .mx((NODE - 2.0) / 2.0)
                .grow(1.0)
                .fill(line_color)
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

    // Step 4 (index 3) is the cleanup step: badge + one-line summary
    // instead of the plain detail line, and the full Before/After diff
    // and prompt text when details are expanded.
    if index == 3 {
        content = content.child(cleanup_summary_head(p, record));
        if expanded && record.kind != CleanupOutcomeKind::Off {
            content = content.child(cleanup_detail_body(p, entry, record));
        }
    } else {
        content = content.child(
            text(step.detail.clone())
                .key(format!("timeline-step-{index}-detail"))
                .font(p.k.ty.small)
                .color(p.muted())
                .wrap(),
        );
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
        }
    }

    #[test]
    fn cleaned_entry_has_five_done_steps_with_measured_cleanup() {
        english();
        let steps = lifecycle_steps(&sample_entry(), None);
        assert_eq!(steps.len(), 5);
        assert!(steps.iter().all(|step| step.status == StepStatus::Done));
        assert_eq!(steps[0].title, "Recording started");
        assert_eq!(steps[0].detail, "Notes");
        assert_eq!(steps[1].title, "Speech captured");
        assert!(steps[1].meta.contains('s'));
        assert_eq!(steps[2].title, "Transcription done");
        assert!(steps[2].detail.contains("Gemini"));
        assert_eq!(steps[3].title, "AI cleanup done");
        assert_eq!(steps[3].meta, "2.3s");
        assert_eq!(steps[3].detail, "Cleanup: Gemini · 2.3s · 6 word changes");
        assert_eq!(steps[4].title, "Saved");
    }

    #[test]
    fn exported_entry_shows_the_export_in_its_saved_step() {
        english();
        let steps = lifecycle_steps(&sample_entry(), Some("Exported TXT"));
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
        let steps = lifecycle_steps(&entry, None);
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
        let steps = lifecycle_steps(&entry, None);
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
        let steps = lifecycle_steps(&entry, None);
        assert_eq!(steps[3].status, StepStatus::Pending);
        assert_eq!(steps[3].meta, "—");
        assert_eq!(steps[3].detail, "Cleanup off");
    }
}
