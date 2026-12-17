//! Storage usage/expiry helpers and History detail rendering (cleanup result,
//! full metadata, progress bar + timeline, expandable view, Export TXT/SRT/Markdown).

use rune::{El, Transition, Tx, col, el, row, text};
use rune_kit::{Menu as KitMenu, MenuItem, Placement, Progress};

use super::super::controls::{self, ButtonKind, Paint, button, nested, note, section};
use super::super::icons::FOLDER;
use super::super::list_detail as ld;
use super::super::lists::section_label;
use super::super::{Menu, Ui};
use super::HistoryPane;
use crate::desktop::file_dialog::{Dialog, Filter, Target};
use crate::desktop::i18n::{event_age, tr, tr_fill, tr_named};
use crate::history::{
    CleanupOutcomeKind, CleanupRecord, HistoryEntry, HistoryRetention, PendingExpiry, StorageUsage,
};

/// One History export format: TXT (metadata + transcript), SRT (one timed
/// cue per dictation), or Markdown (one section per dictation).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ExportFormat {
    Txt,
    Srt,
    Markdown,
}

impl ExportFormat {
    pub(super) const ALL: [Self; 3] = [Self::Txt, Self::Srt, Self::Markdown];

    fn label(self) -> &'static str {
        match self {
            Self::Txt => "TXT",
            Self::Srt => "SRT",
            Self::Markdown => "Markdown",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Txt => "txt",
            Self::Srt => "srt",
            Self::Markdown => "md",
        }
    }

    fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Txt => &["txt"],
            Self::Srt => &["srt"],
            Self::Markdown => &["md"],
        }
    }

    fn filter_label(self) -> &'static str {
        match self {
            Self::Txt => "Text files",
            Self::Srt => "Subtitle files",
            Self::Markdown => "Markdown files",
        }
    }
}

/// An export Save dialog in flight: the entries it writes, in which format.
pub(in crate::rune_ui) struct ExportJob {
    ids: Vec<u64>,
    format: ExportFormat,
    pending: crate::desktop::file_dialog::Pending,
}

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
        let Some(result) = self
            .export_dialog
            .as_ref()
            .and_then(|job| job.pending.poll())
        else {
            return false;
        };
        let job = self
            .export_dialog
            .take()
            .expect("a pending export was polled");
        match result {
            Ok(Some(path)) => {
                let entries: Vec<&HistoryEntry> =
                    job.ids.iter().filter_map(|id| self.entry(*id)).collect();
                if entries.is_empty() {
                    self.export_feedback = Some((job.ids, tr("Nothing to export").to_owned()));
                } else {
                    let content = export_content(&entries, job.format);
                    match std::fs::write(&path, content) {
                        Ok(()) => {
                            self.export_feedback =
                                Some((job.ids, tr_fill("Exported {}", job.format.label())));
                        }
                        Err(error) => {
                            self.export_feedback =
                                Some((job.ids, tr_fill("Export failed: {}", &error.to_string())));
                        }
                    }
                }
            }
            Ok(None) => {}
            Err(error) => {
                self.export_feedback = Some((job.ids, tr_fill("Export failed: {}", &error)));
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
            duration_ms: None,
            word_changes: None,
            prompt_label: None,
            prompt_text: None,
        }
    } else {
        CleanupRecord {
            kind: CleanupOutcomeKind::Off,
            provider: None,
            error: None,
            duration_ms: None,
            word_changes: None,
            prompt_label: None,
            prompt_text: None,
        }
    }
}

/// A History row's title: the first two lines of the text, joined and
/// capped, so one long dictation never floods the list.
pub(super) fn row_title(text: &str) -> String {
    const MAX_CHARS: usize = 160;
    let mut lines = text.lines();
    let mut title = lines.next().unwrap_or("").to_owned();
    if let Some(second) = lines.next()
        && !second.trim().is_empty()
    {
        title.push(' ');
        title.push_str(second.trim());
    }
    if title.chars().count() > MAX_CHARS {
        title = title.chars().take(MAX_CHARS).collect();
        title.push('…');
    }
    title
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

/// Human-readable vocabulary usage note for History rows and timeline:
/// `"Vocabulary: N words"` when `N > 0`, `"Vocabulary: not used"` when
/// recorded as `0`, and `None` for legacy/unrecorded entries.
pub(super) fn vocabulary_note(vocabulary_terms: Option<usize>) -> Option<String> {
    match vocabulary_terms {
        None => None,
        Some(0) => Some(tr("Vocabulary: not used").to_owned()),
        Some(1) => Some(tr("Vocabulary: 1 word").to_owned()),
        Some(n) => Some(tr_fill("Vocabulary: {} words", &n.to_string())),
    }
}

/// Value for the expanded History facts list (`"4 words"`, `"1 word"`, or
/// `"Not used"`), or `None` for legacy/unrecorded entries.
pub(super) fn vocabulary_fact(vocabulary_terms: Option<usize>) -> Option<String> {
    match vocabulary_terms {
        None => None,
        Some(0) => Some(tr("Not used").to_owned()),
        Some(1) => Some(tr("1 word").to_owned()),
        Some(n) => Some(tr_fill("{} words", &n.to_string())),
    }
}

/// Human-readable script-conversion note for History rows and timeline when
/// Devanagari → Roman Hinglish conversion ran, or `None` otherwise (including
/// legacy entries).
pub(super) fn script_conversion_note(script_converted: bool) -> Option<String> {
    script_converted.then(|| tr("Script: Devanagari → Roman Hinglish").to_owned())
}

/// The cleanup outcome as one export line: `Cleaned with Gemini`,
/// `Cleanup off`, or the fail-open error.
pub(super) fn cleanup_label(entry: &HistoryEntry) -> String {
    let cleanup = entry_cleanup_record(entry);
    match cleanup.kind {
        CleanupOutcomeKind::Cleaned => match cleanup.provider.as_deref() {
            Some(p) => format!("Cleaned with {p}"),
            None => "Cleaned".to_owned(),
        },
        CleanupOutcomeKind::Off => "Cleanup off".to_owned(),
        CleanupOutcomeKind::Failed => match cleanup.error.as_deref() {
            Some(err) => format!("Cleanup failed — raw text shown ({err})"),
            None => "Cleanup failed — raw text shown".to_owned(),
        },
    }
}

pub(super) fn export_text_content(entry: &HistoryEntry) -> String {
    let mut cleanup_line = cleanup_label(entry);
    if let Some(duration) = entry.cleanup.as_ref().and_then(|record| record.duration_ms) {
        cleanup_line.push_str(&format!(
            " · {}",
            crate::history::format_cleanup_duration(Some(duration))
        ));
    }
    let mut out = format!(
        "Awaz Dictation #{}\nDate: {}\nKind: {}\nDuration: {} ms ({} words)\nModel: {}\nCleanup: {}\n",
        entry.id,
        format_local_datetime(entry.timestamp_ms),
        entry.kind.label(),
        entry.audio_ms,
        word_count(&entry.final_text),
        entry.model.as_deref().unwrap_or("Unknown"),
        cleanup_line,
    );
    if let Some(label) = entry
        .cleanup
        .as_ref()
        .and_then(|record| record.prompt_label.as_deref())
    {
        out.push_str(&format!("Cleanup prompt: {label}\n"));
    }
    if entry.script_converted {
        out.push_str("Script: Devanagari → Roman Hinglish\n");
    }
    out.push_str(&format!("\nTranscript:\n{}\n", entry.final_text));
    if entry.raw_text.trim() != entry.final_text.trim() {
        out.push_str(&format!("\nRaw transcript:\n{}\n", entry.raw_text));
    }
    out
}

/// An SRT timestamp: `HH:MM:SS,mmm`.
fn format_srt_timestamp(ms: u64) -> String {
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1_000 % 60,
        ms % 1_000
    )
}

/// One timed cue per dictation, oldest first, a half-second gap between
/// cues; a dictation with no measured audio still gets a one-second cue.
pub(super) fn export_srt_content(entries: &[&HistoryEntry]) -> String {
    let mut out = String::new();
    let mut at_ms = 0u64;
    for (index, entry) in entries.iter().enumerate() {
        let duration_ms = entry.audio_ms.max(1_000);
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            index + 1,
            format_srt_timestamp(at_ms),
            format_srt_timestamp(at_ms + duration_ms),
            entry.final_text.trim()
        ));
        at_ms += duration_ms + 500;
    }
    out
}

pub(super) fn export_markdown_content(entries: &[&HistoryEntry]) -> String {
    let mut out = String::from("# Awaz dictations\n");
    for entry in entries {
        let mut cleanup_line = cleanup_label(entry);
        if let Some(duration) = entry.cleanup.as_ref().and_then(|record| record.duration_ms) {
            cleanup_line.push_str(&format!(
                " · {}",
                crate::history::format_cleanup_duration(Some(duration))
            ));
        }
        let script_line = if entry.script_converted {
            "- **Script:** Devanagari → Roman Hinglish\n"
        } else {
            ""
        };
        out.push_str(&format!(
            "\n## Dictation #{} — {}\n\n- **Model:** {}\n- **Duration:** {} ms ({} words)\n- **Cleanup:** {}\n{}\n{}\n",
            entry.id,
            format_local_datetime(entry.timestamp_ms),
            entry.model.as_deref().unwrap_or("Unknown"),
            entry.audio_ms,
            word_count(&entry.final_text),
            cleanup_line,
            script_line,
            entry.final_text
        ));
        if entry.raw_text.trim() != entry.final_text.trim() {
            out.push_str(&format!("\n### Raw transcript\n\n{}\n", entry.raw_text));
        }
    }
    out
}

/// The selected entries' content in `format`, oldest first — the same order
/// Copy uses — so a multi-entry file reads in the order they happened.
pub(super) fn export_content(entries: &[&HistoryEntry], format: ExportFormat) -> String {
    let ordered: Vec<&HistoryEntry> = entries.iter().rev().copied().collect();
    match format {
        ExportFormat::Txt => ordered
            .iter()
            .map(|entry| export_text_content(entry))
            .collect::<Vec<_>>()
            .join("\n---\n\n"),
        ExportFormat::Srt => export_srt_content(&ordered),
        ExportFormat::Markdown => export_markdown_content(&ordered),
    }
}

pub(super) fn start_export(ui: &mut Ui, ids: Vec<u64>, format: ExportFormat) {
    if ui.history.export_dialog.is_some() || ids.is_empty() {
        return;
    }
    let waker = ui.modes.waker.clone();
    let file_name = if ids.len() == 1 {
        format!("awaz-dictation-{}.{}", ids[0], format.extension())
    } else {
        format!("awaz-dictations-{}.{}", ids.len(), format.extension())
    };
    let pending = crate::desktop::file_dialog::open(
        Dialog {
            title: tr("Export dictations").to_owned(),
            target: Target::Save {
                filters: vec![Filter {
                    label: tr(format.filter_label()).to_owned(),
                    extensions: format.extensions(),
                }],
                file_name,
            },
            directory: crate::app_paths::downloads_dir(),
        },
        move || {
            if let Some(waker) = &waker {
                waker();
            }
        },
    );
    ui.history.export_dialog = Some(ExportJob {
        ids,
        format,
        pending,
    });
}

/// The detail view's Export menu: TXT, SRT, or Markdown for the entry.
pub(super) fn export_menu(ui: &Ui, p: Paint, layer: &mut Vec<El>, ids: Vec<u64>) -> El {
    let open = ui.open == Some(Menu::HistoryExport);
    let busy = ui.history.export_dialog.is_some();
    let trigger = button(
        p,
        "history-export",
        if busy { tr("Saving…") } else { tr("Export") },
        ButtonKind::Secondary,
        |ui, _| {
            ui.open = (ui.open != Some(Menu::HistoryExport)).then_some(Menu::HistoryExport);
        },
    );
    let mut menu = KitMenu::new("history-export")
        .trigger(trigger)
        .placement(Placement::BottomEnd)
        .gutter(4.0)
        .open(open)
        .on_close(|ui: &mut Ui| ui.open = None);
    for format in ExportFormat::ALL {
        let ids = ids.clone();
        menu = menu.item(MenuItem::new(tr(format.label())).disabled(busy).on_select(
            move |ui: &mut Ui| {
                ui.open = None;
                start_export(ui, ids.clone(), format);
            },
        ));
    }
    menu.build(p.k, layer)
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

/// The cleanup step's expanded body: the failure note when cleanup
/// failed, the Before (raw) vs After (cleaned) texts, and the prompt
/// that ran. Shown inside the timeline's AI cleanup step when details
/// are expanded.
pub(super) fn cleanup_detail_body(p: Paint, entry: &HistoryEntry, record: &CleanupRecord) -> El {
    let mut content = col().key("cleanup-detail-card").gap(10.0);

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

    // Which prompt cleanup used: its label, and the full text below it.
    // Entries stored before 1.3.8 never recorded a prompt, so they show "—".
    let mut prompt = col()
        .key("cleanup-prompt-box")
        .gap(4.0)
        .child(section_label(
            p,
            "cleanup-prompt-label",
            tr("Cleanup prompt"),
        ))
        .child(
            text(
                record
                    .prompt_label
                    .clone()
                    .unwrap_or_else(|| "—".to_owned()),
            )
            .key("cleanup-prompt-name")
            .font(p.k.ty.small)
            .color(p.text())
            .wrap(),
        );
    if let Some(prompt_text) = &record.prompt_text {
        prompt = prompt.child(
            text(prompt_text.clone())
                .key("cleanup-prompt-text")
                .font(p.k.ty.small)
                .color(p.muted())
                .wrap(),
        );
    }
    content.child(prompt)
}

/// Visual audio/word progress bar ("Dictation length & pace"). The old
/// 3-step pipeline card is gone: the lifecycle timeline (§7) shows the
/// pipeline now.
pub(super) fn progress_section(p: Paint, entry: &HistoryEntry) -> El {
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

    section(
        p,
        "history-audio-progress-card",
        tr("Dictation length & pace"),
        vec![nested(progress_row)],
    )
}

/// Animated expandable details container (progress bar + full metadata
/// facts). The cleanup Before/After diff and prompt now live inside the
/// lifecycle timeline's AI cleanup step, not here.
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

    if let Some((exported_ids, msg)) = &ui.history.export_feedback
        && exported_ids.contains(&entry.id)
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
            .child(progress_section(p, entry))
            .child(ld::facts(p, facts));
        inner
    } else {
        el().key("history-collapsed-details")
    }
}

/// Brings entry `id`'s version `index` back as its text.
fn restore(ui: &mut Ui, id: u64, index: usize) {
    ui.history.version_copied = None;
    if let Some(store) = &ui.history.store {
        if let Err(error) = store.restore_version(id, index) {
            ui.history.error = Some(error.to_string());
        }
        ui.history.reload(ui.settings.labs.history_stats);
    } else if let Some(entry) = ui.history.entries.iter_mut().find(|entry| entry.id == id) {
        entry.restore(index);
    }
}

/// The model that made a text, with the language chosen for its run.
pub(super) fn model_label(model: Option<&str>, language: Option<&str>) -> Option<String> {
    let model = model?;
    Some(match language {
        Some(language) => format!(
            "{model} · {}",
            crate::transcription::models::language_name(language)
        ),
        None => model.to_owned(),
    })
}

/// Labs › Keep recordings: the texts Replace kept, newest first, each with
/// its model and age, Copy, and Use this version.
pub(super) fn versions_section(ui: &Ui, p: Paint, entry: &HistoryEntry) -> El {
    let id = entry.id;
    let mut section =
        col()
            .key("versions")
            .gap(12.0)
            .child(section_label(p, "label", tr("Earlier versions")));
    for (index, version) in entry.versions.iter().enumerate() {
        let mut meta = model_label(version.model.as_deref(), version.language.as_deref())
            .unwrap_or_else(|| tr("Unknown model").to_owned());
        meta.push_str(" · ");
        meta.push_str(&event_age(version.timestamp_ms));
        let copied = ui.history.version_copied == Some((id, index));
        section = section.child(
            col()
                .key(format!("version{index}"))
                .gap(6.0)
                .child(
                    text(meta)
                        .key("meta")
                        .font(controls::DESCRIPTION)
                        .color(p.muted()),
                )
                .child(
                    text(version.final_text.clone())
                        .key("text")
                        .font(p.k.ty.body)
                        .color(p.text())
                        .wrap(),
                )
                .child(
                    row()
                        .key("actions")
                        .gap(8.0)
                        .child(button(
                            p,
                            "copy",
                            if copied { tr("Copied") } else { tr("Copy") },
                            ButtonKind::Secondary,
                            move |ui: &mut Ui, tx: &mut Tx| {
                                if let Some(version) = ui
                                    .history
                                    .entry(id)
                                    .and_then(|entry| entry.versions.get(index))
                                {
                                    tx.copy(version.final_text.clone());
                                    ui.history.version_copied = Some((id, index));
                                }
                            },
                        ))
                        .child(button(
                            p,
                            "use",
                            tr("Use this version"),
                            ButtonKind::Secondary,
                            move |ui: &mut Ui, _| restore(ui, id, index),
                        )),
                ),
        );
    }
    section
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
                duration_ms: None,
                word_changes: None,
                prompt_label: None,
                prompt_text: None,
            }),
            transcription_breakdown: None,
            vocabulary_terms: None,
            script_converted: false,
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
    fn export_text_content_includes_measured_cleanup_time_and_prompt() {
        let mut entry = sample_entry();
        entry.cleanup = Some(CleanupRecord {
            kind: CleanupOutcomeKind::Cleaned,
            provider: Some("Gemini".into()),
            error: None,
            duration_ms: Some(2_300),
            word_changes: Some(1),
            prompt_label: Some("Default cleanup prompt".into()),
            prompt_text: Some("Fix punctuation.".into()),
        });
        let txt = export_text_content(&entry);
        assert!(txt.contains("Cleanup: Cleaned with Gemini · 2.3s"));
        assert!(txt.contains("Cleanup prompt: Default cleanup prompt"));
    }

    #[test]
    fn row_title_keeps_the_first_two_lines_and_caps_length() {
        assert_eq!(row_title("one\ntwo\nthree"), "one two");
        assert_eq!(row_title("single line"), "single line");
        let long = "word ".repeat(50);
        let titled = row_title(&long);
        assert!(titled.ends_with('…'));
        assert_eq!(titled.chars().count(), 161);
    }

    #[test]
    fn export_srt_content_numbers_cues_oldest_first_and_times_them() {
        let first = sample_entry();
        let mut second = sample_entry();
        second.id = 8;
        second.audio_ms = 2_000;
        second.final_text = "Second line.".into();
        second.raw_text = "Second line.".into();
        // Newest first in, oldest first out.
        let srt = export_content(&[&second, &first], ExportFormat::Srt);
        assert!(srt.starts_with("1\n00:00:00,000 --> 00:00:03,000\nHello, world.\n"));
        assert!(srt.contains("2\n00:00:03,500 --> 00:00:05,500\nSecond line.\n"));
    }

    #[test]
    fn export_markdown_content_lists_each_dictation_with_metadata() {
        let md = export_content(&[&sample_entry()], ExportFormat::Markdown);
        assert!(md.starts_with("# Awaz dictations\n"));
        assert!(md.contains("## Dictation #7 — "));
        assert!(md.contains("- **Cleanup:** Cleaned with Gemini"));
        assert!(md.contains("Hello, world."));
        assert!(md.contains("### Raw transcript\n\num hello world"));
    }

    #[test]
    fn export_content_joins_txt_oldest_first() {
        let first = sample_entry();
        let mut second = sample_entry();
        second.id = 8;
        second.final_text = "Second line.".into();
        let txt = export_content(&[&second, &first], ExportFormat::Txt);
        assert!(txt.find("Awaz Dictation #7").unwrap() < txt.find("Awaz Dictation #8").unwrap());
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

    #[test]
    fn vocabulary_note_and_fact_show_count_not_used_or_none_for_legacy() {
        crate::desktop::i18n::apply(Some("en"));
        assert_eq!(vocabulary_note(None), None);
        assert_eq!(
            vocabulary_note(Some(0)).as_deref(),
            Some("Vocabulary: not used")
        );
        assert_eq!(
            vocabulary_note(Some(1)).as_deref(),
            Some("Vocabulary: 1 word")
        );
        assert_eq!(
            vocabulary_note(Some(4)).as_deref(),
            Some("Vocabulary: 4 words")
        );

        assert_eq!(vocabulary_fact(None), None);
        assert_eq!(vocabulary_fact(Some(0)).as_deref(), Some("Not used"));
        assert_eq!(vocabulary_fact(Some(1)).as_deref(), Some("1 word"));
        assert_eq!(vocabulary_fact(Some(4)).as_deref(), Some("4 words"));
    }

    #[test]
    fn script_conversion_note_shows_only_when_converted() {
        crate::desktop::i18n::apply(Some("en"));
        assert_eq!(script_conversion_note(false), None);
        assert_eq!(
            script_conversion_note(true).as_deref(),
            Some("Script: Devanagari → Roman Hinglish")
        );
    }
}
