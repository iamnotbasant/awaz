//! General › Server: the remote Awaz server's address and keys, always
//! shown in General so the four Koto fields are one tap away — never behind
//! Labs. The address lives in `settings.json` (saved like any other text
//! field, once typing pauses); the keys live in Windows Credential Manager,
//! never in settings. The Dictation mode picker at the top is the same
//! switch as Labs › Server mode: picking Server sends dictation to the
//! server instead of a local model, and picking Local turns it off.

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use rune::{TextEdit, edit_access};
use rune_kit::TextInput;

use super::*;
use crate::app_settings::{AppSettings, ServerScript};
use crate::labs::Feature;
use crate::rune_ui::controls::{nested, section, setting_row};
use crate::rune_ui::icons::{GLOBE, LANGUAGES, REFRESH, SPARKLES, WAVE};
use crate::server_transcription::{CredentialSlot, load_credentials, save_credential};

/// How long after the last keystroke a changed key is written to Windows
/// Credential Manager, matching the settings draft delay.
const KEY_SAVE_DELAY: Duration = Duration::from_millis(250);

/// A connection check's outcome: the Worker's answer, or the exact
/// user-facing error.
type CheckOutcome = Result<String, String>;

/// The Server pane's fields and background work.
pub(in crate::rune_ui) struct ServerPane {
    pub(in crate::rune_ui) address: TextEdit,
    pub(in crate::rune_ui) access_key: TextEdit,
    pub(in crate::rune_ui) sarvam_api_key: TextEdit,
    pub(in crate::rune_ui) gemini_api_key: TextEdit,
    pub(in crate::rune_ui) groq_api_key: TextEdit,
    /// The key texts as last saved, so only changed keys are rewritten.
    pub(in crate::rune_ui) saved_keys: SavedKeys,
    /// When a key field last changed without being saved.
    pub(in crate::rune_ui) keys_since: Option<Instant>,
    /// A connection check in flight, or its outcome since the last render.
    pub(in crate::rune_ui) check: CheckState,
    /// Whether the address field holds typing the saved settings don't have.
    pub(in crate::rune_ui) address_dirty: bool,
}

#[derive(Default)]
pub(in crate::rune_ui) struct SavedKeys {
    pub(in crate::rune_ui) access_key: String,
    pub(in crate::rune_ui) sarvam_api_key: String,
    pub(in crate::rune_ui) gemini_api_key: String,
    pub(in crate::rune_ui) groq_api_key: String,
}

pub(in crate::rune_ui) enum CheckState {
    Idle,
    Checking(Receiver<CheckOutcome>),
    Done(CheckOutcome),
}

impl ServerPane {
    pub(in crate::rune_ui) fn new(settings: &AppSettings) -> Self {
        let creds = load_credentials();
        Self {
            address: TextEdit::new(settings.server.address.clone()),
            access_key: TextEdit::new(creds.access_key.to_string()),
            sarvam_api_key: TextEdit::new(creds.sarvam_api_key.to_string()),
            gemini_api_key: TextEdit::new(creds.gemini_api_key.to_string()),
            groq_api_key: TextEdit::new(creds.groq_api_key.to_string()),
            saved_keys: SavedKeys {
                access_key: creds.access_key.to_string(),
                sarvam_api_key: creds.sarvam_api_key.to_string(),
                gemini_api_key: creds.gemini_api_key.to_string(),
                groq_api_key: creds.groq_api_key.to_string(),
            },
            keys_since: None,
            check: CheckState::Idle,
            address_dirty: false,
        }
    }

    /// Whether the address field differs from the saved address.
    pub(in crate::rune_ui) fn matches_saved(&self, saved: &str) -> bool {
        self.address.text == saved
    }

    /// The address field's current text, for the settings draft.
    pub(in crate::rune_ui) fn project_address(&self) -> String {
        self.address.text.clone()
    }

    /// Whether the address field holds unsaved typing.
    pub(in crate::rune_ui) fn address_dirty(&self) -> bool {
        self.address_dirty
    }

    /// A settings save took the address: the field is clean again.
    pub(in crate::rune_ui) fn committed(&mut self) {
        self.address_dirty = false;
    }

    /// An external save changed the address: rebase the field, dropping a
    /// stale draft.
    pub(in crate::rune_ui) fn rebase_address(&mut self, saved: &str) {
        self.address = TextEdit::new(saved.to_owned());
        self.address_dirty = false;
    }

    /// Whether a connection check is running, so the window keeps its fast
    /// tick until the answer arrives.
    pub(in crate::rune_ui) fn checking(&self) -> bool {
        matches!(self.check, CheckState::Checking(_))
    }
}

/// Writes changed keys now (leaving the pane or quitting), ignoring the
/// pause delay. False when a save failed, with `ui.error` saying why.
pub(in crate::rune_ui) fn flush_keys(ui: &mut Ui) -> bool {
    ui.server.keys_since = None;
    save_changed_keys(ui).1
}

/// The Server card, always shown in General: the Dictation mode picker
/// first, then the four fields, so Server mode never hides behind Labs.
/// Picking Server is the same switch as Labs › Server mode, so the two
/// stay in sync through the one saved setting.
#[allow(clippy::vec_init_then_push)]
pub(super) fn card(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> Option<El> {
    let mut rows = Vec::<CardRow>::new();
    rows.push(mode_row(ui, p, layer).into());
    rows.push(address_row(ui, p).into());
    rows.push(
        key_row(
            ui,
            p,
            "server-access-key",
            tr("Access key"),
            &ui.server.access_key,
            |ui| &mut ui.server.access_key,
        )
        .into(),
    );
    rows.push(
        key_row(
            ui,
            p,
            "server-sarvam-key",
            tr("Sarvam API key"),
            &ui.server.sarvam_api_key,
            |ui| &mut ui.server.sarvam_api_key,
        )
        .into(),
    );
    rows.push(
        key_row(
            ui,
            p,
            "server-gemini-key",
            tr("Gemini API key (optional)"),
            &ui.server.gemini_api_key,
            |ui| &mut ui.server.gemini_api_key,
        )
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
    rows.push(script_row(ui, p, layer).into());
    rows.push(tidy_row(ui, p).into());
    rows.push(check_row(ui, p).into());
    Some(section(p, "server", tr("Server"), rows))
}

/// Local or Server (online): where dictation runs. The same switch as
/// Labs › Server mode, so picking here flips that toggle too, and the
/// transcription engine follows the one saved setting.
fn mode_row(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    icon_row(
        p,
        "dictation-mode",
        &WAVE,
        tr("Dictation mode"),
        None,
        pick_select(
            ui,
            p,
            "dictation-mode",
            tr("Dictation mode"),
            vec![tr("Local"), tr("Server")],
            usize::from(Feature::ServerMode.on(&ui.settings)),
            |ui: &mut Ui, index: usize| {
                ui.update(|settings| Feature::ServerMode.set(settings, index == 1));
            },
            layer,
        ),
    )
}

fn address_row(ui: &Ui, p: Paint) -> El {
    icon_row(
        p,
        "server-address",
        &GLOBE,
        tr("Server address"),
        None,
        TextInput::new(&ui.server.address)
            .label(tr("Server address"))
            .placeholder("https://…")
            .width(Some(320.0))
            .on_edit(edit_access(|ui: &mut Ui| {
                ui.server.address_dirty = true;
                &mut ui.server.address
            }))
            .build(p.k)
            .key("server-address-field"),
    )
}

/// A key field, nested under the address row: the secret is masked, and a
/// change is written to Windows Credential Manager once typing pauses.
fn key_row(
    _ui: &Ui,
    p: Paint,
    key: &'static str,
    label: &'static str,
    field: &TextEdit,
    access: fn(&mut Ui) -> &mut TextEdit,
) -> El {
    nested(setting_row(
        p,
        key,
        label,
        None,
        TextInput::new(field)
            .label(label)
            .width(Some(320.0))
            .secure()
            .on_edit(edit_access(move |ui: &mut Ui| {
                ui.server.keys_since = Some(Instant::now());
                access(ui)
            }))
            .build(p.k)
            .key(format!("{key}-field")),
    ))
}

fn script_row(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    icon_row(
        p,
        "server-script",
        &LANGUAGES,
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
                ui.update(|settings| settings.server.script = ServerScript::from_index(index));
            },
            layer,
        ),
    )
}

fn tidy_row(ui: &Ui, p: Paint) -> El {
    icon_toggle_row(
        p,
        "server-tidy",
        &SPARKLES,
        tr("Tidy with Gemini"),
        None,
        ui.settings.server.tidy_with_gemini,
        |ui: &mut Ui| {
            ui.update(|settings| {
                settings.server.tidy_with_gemini = !settings.server.tidy_with_gemini;
            });
        },
    )
}

fn check_row(ui: &Ui, p: Paint) -> El {
    let (description, color) = match &ui.server.check {
        CheckState::Idle => (None, p.muted()),
        CheckState::Checking(_) => (Some(tr("Checking…").to_string()), p.muted()),
        CheckState::Done(Ok(_)) => (Some(tr("Connected").to_string()), p.muted()),
        CheckState::Done(Err(error)) => (Some(error.clone()), p.danger()),
    };
    icon_described_row(
        p,
        "server-check",
        &REFRESH,
        tr("Connection"),
        description.map(|copy| (copy, color)),
        button(
            p,
            "server-check-button",
            tr("Check connection"),
            ButtonKind::Secondary,
            |ui: &mut Ui, _: &mut Tx| start_check(ui),
        ),
    )
}

/// Asks `GET /v1/status` with the typed address and access key on a worker
/// thread, so the UI never blocks on the network.
fn start_check(ui: &mut Ui) {
    let address = ui.server.address.text.clone();
    let access_key = ui.server.access_key.text.clone();
    let (tx, rx) = channel();
    match std::thread::Builder::new()
        .name("awaz-server-check".to_owned())
        .spawn(move || {
            let _ = tx.send(crate::server_transcription::check_connection(
                &address,
                &access_key,
            ));
        }) {
        Ok(_) => ui.server.check = CheckState::Checking(rx),
        Err(_) => {
            ui.server.check =
                CheckState::Done(Err("Could not start the connection check.".to_owned()));
        }
    }
}

/// Drains a finished connection check and writes changed keys once typing
/// pauses. True when the pane changed what the window shows.
pub(in crate::rune_ui) fn poll(ui: &mut Ui) -> bool {
    let mut changed = false;
    if let CheckState::Checking(rx) = &ui.server.check {
        match rx.try_recv() {
            Ok(outcome) => {
                ui.server.check = CheckState::Done(outcome);
                changed = true;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                ui.server.check = CheckState::Done(Err(
                    "The connection check ended before answering.".to_owned(),
                ));
                changed = true;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }
    if let Some(since) = ui.server.keys_since
        && Instant::now().duration_since(since) >= KEY_SAVE_DELAY
    {
        ui.server.keys_since = None;
        changed |= save_changed_keys(ui).0;
    }
    changed
}

/// Writes every changed key to Windows Credential Manager. Returns
/// (changed, ok): whether a key was saved or an error shown, and whether
/// every save succeeded.
fn save_changed_keys(ui: &mut Ui) -> (bool, bool) {
    let mut changed = false;
    let mut ok = true;
    for (slot, current, saved) in [
        (
            CredentialSlot::AccessKey,
            ui.server.access_key.text.clone(),
            ui.server.saved_keys.access_key.clone(),
        ),
        (
            CredentialSlot::SarvamApiKey,
            ui.server.sarvam_api_key.text.clone(),
            ui.server.saved_keys.sarvam_api_key.clone(),
        ),
        (
            CredentialSlot::GeminiApiKey,
            ui.server.gemini_api_key.text.clone(),
            ui.server.saved_keys.gemini_api_key.clone(),
        ),
        (
            CredentialSlot::GroqApiKey,
            ui.server.groq_api_key.text.clone(),
            ui.server.saved_keys.groq_api_key.clone(),
        ),
    ] {
        if current == saved {
            continue;
        }
        match save_credential(slot, &current) {
            Ok(()) => {
                match slot {
                    CredentialSlot::AccessKey => ui.server.saved_keys.access_key = current,
                    CredentialSlot::SarvamApiKey => ui.server.saved_keys.sarvam_api_key = current,
                    CredentialSlot::GeminiApiKey => ui.server.saved_keys.gemini_api_key = current,
                    CredentialSlot::GroqApiKey => ui.server.saved_keys.groq_api_key = current,
                }
                changed = true;
            }
            Err(error) => {
                ui.error = Some(error);
                changed = true;
                ok = false;
            }
        }
    }
    (changed, ok)
}
