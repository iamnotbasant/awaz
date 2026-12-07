//! Settings › Storage card: separate toggles for saving transcripts and audio
//! recordings, separate retention days for both, current disk usage, and
//! confirmation before deleting expired data.

use rune::{El, col, row, text};

use super::Ui;
use super::controls::{
    ButtonKind, CardRow, Paint, button, icon_row, icon_toggle_row, nested, note, section,
    setting_row,
};
use super::general::pick_select;
use super::icons::{FOLDER, VOLUME};
use super::list_detail::HISTORY_ICON;
use crate::desktop::i18n::{tr, tr_fill, tr_named};
use crate::history::{HistoryRetention, StorageUsage};

pub(super) fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.1} GB", b / GB)
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", b / MB)
    } else if bytes >= 1024 {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub(super) fn storage_section(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let settings = &ui.settings;
    let usage: StorageUsage = ui.history.storage_usage_snapshot();
    let usage_copy = tr_named(
        "History: {entries} ({history_size}) · Recordings: {recordings} ({rec_size})",
        &[
            ("entries", &usage.entries.to_string()),
            ("history_size", &format_bytes(usage.history_bytes)),
            ("recordings", &usage.recordings.to_string()),
            ("rec_size", &format_bytes(usage.recording_bytes)),
        ],
    );

    let history_choices = HistoryRetention::HISTORY_STORAGE_CHOICES;
    let history_index = history_choices
        .iter()
        .position(|r| *r == settings.history_retention)
        .unwrap_or(0);
    let rec_choices = HistoryRetention::RECORDING_CHOICES;
    let rec_index = rec_choices
        .iter()
        .position(|r| *r == settings.recording_retention)
        .unwrap_or(1);

    let mut rows: Vec<CardRow> = vec![
        icon_toggle_row(
            p,
            "storage-save-transcripts",
            &HISTORY_ICON,
            tr("Save transcripts"),
            Some(tr("Keep dictated text in History")),
            settings.save_transcripts,
            |ui: &mut Ui| {
                let on = !ui.settings.save_transcripts;
                ui.update(|s| s.save_transcripts = on);
            },
        )
        .into(),
        icon_toggle_row(
            p,
            "storage-save-recordings",
            &VOLUME,
            tr("Save audio recordings"),
            Some(tr("Keep audio beside each dictation for replay")),
            settings.save_recordings || settings.labs.keep_recordings,
            |ui: &mut Ui| {
                let on = !(ui.settings.save_recordings || ui.settings.labs.keep_recordings);
                ui.update(|s| {
                    s.save_recordings = on;
                    if !on {
                        s.labs.keep_recordings = false;
                    }
                });
            },
        )
        .into(),
        icon_row(
            p,
            "storage-history-retention",
            &HISTORY_ICON,
            tr("History retention"),
            Some(tr("How long transcripts stay in History")),
            pick_select(
                ui,
                p,
                "storage-history-retention",
                tr("History retention"),
                history_choices.iter().map(|r| tr(r.label())).collect(),
                history_index,
                move |ui: &mut Ui, index| {
                    let retention = history_choices[index];
                    if ui.settings.history_retention != retention
                        && ui.update(|s| s.history_retention = retention)
                    {
                        ui.history.expiry_snoozed = false;
                        ui.history.reload(ui.settings.labs.history_stats);
                    }
                },
                layer,
            ),
        )
        .into(),
        icon_row(
            p,
            "storage-recording-retention",
            &VOLUME,
            tr("Recordings retention"),
            Some(tr("How long kept audio files are stored")),
            pick_select(
                ui,
                p,
                "storage-recording-retention",
                tr("Recordings retention"),
                rec_choices.iter().map(|r| tr(r.label())).collect(),
                rec_index,
                move |ui: &mut Ui, index| {
                    let retention = rec_choices[index];
                    if ui.settings.recording_retention != retention
                        && ui.update(|s| s.recording_retention = retention)
                    {
                        ui.history.expiry_snoozed = false;
                    }
                },
                layer,
            ),
        )
        .into(),
        icon_row(
            p,
            "storage-usage",
            &FOLDER,
            tr("Storage used"),
            Some(usage_copy.as_str()),
            text(format_bytes(
                usage.history_bytes.saturating_add(usage.recording_bytes),
            ))
            .key("storage-total-bytes")
            .font(p.tabular(p.label()))
            .color(p.text()),
        )
        .into(),
    ];

    if let Some(pending) = ui.history.pending_expiry(settings.recording_retention)
        && !ui.history.expiry_snoozed
    {
        let summary = tr_named(
            "{entries} history entries and {recordings} recordings ({size}) are past retention.",
            &[
                ("entries", &pending.entries.to_string()),
                ("recordings", &pending.recordings.to_string()),
                ("size", &format_bytes(pending.bytes)),
            ],
        );
        rows.push(
            nested(setting_row(
                p,
                "storage-expiry-confirm",
                tr("Expired data ready to delete"),
                Some(summary.as_str()),
                row()
                    .key("storage-expiry-actions")
                    .gap(8.0)
                    .center_y()
                    .child(button(
                        p,
                        "storage-expiry-delete",
                        tr("Delete expired"),
                        ButtonKind::Danger,
                        |ui: &mut Ui, _| {
                            let rec_ret = ui.settings.recording_retention;
                            ui.history
                                .confirm_expiry(rec_ret, ui.settings.labs.history_stats);
                        },
                    ))
                    .child(button(
                        p,
                        "storage-expiry-keep",
                        tr("Keep for now"),
                        ButtonKind::Secondary,
                        |ui: &mut Ui, _| ui.history.expiry_snoozed = true,
                    )),
            ))
            .into(),
        );
    } else if !settings.save_transcripts {
        rows.push(
            nested(note(
                "storage-transcripts-off-note",
                tr("Saving transcripts is off — new dictations are not stored."),
                p.muted(),
            ))
            .into(),
        );
    }

    let _ = (col as fn() -> El, tr_fill);
    section(p, "storage", tr("Storage"), rows)
}
