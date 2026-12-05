#![allow(dead_code)]
//! The sidebar's update UI (disabled in Awaz 1.0.0).

use super::sidebar::FOOTER_LINE;
use super::*;

const SHOWN: usize = 3;

/// In-app updates are disabled in Awaz 1.0.0.
pub(super) fn control(_ui: &Ui, _p: Paint) -> Option<El> {
    None
}

/// In-app updates are disabled in Awaz 1.0.0.
pub(super) fn blocked(_ui: &Ui, _p: Paint) -> Option<El> {
    None
}

/// In-app updates are disabled in Awaz 1.0.0.
pub(super) fn notes(_ui: &Ui, _p: Paint) -> Option<El> {
    None
}

/// The first few changes and the release notes for this staged build.
fn list(p: Paint, notes: &crate::desktop::host::UpdateNotes) -> Option<El> {
    if notes.items.is_empty() {
        return None;
    }
    let c = &p.k.c;
    let url = notes.url.clone();
    let link = row()
        .key("whats-new")
        .h(FOOTER_LINE)
        .px(6.0)
        .center_y()
        .self_start()
        .radius(p.k.radius.sm)
        .role("link")
        .label(tr("Release notes"))
        .hover(c.hover)
        .press(c.pressed)
        .focusable(true)
        .focus_ring(2.0, -2.0, c.border_focus)
        .on_press(move |ui: &mut Ui| {
            if ui.live()
                && let Err(error) = crate::desktop::opencode_catalog::open_url(&url)
            {
                ui.error = Some(format!("{error:#}"));
            }
        })
        .child(
            text(tr("Release notes"))
                .key("label")
                .font(p.k.ty.small)
                .color(c.text_muted)
                .truncate(),
        );
    let items = notes
        .items
        .iter()
        .take(SHOWN)
        .enumerate()
        .map(|(index, item)| {
            text(format!("· {item}"))
                .key(format!("item{index}"))
                .font(p.k.ty.small)
                .color(p.faint())
                .truncate()
                .px(6.0)
        });
    Some(
        col()
            .key("sidebar-update-notes")
            .mt(6.0)
            .gap(2.0)
            .child(link)
            .children(items),
    )
}
