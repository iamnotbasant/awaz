//! Local Profile (`Pane::Profile`), linked provider status dots, About card,
//! GitHub issue crash/bug reporter (`ReportCategory`, zero stored tokens),
//! and the top-of-window crash recovery banner.

use rune::{El, row, text};
use rune_kit::TextInput;

use super::controls::{
    ButtonKind, CardRow, Paint, button, icon_row, nested, note, section, setting_row, status_dot,
};
use super::general::pick_select;
use super::icons::{GLOBE, SPARKLES, TERMINAL, USER};
use super::lists::{Tone, status_pill, tone_tag};
use super::{Pane, Ui, scroll_body};
use crate::crash_report::{CrashReport, ReportCategory, github_issue_url};
use crate::desktop::i18n::{tr, tr_fill};

const REPO_URL: &str = "https://github.com/iamnotbasant/awaz";

/// Banner shown at the top of panes on the launch after an unexpected exit.
pub(super) fn crash_banner(ui: &Ui, p: Paint) -> Option<El> {
    let report = ui.crash_report.as_ref()?;
    let summary = tr_fill("Last time crash hua / unexpected error: {}", &report.error);
    Some(
        row()
            .key("crash-recovery-banner")
            .fill(p.k.c.warning.bg)
            .border(p.hair, p.k.c.warning.border)
            .px(14.0)
            .py(10.0)
            .gap(10.0)
            .center_y()
            .child(status_dot(p.warning()))
            .child(
                text(summary)
                    .key("crash-banner-copy")
                    .font(p.k.ty.small)
                    .color(p.text())
                    .grow(1.0)
                    .wrap(),
            )
            .child(button(
                p,
                "crash-banner-report",
                tr("Report on GitHub"),
                ButtonKind::Primary,
                |ui: &mut Ui, _| {
                    ui.report_category = ReportCategory::Crash;
                    open_github_issue(ui);
                },
            ))
            .child(button(
                p,
                "crash-banner-dismiss",
                tr("Dismiss"),
                ButtonKind::Secondary,
                |ui: &mut Ui, _| {
                    crate::crash_report::acknowledge();
                    ui.crash_report = None;
                },
            )),
    )
}

pub(super) fn open_github_issue(ui: &mut Ui) {
    let url = github_issue_url(
        ui.report_category,
        &ui.report_note.text,
        ui.crash_report.as_ref(),
    );
    if ui.live()
        && let Err(error) = crate::desktop::opencode_catalog::open_url(&url)
    {
        ui.error = Some(format!("{error:#}"));
    }
}

fn provider_ready_status(ui: &Ui, kind: &str) -> bool {
    match kind {
        "sarvam" => {
            !ui.server.access_key.text.trim().is_empty()
                || !ui.server.sarvam_api_key.text.trim().is_empty()
                || !ui.server.address.text.trim().is_empty()
        }
        "groq" => !ui.server.groq_api_key.text.trim().is_empty(),
        "gemini" => {
            !ui.server.gemini_api_key.text.trim().is_empty()
                || !ui.server.access_key.text.trim().is_empty()
        }
        _ => false,
    }
}

pub(super) fn pane(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let display_name = if ui.profile_name.text.trim().is_empty() {
        tr("Awaz user").to_owned()
    } else {
        ui.profile_name.text.clone()
    };

    let identity_rows: Vec<CardRow> = vec![
        icon_row(
            p,
            "profile-identity-card",
            &USER,
            &display_name,
            Some(
                tr_fill(
                    "Awaz v{} · Local voice appliance",
                    env!("CARGO_PKG_VERSION"),
                )
                .as_str(),
            ),
            status_pill(p, "profile-local-badge", tr("Local"), Tone::Success),
        )
        .into(),
        setting_row(
            p,
            "profile-name-row",
            tr("Your name"),
            Some(tr("Stored only on this device in settings.json")),
            TextInput::new(&ui.profile_name)
                .placeholder(tr("Enter your name"))
                .width(Some(240.0))
                .on_edit(|ui: &mut Ui| &mut ui.profile_name)
                .build(p.k)
                .key("profile-name-input"),
        )
        .into(),
    ];

    let sarvam_ok = provider_ready_status(ui, "sarvam");
    let groq_ok = provider_ready_status(ui, "groq");
    let gemini_ok = provider_ready_status(ui, "gemini");
    let status_chip = |key: &str, ready: bool| {
        row()
            .key(format!("{key}-status"))
            .gap(6.0)
            .center_y()
            .child(status_dot(if ready { p.success() } else { p.muted() }))
            .child(if ready {
                status_pill(p, &format!("{key}-pill"), tr("Configured"), Tone::Success)
            } else {
                tone_tag(p, &format!("{key}-pill"), tr("Not set"), Tone::Neutral)
            })
    };

    let mut provider_rows: Vec<CardRow> = vec![
        icon_row(
            p,
            "profile-provider-sarvam",
            &GLOBE,
            "Sarvam",
            Some("Saaras v4"),
            status_chip("profile-sarvam", sarvam_ok),
        )
        .into(),
        icon_row(
            p,
            "profile-provider-groq",
            &TERMINAL,
            "Grok / Groq",
            Some("Whisper & AI Cleanup"),
            status_chip("profile-groq", groq_ok),
        )
        .into(),
        icon_row(
            p,
            "profile-provider-gemini",
            &SPARKLES,
            "Gemini",
            Some("gemini-transcribe-1 · gemini-4-live"),
            status_chip("profile-gemini", gemini_ok),
        )
        .into(),
        nested(note(
            "profile-manage-providers-note",
            tr("Manage keys and select your active speech model in Models."),
            p.muted(),
        ))
        .into(),
    ];
    for connector in &ui.settings.server.custom_connectors {
        let ready = !crate::custom_transcription::connector_key(&connector.id).is_empty();
        provider_rows.push(
            icon_row(
                p,
                &format!("profile-custom-{}", connector.id),
                &TERMINAL,
                &connector.name,
                Some(connector.model.as_str()),
                status_chip(&format!("profile-custom-{}", connector.id), ready),
            )
            .into(),
        );
    }

    let categories = ReportCategory::ALL;
    let cat_index = categories
        .iter()
        .position(|c| *c == ui.report_category)
        .unwrap_or(0);
    let mut report_rows: Vec<CardRow> = vec![
        setting_row(
            p,
            "profile-report-category",
            tr("Category"),
            Some(tr("Choose the GitHub issue label before opening")),
            pick_select(
                ui,
                p,
                "profile-report-category",
                tr("Category"),
                categories.iter().map(|c| tr(c.label())).collect(),
                cat_index,
                |ui: &mut Ui, index| {
                    if let Some(cat) = ReportCategory::ALL.get(index).copied() {
                        ui.report_category = cat;
                    }
                },
                layer,
            ),
        )
        .into(),
        setting_row(
            p,
            "profile-report-note",
            tr("Notes (optional)"),
            Some(tr("Opens prefilled on GitHub — zero tokens stored in Awaz")),
            TextInput::new(&ui.report_note)
                .placeholder(tr("Describe what happened…"))
                .width(Some(260.0))
                .on_edit(|ui: &mut Ui| &mut ui.report_note)
                .build(p.k)
                .key("profile-report-note-input"),
        )
        .into(),
        setting_row(
            p,
            "profile-report-submit",
            tr("Report a problem"),
            Some("github.com/iamnotbasant/awaz/issues/new"),
            button(
                p,
                "profile-report-button",
                tr("Report on GitHub"),
                ButtonKind::Primary,
                |ui: &mut Ui, _| open_github_issue(ui),
            ),
        )
        .into(),
    ];

    if let Some(report) = &ui.crash_report {
        let copy = crash_summary(report);
        report_rows.push(
            nested(setting_row(
                p,
                "profile-latest-crash",
                tr("Saved crash report"),
                Some(copy.as_str()),
                button(
                    p,
                    "profile-crash-dismiss",
                    tr("Clear"),
                    ButtonKind::Secondary,
                    |ui: &mut Ui, _| {
                        crate::crash_report::acknowledge();
                        ui.crash_report = None;
                    },
                ),
            ))
            .into(),
        );
    }

    let about_rows: Vec<CardRow> = vec![
        icon_row(
            p,
            "profile-about-repo",
            &GLOBE,
            tr("Awaz repository"),
            Some(REPO_URL),
            row()
                .key("profile-about-actions")
                .gap(8.0)
                .center_y()
                .child(button(
                    p,
                    "profile-open-updates",
                    tr("Updates & changelog"),
                    ButtonKind::Secondary,
                    |ui: &mut Ui, _| ui.pane = Pane::Updates,
                ))
                .child(button(
                    p,
                    "profile-open-repo",
                    tr("Open GitHub"),
                    ButtonKind::Secondary,
                    |ui: &mut Ui, _| {
                        if ui.live()
                            && let Err(error) = crate::desktop::opencode_catalog::open_url(REPO_URL)
                        {
                            ui.error = Some(format!("{error:#}"));
                        }
                    },
                )),
        )
        .into(),
    ];

    let content = super::controls::page("content")
        .child(section(p, "profile-identity", tr("Profile"), identity_rows))
        .child(section(
            p,
            "profile-providers",
            tr("Linked providers"),
            provider_rows,
        ))
        .child(section(
            p,
            "profile-report",
            tr("Crash & issue reporting"),
            report_rows,
        ))
        .child(section(p, "profile-about", tr("About"), about_rows));

    scroll_body(p.k, "scroll", content)
}

fn crash_summary(report: &CrashReport) -> String {
    format!("v{} · {} · {}", report.version, report.os, report.error)
}
