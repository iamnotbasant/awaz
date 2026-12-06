//! The Models pane: model cards for Local, Server (Sarvam Saaras v4), Groq
//! (Whisper), Gemini, and Whisper (Groq), live session-only health dots,
//! field copy buttons, honest daily usage counters, and the Add Model modal
//! sheet.

use std::time::Instant;

use rune::{El, TextEdit, Tx, edit_access, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, TextInput};

use super::controls::{
    ButtonKind, CardRow, ModalWidth, Paint, button, card, icon_described_row, icon_row,
    modal_panel, modal_sheet, nested, note, section, setting_row, status_dot,
};
use super::general::pick_select;
use super::general::server::{
    CheckState, CustomBuilder, ModelCard, ProbeDot, probe_local, start_builder_check,
    start_custom_check, start_gemini_check, start_groq_check, start_server_check,
};
use super::icons::{FOLDER, GLOBE, REFRESH, SPARKLES, TERMINAL, WAVE, ZAP};
use super::lists::status_pill;
use super::{Modal, Ui, scroll_body};
use crate::app_settings::{
    ConnectorKind, CustomConnector, DictationProvider, GroqModel, ServerScript,
};
use crate::custom_transcription::{custom_usage_snapshot, save_connector_key};
use crate::desktop::i18n::{tr, tr_fill};
use crate::transcription::models as transcription_models;

const SARVAM_DASHBOARD_URL: &str = "https://dashboard.sarvam.ai/";
const GROQ_CONSOLE_URL: &str = "https://console.groq.com/";
const GEMINI_STUDIO_URL: &str = "https://aistudio.google.com/";
/// Sarvam STT approximate billing rate: ₹30 / hour = ₹0.50 / min.
const SARVAM_INR_PER_MINUTE: f64 = 0.50;

pub(super) fn on_open(ui: &mut Ui) {
    probe_local(ui);
    if !ui.live() {
        return;
    }
    match ui.server.expanded {
        Some(ModelCard::Server) => maybe_probe_server(ui),
        Some(ModelCard::Groq) => maybe_probe_groq(ui),
        Some(ModelCard::Gemini) => maybe_probe_gemini(ui),
        Some(ModelCard::Whisper) => maybe_probe_groq(ui),
        _ => match ui.settings.effective_dictation_provider() {
            DictationProvider::Server => maybe_probe_server(ui),
            DictationProvider::Groq => maybe_probe_groq(ui),
            DictationProvider::Gemini => maybe_probe_gemini(ui),
            DictationProvider::Whisper => maybe_probe_groq(ui),
            DictationProvider::Local => {}
            DictationProvider::Custom => {}
        },
    }
    if let Some(id) = ui.server.custom_expanded.clone() {
        maybe_probe_custom(ui, &id);
    }
    if ui.settings.effective_dictation_provider() == DictationProvider::Custom
        && let Some(id) = ui.settings.server.custom_provider_id.clone()
    {
        maybe_probe_custom(ui, &id);
    }
}

fn maybe_probe_server(ui: &mut Ui) {
    if ui.live()
        && !ui.server.server_probed_once
        && !ui.server.address.text.trim().is_empty()
        && !ui.server.access_key.text.trim().is_empty()
    {
        start_server_check(ui);
    }
}

fn maybe_probe_groq(ui: &mut Ui) {
    if ui.live() && !ui.server.groq_probed_once && !ui.server.groq_api_key.text.trim().is_empty() {
        start_groq_check(ui);
    }
}

fn maybe_probe_gemini(ui: &mut Ui) {
    if ui.live()
        && !ui.server.gemini_probed_once
        && !ui.server.gemini_api_key.text.trim().is_empty()
    {
        start_gemini_check(ui);
    }
}

fn maybe_probe_custom(ui: &mut Ui, id: &str) {
    if ui.live()
        && !ui.server.custom_probed_once.contains(id)
        && !crate::custom_transcription::connector_key(id)
            .trim()
            .is_empty()
    {
        start_custom_check(ui, id);
    }
}

pub(super) fn header_actions(_ui: &Ui, p: Paint) -> Vec<El> {
    vec![button(
        p,
        "add-model-button",
        tr("Add model"),
        ButtonKind::Secondary,
        |ui: &mut Ui, _| ui.open_modal(Modal::AddModel),
    )]
}

pub(super) fn pane(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let mut content = super::controls::page("content");
    content = content.child(local_card(ui, p));
    content = content.child(server_card(ui, p, layer));
    if groq_visible(ui) {
        content = content.child(groq_card(ui, p, layer));
    }
    if gemini_visible(ui) {
        content = content.child(gemini_card(ui, p, layer));
    }
    if whisper_visible(ui) {
        content = content.child(whisper_card(ui, p, layer));
    }
    for connector in ui
        .settings
        .server
        .custom_connectors
        .iter()
        .filter(|connector| connector.kind.is_transcription())
    {
        content = content.child(custom_card(ui, p, connector));
    }
    scroll_body(p.k, "scroll", content)
}

fn groq_visible(ui: &Ui) -> bool {
    ui.settings.server.groq_added
        || ui.settings.effective_dictation_provider() == DictationProvider::Groq
        || !ui.server.groq_api_key.text.trim().is_empty()
}

fn gemini_visible(ui: &Ui) -> bool {
    ui.settings.server.gemini_added
        || ui.settings.effective_dictation_provider() == DictationProvider::Gemini
        || !ui.server.gemini_api_key.text.trim().is_empty()
}

fn whisper_visible(ui: &Ui) -> bool {
    ui.settings.server.whisper_added
        || ui.settings.effective_dictation_provider() == DictationProvider::Whisper
}

fn probe_color(p: Paint, dot: ProbeDot) -> rune::Color {
    match dot {
        ProbeDot::Ok => p.success(),
        ProbeDot::Unchecked => p.faint(),
        ProbeDot::Failed => p.danger(),
    }
}

fn probe_status_text(dot: ProbeDot) -> &'static str {
    match dot {
        ProbeDot::Ok => tr("Ready"),
        ProbeDot::Unchecked => tr("Not checked"),
        ProbeDot::Failed => tr("Needs attention"),
    }
}

#[allow(clippy::too_many_arguments)]
fn model_card_header(
    p: Paint,
    key: &'static str,
    icon: &'static rune::Icon,
    title: &'static str,
    subtitle: String,
    dot: ProbeDot,
    selected: bool,
    expanded: bool,
    on_select: fn(&mut Ui),
    on_edit: fn(&mut Ui),
) -> El {
    let dot_label = probe_status_text(dot);
    let status = row()
        .key(format!("{key}-status"))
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
    let select_btn = if selected {
        status_pill(
            p,
            &format!("{key}-active"),
            tr("In use"),
            super::lists::Tone::Success,
        )
    } else {
        button(
            p,
            &format!("{key}-select"),
            tr("Select"),
            ButtonKind::Secondary,
            move |ui: &mut Ui, _| on_select(ui),
        )
    };
    let edit_btn = button(
        p,
        &format!("{key}-edit"),
        if expanded { tr("Done") } else { tr("Edit") },
        ButtonKind::Secondary,
        move |ui: &mut Ui, _| on_edit(ui),
    );
    let controls = row()
        .key(format!("{key}-actions"))
        .gap(8.0)
        .center_y()
        .child(status)
        .child(select_btn)
        .child(edit_btn);
    icon_row(p, key, icon, title, Some(subtitle.as_str()), controls)
}

fn local_card(ui: &Ui, p: Paint) -> El {
    let active = ui.settings.effective_dictation_provider() == DictationProvider::Local;
    let expanded = ui.server.expanded == Some(ModelCard::Local);
    let model = transcription_models::definition(ui.settings.transcription.model);
    let ready = ui.picker.selected_ready(&ui.settings);
    let subtitle = if ready || ui.server.local_probe == ProbeDot::Ok {
        model.name.to_string()
    } else {
        tr("No speech model installed").to_owned()
    };
    let mut rows: Vec<CardRow> = vec![
        model_card_header(
            p,
            "model-card-local",
            &WAVE,
            tr("Local models"),
            subtitle,
            ui.server.local_probe,
            active,
            expanded,
            |ui| {
                ui.update(|s| s.set_dictation_provider(DictationProvider::Local));
                probe_local(ui);
            },
            |ui| {
                probe_local(ui);
                ui.server.expanded =
                    (ui.server.expanded != Some(ModelCard::Local)).then_some(ModelCard::Local);
            },
        )
        .into(),
    ];
    if expanded || active {
        rows.push(
            nested(icon_row(
                p,
                "manage-models",
                &FOLDER,
                tr("Manage models"),
                Some(model.name.as_ref()),
                button(
                    p,
                    "manage-models-control",
                    tr("Manage models"),
                    ButtonKind::Secondary,
                    |ui: &mut Ui, _| super::picker::open(ui),
                ),
            ))
            .into(),
        );
    }
    section(p, "local-models-section", tr("Local"), rows)
}

fn server_card(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let active = ui.settings.effective_dictation_provider() == DictationProvider::Server;
    let expanded = ui.server.expanded == Some(ModelCard::Server);
    let subtitle = if ui.settings.server.address.trim().is_empty() {
        tr("Remote Sarvam transcription via your Awaz server").to_owned()
    } else {
        ui.settings.server.address.trim().to_owned()
    };
    let mut rows: Vec<CardRow> = vec![
        model_card_header(
            p,
            "model-card-server",
            &GLOBE,
            tr("Sarvam — Saaras v4"),
            subtitle,
            ui.server.server_probe,
            active,
            expanded,
            |ui| {
                ui.update(|s| s.set_dictation_provider(DictationProvider::Server));
                ui.server.expanded = Some(ModelCard::Server);
                maybe_probe_server(ui);
            },
            |ui| {
                let open = ui.server.expanded != Some(ModelCard::Server);
                ui.server.expanded = open.then_some(ModelCard::Server);
                if open {
                    maybe_probe_server(ui);
                }
            },
        )
        .into(),
    ];
    if expanded {
        rows.push(
            nested(field_with_copy_row(
                ui,
                p,
                "server-address",
                tr("Server address"),
                &ui.server.address,
                Some("https://…"),
                false,
                |ui| {
                    ui.server.address_dirty = true;
                    &mut ui.server.address
                },
                ui.server.address.text.clone(),
            ))
            .into(),
        );
        rows.push(
            nested(field_with_copy_row(
                ui,
                p,
                "server-access-key",
                tr("Access key"),
                &ui.server.access_key,
                None,
                true,
                |ui| {
                    ui.server.keys_since = Some(Instant::now());
                    &mut ui.server.access_key
                },
                ui.server.access_key.text.clone(),
            ))
            .into(),
        );
        rows.push(
            nested(field_with_copy_row(
                ui,
                p,
                "server-sarvam-key",
                tr("Sarvam API key"),
                &ui.server.sarvam_api_key,
                None,
                true,
                |ui| {
                    ui.server.keys_since = Some(Instant::now());
                    &mut ui.server.sarvam_api_key
                },
                ui.server.sarvam_api_key.text.clone(),
            ))
            .into(),
        );
        rows.push(
            nested(note(
                "server-keys-note",
                tr("Keys are kept in Windows Credential Manager, never in settings"),
                p.muted(),
            ))
            .into(),
        );
        rows.push(
            nested(setting_row(
                p,
                "server-script",
                tr("Server script"),
                None,
                pick_select(
                    ui,
                    p,
                    "server-script",
                    tr("Server script"),
                    ServerScript::ALL
                        .iter()
                        .map(|script| script.label())
                        .collect(),
                    ui.settings.server.script.index(),
                    |ui: &mut Ui, index: usize| {
                        ui.update(|settings| {
                            settings.server.script = ServerScript::from_index(index);
                        });
                    },
                    layer,
                ),
            ))
            .into(),
        );
        rows.push(
            nested(check_connection_row(
                ui,
                p,
                &ui.server.check,
                "server-check",
                start_server_check,
            ))
            .into(),
        );
        if crate::server_transcription::sarvam_credits_exhausted() {
            rows.push(
                nested(note(
                    "sarvam-credits-exhausted",
                    tr("Sarvam credits exhausted — top up in Sarvam dashboard"),
                    p.danger(),
                ))
                .into(),
            );
        }
        rows.push(nested(sarvam_usage_row(ui, p)).into());
    }
    section(p, "server-models-section", tr("Sarvam"), rows)
}

fn groq_card(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let active = ui.settings.effective_dictation_provider() == DictationProvider::Groq;
    let expanded = ui.server.expanded == Some(ModelCard::Groq);
    let subtitle = ui.settings.server.groq_model.label().to_owned();
    let mut rows: Vec<CardRow> = vec![
        model_card_header(
            p,
            "model-card-groq",
            &ZAP,
            tr("Grok — Whisper"),
            subtitle,
            ui.server.groq_probe,
            active,
            expanded,
            |ui| {
                ui.update(|s| s.set_dictation_provider(DictationProvider::Groq));
                ui.server.expanded = Some(ModelCard::Groq);
                maybe_probe_groq(ui);
            },
            |ui| {
                let open = ui.server.expanded != Some(ModelCard::Groq);
                ui.server.expanded = open.then_some(ModelCard::Groq);
                if open {
                    maybe_probe_groq(ui);
                }
            },
        )
        .into(),
    ];
    if expanded {
        rows.push(
            nested(field_with_copy_row(
                ui,
                p,
                "groq-api-key",
                tr("Groq API key"),
                &ui.server.groq_api_key,
                Some("gsk_…"),
                true,
                |ui| {
                    ui.server.keys_since = Some(Instant::now());
                    &mut ui.server.groq_api_key
                },
                ui.server.groq_api_key.text.clone(),
            ))
            .into(),
        );
        rows.push(
            nested(setting_row(
                p,
                "groq-model",
                tr("Groq model"),
                None,
                pick_select(
                    ui,
                    p,
                    "groq-model",
                    tr("Groq model"),
                    GroqModel::ALL.iter().map(|m| m.label()).collect(),
                    ui.settings.server.groq_model.index(),
                    |ui: &mut Ui, index: usize| {
                        ui.update(|settings| {
                            settings.server.groq_model = GroqModel::from_index(index);
                        });
                    },
                    layer,
                ),
            ))
            .into(),
        );
        rows.push(
            nested(check_connection_row(
                ui,
                p,
                &ui.server.groq_check,
                "groq-check",
                start_groq_check,
            ))
            .into(),
        );
        rows.push(
            nested(note(
                "groq-limits-hint",
                tr("Free tier (from 14 Dec 2026): 10 req/min, 100 req/day · Whisper 30 min/hr, 2 hr/day"),
                p.muted(),
            ))
            .into(),
        );
        rows.push(nested(groq_usage_row(ui, p)).into());
    }
    section(p, "groq-models-section", tr("Grok"), rows)
}

fn gemini_card(ui: &Ui, p: Paint, _layer: &mut Vec<El>) -> El {
    let active = ui.settings.effective_dictation_provider() == DictationProvider::Gemini;
    let expanded = ui.server.expanded == Some(ModelCard::Gemini);
    let subtitle = crate::gemini_transcription::GEMINI_TRANSCRIBE_MODEL.to_owned();
    let mut rows: Vec<CardRow> = vec![
        model_card_header(
            p,
            "model-card-gemini",
            &SPARKLES,
            tr("Gemini — gemini-2.5-flash"),
            subtitle,
            ui.server.gemini_probe,
            active,
            expanded,
            |ui| {
                ui.update(|s| s.set_dictation_provider(DictationProvider::Gemini));
                ui.server.expanded = Some(ModelCard::Gemini);
                maybe_probe_gemini(ui);
            },
            |ui| {
                let open = ui.server.expanded != Some(ModelCard::Gemini);
                ui.server.expanded = open.then_some(ModelCard::Gemini);
                if open {
                    maybe_probe_gemini(ui);
                }
            },
        )
        .into(),
    ];
    if expanded {
        rows.push(
            nested(field_with_copy_row(
                ui,
                p,
                "gemini-api-key",
                tr("Gemini API key"),
                &ui.server.gemini_api_key,
                Some("AIza…"),
                true,
                |ui| {
                    ui.server.keys_since = Some(Instant::now());
                    &mut ui.server.gemini_api_key
                },
                ui.server.gemini_api_key.text.clone(),
            ))
            .into(),
        );
        rows.push(
            nested(note(
                "gemini-direct-note",
                tr("Transcribes with your Gemini API key — no Awaz server needed"),
                p.muted(),
            ))
            .into(),
        );
        rows.push(
            nested(check_connection_row(
                ui,
                p,
                &ui.server.gemini_check,
                "gemini-check",
                start_gemini_check,
            ))
            .into(),
        );
        rows.push(nested(gemini_usage_row(ui, p)).into());
    }
    section(p, "gemini-models-section", tr("Gemini"), rows)
}

fn whisper_card(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let active = ui.settings.effective_dictation_provider() == DictationProvider::Whisper;
    let expanded = ui.server.expanded == Some(ModelCard::Whisper);
    let subtitle = tr("Engine: Groq Whisper").to_owned();
    let mut rows: Vec<CardRow> = vec![
        model_card_header(
            p,
            "model-card-whisper",
            &WAVE,
            tr("Whisper — Groq"),
            subtitle,
            ui.server.groq_probe,
            active,
            expanded,
            |ui| {
                ui.update(|s| s.set_dictation_provider(DictationProvider::Whisper));
                ui.server.expanded = Some(ModelCard::Whisper);
                maybe_probe_groq(ui);
            },
            |ui| {
                let open = ui.server.expanded != Some(ModelCard::Whisper);
                ui.server.expanded = open.then_some(ModelCard::Whisper);
                if open {
                    maybe_probe_groq(ui);
                }
            },
        )
        .into(),
    ];
    if expanded {
        rows.push(
            nested(field_with_copy_row(
                ui,
                p,
                "whisper-groq-key",
                tr("Groq API key"),
                &ui.server.groq_api_key,
                Some("gsk_…"),
                true,
                |ui| {
                    ui.server.keys_since = Some(Instant::now());
                    &mut ui.server.groq_api_key
                },
                ui.server.groq_api_key.text.clone(),
            ))
            .into(),
        );
        rows.push(
            nested(setting_row(
                p,
                "whisper-model",
                tr("Groq model"),
                None,
                pick_select(
                    ui,
                    p,
                    "whisper-model",
                    tr("Groq model"),
                    GroqModel::ALL.iter().map(|m| m.label()).collect(),
                    ui.settings.server.groq_model.index(),
                    |ui: &mut Ui, index: usize| {
                        ui.update(|settings| {
                            settings.server.groq_model = GroqModel::from_index(index);
                        });
                    },
                    layer,
                ),
            ))
            .into(),
        );
        rows.push(
            nested(check_connection_row(
                ui,
                p,
                &ui.server.groq_check,
                "whisper-check",
                start_groq_check,
            ))
            .into(),
        );
        rows.push(
            nested(note(
                "whisper-limits-hint",
                tr("Free tier (from 14 Dec 2026): 10 req/min, 100 req/day · Whisper 30 min/hr, 2 hr/day"),
                p.muted(),
            ))
            .into(),
        );
        rows.push(nested(groq_usage_row(ui, p)).into());
    }
    section(p, "whisper-models-section", tr("Whisper"), rows)
}

fn custom_card(ui: &Ui, p: Paint, connector: &CustomConnector) -> El {
    let id = connector.id.clone();
    let key = format!("custom-card-{id}");
    let active = ui.settings.effective_dictation_provider() == DictationProvider::Custom
        && ui.settings.server.custom_provider_id.as_deref() == Some(id.as_str());
    let expanded = ui.server.custom_expanded.as_deref() == Some(id.as_str());
    let dot = ui
        .server
        .custom_probes
        .get(&id)
        .copied()
        .unwrap_or_default();
    let mut rows: Vec<CardRow> = vec![
        custom_card_header(
            p,
            &key,
            &connector.name,
            connector.model.clone(),
            dot,
            active,
            expanded,
            {
                let id = id.clone();
                move |ui: &mut Ui| {
                    ui.update(|s| s.set_custom_dictation_provider(&id));
                    ui.server.custom_expanded = Some(id.clone());
                    maybe_probe_custom(ui, &id);
                }
            },
            {
                let id = id.clone();
                move |ui: &mut Ui| {
                    let open = ui.server.custom_expanded.as_deref() != Some(id.as_str());
                    ui.server.custom_expanded = open.then_some(id.clone());
                    if open {
                        maybe_probe_custom(ui, &id);
                    }
                }
            },
        )
        .into(),
    ];
    if expanded {
        let details = format!("{} · {}", connector.base_url, connector.model);
        rows.push(nested(note(&format!("{key}-details"), details.as_str(), p.muted())).into());
        rows.push(nested(custom_check_row(ui, p, &id)).into());
        rows.push(nested(custom_usage_row(ui, p, connector)).into());
        let delete_armed = ui.server.custom_delete_armed.as_deref() == Some(id.as_str());
        let edit_id = id.clone();
        let delete_id = id.clone();
        let delete_id2 = id.clone();
        rows.push(
            nested(setting_row(
                p,
                &format!("{key}-manage"),
                tr("Manage"),
                None,
                row()
                    .key(format!("{key}-manage-controls"))
                    .gap(8.0)
                    .center_y()
                    .child(button(
                        p,
                        &format!("{key}-manage-edit"),
                        tr("Edit"),
                        ButtonKind::Secondary,
                        move |ui: &mut Ui, _| {
                            open_custom_builder_for_edit(ui, &edit_id);
                        },
                    ))
                    .child(button(
                        p,
                        &format!("{key}-delete"),
                        if delete_armed {
                            tr("Tap again to delete")
                        } else {
                            tr("Delete")
                        },
                        ButtonKind::Danger,
                        move |ui: &mut Ui, _| {
                            if ui.server.custom_delete_armed.as_deref() == Some(delete_id.as_str())
                            {
                                delete_custom_connector(ui, &delete_id2);
                            } else {
                                ui.server.custom_delete_armed = Some(delete_id.clone());
                            }
                        },
                    )),
            ))
            .into(),
        );
    }
    section(p, &format!("{key}-section"), tr("Custom"), rows)
}

#[allow(clippy::too_many_arguments)]
fn custom_card_header(
    p: Paint,
    key: &str,
    title: &str,
    subtitle: String,
    dot: ProbeDot,
    selected: bool,
    expanded: bool,
    on_select: impl Fn(&mut Ui) + 'static,
    on_edit: impl Fn(&mut Ui) + 'static,
) -> El {
    let dot_label = probe_status_text(dot);
    let status = row()
        .key(format!("{key}-status"))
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
    let select_btn = if selected {
        status_pill(
            p,
            &format!("{key}-active"),
            tr("In use"),
            super::lists::Tone::Success,
        )
    } else {
        button(
            p,
            &format!("{key}-select"),
            tr("Select"),
            ButtonKind::Secondary,
            move |ui: &mut Ui, _| on_select(ui),
        )
    };
    let edit_btn = button(
        p,
        &format!("{key}-edit"),
        if expanded { tr("Done") } else { tr("Edit") },
        ButtonKind::Secondary,
        move |ui: &mut Ui, _| on_edit(ui),
    );
    let controls = row()
        .key(format!("{key}-actions"))
        .gap(8.0)
        .center_y()
        .child(status)
        .child(select_btn)
        .child(edit_btn);
    icon_row(p, key, &TERMINAL, title, Some(subtitle.as_str()), controls)
}

fn custom_check_row(ui: &Ui, p: Paint, id: &str) -> El {
    let state = ui
        .server
        .custom_checks
        .get(id)
        .map(|state| match state {
            CheckState::Idle => (None, p.muted()),
            CheckState::Checking(_) => (Some(tr("Checking…").to_string()), p.muted()),
            CheckState::Done(Ok(_)) => (Some(tr("Connected").to_string()), p.muted()),
            CheckState::Done(Err(error)) => (Some(error.clone()), p.danger()),
        })
        .unwrap_or((None, p.muted()));
    let (description, color) = state;
    let check_id = id.to_owned();
    icon_described_row(
        p,
        &format!("custom-check-{id}"),
        &REFRESH,
        tr("Connection"),
        description.map(|copy| (copy, color)),
        button(
            p,
            &format!("custom-check-{id}-button"),
            tr("Check connection"),
            ButtonKind::Secondary,
            move |ui: &mut Ui, _| start_custom_check(ui, &check_id),
        ),
    )
}

fn custom_usage_row(_ui: &Ui, p: Paint, connector: &CustomConnector) -> El {
    let usage = custom_usage_snapshot(&connector.id);
    let mins = (usage.audio_ms as f64) / 60_000.0;
    let copy = if connector.kind.is_cleanup() && !connector.kind.is_transcription() {
        format!("{}: {}", tr("Cleanup calls today"), usage.cleanup_calls)
    } else {
        format!(
            "{}: {:.1} min · {}: {}",
            tr("Audio today"),
            mins,
            tr("Cleanup calls today"),
            usage.cleanup_calls
        )
    };
    setting_row(
        p,
        &format!("custom-usage-{}", connector.id),
        tr("Usage"),
        Some(copy.as_str()),
        text(tr("Today from this app"))
            .key(format!("custom-usage-{}-label", connector.id))
            .font(p.k.ty.small)
            .color(p.muted()),
    )
}

fn delete_custom_connector(ui: &mut Ui, id: &str) {
    let id = id.to_owned();
    ui.update(|settings| {
        settings
            .server
            .custom_connectors
            .retain(|connector| connector.id != id);
        if settings.server.provider == DictationProvider::Custom
            && settings.server.custom_provider_id.as_deref() == Some(id.as_str())
        {
            settings.server.provider = DictationProvider::Local;
            settings.server.custom_provider_id = None;
        }
        if settings.server.cleanup_provider == crate::app_settings::CleanupProvider::Custom
            && settings.server.cleanup_custom_id.as_deref() == Some(id.as_str())
        {
            settings.server.cleanup_provider = crate::app_settings::CleanupProvider::Off;
            settings.server.cleanup_custom_id = None;
        }
    });
    let _ = crate::server_transcription::delete_custom_key(&id);
    ui.server.custom_checks.remove(&id);
    ui.server.custom_probes.remove(&id);
    ui.server.custom_probed_once.remove(&id);
    ui.server.custom_expanded = None;
    ui.server.custom_delete_armed = None;
}

fn sarvam_usage_row(ui: &Ui, p: Paint) -> El {
    let usage = current_usage(ui);
    let mins = (usage.sarvam_audio_ms as f64) / 60_000.0;
    let rupees = mins * SARVAM_INR_PER_MINUTE;
    let copy = format!(
        "{}: {:.1} min audio ≈ ₹{:.2}",
        tr("Today from this app"),
        mins,
        rupees
    );
    setting_row(
        p,
        "sarvam-usage",
        tr("Usage"),
        Some(copy.as_str()),
        button(
            p,
            "sarvam-dashboard-link",
            tr("Open Sarvam Dashboard"),
            ButtonKind::Secondary,
            |ui: &mut Ui, _| open_external(ui, SARVAM_DASHBOARD_URL),
        ),
    )
}

fn groq_usage_row(ui: &Ui, p: Paint) -> El {
    let usage = current_usage(ui);
    let mins = (usage.groq_audio_ms as f64) / 60_000.0;
    let remaining = match usage.groq_remaining_requests {
        Some(n) => format!("{n}"),
        None => "—".to_owned(),
    };
    let copy = format!(
        "{}: {remaining} · {}: {mins:.1} min (limit 2 h/day)",
        tr("Requests remaining today"),
        tr("Audio today")
    );
    setting_row(
        p,
        "groq-usage",
        tr("Usage"),
        Some(copy.as_str()),
        button(
            p,
            "groq-console-link",
            tr("Open Groq Console"),
            ButtonKind::Secondary,
            |ui: &mut Ui, _| open_external(ui, GROQ_CONSOLE_URL),
        ),
    )
}

fn gemini_usage_row(ui: &Ui, p: Paint) -> El {
    let usage = current_usage(ui);
    let copy = format!(
        "{}: {} tokens",
        tr("Tokens today (from this app)"),
        usage.gemini_tokens
    );
    setting_row(
        p,
        "gemini-usage",
        tr("Usage"),
        Some(copy.as_str()),
        button(
            p,
            "gemini-studio-link",
            tr("Open Google AI Studio"),
            ButtonKind::Secondary,
            |ui: &mut Ui, _| open_external(ui, GEMINI_STUDIO_URL),
        ),
    )
}

pub(super) fn current_usage(ui: &Ui) -> crate::app_settings::ProviderUsage {
    let live = crate::server_transcription::usage_snapshot();
    if ui.live() {
        live
    } else {
        let today = crate::history::stats::local_day(crate::history::now_ms());
        let saved = ui.settings.server.usage.for_day(today);
        crate::app_settings::ProviderUsage {
            day: today,
            sarvam_audio_ms: saved.sarvam_audio_ms.max(live.sarvam_audio_ms),
            groq_audio_ms: saved.groq_audio_ms.max(live.groq_audio_ms),
            groq_remaining_requests: saved
                .groq_remaining_requests
                .or(live.groq_remaining_requests),
            groq_remaining_tokens: saved.groq_remaining_tokens.or(live.groq_remaining_tokens),
            gemini_tokens: saved.gemini_tokens.max(live.gemini_tokens),
        }
    }
}

pub(super) fn open_external(ui: &mut Ui, url: &str) {
    if ui.live()
        && let Err(error) = crate::desktop::opencode_catalog::open_url(url)
    {
        ui.error = Some(format!("{error:#}"));
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn field_with_copy_row(
    ui: &Ui,
    p: Paint,
    key: &'static str,
    label: &'static str,
    field: &TextEdit,
    placeholder: Option<&'static str>,
    secure: bool,
    access: fn(&mut Ui) -> &mut TextEdit,
    copy_value: String,
) -> El {
    let mut input = TextInput::new(field).label(label).width(Some(284.0));
    if let Some(placeholder) = placeholder {
        input = input.placeholder(placeholder);
    }
    if secure {
        input = input.secure();
    }
    let input_el = input
        .on_edit(edit_access(access))
        .build(p.k)
        .key(format!("{key}-field"));
    let glyph = if ui.server.is_copied(key) {
        p.k.glyph.check_small
    } else {
        &rune_theme_opencode::icons::OUTLINE_COPY
    };
    let copy_btn = IconButton::new(glyph)
        .variant(IconButtonVariant::Neutral)
        .control_size(ControlSize::Large)
        .label(tr_fill("Copy {}", label))
        .on_press_tx(move |ui: &mut Ui, tx: &mut Tx| {
            tx.copy(copy_value.clone());
            ui.server.mark_copied(key);
        })
        .build(p.k)
        .key(format!("{key}-copy"));
    let control = row()
        .key(format!("{key}-controls"))
        .gap(8.0)
        .center_y()
        .child(input_el)
        .child(copy_btn);
    setting_row(p, key, label, None, control)
}

fn check_connection_row(
    _ui: &Ui,
    p: Paint,
    state: &CheckState,
    key: &'static str,
    start: fn(&mut Ui),
) -> El {
    let (description, color) = match state {
        CheckState::Idle => (None, p.muted()),
        CheckState::Checking(_) => (Some(tr("Checking…").to_string()), p.muted()),
        CheckState::Done(Ok(_)) => (Some(tr("Connected").to_string()), p.muted()),
        CheckState::Done(Err(error)) => (Some(error.clone()), p.danger()),
    };
    icon_described_row(
        p,
        key,
        &REFRESH,
        tr("Connection"),
        description.map(|copy| (copy, color)),
        button(
            p,
            &format!("{key}-button"),
            tr("Check connection"),
            ButtonKind::Secondary,
            move |ui: &mut Ui, _| start(ui),
        ),
    )
}

pub(super) fn close_add_model(ui: &mut Ui) {
    ui.close_modal_if(Modal::AddModel);
}

/// Modal sheet listing cloud providers available to add to Models.
pub(super) fn add_model_modal(ui: &Ui, p: Paint) -> [El; 2] {
    let added = groq_visible(ui);
    let groq_row = icon_row(
        p,
        "add-provider-groq-row",
        &ZAP,
        tr("Grok — Whisper"),
        Some(tr(
            "Fast cloud Whisper transcription (whisper-large-v3-turbo / whisper-large-v3)",
        )),
        button(
            p,
            "add-provider-groq",
            if added { tr("Open") } else { tr("Add") },
            ButtonKind::Primary,
            |ui: &mut Ui, _| {
                ui.update(|s| s.server.groq_added = true);
                ui.server.expanded = Some(ModelCard::Groq);
                close_add_model(ui);
            },
        ),
    );
    let gemini_added = gemini_visible(ui);
    let gemini_row = icon_row(
        p,
        "add-provider-gemini-row",
        &SPARKLES,
        tr("Gemini — gemini-2.5-flash"),
        Some(tr("Cloud transcription with Gemini (gemini-2.5-flash)")),
        button(
            p,
            "add-provider-gemini",
            if gemini_added { tr("Open") } else { tr("Add") },
            ButtonKind::Primary,
            |ui: &mut Ui, _| {
                ui.update(|s| s.server.gemini_added = true);
                ui.server.expanded = Some(ModelCard::Gemini);
                close_add_model(ui);
            },
        ),
    );
    let whisper_added = whisper_visible(ui);
    let whisper_row = icon_row(
        p,
        "add-provider-whisper-row",
        &WAVE,
        tr("Whisper — Groq"),
        Some(tr("Whisper speech-to-text, powered by Groq")),
        button(
            p,
            "add-provider-whisper",
            if whisper_added { tr("Open") } else { tr("Add") },
            ButtonKind::Primary,
            |ui: &mut Ui, _| {
                ui.update(|s| s.server.whisper_added = true);
                ui.server.expanded = Some(ModelCard::Whisper);
                close_add_model(ui);
            },
        ),
    );
    let custom_row = icon_row(
        p,
        "add-provider-custom-row",
        &TERMINAL,
        tr("Custom connector"),
        Some(tr(
            "Your own OpenAI-compatible provider: name, base URL, model, key",
        )),
        button(
            p,
            "add-provider-custom",
            tr("Add"),
            ButtonKind::Primary,
            |ui: &mut Ui, _| {
                ui.server.custom_builder = Some(CustomBuilder::new());
                close_add_model(ui);
                ui.open_modal(Modal::CustomConnector);
            },
        ),
    );
    let body = vec![card(
        p,
        "add-model-providers",
        vec![
            CardRow::from(groq_row),
            CardRow::from(gemini_row),
            CardRow::from(whisper_row),
            CardRow::from(custom_row),
            CardRow::from(note(
                "add-model-more-note",
                tr("More providers coming soon"),
                p.muted(),
            )),
        ],
    )];
    let footer = vec![button(
        p,
        "add-model-close",
        tr("Close"),
        ButtonKind::Secondary,
        |ui: &mut Ui, _| close_add_model(ui),
    )];
    let panel = modal_panel(
        p,
        "add-model-modal",
        tr("Add model"),
        ModalWidth::Narrow,
        body,
        footer,
    );
    modal_sheet(p, "add-model", panel, close_add_model)
}

pub(super) fn close_custom_builder(ui: &mut Ui) {
    ui.server.custom_builder = None;
    ui.close_modal_if(Modal::CustomConnector);
}

fn open_custom_builder_for_edit(ui: &mut Ui, id: &str) {
    if let Some(connector) = ui.settings.custom_connector(id).cloned() {
        ui.server.custom_builder = Some(CustomBuilder::edit(&connector));
        ui.open_modal(Modal::CustomConnector);
    }
}

fn builder_name_field(ui: &mut Ui) -> &mut TextEdit {
    &mut ui
        .server
        .custom_builder
        .as_mut()
        .expect("custom connector sheet is open")
        .name
}

fn builder_base_url_field(ui: &mut Ui) -> &mut TextEdit {
    &mut ui
        .server
        .custom_builder
        .as_mut()
        .expect("custom connector sheet is open")
        .base_url
}

fn builder_api_key_field(ui: &mut Ui) -> &mut TextEdit {
    &mut ui
        .server
        .custom_builder
        .as_mut()
        .expect("custom connector sheet is open")
        .api_key
}

fn builder_model_field(ui: &mut Ui) -> &mut TextEdit {
    &mut ui
        .server
        .custom_builder
        .as_mut()
        .expect("custom connector sheet is open")
        .model
}

fn builder_text_row(
    p: Paint,
    key: &'static str,
    label: &'static str,
    field: &TextEdit,
    placeholder: Option<&'static str>,
    access: fn(&mut Ui) -> &mut TextEdit,
) -> El {
    let mut input = TextInput::new(field).label(label).width(Some(260.0));
    if let Some(placeholder) = placeholder {
        input = input.placeholder(placeholder);
    }
    let input_el = input
        .on_edit(edit_access(access))
        .build(p.k)
        .key(format!("{key}-field"));
    setting_row(p, key, label, None, input_el)
}

/// The Add/Edit custom connector sheet: name, kind, base URL, key, model,
/// Test connection, and Save/Cancel.
pub(super) fn custom_connector_modal(ui: &Ui, p: Paint) -> [El; 2] {
    let Some(builder) = ui.server.custom_builder.as_ref() else {
        let footer = vec![button(
            p,
            "custom-builder-close",
            tr("Close"),
            ButtonKind::Secondary,
            |ui: &mut Ui, _| close_custom_builder(ui),
        )];
        let panel = modal_panel(
            p,
            "custom-builder-modal",
            tr("Add custom connector"),
            ModalWidth::Narrow,
            vec![],
            footer,
        );
        return modal_sheet(p, "custom-builder", panel, close_custom_builder);
    };
    let editing = builder.id.is_some();
    let kind = builder.kind;
    let kind_control = row()
        .key("custom-builder-kind-controls")
        .gap(8.0)
        .center_y()
        .child(button(
            p,
            "custom-builder-kind-transcription",
            tr("Transcription"),
            if kind == ConnectorKind::Transcription {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            },
            |ui: &mut Ui, _| {
                if let Some(builder) = ui.server.custom_builder.as_mut() {
                    builder.kind = ConnectorKind::Transcription;
                }
            },
        ))
        .child(button(
            p,
            "custom-builder-kind-cleanup",
            tr("Cleanup"),
            if kind == ConnectorKind::Cleanup {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            },
            |ui: &mut Ui, _| {
                if let Some(builder) = ui.server.custom_builder.as_mut() {
                    builder.kind = ConnectorKind::Cleanup;
                }
            },
        ))
        .child(button(
            p,
            "custom-builder-kind-both",
            tr("Both"),
            if kind == ConnectorKind::Both {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            },
            |ui: &mut Ui, _| {
                if let Some(builder) = ui.server.custom_builder.as_mut() {
                    builder.kind = ConnectorKind::Both;
                }
            },
        ));
    let mut rows: Vec<CardRow> = vec![
        builder_text_row(
            p,
            "custom-builder-name",
            tr("Display name"),
            &builder.name,
            Some("Mera Whisper"),
            builder_name_field,
        )
        .into(),
        setting_row(
            p,
            "custom-builder-kind",
            tr("Kind"),
            Some(tr("What this connector is used for.")),
            kind_control,
        )
        .into(),
        builder_text_row(
            p,
            "custom-builder-base-url",
            tr("Base URL"),
            &builder.base_url,
            Some("https://api.groq.com/openai/v1"),
            builder_base_url_field,
        )
        .into(),
        nested(note(
            "custom-builder-base-url-hint",
            tr("OpenAI-compatible base URL, e.g. https://api.groq.com/openai/v1"),
            p.muted(),
        ))
        .into(),
        field_with_copy_row(
            ui,
            p,
            "custom-builder-api-key",
            tr("API key"),
            &builder.api_key,
            Some("sk_…"),
            true,
            builder_api_key_field,
            builder.api_key.text.clone(),
        )
        .into(),
        nested(note(
            "custom-builder-api-key-hint",
            tr("Stored in Windows Credential Manager, never in settings. Leave empty if your server needs no key."),
            p.muted(),
        ))
        .into(),
        builder_text_row(
            p,
            "custom-builder-model",
            tr("Model id"),
            &builder.model,
            Some("whisper-large-v3-turbo"),
            builder_model_field,
        )
        .into(),
        nested(note(
            "custom-builder-model-hint",
            tr("Model id, e.g. whisper-large-v3-turbo for transcription, gpt-oss-120b for cleanup."),
            p.muted(),
        ))
        .into(),
        check_connection_row(
            ui,
            p,
            &builder.test,
            "custom-builder-check",
            start_builder_check,
        )
        .into(),
    ];
    if let Some(error) = &builder.error {
        rows.push(nested(note("custom-builder-error", error.as_str(), p.danger())).into());
    }
    let body = vec![card(p, "custom-builder-fields", rows)];
    let footer = vec![
        button(
            p,
            "custom-builder-cancel",
            tr("Cancel"),
            ButtonKind::Secondary,
            |ui: &mut Ui, _| close_custom_builder(ui),
        ),
        button(
            p,
            "custom-builder-save",
            tr("Save"),
            ButtonKind::Primary,
            |ui: &mut Ui, _| save_custom_builder(ui),
        ),
    ];
    let panel = modal_panel(
        p,
        "custom-builder-modal",
        if editing {
            tr("Edit custom connector")
        } else {
            tr("Add custom connector")
        },
        ModalWidth::Narrow,
        body,
        footer,
    );
    modal_sheet(p, "custom-builder", panel, close_custom_builder)
}

fn save_custom_builder(ui: &mut Ui) {
    let Some(builder) = ui.server.custom_builder.as_ref() else {
        return;
    };
    let name = builder.name.text.trim().to_owned();
    let base_url = builder.base_url.text.trim().to_owned();
    let api_key = builder.api_key.text.trim().to_owned();
    let model = builder.model.text.trim().to_owned();
    let kind = builder.kind;
    let saved_id = builder.id.clone();
    let fail = |ui: &mut Ui, message: String| {
        if let Some(builder) = ui.server.custom_builder.as_mut() {
            builder.error = Some(message);
        }
    };
    if name.is_empty() {
        fail(ui, tr("Enter a display name.").to_owned());
        return;
    }
    if model.is_empty() {
        fail(ui, tr("Enter a model id.").to_owned());
        return;
    }
    if let Err(error) = crate::custom_transcription::normalize_base_url(&base_url) {
        fail(ui, error);
        return;
    }
    let id = saved_id.unwrap_or_else(|| ui.settings.next_custom_id());
    if let Err(error) = save_connector_key(&id, &api_key) {
        fail(ui, error);
        return;
    }
    ui.update(|settings| {
        if let Some(existing) = settings
            .server
            .custom_connectors
            .iter_mut()
            .find(|connector| connector.id == id)
        {
            existing.name = name.clone();
            existing.kind = kind;
            existing.base_url = base_url.clone();
            existing.model = model.clone();
        } else {
            settings.server.custom_connectors.push(CustomConnector {
                id: id.clone(),
                name,
                kind,
                base_url,
                model,
                day: 0,
                audio_ms: 0,
                cleanup_calls: 0,
            });
        }
    });
    ui.server.custom_builder = None;
    ui.server.custom_probes.remove(&id);
    ui.server.custom_probed_once.remove(&id);
    ui.server.custom_checks.remove(&id);
    ui.server.custom_expanded = Some(id);
    ui.close_modal_if(Modal::CustomConnector);
}
