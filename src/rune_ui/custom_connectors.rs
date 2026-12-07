//! Custom connectors in the Models pane: one flat card per user-added
//! OpenAI-compatible provider (probe dot, usage, Edit/Delete), and the
//! Add/Edit custom connector sheet (builder).

use rune::{El, TextEdit, edit_access, row, text};
use rune_kit::TextInput;

use super::controls::{
    ButtonKind, CardRow, ModalWidth, Paint, button, button_enabled, card, icon_described_row,
    icon_row, modal_panel, modal_sheet, nested, note, setting_row, status_dot,
};
use super::general::server::{
    CheckState, CustomBuilder, ProbeDot, start_builder_check, start_custom_check,
};
use super::icons::{REFRESH, TERMINAL};
use super::models_pane::{
    check_connection_row, field_with_copy_row, model_section, probe_color, probe_status_text,
    selected_badge,
};
use super::{Modal, Ui};
use crate::app_settings::{ConnectorKind, CustomConnector, DictationProvider};
use crate::custom_transcription::{custom_usage_snapshot, save_connector_key};
use crate::desktop::i18n::tr;

/// Probe a custom connector's saved key once per session, when its card is
/// open or it is the active provider.
pub(super) fn maybe_probe_custom(ui: &mut Ui, id: &str) {
    if ui.live()
        && !ui.server.custom_probed_once.contains(id)
        && !crate::custom_transcription::connector_key(id)
            .trim()
            .is_empty()
    {
        start_custom_check(ui, id);
    }
}

pub(super) fn custom_card(ui: &Ui, p: Paint, connector: &CustomConnector) -> El {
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
    model_section(p, &format!("{key}-section"), tr("Custom"), active, rows)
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
        selected_badge(p, &format!("{key}-active"))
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
    let checking = matches!(
        ui.server.custom_checks.get(id),
        Some(CheckState::Checking(_))
    );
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
        button_enabled(
            p,
            &format!("custom-check-{id}-button"),
            if checking {
                tr("Checking…")
            } else {
                tr("Check connection")
            },
            ButtonKind::Secondary,
            !checking,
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
