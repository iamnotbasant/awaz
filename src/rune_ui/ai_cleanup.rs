//! The AI Cleanup pane: post-dictation transcript polishing (Off, Gemini via
//! your Awaz Worker, or Groq `openai/gpt-oss-120b`), key input with copy, and
//! honest daily usage counters.

use std::time::Instant;

use rune::El;

use super::controls::{
    ButtonKind, CardRow, Paint, button, icon_row, icon_toggle_row, nested, note, section,
    setting_row,
};
use super::general::pick_select;
use super::icons::{GLOBE, SPARKLES};
use super::models_pane::{current_usage, field_with_copy_row, open_external};
use super::{Ui, scroll_body};
use crate::app_settings::CleanupProvider;
use crate::desktop::i18n::tr;

const AI_STUDIO_URL: &str = "https://aistudio.google.com/";
const GROQ_CONSOLE_URL: &str = "https://console.groq.com/";

pub(super) fn pane(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let provider = ui.settings.server.cleanup_provider;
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
            pick_select(
                ui,
                p,
                "ai-cleanup-provider",
                tr("Provider"),
                CleanupProvider::ALL.iter().map(|c| c.label()).collect(),
                provider.index(),
                |ui: &mut Ui, index: usize| {
                    ui.update(|settings| {
                        settings.server.cleanup_provider = CleanupProvider::from_index(index);
                    });
                },
                layer,
            ),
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
        CleanupProvider::Gemini | CleanupProvider::Groq => {}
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
    }
}
