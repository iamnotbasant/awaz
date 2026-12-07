#![allow(dead_code)]
//! The sidebar's update UI: surfaces GitHub Release availability banner and
//! release note summary links into `Pane::Updates`.

use super::sidebar::FOOTER_LINE;
use super::*;

const SHOWN: usize = 3;

/// Compact clickable banner in the sidebar footer when a new GitHub Release
/// (`DesktopUpdateStatus::Available`) is available.
pub(super) fn control(ui: &Ui, p: Paint) -> Option<El> {
    let (ver, _url) = super::updates::available_update_info(ui)?;
    let c = &p.k.c;
    let label = tr_fill("{} available — See what's new", &ver);
    Some(
        row()
            .key("sidebar-update-control")
            .h(FOOTER_LINE)
            .px(6.0)
            .mt(4.0)
            .gap(6.0)
            .center_y()
            .radius(p.k.radius.sm)
            .fill(c.layer_01)
            .border(p.hair, p.accent())
            .role("button")
            .label(label.clone())
            .hover(c.hover)
            .press(c.pressed)
            .focusable(true)
            .focus_ring(2.0, -2.0, c.border_focus)
            .on_press(|ui: &mut Ui| {
                ui.labs_open = false;
                ui.pane = Pane::Updates;
            })
            .child(super::controls::status_dot(p.accent()))
            .child(
                text(label)
                    .key("label")
                    .font(p.k.ty.small)
                    .color(p.accent())
                    .truncate(),
            ),
    )
}

/// Optional status chip for active update checks or errors.
pub(super) fn blocked(_ui: &Ui, _p: Paint) -> Option<El> {
    None
}

/// Release notes preview when a release offer carries bullet summaries.
pub(super) fn notes(ui: &Ui, p: Paint) -> Option<El> {
    let view = ui.view.as_ref()?;
    if view.update_status != DesktopUpdateStatus::Available {
        return None;
    }
    list(p, view.update_notes.as_ref()?)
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
