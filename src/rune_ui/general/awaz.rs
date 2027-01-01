//! Awaz's own General rows: the floating mic toggle and the silence
//! auto-stop pick. They live here, not in `general.rs`, so that file stays
//! under the code-shape ceiling.

use rune::El;

use crate::app_settings::SilenceAutoStop;
use crate::desktop::i18n::tr;
use crate::rune_ui::Ui;
use crate::rune_ui::controls::{CardRow, Paint, icon_toggle_row};
use crate::rune_ui::icons::{MIC, TIMER};

use super::pick_row;

/// Dictation › Silence auto-stop: OFF/3s/5s/10s, default OFF.
pub(super) fn silence_auto_stop_row(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> CardRow {
    let silences = SilenceAutoStop::ALL;
    pick_row(
        ui,
        p,
        "silence-auto-stop",
        &TIMER,
        tr("Silence auto-stop"),
        silences.iter().map(|silence| tr(silence.label())).collect(),
        silences
            .iter()
            .position(|silence| *silence == ui.settings.silence_auto_stop)
            .unwrap_or(0),
        |ui, index| {
            let silence = SilenceAutoStop::ALL[index];
            if ui.settings.silence_auto_stop != silence {
                ui.update(|settings| settings.silence_auto_stop = silence);
            }
        },
        layer,
    )
}

/// Output › Floating mic: the always-on-top mic button over every app.
pub(super) fn floating_mic_row(ui: &Ui, p: Paint) -> CardRow {
    icon_toggle_row(
        p,
        "floating-mic",
        &MIC,
        tr("Floating mic"),
        tr("A small mic button over every app: tap it to dictate, drag it anywhere"),
        ui.settings.floating_mic_hud,
        |ui: &mut Ui| {
            let enabled = !ui.settings.floating_mic_hud;
            ui.update(|settings| settings.floating_mic_hud = enabled);
        },
    )
    .into()
}
