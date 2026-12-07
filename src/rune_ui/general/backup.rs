//! General › Settings backup: Export/Import as JSON, never with keys.
//!
//! Export writes the current settings to a file the person picks; Import
//! reads one back and applies it whole. The file dialog runs async, so the
//! job lives on `Ui` until [`poll`] finishes it.

use rune::{El, row};

use super::super::Ui;
use super::super::controls::{ButtonKind, CardRow, Paint, button_enabled, icon_row, note};
use super::super::icons::DOWNLOAD;
use crate::app_settings::backup;
use crate::desktop::file_dialog::{Dialog, Filter, Pending, Target};
use crate::desktop::i18n::{tr, tr_fill};

/// An Export or Import file dialog in flight.
pub(in crate::rune_ui) struct BackupJob {
    export: bool,
    pending: Pending,
}

fn json_filter() -> Filter {
    Filter {
        label: tr("JSON").to_owned(),
        extensions: &["json"],
    }
}

/// The Settings backup section's rows: Export and Import, and the last
/// outcome once one ran.
pub(super) fn rows(ui: &Ui, p: Paint, _layer: &mut Vec<El>) -> Vec<CardRow> {
    let busy = ui.backup_dialog.is_some();
    let mut rows = vec![
        icon_row(
            p,
            "settings-backup",
            &DOWNLOAD,
            tr("Settings backup"),
            Some(tr(
                "Export your settings as JSON, or import one. Keys are never included",
            )),
            row()
                .key("settings-backup-control")
                .gap(8.0)
                .child(button_enabled(
                    p,
                    "settings-backup-export",
                    tr("Export…"),
                    ButtonKind::Secondary,
                    !busy,
                    |ui, _| start_export(ui),
                ))
                .child(button_enabled(
                    p,
                    "settings-backup-import",
                    tr("Import…"),
                    ButtonKind::Secondary,
                    !busy,
                    |ui, _| start_import(ui),
                )),
        )
        .into(),
    ];
    if let Some(feedback) = &ui.backup_feedback {
        rows.push(note("settings-backup-feedback", feedback, p.muted()).into());
    }
    rows
}

fn start_export(ui: &mut Ui) {
    if ui.backup_dialog.is_some() {
        return;
    }
    let waker = ui.modes.waker.clone();
    let pending = crate::desktop::file_dialog::open(
        Dialog {
            title: tr("Export settings").to_owned(),
            target: Target::Save {
                filters: vec![json_filter()],
                file_name: "awaz-settings.json".to_owned(),
            },
            directory: crate::app_paths::downloads_dir(),
        },
        move || {
            if let Some(waker) = &waker {
                waker();
            }
        },
    );
    ui.backup_dialog = Some(BackupJob {
        export: true,
        pending,
    });
}

fn start_import(ui: &mut Ui) {
    if ui.backup_dialog.is_some() {
        return;
    }
    let waker = ui.modes.waker.clone();
    let pending = crate::desktop::file_dialog::open(
        Dialog {
            title: tr("Import settings").to_owned(),
            target: Target::File(vec![json_filter()]),
            directory: crate::app_paths::downloads_dir(),
        },
        move || {
            if let Some(waker) = &waker {
                waker();
            }
        },
    );
    ui.backup_dialog = Some(BackupJob {
        export: false,
        pending,
    });
}

/// Finishes the backup dialog in flight: writes the export, or reads and
/// applies the import. Returns `true` when a dialog finished.
pub(in crate::rune_ui) fn poll(ui: &mut Ui) -> bool {
    let Some(result) = ui.backup_dialog.as_ref().and_then(|job| job.pending.poll()) else {
        return false;
    };
    let job = ui
        .backup_dialog
        .take()
        .expect("a pending backup was polled");
    match result {
        Ok(Some(path)) => {
            if job.export {
                match backup::export_json(&ui.settings) {
                    Ok(json) => match std::fs::write(&path, json) {
                        Ok(()) => {
                            ui.backup_feedback = Some(tr("Settings exported").to_owned());
                        }
                        Err(error) => {
                            ui.backup_feedback =
                                Some(tr_fill("Export failed: {}", &error.to_string()));
                        }
                    },
                    Err(error) => {
                        ui.backup_feedback = Some(tr_fill("Export failed: {}", &error));
                    }
                }
            } else {
                match std::fs::read_to_string(&path)
                    .map_err(|error| format!("{error:#}"))
                    .and_then(|json| backup::import_json(&json))
                {
                    Ok(imported) => {
                        ui.update(|settings| *settings = imported);
                        ui.backup_feedback = Some(tr("Settings imported").to_owned());
                    }
                    Err(error) => {
                        ui.backup_feedback = Some(tr_fill("Import failed: {}", &error));
                    }
                }
            }
        }
        Ok(None) => {}
        Err(error) => {
            ui.backup_feedback = Some(if job.export {
                tr_fill("Export failed: {}", &error)
            } else {
                tr_fill("Import failed: {}", &error)
            });
        }
    }
    true
}
