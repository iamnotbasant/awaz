//! Offline TinyASR Hindi model card in the Models pane: flat visible-by-default
//! card with Select/Selected state, background download with live progress %,
//! on-disk status, re-download, and armed delete.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use rune::{El, row, text};

use super::Ui;
use super::controls::{
    ButtonKind, CardRow, Paint, button, button_enabled, icon_row, nested, note, setting_row,
    status_dot,
};
use super::general::server::{ModelCard, ProbeDot};
use super::icons::WAVE;
use super::models_pane::{model_section, probe_color, probe_status_text, selected_badge};
use crate::app_settings::DictationProvider;
use crate::desktop::i18n::{tr, tr_fill};

/// Progress or completion message sent by the background download worker.
pub(in crate::rune_ui) enum OfflineDownloadMsg {
    Progress(u8),
    Done(Result<(), String>),
}

/// Download state for the Offline TinyASR Hindi model card.
#[derive(Default)]
pub(in crate::rune_ui) enum OfflineDownloadState {
    #[default]
    Idle,
    Downloading {
        pct: u8,
        rx: Receiver<OfflineDownloadMsg>,
    },
    Done(Result<(), String>),
}

/// True when the Offline model is installed (or overridden by a snap fixture).
pub(in crate::rune_ui) fn is_installed(ui: &Ui) -> bool {
    ui.server
        .offline_installed
        .unwrap_or_else(crate::offline_transcription::is_downloaded)
}

/// Starts downloading the pinned TinyASR Hindi + Silero VAD files on a
/// background thread so the UI never blocks.
pub(in crate::rune_ui) fn start_download(ui: &mut Ui) {
    if matches!(
        ui.server.offline_download,
        OfflineDownloadState::Downloading { .. }
    ) {
        return;
    }
    let (tx, rx) = channel();
    match std::thread::Builder::new()
        .name("awaz-offline-download".to_owned())
        .spawn(move || {
            let progress_tx = tx.clone();
            let result = crate::offline_transcription::download::download_models(move |pct| {
                let _ = progress_tx.send(OfflineDownloadMsg::Progress(pct));
            });
            let _ = tx.send(OfflineDownloadMsg::Done(result));
        }) {
        Ok(_) => {
            ui.server.offline_installed = None;
            ui.server.offline_delete_armed = false;
            ui.server.offline_download = OfflineDownloadState::Downloading { pct: 0, rx };
        }
        Err(_) => {
            ui.server.offline_download =
                OfflineDownloadState::Done(Err("Could not start the model download.".to_owned()));
        }
    }
}

/// Drains download progress/completion messages from the background thread.
pub(in crate::rune_ui) fn poll(ui: &mut Ui) -> bool {
    let mut changed = false;
    let finished = match &mut ui.server.offline_download {
        OfflineDownloadState::Downloading { pct, rx } => loop {
            match rx.try_recv() {
                Ok(OfflineDownloadMsg::Progress(next)) => {
                    if *pct != next {
                        *pct = next;
                        changed = true;
                    }
                }
                Ok(OfflineDownloadMsg::Done(outcome)) => {
                    changed = true;
                    break Some(outcome);
                }
                Err(TryRecvError::Empty) => break None,
                Err(TryRecvError::Disconnected) => {
                    changed = true;
                    break Some(Err("The model download stopped unexpectedly.".to_owned()));
                }
            }
        },
        _ => return false,
    };
    if let Some(outcome) = finished {
        ui.server.offline_installed = None;
        ui.server.offline_download = OfflineDownloadState::Done(outcome);
    }
    changed
}

/// Renders the flat `ModelCard::Offline` section shown by default in Models.
pub(super) fn card(ui: &Ui, p: Paint) -> El {
    let active = ui.settings.effective_dictation_provider() == DictationProvider::Offline;
    let expanded = ui.server.expanded == Some(ModelCard::Offline);
    let installed = is_installed(ui);
    let downloading_pct = match &ui.server.offline_download {
        OfflineDownloadState::Downloading { pct, .. } => Some(*pct),
        _ => None,
    };
    let dot = if installed {
        ProbeDot::Ok
    } else {
        ProbeDot::Unchecked
    };
    let subtitle = if let Some(pct) = downloading_pct {
        tr_fill("Downloading… {}% (~34 MB)", &pct.to_string())
    } else if installed {
        let mb = (crate::offline_transcription::download::installed_bytes() as f64) / 1_048_576.0;
        if mb >= 1.0 {
            format!("{} · {mb:.0} MB", tr("On-device · Roman Hinglish"))
        } else {
            tr("On-device · Roman Hinglish · Downloaded").to_owned()
        }
    } else {
        tr("On-device · Roman Hinglish · ~34 MB download").to_owned()
    };

    let dot_label = probe_status_text(dot);
    let status = row()
        .key("model-card-offline-status")
        .gap(6.0)
        .center_y()
        .child(status_dot(probe_color(p, dot)))
        .child(
            text(dot_label)
                .key("status-label")
                .font(p.k.ty.small)
                .color(p.muted())
                .a11y_hidden(),
        );
    let select_btn = if active {
        selected_badge(p, "model-card-offline-active")
    } else {
        button(
            p,
            "model-card-offline-select",
            tr("Select"),
            ButtonKind::Secondary,
            |ui: &mut Ui, _| {
                ui.update(|s| s.set_dictation_provider(DictationProvider::Offline));
                ui.server.expanded = Some(ModelCard::Offline);
            },
        )
    };
    let edit_btn = button(
        p,
        "model-card-offline-edit",
        if expanded { tr("Done") } else { tr("Edit") },
        ButtonKind::Secondary,
        |ui: &mut Ui, _| {
            let open = ui.server.expanded != Some(ModelCard::Offline);
            ui.server.expanded = open.then_some(ModelCard::Offline);
        },
    );
    let controls = row()
        .key("model-card-offline-actions")
        .gap(8.0)
        .center_y()
        .child(status)
        .child(select_btn)
        .child(edit_btn);
    let header = icon_row(
        p,
        "model-card-offline",
        &WAVE,
        tr("Offline — TinyASR Hindi"),
        Some(subtitle.as_str()),
        controls,
    );

    let mut rows: Vec<CardRow> = vec![header.into()];
    if expanded || (active && !installed) || downloading_pct.is_some() {
        rows.push(
            nested(note(
                "offline-privacy-note",
                tr("Runs fully on-device in Roman Hinglish — no internet, no API key, no AI Cleanup."),
                p.muted(),
            ))
            .into(),
        );
        if active && !installed && downloading_pct.is_none() {
            rows.push(
                nested(note(
                    "offline-missing-note",
                    tr("Download the model below before dictating offline."),
                    p.danger(),
                ))
                .into(),
            );
        }
        if let OfflineDownloadState::Done(Err(error)) = &ui.server.offline_download {
            rows.push(nested(note("offline-download-error", error.as_str(), p.danger())).into());
        }
        let action_control = if let Some(pct) = downloading_pct {
            let fraction = (f32::from(pct) / 100.0).clamp(0.0, 1.0);
            row()
                .key("offline-download-progress-row")
                .gap(8.0)
                .center_y()
                .child(
                    rune_kit::Progress::new(Some(fraction))
                        .show_value()
                        .build(p.k)
                        .key("offline-download-progress")
                        .w(120.0),
                )
                .child(button_enabled(
                    p,
                    "offline-download-button",
                    tr("Downloading…"),
                    ButtonKind::Secondary,
                    false,
                    |_, _| {},
                ))
        } else if installed {
            let armed = ui.server.offline_delete_armed;
            row()
                .key("offline-manage-actions")
                .gap(8.0)
                .center_y()
                .child(button(
                    p,
                    "offline-redownload-button",
                    tr("Re-download"),
                    ButtonKind::Secondary,
                    |ui: &mut Ui, _| start_download(ui),
                ))
                .child(button(
                    p,
                    "offline-delete-button",
                    if armed {
                        tr("Tap again to delete")
                    } else {
                        tr("Delete")
                    },
                    ButtonKind::Danger,
                    |ui: &mut Ui, _| {
                        if ui.server.offline_delete_armed {
                            ui.server.offline_delete_armed = false;
                            match crate::offline_transcription::download::delete_models() {
                                Ok(()) => {
                                    ui.server.offline_installed = Some(false);
                                    ui.server.offline_download = OfflineDownloadState::Idle;
                                }
                                Err(error) => {
                                    ui.server.offline_download =
                                        OfflineDownloadState::Done(Err(error));
                                }
                            }
                        } else {
                            ui.server.offline_delete_armed = true;
                        }
                    },
                ))
        } else {
            button(
                p,
                "offline-download-button",
                tr("Download (~34 MB)"),
                ButtonKind::Secondary,
                |ui: &mut Ui, _| start_download(ui),
            )
        };
        let label = if installed {
            tr("Model files")
        } else {
            tr("Download")
        };
        rows.push(
            nested(setting_row(
                p,
                "offline-model-row",
                label,
                None,
                action_control,
            ))
            .into(),
        );
    }
    model_section(p, "offline-models-section", tr("Offline"), active, rows)
}
