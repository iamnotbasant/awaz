//! The AI Cleanup pane: post-dictation transcript polishing (Off, Gemini via
//! your Awaz Worker, or Groq `openai/gpt-oss-120b`), key input with copy, and
//! honest daily usage counters.

use std::time::Instant;

use rune::El;
use rune_kit::TextArea;

use super::controls::{
    ButtonKind, CardRow, Paint, button, button_enabled, icon_row, icon_toggle_row, nested, note,
    section, setting_row,
};
use super::general::quiet_select;
use super::icons::{GLOBE, SPARKLES, TERMINAL};
use super::lists::{Tone, status_pill, tone_tag};
use super::models_pane::{current_usage, field_with_copy_row, open_external};
use super::overlays::Menu;
use super::{Pane, Ui, scroll_body};
use crate::app_settings::CleanupProvider;
use crate::desktop::i18n::{tr, tr_fill};
use crate::history::{CleanupOutcomeKind, CleanupRecord};

const AI_STUDIO_URL: &str = "https://aistudio.google.com/";
const GROQ_CONSOLE_URL: &str = "https://console.groq.com/";

/// The most recent cleanup outcome from the running session or retained History.
pub(super) fn latest_cleanup_status(ui: &Ui) -> Option<CleanupRecord> {
    crate::server_transcription::last_cleanup().or_else(|| ui.history.latest_cleanup())
}

fn latest_or_off_record(ui: &Ui) -> CleanupRecord {
    latest_cleanup_status(ui).unwrap_or(CleanupRecord {
        kind: CleanupOutcomeKind::Off,
        provider: None,
        error: None,
        duration_ms: None,
        word_changes: None,
        prompt_label: None,
        prompt_text: None,
    })
}

fn configured_provider_label(ui: &Ui) -> (&str, bool) {
    let provider = ui.settings.server.cleanup_provider;
    let enabled = ui.settings.server.cleanup_enabled && provider != CleanupProvider::Off;
    let label = if enabled {
        match provider {
            CleanupProvider::Custom => ui
                .settings
                .server
                .cleanup_custom_id
                .as_deref()
                .and_then(|id| ui.settings.custom_connector(id))
                .map(|c| c.name.as_str())
                .unwrap_or("Custom"),
            _ => provider.label(),
        }
    } else {
        "Off"
    };
    (label, enabled)
}

/// Whether `record` is a successful Gemini cleanup, whose `"Cleaned with Gemini"`
/// pill/badge/HUD notice is suppressed while keeping other providers,
/// `Off`/`Failed` indicators, and History timeline/export details.
pub(super) fn is_gemini_cleaned(record: &CleanupRecord) -> bool {
    record.kind == CleanupOutcomeKind::Cleaned
        && record.provider.as_deref().is_some_and(|provider| {
            provider
                .trim()
                .eq_ignore_ascii_case(CleanupProvider::Gemini.label())
        })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CleanupBadgeKind {
    Pill,
    Tag,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct CleanupBadgeSpec {
    pub(super) label: String,
    pub(super) tone: Tone,
    pub(super) kind: CleanupBadgeKind,
}

/// Builds the status pill/tag specification for a cleanup outcome, returning
/// `None` when cleanup succeeded with Gemini (`"Cleaned with Gemini"` is
/// suppressed across panes, HUD notices, and History head badges).
pub(super) fn cleanup_badge_spec(record: &CleanupRecord) -> Option<CleanupBadgeSpec> {
    if is_gemini_cleaned(record) {
        return None;
    }
    Some(match record.kind {
        CleanupOutcomeKind::Cleaned => CleanupBadgeSpec {
            label: match record.provider.as_deref() {
                Some(provider) => tr_fill("Cleaned with {}", provider),
                None => tr("Cleaned").to_owned(),
            },
            tone: Tone::Success,
            kind: CleanupBadgeKind::Pill,
        },
        CleanupOutcomeKind::Off => CleanupBadgeSpec {
            label: tr("Cleanup off").to_owned(),
            tone: Tone::Neutral,
            kind: CleanupBadgeKind::Tag,
        },
        CleanupOutcomeKind::Failed => CleanupBadgeSpec {
            label: tr("Cleanup failed — raw text shown").to_owned(),
            tone: Tone::Warning,
            kind: CleanupBadgeKind::Tag,
        },
    })
}

/// Status pill/tag for a cleanup outcome, or `None` when suppressed (Gemini cleaned).
pub(super) fn cleanup_badge(p: Paint, key: &str, record: &CleanupRecord) -> Option<El> {
    let spec = cleanup_badge_spec(record)?;
    Some(match spec.kind {
        CleanupBadgeKind::Pill => status_pill(p, key, &spec.label, spec.tone),
        CleanupBadgeKind::Tag => tone_tag(p, key, &spec.label, spec.tone),
    })
}

/// One-line AI cleanup provider + last outcome status row for General settings.
pub(super) fn general_status_row(ui: &Ui, p: Paint) -> CardRow {
    let (provider_label, enabled) = configured_provider_label(ui);
    let record = latest_or_off_record(ui);
    let description = match (&record.kind, &record.error) {
        (CleanupOutcomeKind::Failed, Some(err)) => {
            tr_fill("Last dictation fell back to raw text: {}", err)
        }
        (CleanupOutcomeKind::Cleaned, _) => {
            tr_fill("Provider: {} · Last cleaned OK", provider_label)
        }
        _ if enabled => tr_fill("Provider: {} · Waiting for next dictation", provider_label),
        _ => tr("Cleanup is currently off").to_owned(),
    };
    let dot_color = match record.kind {
        CleanupOutcomeKind::Cleaned => p.success(),
        CleanupOutcomeKind::Failed => p.warning(),
        CleanupOutcomeKind::Off => {
            if enabled {
                p.accent()
            } else {
                p.muted()
            }
        }
    };
    icon_row(
        p,
        "general-ai-cleanup",
        &SPARKLES,
        tr("AI Cleanup"),
        Some(description.as_str()),
        rune::row()
            .key("general-ai-cleanup-control")
            .gap(8.0)
            .center_y()
            .child(super::controls::status_dot(dot_color))
            .children(cleanup_badge(p, "general-ai-cleanup-badge", &record))
            .child(button(
                p,
                "general-ai-cleanup-open",
                tr("Configure"),
                ButtonKind::Secondary,
                |ui: &mut Ui, _| ui.pane = Pane::AiCleanup,
            )),
    )
    .into()
}

pub(super) fn pane(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let provider = ui.settings.server.cleanup_provider;
    let custom_connectors: Vec<&crate::app_settings::CustomConnector> = ui
        .settings
        .server
        .custom_connectors
        .iter()
        .filter(|connector| connector.kind.is_cleanup())
        .collect();
    let custom_ids: Vec<String> = custom_connectors
        .iter()
        .map(|connector| connector.id.clone())
        .collect();
    let mut provider_labels: Vec<String> = [
        CleanupProvider::Off,
        CleanupProvider::Gemini,
        CleanupProvider::Groq,
    ]
    .iter()
    .map(|c| c.label().to_owned())
    .collect();
    provider_labels.extend(custom_connectors.iter().map(|c| c.name.clone()));
    let provider_selected = match provider {
        CleanupProvider::Off => 0,
        CleanupProvider::Gemini => 1,
        CleanupProvider::Groq => 2,
        CleanupProvider::Custom => {
            3 + custom_ids
                .iter()
                .position(|id| Some(id.as_str()) == ui.settings.server.cleanup_custom_id.as_deref())
                .unwrap_or(0)
        }
    };
    let (provider_label, enabled) = configured_provider_label(ui);
    let status_record = latest_or_off_record(ui);
    let status_description = match (&status_record.kind, &status_record.error) {
        (CleanupOutcomeKind::Failed, Some(err)) => {
            tr_fill("Last dictation fell back to raw text: {}", err)
        }
        (CleanupOutcomeKind::Failed, None) => tr("Cleanup failed — raw text shown").to_owned(),
        (CleanupOutcomeKind::Cleaned, _) => tr("Last dictation was cleaned").to_owned(),
        _ if enabled => tr_fill("Provider: {} · Waiting for next dictation", provider_label),
        _ => tr("Cleanup is currently off").to_owned(),
    };

    let mut rows: Vec<CardRow> = vec![
        icon_toggle_row(
            p,
            "ai-cleanup-toggle",
            &SPARKLES,
            tr("Tidy transcripts"),
            Some(tr(
                "Clean up punctuation and formatting after dictation using the selected provider",
            )),
            ui.settings.server.cleanup_enabled,
            |ui: &mut Ui| {
                ui.update(|settings| {
                    settings.server.cleanup_enabled = !settings.server.cleanup_enabled;
                });
            },
        )
        .into(),
        icon_row(
            p,
            "ai-cleanup-provider",
            &GLOBE,
            tr("Provider"),
            None,
            quiet_select(
                ui,
                p,
                Menu::Pick("ai-cleanup-provider"),
                "ai-cleanup-provider-control".to_owned(),
                tr("Provider"),
                provider_labels,
                provider_selected,
                move |ui: &mut Ui, index: usize| match index {
                    1 => {
                        ui.update(|settings| {
                            settings.server.cleanup_provider = CleanupProvider::Gemini;
                        });
                    }
                    2 => {
                        ui.update(|settings| {
                            settings.server.cleanup_provider = CleanupProvider::Groq;
                        });
                    }
                    _ if index >= 3 => {
                        if let Some(id) = custom_ids.get(index - 3) {
                            ui.update(|settings| settings.set_custom_cleanup_provider(id));
                        }
                    }
                    _ => {
                        ui.update(|settings| {
                            settings.server.cleanup_provider = CleanupProvider::Off;
                        });
                    }
                },
                layer,
            ),
        )
        .into(),
        setting_row(
            p,
            "ai-cleanup-status-row",
            tr("Cleanup status"),
            Some(status_description.as_str()),
            rune::row()
                .key("ai-cleanup-status-control")
                .center_y()
                .children(cleanup_badge(p, "ai-cleanup-status-badge", &status_record)),
        )
        .into(),
    ];

    match provider {
        CleanupProvider::Off => {
            rows.push(
                nested(note(
                    "ai-cleanup-off-note",
                    tr("Select Gemini or Groq to tidy transcripts after dictation. Dictation works normally while off."),
                    p.muted(),
                ))
                .into(),
            );
        }
        CleanupProvider::Gemini | CleanupProvider::Groq | CleanupProvider::Custom => {}
    }

    // Both provider keys are always visible, so a saved key is never hidden
    // behind the provider selector.
    rows.push(
        nested(field_with_copy_row(
            ui,
            p,
            "cleanup-gemini-key",
            tr("Gemini API key"),
            &ui.server.gemini_api_key,
            None,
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
            "cleanup-gemini-note",
            tr("Uses your Awaz server's /v1/polish endpoint with your Gemini key"),
            p.muted(),
        ))
        .into(),
    );
    if provider == CleanupProvider::Gemini {
        if ui.settings.server.address.trim().is_empty()
            || ui.server.access_key.text.trim().is_empty()
        {
            rows.push(
                nested(note(
                    "cleanup-gemini-server-hint",
                    tr("Configure Server address and Access key in Models › Sarvam"),
                    p.warning(),
                ))
                .into(),
            );
        }
    } else {
        rows.push(
            nested(note(
                "cleanup-gemini-select-hint",
                tr("Select Gemini above to use this key for cleanup"),
                p.muted(),
            ))
            .into(),
        );
    }
    rows.push(
        nested(field_with_copy_row(
            ui,
            p,
            "cleanup-groq-key",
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
        nested(note(
            "cleanup-groq-note",
            tr("Uses Groq openai/gpt-oss-120b directly (reuses your Groq key)"),
            p.muted(),
        ))
        .into(),
    );
    if provider != CleanupProvider::Groq {
        rows.push(
            nested(note(
                "cleanup-groq-select-hint",
                tr("Select Groq above to use this key for cleanup"),
                p.muted(),
            ))
            .into(),
        );
    }

    let mut content = super::controls::page("content").child(section(
        p,
        "ai-cleanup-section",
        tr("AI Cleanup"),
        rows,
    ));

    // The cleanup prompt, editable: the field shows the prompt cleanups
    // use (the built-in default while nothing is edited). Typing saves
    // after a pause, like the other text fields; Reset restores the
    // default at once. The label names the prompt in use, matching the
    // label History records for each entry.
    let prompt_edited = ui.server.project_cleanup_prompt().is_some();
    let prompt_label = if prompt_edited {
        crate::history::CUSTOM_CLEANUP_PROMPT_LABEL
    } else {
        crate::history::DEFAULT_CLEANUP_PROMPT_LABEL
    };
    let prompt_rows: Vec<CardRow> = vec![
        nested(
            TextArea::new(&ui.server.cleanup_prompt)
                .label(tr("Cleanup prompt"))
                .rows(4)
                .width(None)
                .on_edit(|ui: &mut Ui| {
                    ui.server.cleanup_prompt_dirty = true;
                    &mut ui.server.cleanup_prompt
                })
                .build(p.k)
                .key("cleanup-prompt-field"),
        )
        .into(),
        nested(note(
            "cleanup-prompt-note",
            tr("Your edited prompt is used for future cleanups."),
            p.muted(),
        ))
        .into(),
        setting_row(
            p,
            "cleanup-prompt-reset",
            prompt_label,
            None,
            button_enabled(
                p,
                "cleanup-prompt-reset-button",
                tr("Reset to default"),
                ButtonKind::Secondary,
                prompt_edited,
                |ui: &mut Ui, _| {
                    ui.server.cleanup_prompt = rune::TextEdit::new(
                        crate::custom_transcription::CLEANUP_SYSTEM_PROMPT.to_owned(),
                    );
                    ui.update(|settings| {
                        settings.server.cleanup_prompt = None;
                    });
                },
            ),
        )
        .into(),
    ];
    content = content.child(section(
        p,
        "ai-cleanup-prompt-section",
        tr("Cleanup prompt"),
        prompt_rows,
    ));

    if !custom_connectors.is_empty() {
        let mut custom_rows: Vec<CardRow> = vec![];
        for connector in &custom_connectors {
            let id = connector.id.clone();
            let dot = ui
                .server
                .custom_probes
                .get(&id)
                .copied()
                .unwrap_or_default();
            let dot_color = match dot {
                super::general::server::ProbeDot::Ok => p.success(),
                super::general::server::ProbeDot::Unchecked => p.faint(),
                super::general::server::ProbeDot::Failed => p.danger(),
            };
            let dot_label = match dot {
                super::general::server::ProbeDot::Ok => tr("Ready"),
                super::general::server::ProbeDot::Unchecked => tr("Not checked"),
                super::general::server::ProbeDot::Failed => tr("Needs attention"),
            };
            let test_id = id.clone();
            let manage_id = id.clone();
            let controls = rune::row()
                .key(format!("cleanup-custom-{id}-actions"))
                .gap(8.0)
                .center_y()
                .child(
                    super::controls::status_dot(dot_color).key(format!("cleanup-custom-{id}-dot")),
                )
                .child(
                    rune::text(dot_label)
                        .key("status-label")
                        .font(p.k.ty.small)
                        .color(p.muted())
                        .a11y_hidden(),
                )
                .child(button(
                    p,
                    &format!("cleanup-custom-{id}-test"),
                    tr("Check connection"),
                    ButtonKind::Secondary,
                    move |ui: &mut Ui, _| {
                        super::general::server::start_custom_check(ui, &test_id);
                    },
                ))
                .child(button(
                    p,
                    &format!("cleanup-custom-{id}-manage"),
                    tr("Manage in Models"),
                    ButtonKind::Secondary,
                    move |ui: &mut Ui, _| {
                        ui.server.custom_expanded = Some(manage_id.clone());
                        ui.pane = Pane::Models;
                        super::models_pane::on_open(ui);
                    },
                ));
            custom_rows.push(
                icon_row(
                    p,
                    &format!("cleanup-custom-{id}"),
                    &TERMINAL,
                    &connector.name,
                    Some(connector.model.as_str()),
                    controls,
                )
                .into(),
            );
        }
        content = content.child(section(
            p,
            "ai-cleanup-custom-section",
            tr("Custom connectors"),
            custom_rows,
        ));
    }

    if let Some(usage_card) = usage_section(ui, p, provider) {
        content = content.child(usage_card);
    }

    scroll_body(p.k, "scroll", content)
}

fn usage_section(ui: &Ui, p: Paint, provider: CleanupProvider) -> Option<El> {
    let usage = current_usage(ui);
    match provider {
        CleanupProvider::Off => None,
        CleanupProvider::Gemini => {
            let copy = format!(
                "{}: {}",
                tr("Tokens today (from this app)"),
                usage.gemini_tokens
            );
            let row = setting_row(
                p,
                "cleanup-gemini-usage",
                tr("Gemini usage"),
                Some(copy.as_str()),
                button(
                    p,
                    "gemini-dashboard-link",
                    tr("Open Google AI Studio"),
                    ButtonKind::Secondary,
                    |ui: &mut Ui, _| open_external(ui, AI_STUDIO_URL),
                ),
            );
            Some(section(p, "ai-cleanup-usage", tr("Usage"), vec![row]))
        }
        CleanupProvider::Groq => {
            let remaining = match usage.groq_remaining_requests {
                Some(n) => format!("{n}"),
                None => "—".to_owned(),
            };
            let copy = format!("{}: {remaining}", tr("Requests remaining today"));
            let row = setting_row(
                p,
                "cleanup-groq-usage",
                tr("Groq usage"),
                Some(copy.as_str()),
                button(
                    p,
                    "cleanup-groq-console-link",
                    tr("Open Groq Console"),
                    ButtonKind::Secondary,
                    |ui: &mut Ui, _| open_external(ui, GROQ_CONSOLE_URL),
                ),
            );
            Some(section(p, "ai-cleanup-usage", tr("Usage"), vec![row]))
        }
        CleanupProvider::Custom => {
            let id = ui.settings.server.cleanup_custom_id.clone()?;
            let usage = crate::custom_transcription::custom_usage_snapshot(&id);
            let copy = format!("{}: {}", tr("Cleanup calls today"), usage.cleanup_calls);
            let manage_id = id.clone();
            let row = setting_row(
                p,
                "cleanup-custom-usage",
                tr("Custom usage"),
                Some(copy.as_str()),
                button(
                    p,
                    "cleanup-custom-manage",
                    tr("Manage in Models"),
                    ButtonKind::Secondary,
                    move |ui: &mut Ui, _| {
                        ui.server.custom_expanded = Some(manage_id.clone());
                        ui.pane = Pane::Models;
                        super::models_pane::on_open(ui);
                    },
                ),
            );
            Some(section(p, "ai-cleanup-usage", tr("Usage"), vec![row]))
        }
    }
}
