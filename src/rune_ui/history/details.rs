//! Storage usage/expiry helpers and History detail rendering (cleanup result,
//! full metadata, progress bar + timeline, expandable view, Export TXT).

use rune::{El, Transition, col, el, row, text};
use rune_kit::Progress;

use super::super::Ui;
use super::super::ai_cleanup::cleanup_badge;
use super::super::controls::{
    self, ButtonKind, Paint, button, card, icon_row, nested, note, section, status_dot,
};
use super::super::icons::{BOOK, FOLDER, SPARKLES, TIMER};
use super::super::list_detail as ld;
use super::super::lists::section_label;
use super::HistoryPane;
use crate::desktop::file_dialog::{Dialog, Filter, Target};
use crate::desktop::i18n::{tr, tr_fill, tr_named};
use crate::history::{
    CleanupOutcomeKind, CleanupRecord, HistoryEntry, HistoryRetention, PendingExpiry, StorageUsage,
};

impl HistoryPane {
    pub(in crate::rune_ui) fn storage_usage_snapshot(&self) -> StorageUsage {
        self.store()
            .map(|store| store.storage_usage())
            .unwrap_or_default()
    }

    pub(in crate::rune_ui) fn pending_expiry(
        &self,
        recording_retention: HistoryRetention,
    ) -> Option<PendingExpiry> {
        let pending = self.store()?.pending_expiry(recording_retention);
        (!pending.is_empty()).then_some(pending)
    }

    pub(in crate::rune_ui) fn confirm_expiry(
        &mut self,
        recording_retention: HistoryRetention,
        stats_on: bool,
    ) {
        if let Some(store) = self.store()
            && let Err(error) = store.confirm_expiry(recording_retention)
        {
            tracing::warn!(%error, "could not delete expired history/recordings");
        }
        self.expiry_snoozed = false;
        self.reload(stats_on);
    }

    pub(in crate::rune_ui) fn latest_cleanup(&self) -> Option<CleanupRecord> {
        self.store()
            .and_then(|store| store.latest_cleanup())
            .or_else(|| self.entries.iter().find_map(|e| e.cleanup.clone()))
    }

    pub(super) fn poll_export(&mut self) -> bool {
        let Some((id, pending)) = &self.export_dialog else {
            return false;
        };
        let id = *id;
        let Some(result) = pending.poll() else {
            return false;
        };
        self.export_dialog = None;
        match result {
            Ok(Some(path)) => {
                if let Some(entry) = self.entry(id) {
                    let content = export_text_content(entry);
                    match std::fs::write(&path, content) {
                        Ok(()) => {
                            self.export_feedback = Some((id, tr("Exported TXT").to_owned()));
                        }
                        Err(error) => {
                            self.export_feedback =
                                Some((id, tr_fill("Export failed: {}", &error.to_string())));
                        }
                    }
                }
            }
            Ok(None) => {}
            Err(error) => {
                self.export_feedback = Some((id, tr_fill("Export failed: {}", &error)));
            }
        }
        true
    }
}

/// Smooth insertion/shrink-out transition for History list rows without
/// affecting row hover/selection latency.
pub(super) fn row_transition() -> Transition {
    Transition::asymmetric(
        Transition::offset(0.0, 8.0).combined(Transition::opacity()),
        Transition::scale(0.96).combined(Transition::opacity()),
    )
}

/// Cleanup record for an entry, inferring a compact fallback for legacy entries
/// stored before cleanup metadata existed.
pub(super) fn entry_cleanup_record(entry: &HistoryEntry) -> CleanupRecord {
    if let Some(record) = &entry.cleanup {
        return record.clone();
    }
    if entry.raw_text.trim() != entry.final_text.trim() && !entry.raw_text.trim().is_empty() {
        CleanupRecord {
            kind: CleanupOutcomeKind::Cleaned,
            provider: None,
            error: None,
        }
    } else {
        CleanupRecord {
            kind: CleanupOutcomeKind::Off,
            provider: None,
            error: None,
        }
    }
}

/// Compact cleanup pill shown on each History list entry.
pub(super) fn list_badge(p: Paint, entry: &HistoryEntry) -> El {
    let record = entry_cleanup_record(entry);
    cleanup_badge(p, &format!("row-cleanup-{}", entry.id), &record)
}

/// Exact local date and time string formatted as `YYYY-MM-DD · HH:MM:SS`.
pub(super) fn format_local_datetime(timestamp_ms: u64) -> String {
    let iso = crate::meeting::query::iso_local(timestamp_ms);
    if iso.len() >= 19 && iso.as_bytes().get(10) == Some(&b'T') {
        format!("{} · {}", &iso[0..10], &iso[11..19])
    } else {
        iso
    }
}

pub(super) fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

pub(super) fn export_text_content(entry: &HistoryEntry) -> String {
    let cleanup = entry_cleanup_record(entry);
    let cleanup_label = match cleanup.kind {
        CleanupOutcomeKind::Cleaned => match cleanup.provider.as_deref() {
            Some(p) => format!("Cleaned with {p}"),
            None => "Cleaned".to_owned(),
        },
        CleanupOutcomeKind::Off => "Cleanup off".to_owned(),
        CleanupOutcomeKind::Failed => match cleanup.error.as_deref() {
            Some(err) => format!("Cleanup failed — raw text shown ({err})"),
            None => "Cleanup failed — raw text shown".to_owned(),
        },
    };
    let mut out = format!(
        "Awaz Dictation #{}\nDate: {}\nKind: {}\nDuration: {} ms ({} words)\nModel: {}\nCleanup: {}\n\nTranscript:\n{}\n",
        entry.id,
        format_local_datetime(entry.timestamp_ms),
        entry.kind.label(),
        entry.audio_ms,
        word_count(&entry.final_text),
        entry.model.as_deref().unwrap_or("Unknown"),
        cleanup_label,
        entry.final_text
    );
    if entry.raw_text.trim() != entry.final_text.trim() {
        out.push_str(&format!("\nRaw transcript:\n{}\n", entry.raw_text));
    }
    out
}

pub(super) fn start_export(ui: &mut Ui, id: u64) {
    if ui.history.export_dialog.is_some() {
        return;
    }
    let waker = ui.modes.waker.clone();
    let pending = crate::desktop::file_dialog::open(
        Dialog {
            title: tr("Export dictation").to_owned(),
            target: Target::Save {
                filters: vec![Filter {
                    label: tr("Text files").to_owned(),
                    extensions: &["txt"],
                }],
                file_name: format!("awaz-dictation-{id}.txt"),
            },
            directory: crate::app_paths::downloads_dir(),
        },
        move || {
            if let Some(waker) = &waker {
                waker();
            }
        },
    );
    ui.history.export_dialog = Some((id, pending));
}

pub(super) fn export_button(ui: &Ui, p: Paint, id: u64) -> El {
    let busy = ui
        .history
        .export_dialog
        .as_ref()
        .is_some_and(|(active, _)| *active == id);
    let label = if busy {
        tr("Saving…")
    } else {
        tr("Export TXT")
    };
    button(
        p,
        "history-export",
        label,
        ButtonKind::Secondary,
        move |ui, _| {
            start_export(ui, id);
        },
    )
}

pub(super) fn expand_toggle_button(ui: &Ui, p: Paint) -> El {
    let label = if ui.history.details_expanded {
        tr("Collapse details")
    } else {
        tr("Expand details")
    };
    button(
        p,
        "history-expand-toggle",
        label,
        ButtonKind::Secondary,
        |ui, _| {
            ui.history.details_expanded = !ui.history.details_expanded;
        },
    )
}

/// Before vs After AI cleanup card + word delta summary + failure fallback message.
pub(super) fn cleanup_section(p: Paint, entry: &HistoryEntry) -> El {
    let record = entry_cleanup_record(entry);
    let badge = cleanup_badge(p, "detail-cleanup-badge", &record);
    let raw_words = word_count(&entry.raw_text);
    let final_words = word_count(&entry.final_text);
    let delta_summary = if entry.raw_text.trim() != entry.final_text.trim() {
        tr_named(
            "Before → After: {raw} words → {cleaned} words",
            &[
                ("raw", &raw_words.to_string()),
                ("cleaned", &final_words.to_string()),
            ],
        )
    } else if record.kind == CleanupOutcomeKind::Cleaned {
        tr_named(
            "No text edits needed ({words} words)",
            &[("words", &final_words.to_string())],
        )
    } else {
        tr_named("{words} words", &[("words", &final_words.to_string())])
    };

    let mut content = col()
        .key("cleanup-detail-card")
        .px(14.0)
        .py(10.0)
        .gap(10.0)
        .child(
            row()
                .key("cleanup-detail-head")
                .flex_wrap()
                .justify_between()
                .center_y()
                .gap(8.0)
                .child(badge)
                .child(
                    text(delta_summary)
                        .key("cleanup-word-delta")
                        .font(p.tabular(p.meta()))
                        .color(p.muted())
                        .shrink()
                        .wrap(),
                ),
        );

    if record.kind == CleanupOutcomeKind::Failed
        && let Some(err) = &record.error
    {
        content = content.child(note("cleanup-error-note", err, p.warning()));
    }

    if entry.raw_text.trim() != entry.final_text.trim() {
        content = content
            .child(
                col()
                    .key("cleanup-before-box")
                    .gap(4.0)
                    .child(section_label(p, "before-label", tr("Before (raw)")))
                    .child(
                        text(entry.raw_text.clone())
                            .key("before-text")
                            .font(p.k.ty.small)
                            .color(p.muted())
                            .wrap(),
                    ),
            )
            .child(
                col()
                    .key("cleanup-after-box")
                    .gap(4.0)
                    .child(section_label(p, "after-label", tr("After (cleaned)")))
                    .child(
                        text(entry.final_text.clone())
                            .key("after-text")
                            .font(p.k.ty.small)
                            .color(p.text())
                            .wrap(),
                    ),
            );
    }

    section(
        p,
        "history-cleanup-result",
        tr("AI Cleanup result"),
        vec![nested(content)],
    )
}

/// Visual audio/word progress bar + 3-step pipeline timeline (`Dictated → Cleanup → Saved`).
pub(super) fn progress_and_timeline(p: Paint, entry: &HistoryEntry) -> El {
    let words = word_count(&entry.final_text);
    let audio_secs = entry.audio_ms as f64 / 1000.0;
    let wpm = if entry.audio_ms > 0 {
        ((words as f64 / (entry.audio_ms as f64 / 60_000.0)).round() as u64).min(999)
    } else {
        0
    };
    let bar_fraction = if entry.audio_ms == 0 {
        0.0
    } else {
        (entry.audio_ms as f32 / 60_000.0).clamp(0.06, 1.0)
    };
    let rate_summary = tr_named(
        "{secs}s audio · {words} words · {wpm} WPM",
        &[
            ("secs", &format!("{audio_secs:.1}")),
            ("words", &words.to_string()),
            ("wpm", &wpm.to_string()),
        ],
    );

    let record = entry_cleanup_record(entry);
    let step2_color = match record.kind {
        CleanupOutcomeKind::Cleaned => p.success(),
        CleanupOutcomeKind::Failed => p.warning(),
        CleanupOutcomeKind::Off => p.muted(),
    };
    let step2_desc = match record.kind {
        CleanupOutcomeKind::Cleaned => record
            .provider
            .as_deref()
            .map(|name| tr_fill("Cleaned with {}", name))
            .unwrap_or_else(|| tr("Cleaned").to_owned()),
        CleanupOutcomeKind::Failed => tr("Cleanup failed — raw text shown").to_owned(),
        CleanupOutcomeKind::Off => tr("Cleanup off").to_owned(),
    };
    let step1_desc = match entry.model.as_deref() {
        Some(m) => tr_named(
            "{model} · {ms} ms inference",
            &[("model", m), ("ms", &entry.inference_ms.to_string())],
        ),
        None => tr_fill("{} ms inference", &entry.inference_ms.to_string()),
    };
    let step3_desc = format!(
        "{} · {} ms total",
        format_local_datetime(entry.timestamp_ms),
        entry.total_ms
    );

    let timeline = card(
        p,
        "history-timeline",
        vec![
            icon_row(
                p,
                "timeline-dictated",
                &TIMER,
                tr("1. Dictated"),
                Some(step1_desc.as_str()),
                status_dot(p.success()),
            ),
            icon_row(
                p,
                "timeline-cleanup",
                &SPARKLES,
                tr("2. AI Cleanup"),
                Some(step2_desc.as_str()),
                status_dot(step2_color),
            ),
            icon_row(
                p,
                "timeline-saved",
                &BOOK,
                tr("3. Saved"),
                Some(step3_desc.as_str()),
                status_dot(p.accent()),
            ),
        ],
    );

    let progress_row = row()
        .key("history-progress-row")
        .px(14.0)
        .py(10.0)
        .gap(12.0)
        .flex_wrap()
        .center_y()
        .child(
            Progress::new(Some(bar_fraction))
                .show_value()
                .build(p.k)
                .key("history-audio-progress")
                .grow(1.0),
        )
        .child(
            text(rate_summary)
                .key("history-audio-rate")
                .font(p.tabular(p.meta()))
                .color(p.muted()),
        );

    col()
        .key("history-progress-and-timeline")
        .gap(12.0)
        .child(section(
            p,
            "history-audio-progress-card",
            tr("Dictation length & pace"),
            vec![nested(progress_row)],
        ))
        .child(
            col()
                .key("history-timeline-wrap")
                .gap(6.0)
                .child(section_label(
                    p,
                    "timeline-label",
                    tr("Processing pipeline"),
                ))
                .child(timeline),
        )
}

/// Animated expandable details container (Before/After cleanup, progress +
/// timeline, full metadata facts).
pub(super) fn expanded_detail_sections(
    ui: &Ui,
    p: Paint,
    entry: &HistoryEntry,
    facts: Vec<(&'static str, String)>,
) -> El {
    let mut inner = col()
        .key("history-expanded-details")
        .gap(16.0)
        .transition(controls::folds());

    if let Some((exported_id, msg)) = &ui.history.export_feedback
        && *exported_id == entry.id
    {
        inner = inner.child(
            row()
                .key("history-export-feedback")
                .gap(8.0)
                .center_y()
                .child(rune::icon(&FOLDER, 14.0).color(p.success()))
                .child(
                    text(msg.clone())
                        .key("history-export-feedback-text")
                        .font(p.k.ty.small)
                        .color(p.success()),
                ),
        );
    }

    if ui.history.details_expanded {
        inner = inner
            .child(cleanup_section(p, entry))
            .child(progress_and_timeline(p, entry))
            .child(ld::facts(p, facts));
        inner
    } else {
        el().key("history-collapsed-details")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{HistoryEntry, HistoryKind};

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
            }),
        }
    }

    #[test]
    fn export_text_content_includes_metadata_and_before_after() {
        let txt = export_text_content(&sample_entry());
        assert!(txt.contains("Awaz Dictation #7"));
        assert!(txt.contains("Cleanup: Cleaned with Gemini"));
        assert!(txt.contains("Hello, world."));
        assert!(txt.contains("Raw transcript:\num hello world"));
    }

    #[test]
    fn word_count_and_datetime_are_populated() {
        let entry = sample_entry();
        assert_eq!(word_count(&entry.raw_text), 3);
        assert_eq!(word_count(&entry.final_text), 2);
        let dt = format_local_datetime(entry.timestamp_ms);
        assert!(
            dt.contains(" · "),
            "expected formatted date · time, got {dt}"
        );
    }
}
