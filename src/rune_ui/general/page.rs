//! General's always-visible basics and per-window Advanced fold.
use super::*;
use crate::rune_ui::controls::{icon_row, section, segmented};
use crate::rune_ui::{platform_settings as os, scroll_body};

pub(in crate::rune_ui) fn pane(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let mut content = controls::page("content")
        .children(os::permissions_section(ui, p))
        .children(os::error_section(ui, p));
    if ui.platform.caps.listener_control {
        content = content.child(s::listener_card(ui, p).1);
    }
    if !ui.records_shortcuts() {
        content = content.child(s::desktop_commands(ui, p));
    }
    content = content.child(mode_toggle(ui, p));
    content = content.children(basics(ui, p, layer));
    // Online shows the Server card; Offline hides it, and the toggle above
    // is the same switch as the card's own Dictation mode picker.
    if crate::labs::Feature::ServerMode.on(&ui.settings) {
        if let Some(card) = server::card(ui, p, layer) {
            content = content.child(card);
        }
    }
    content = content.child(advanced_toggle(ui, p, Pane::General));
    if advanced_open(ui, Pane::General) {
        for (key, title, rows) in [
            ("more-dictation", tr("Dictation"), dictation(ui, p, layer)),
            ("output", tr("Output"), output(ui, p, layer)),
            ("application", tr("Application"), application(ui, p, layer)),
        ] {
            if !rows.is_empty() {
                content = content.child(section(p, key, title, rows));
            }
        }
    }
    scroll_body(p.k, "scroll", content)
}

/// The Offline / Online toggle at the top of General: the same switch as
/// Labs › Server mode and the Server card's Dictation mode picker, so all
/// three stay in sync. Offline shows the local system (speech model,
/// downloads); Online shows the Server card. The Server setting itself
/// stays on under the hood: flipping back to Online finds its saved
/// fields untouched.
pub(super) fn mode_toggle(ui: &Ui, p: Paint) -> El {
    let online = crate::labs::Feature::ServerMode.on(&ui.settings);
    let row: CardRow = icon_row(
        p,
        "dictation-mode-toggle-row",
        &WAVE,
        tr("Dictation mode"),
        None,
        segmented(
            p,
            "dictation-mode-toggle-control",
            &[tr("Offline"), tr("Online")],
            usize::from(online),
            |ui: &mut Ui, index: usize| {
                ui.update(|settings| crate::labs::Feature::ServerMode.set(settings, index == 1));
            },
        ),
    )
    .into();
    section(p, "dictation-mode-toggle", tr("Dictation mode"), vec![row])
}

/// Toggle's cancel shortcut. A shortcuts portal would hold its key from
/// every app for as long as Hex runs, so on Wayland it says to bind
/// `hex dictation cancel` in the desktop instead. Its description comes back
/// for search too.
pub(super) fn cancel_rows(ui: &Ui, p: Paint) -> (&'static str, Vec<CardRow>) {
    if matches!(
        ui.shortcuts(),
        Some(crate::desktop::host::DesktopShortcuts::Portal(_))
    ) {
        let description =
            tr("Bind awaz dictation cancel to a key in your desktop's keyboard shortcuts");
        return (
            description,
            vec![
                icon_row(
                    p,
                    "cancel-shortcut",
                    &CIRCLE_X,
                    tr("Cancel"),
                    Some(description),
                    row().key("cancel-shortcut-control"),
                )
                .into(),
            ],
        );
    }
    let description = tr("Discards the recording");
    (
        description,
        shortcut_rows(
            ui,
            p,
            "cancel-shortcut",
            &CIRCLE_X,
            tr("Cancel"),
            ShortcutTarget::Cancel,
            Some(description),
        ),
    )
}
