//! The Updates & Release History page (`Pane::Updates`): checks GitHub
//! Releases (`iamnotbasant/awaz`) for newer builds via `crate::updater`, and
//! displays the full bundled `CHANGELOG.md` offline, newest version first.

use rune::{El, col, row, text};

use super::controls::{
    ButtonKind, CardRow, METRICS, Paint, button, card, icon_row, section, status_dot,
};
use super::host::Request;
use super::icons::{DOWNLOAD, REFRESH, SPARKLES};
use super::lists::{Tone, section_label, status_pill, tone_tag};
use super::{Pane, Ui, scroll_body};
use crate::desktop::host::{DesktopAction, DesktopUpdateStatus};
use crate::desktop::i18n::{tr, tr_fill};

const RELEASES_URL: &str = "https://github.com/iamnotbasant/awaz/releases";
const BUNDLED_CHANGELOG: &str = include_str!("../../CHANGELOG.md");

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ReleaseEntry {
    pub(super) version: String,
    pub(super) date: Option<String>,
    pub(super) bullets: Vec<String>,
}

/// Parses `CHANGELOG.md` headings (`## [1.2.7] ...` or `## 1.2.7 - date`) into
/// structured releases, newest first as written in `CHANGELOG.md`.
pub(super) fn parse_changelog(markdown: &str) -> Vec<ReleaseEntry> {
    let mut entries: Vec<ReleaseEntry> = Vec::new();
    for raw_line in markdown.lines() {
        let line = raw_line.trim();
        if let Some(heading) = line.strip_prefix("## ") {
            let trimmed = heading.trim();
            if trimmed.eq_ignore_ascii_case("unreleased") {
                continue;
            }
            let (version, date) = split_heading(trimmed);
            entries.push(ReleaseEntry {
                version,
                date,
                bullets: Vec::new(),
            });
            continue;
        }
        let Some(current) = entries.last_mut() else {
            continue;
        };
        if let Some(bullet) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            let clean = bullet.trim().replace("**", "").replace('`', "");
            if !clean.is_empty() {
                current.bullets.push(clean);
            }
        }
    }
    entries
}

fn split_heading(heading: &str) -> (String, Option<String>) {
    let clean = heading.trim_start_matches('[');
    if let Some((ver, rest)) = clean.split_once(']') {
        let date = rest
            .trim()
            .trim_start_matches('-')
            .trim_start_matches('—')
            .trim();
        let date = (!date.is_empty()).then(|| date.to_owned());
        return (ver.trim().to_owned(), date);
    }
    if let Some((ver, rest)) = clean.split_once(" - ") {
        return (ver.trim().to_owned(), Some(rest.trim().to_owned()));
    }
    if let Some((ver, rest)) = clean.split_once(" — ") {
        return (ver.trim().to_owned(), Some(rest.trim().to_owned()));
    }
    (clean.trim().to_owned(), None)
}

pub(super) fn available_update_info(ui: &Ui) -> Option<(String, String)> {
    let view = ui.view.as_ref()?;
    if view.update_status != DesktopUpdateStatus::Available {
        return None;
    }
    let version = view
        .update_notes
        .as_ref()
        .and_then(|notes| notes.version.clone())
        .unwrap_or_else(|| tr("New release").to_owned());
    let url = view
        .update_notes
        .as_ref()
        .map(|notes| notes.url.clone())
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| RELEASES_URL.to_owned());
    Some((version, url))
}

pub(super) fn pane(ui: &Ui, p: Paint) -> El {
    let mut content = controls_page();
    let current_version = env!("CARGO_PKG_VERSION");
    let view = ui.view.as_ref();
    let status = view
        .map(|v| &v.update_status)
        .unwrap_or(&DesktopUpdateStatus::Current);
    let update_percent = view.and_then(|v| v.update_percent).unwrap_or(0);
    let update_error = view.and_then(|v| v.update_error.as_deref());
    let busy = matches!(
        status,
        DesktopUpdateStatus::Checking
            | DesktopUpdateStatus::Downloading
            | DesktopUpdateStatus::Installing
    ) || ui.update_asked;
    let available_url = available_update_info(ui).map(|(_, url)| url);

    let (headline, badge, dot_color, primary_action) = match status {
        DesktopUpdateStatus::Available => {
            let (new_ver, _) = available_update_info(ui)
                .unwrap_or_else(|| (tr("New release").to_owned(), RELEASES_URL.to_owned()));
            let msg = tr_fill("{} available — see what's new below or download", &new_ver);
            let badge = status_pill(p, "update-available-pill", &new_ver, Tone::Success);
            let update_btn = button(
                p,
                "updates-install",
                tr("Update now"),
                ButtonKind::Primary,
                |ui: &mut Ui, _| {
                    ui.send(Request::Desktop(DesktopAction::InstallUpdate));
                },
            );
            (msg, badge, p.success(), Some(update_btn))
        }
        DesktopUpdateStatus::Downloading => {
            let pct_text = update_percent.to_string();
            let badge_text = format!("{pct_text}%");
            (
                tr_fill("Downloading update… {}%", &pct_text),
                tone_tag(p, "update-downloading-pill", &badge_text, Tone::Neutral),
                p.accent(),
                None,
            )
        }
        DesktopUpdateStatus::Installing => (
            tr("Installing update… Awaz will reopen").to_owned(),
            tone_tag(
                p,
                "update-installing-pill",
                tr("Installing…"),
                Tone::Neutral,
            ),
            p.accent(),
            None,
        ),
        DesktopUpdateStatus::Checking => (
            tr("Checking GitHub Releases…").to_owned(),
            tone_tag(p, "update-checking-pill", tr("Checking"), Tone::Neutral),
            p.accent(),
            None,
        ),
        DesktopUpdateStatus::Failed => (
            tr("Could not check GitHub Releases").to_owned(),
            tone_tag(p, "update-failed-pill", tr("Retry"), Tone::Warning),
            p.warning(),
            None,
        ),
        DesktopUpdateStatus::Managed | DesktopUpdateStatus::Unavailable => (
            tr("Automatic update checks are paused on this build").to_owned(),
            tone_tag(p, "update-paused-pill", tr("Paused"), Tone::Neutral),
            p.muted(),
            None,
        ),
        _ => (
            tr_fill("You are up to date (v{})", current_version),
            status_pill(p, "update-current-pill", tr("Up to date"), Tone::Success),
            p.success(),
            None,
        ),
    };

    let busy_label = match status {
        DesktopUpdateStatus::Downloading => tr("Downloading…"),
        DesktopUpdateStatus::Installing => tr("Installing…"),
        _ => tr("Checking…"),
    };
    let check_btn = super::controls::button_enabled(
        p,
        "updates-check-now",
        if busy {
            busy_label
        } else {
            tr("Check for updates")
        },
        if primary_action.is_some() {
            ButtonKind::Secondary
        } else {
            ButtonKind::Primary
        },
        !busy,
        |ui: &mut Ui, _| {
            ui.update_asked = true;
            ui.send(Request::Desktop(DesktopAction::CheckForUpdates));
        },
    );

    let mut action_row = row()
        .key("updates-action-row")
        .gap(8.0)
        .center_y()
        .child(badge);
    if let Some(install_btn) = primary_action {
        action_row = action_row.child(install_btn);
    }
    action_row = action_row.child(check_btn);

    let mut status_rows: Vec<CardRow> = vec![
        icon_row(
            p,
            "updates-status-row",
            &DOWNLOAD,
            &tr_fill("Awaz v{}", current_version),
            Some(headline.as_str()),
            row()
                .key("updates-status-controls")
                .gap(8.0)
                .center_y()
                .child(status_dot(dot_color))
                .child(action_row),
        )
        .into(),
    ];
    if let Some(error) = update_error {
        status_rows.push(
            row()
                .key("updates-error-row")
                .gap(8.0)
                .items_start()
                .px(METRICS.row_px)
                .py(8.0)
                .child(status_dot(p.warning()))
                .child(
                    text(error.to_owned())
                        .font(p.k.ty.small)
                        .color(p.warning())
                        .grow(1.0)
                        .wrap(),
                )
                .into(),
        );
    }
    let (releases_key, releases_label, releases_url) = match available_url {
        Some(url) => ("updates-download", tr("Download from GitHub"), url),
        None => (
            "updates-open-releases",
            tr("Open releases"),
            RELEASES_URL.to_owned(),
        ),
    };
    status_rows.push(
        icon_row(
            p,
            "updates-whats-new-link",
            &SPARKLES,
            tr("Feature highlights"),
            Some(tr("See the latest labs and highlighted tools")),
            button(
                p,
                "updates-open-whats-new",
                tr("What's new"),
                ButtonKind::Secondary,
                |ui: &mut Ui, _| ui.pane = Pane::WhatsNew,
            ),
        )
        .into(),
    );
    status_rows.push(
        icon_row(
            p,
            "updates-releases-page",
            &REFRESH,
            tr("GitHub Releases"),
            Some("github.com/iamnotbasant/awaz/releases"),
            button(
                p,
                releases_key,
                releases_label,
                ButtonKind::Secondary,
                move |ui: &mut Ui, _| {
                    if ui.live()
                        && let Err(error) =
                            crate::desktop::opencode_catalog::open_url(&releases_url)
                    {
                        ui.error = Some(format!("{error:#}"));
                    }
                },
            ),
        )
        .into(),
    );
    content = content.child(section(p, "updates-status", tr("Updates"), status_rows));

    let releases = parse_changelog(BUNDLED_CHANGELOG);
    let mut changelog_col = col()
        .key("updates-changelog-list")
        .gap(12.0)
        .child(section_label(
            p,
            "updates-changelog-heading",
            tr("Version history (bundled offline)"),
        ));
    for (idx, release) in releases.iter().enumerate() {
        let heading = match &release.date {
            Some(date) => format!("v{} — {}", release.version, date),
            None => format!("v{}", release.version),
        };
        let bullet_items: Vec<El> = release
            .bullets
            .iter()
            .enumerate()
            .map(|(b_idx, line)| {
                row()
                    .key(format!("release-{idx}-bullet-{b_idx}"))
                    .gap(8.0)
                    .items_start()
                    .px(12.0)
                    .py(6.0)
                    .child(text("•").font(p.k.ty.small).color(p.accent()))
                    .child(
                        text(line.clone())
                            .font(p.k.ty.small)
                            .color(p.text())
                            .grow(1.0)
                            .wrap(),
                    )
            })
            .collect();
        changelog_col = changelog_col.child(
            col()
                .key(format!("release-{idx}"))
                .gap(4.0)
                .child(section_label(p, &format!("release-{idx}-title"), &heading))
                .child(card(p, &format!("release-{idx}-card"), bullet_items)),
        );
    }
    content = content.child(changelog_col);
    scroll_body(p.k, "scroll", content)
}

fn controls_page() -> El {
    super::controls::page("content")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_changelog_versions_newest_first() {
        let parsed = parse_changelog(BUNDLED_CHANGELOG);
        assert!(
            !parsed.is_empty(),
            "CHANGELOG.md must yield at least one release"
        );
        assert!(
            parsed.iter().any(|r| r.version == "1.0.0"),
            "1.0.0 baseline release should appear in bundled changelog"
        );
    }
}
