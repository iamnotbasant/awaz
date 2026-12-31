//! The Models pane: model cards for Local, Server (Sarvam Saaras v4), Groq
//! (Whisper), Gemini, and Whisper (Groq), live session-only health dots,
//! field copy buttons, honest daily usage counters, and the Add Model modal
//! sheet.

use std::time::Instant;

use rune::{El, TextEdit, Tx, col, edit_access, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, TextInput};

use super::controls::{
    ButtonKind, CardRow, METRICS, ModalWidth, Paint, button, button_enabled, card,
    icon_described_row, icon_row, modal_panel, modal_sheet, nested, note, section, setting_row,
    status_dot,
};
use super::general::pick_select;
use super::general::server::{
    CheckState, CustomBuilder, ModelCard, ProbeDot, probe_local, start_gemini_check,
    start_gemini_live_check, start_groq_check, start_server_check,
};
use super::icons::{FOLDER, GLOBE, REFRESH, SPARKLES, TERMINAL, WAVE, ZAP};
use super::{Modal, Ui, scroll_body};
use crate::app_settings::{DictationProvider, GroqModel, ServerScript};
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
        Some(ModelCard::GeminiLive) => maybe_probe_gemini_live(ui),
        Some(ModelCard::Whisper) => maybe_probe_groq(ui),
        Some(ModelCard::Offline) => {}
        _ => match ui.settings.effective_dictation_provider() {
            DictationProvider::Server => maybe_probe_server(ui),
            DictationProvider::Groq => maybe_probe_groq(ui),
            DictationProvider::Gemini => maybe_probe_gemini(ui),
            DictationProvider::GeminiLive => maybe_probe_gemini_live(ui),
            DictationProvider::Whisper => maybe_probe_groq(ui),
            DictationProvider::Local => {}
            DictationProvider::Offline => {}
            DictationProvider::Custom => {}
        },
    }
    if let Some(id) = ui.server.custom_expanded.clone() {
        super::custom_connectors::maybe_probe_custom(ui, &id);
    }
    if ui.settings.effective_dictation_provider() == DictationProvider::Custom
        && let Some(id) = ui.settings.server.custom_provider_id.clone()
    {
        super::custom_connectors::maybe_probe_custom(ui, &id);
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

fn maybe_probe_gemini_live(ui: &mut Ui) {
    if ui.live()
        && !ui.server.gemini_live_probed_once
        && !ui.server.gemini_api_key.text.trim().is_empty()
    {
        start_gemini_live_check(ui);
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
    content = content.child(super::offline_model::card(ui, p));
    content = content.child(server_card(ui, p, layer));
    if groq_visible(ui) {
        content = content.child(groq_card(ui, p, layer));
    }
    if gemini_visible(ui) {
        content = content.child(gemini_card(ui, p, layer));
    }
    if gemini_live_visible(ui) {
        content = content.child(gemini_live_card(ui, p, layer));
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
        content = content.child(super::custom_connectors::custom_card(ui, p, connector));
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

fn gemini_live_visible(ui: &Ui) -> bool {
    ui.settings.server.gemini_live_added
        || ui.settings.effective_dictation_provider() == DictationProvider::GeminiLive
}

fn whisper_visible(ui: &Ui) -> bool {
    ui.settings.server.whisper_added
        || ui.settings.effective_dictation_provider() == DictationProvider::Whisper
}

pub(super) fn probe_color(p: Paint, dot: ProbeDot) -> rune::Color {
    match dot {
        ProbeDot::Ok => p.success(),
        ProbeDot::Unchecked => p.faint(),
        ProbeDot::Failed => p.danger(),
    }
}

pub(super) fn probe_status_text(dot: ProbeDot) -> &'static str {
    match dot {
        ProbeDot::Ok => tr("Ready"),
        ProbeDot::Unchecked => tr("Not checked"),
        ProbeDot::Failed => tr("Needs attention"),
    }
}

/// A "Selected" badge with a checkmark icon on the active model card.
pub(super) fn selected_badge(p: Paint, key: &str) -> El {
    let (_, _, ink) = (p.k.c.success.bg, p.k.c.success.border, p.success());
    let wash = if p.k.dark { 0.18 } else { 0.14 };
    let mut font = p.k.ty.small_medium.lh(12.0);
    font.size = 11.5;
    row()
        .key(key)
        .role("status")
        .label(tr("Selected"))
        .h(super::lists::PILL_H)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .radius(999.0)
        .fill(ink.alpha(wash))
        .child(
            rune::icon(p.k.glyph.check_small, 12.0)
                .key("check")
                .color(ink)
                .a11y_hidden(),
        )
        .child(text(tr("Selected")).key("label").font(font).color(ink))
}

/// A model card section: draws a 2px accent border and subtle accent tint when
/// `selected` is true so the active card stands out at a glance.
pub(super) fn model_section(
    p: Paint,
    key: &str,
    title: &str,
    selected: bool,
    rows: Vec<impl Into<CardRow>>,
) -> El {
    if !selected {
        return section(p, key, title, rows);
    }
    let accent_bg =
        p.k.c
            .bg_base
            .mix(p.accent(), if p.k.dark { 0.10 } else { 0.06 });
    let surface = card(p, "card", rows)
        .fill(accent_bg)
        .border(2.0, p.accent())
        .padding(2.0)
        .clip_soft(0.0);
    col()
        .key(key)
        .gap(METRICS.label_gap)
        .child(p.section_label(title).mx(METRICS.row_px))
        .child(surface)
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
    model_section(p, "local-models-section", tr("Local"), active, rows)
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
    model_section(p, "server-models-section", tr("Sarvam"), active, rows)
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
        rows.push(nested(remove_builtin_card_row(ui, p, ModelCard::Groq, "groq")).into());
    }
    model_section(p, "groq-models-section", tr("Grok"), active, rows)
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
            tr("Gemini — gemini-transcribe-1"),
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
        rows.push(nested(remove_builtin_card_row(ui, p, ModelCard::Gemini, "gemini")).into());
    }
    model_section(p, "gemini-models-section", tr("Gemini"), active, rows)
}

fn gemini_live_card(ui: &Ui, p: Paint, _layer: &mut Vec<El>) -> El {
    let active = ui.settings.effective_dictation_provider() == DictationProvider::GeminiLive;
    let expanded = ui.server.expanded == Some(ModelCard::GeminiLive);
    let subtitle = crate::gemini_live_transcription::GEMINI_LIVE_MODEL.to_owned();
    let mut rows: Vec<CardRow> = vec![
        model_card_header(
            p,
            "model-card-gemini-live",
            &SPARKLES,
            tr("Gemini 4 Live — gemini-4-live"),
            subtitle,
            ui.server.gemini_live_probe,
            active,
            expanded,
            |ui| {
                ui.update(|s| s.set_dictation_provider(DictationProvider::GeminiLive));
                ui.server.expanded = Some(ModelCard::GeminiLive);
                maybe_probe_gemini_live(ui);
            },
            |ui| {
                let open = ui.server.expanded != Some(ModelCard::GeminiLive);
                ui.server.expanded = open.then_some(ModelCard::GeminiLive);
                if open {
                    maybe_probe_gemini_live(ui);
                }
            },
        )
        .into(),
    ];
    if expanded {
        rows.push(
            nested(note(
                "gemini-live-key-note",
                tr("Uses your saved Gemini API key above (shared with Gemini & AI Cleanup) — no second key needed"),
                p.muted(),
            ))
            .into(),
        );
        rows.push(
            nested(note(
                "gemini-live-free-tier",
                tr("Free tier: 65,000 TPM, no daily cap, 15 min audio session · falls back to gemini-transcribe-1 on WS failure"),
                p.muted(),
            ))
            .into(),
        );
        rows.push(
            nested(check_connection_row(
                ui,
                p,
                &ui.server.gemini_live_check,
                "gemini-live-check",
                start_gemini_live_check,
            ))
            .into(),
        );
        rows.push(nested(gemini_live_usage_row(ui, p)).into());
        rows.push(
            nested(remove_builtin_card_row(
                ui,
                p,
                ModelCard::GeminiLive,
                "gemini-live",
            ))
            .into(),
        );
    }
    model_section(
        p,
        "gemini-live-models-section",
        tr("Gemini 4 Live"),
        active,
        rows,
    )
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
        rows.push(
            nested(remove_builtin_card_row(
                ui,
                p,
                ModelCard::Whisper,
                "whisper",
            ))
            .into(),
        );
    }
    model_section(p, "whisper-models-section", tr("Whisper"), active, rows)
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
    gemini_usage_row_with_keys(ui, p, "gemini-usage", "gemini-studio-link")
}

fn gemini_live_usage_row(ui: &Ui, p: Paint) -> El {
    gemini_usage_row_with_keys(ui, p, "gemini-live-usage", "gemini-live-studio-link")
}

fn gemini_usage_row_with_keys(
    ui: &Ui,
    p: Paint,
    row_key: &'static str,
    link_key: &'static str,
) -> El {
    let usage = current_usage(ui);
    let copy = format!(
        "{}: {} tokens",
        tr("Tokens today (from this app)"),
        usage.gemini_tokens
    );
    setting_row(
        p,
        row_key,
        tr("Usage"),
        Some(copy.as_str()),
        button(
            p,
            link_key,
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

pub(super) fn check_connection_row(
    _ui: &Ui,
    p: Paint,
    state: &CheckState,
    key: &'static str,
    start: fn(&mut Ui),
) -> El {
    let checking = matches!(state, CheckState::Checking(_));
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
        button_enabled(
            p,
            &format!("{key}-button"),
            if checking {
                tr("Checking…")
            } else {
                tr("Check connection")
            },
            ButtonKind::Secondary,
            !checking,
            move |ui: &mut Ui, _| start(ui),
        ),
    )
}

fn remove_builtin_card_row(ui: &Ui, p: Paint, card_kind: ModelCard, slug: &'static str) -> El {
    let armed = ui.server.builtin_delete_armed == Some(card_kind);
    setting_row(
        p,
        &format!("{slug}-manage"),
        tr("Manage"),
        None,
        button(
            p,
            &format!("{slug}-delete"),
            if armed {
                tr("Tap again to delete")
            } else {
                tr("Delete")
            },
            ButtonKind::Danger,
            move |ui: &mut Ui, _| {
                if ui.server.builtin_delete_armed == Some(card_kind) {
                    ui.server.builtin_delete_armed = None;
                    ui.server.expanded = None;
                    ui.update(|s| match card_kind {
                        ModelCard::Groq => {
                            s.server.groq_added = false;
                            if s.server.provider == DictationProvider::Groq {
                                s.server.provider = DictationProvider::Local;
                            }
                        }
                        ModelCard::Gemini => {
                            s.server.gemini_added = false;
                            if s.server.provider == DictationProvider::Gemini {
                                s.server.provider = DictationProvider::Local;
                            }
                        }
                        ModelCard::GeminiLive => {
                            s.server.gemini_live_added = false;
                            if s.server.provider == DictationProvider::GeminiLive {
                                s.server.provider = DictationProvider::Local;
                            }
                        }
                        ModelCard::Whisper => {
                            s.server.whisper_added = false;
                            if s.server.provider == DictationProvider::Whisper {
                                s.server.provider = DictationProvider::Local;
                            }
                        }
                        ModelCard::Local | ModelCard::Offline | ModelCard::Server => {}
                    });
                } else {
                    ui.server.builtin_delete_armed = Some(card_kind);
                }
            },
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
        tr("Gemini — gemini-transcribe-1"),
        Some(tr("Cloud transcription with Gemini (gemini-transcribe-1)")),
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
    let gemini_live_added = gemini_live_visible(ui);
    let gemini_live_row = icon_row(
        p,
        "add-provider-gemini-live-row",
        &SPARKLES,
        tr("Gemini 4 Live — gemini-4-live"),
        Some(tr(
            "Live WebSocket transcription with Gemini (gemini-4-live)",
        )),
        button(
            p,
            "add-provider-gemini-live",
            if gemini_live_added {
                tr("Open")
            } else {
                tr("Add")
            },
            ButtonKind::Primary,
            |ui: &mut Ui, _| {
                ui.update(|s| s.server.gemini_live_added = true);
                ui.server.expanded = Some(ModelCard::GeminiLive);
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
            CardRow::from(gemini_live_row),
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
