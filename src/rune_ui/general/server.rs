//! State, Credential Manager persistence, and live probe workers for the
//! Models and AI Cleanup panes. Secret keys never touch `settings.json`;
//! they live in Windows Credential Manager and in-memory `Zeroizing` caches.

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use rune::TextEdit;

use super::*;
use crate::app_settings::AppSettings;
use crate::server_transcription::{CredentialSlot, load_credentials, save_credential};

/// How long after the last keystroke a changed key is written to Windows
/// Credential Manager, matching the settings draft delay.
const KEY_SAVE_DELAY: Duration = Duration::from_millis(250);
const COPIED_FEEDBACK_DURATION: Duration = Duration::from_millis(1_500);

/// A connection check's outcome: `"Connected"` or the exact user-facing error.
pub(in crate::rune_ui) type CheckOutcome = Result<String, String>;

/// Live session-only probe status for a model card's dot (never persisted).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(in crate::rune_ui) enum ProbeDot {
    #[default]
    Unchecked,
    Ok,
    Failed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::rune_ui) enum ModelCard {
    Local,
    Server,
    Groq,
    Gemini,
    Whisper,
}

/// The Server, Groq, and AI Cleanup panes' fields and background workers.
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
    /// Server (`GET /v1/status`) check in flight or outcome.
    pub(in crate::rune_ui) check: CheckState,
    /// Groq (`GET /openai/v1/models`) check in flight or outcome.
    pub(in crate::rune_ui) groq_check: CheckState,
    /// Gemini (`GET /v1beta/models/gemini-2.5-flash`) check in flight or outcome.
    pub(in crate::rune_ui) gemini_check: CheckState,
    /// Live session-only status dots (never persisted across restarts).
    pub(in crate::rune_ui) local_probe: ProbeDot,
    pub(in crate::rune_ui) server_probe: ProbeDot,
    pub(in crate::rune_ui) groq_probe: ProbeDot,
    pub(in crate::rune_ui) gemini_probe: ProbeDot,
    pub(in crate::rune_ui) server_probed_once: bool,
    pub(in crate::rune_ui) groq_probed_once: bool,
    pub(in crate::rune_ui) gemini_probed_once: bool,
    /// Which model card is currently expanded for editing in Models.
    pub(in crate::rune_ui) expanded: Option<ModelCard>,
    /// Which field's Copy icon recently showed a check mark.
    pub(in crate::rune_ui) copied: Option<(&'static str, Instant)>,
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
            groq_check: CheckState::Idle,
            gemini_check: CheckState::Idle,
            local_probe: ProbeDot::Unchecked,
            server_probe: ProbeDot::Unchecked,
            groq_probe: ProbeDot::Unchecked,
            gemini_probe: ProbeDot::Unchecked,
            server_probed_once: false,
            groq_probed_once: false,
            gemini_probed_once: false,
            expanded: None,
            copied: None,
            address_dirty: false,
        }
    }

    pub(in crate::rune_ui) fn matches_saved(&self, saved: &str) -> bool {
        self.address.text == saved
    }

    pub(in crate::rune_ui) fn project_address(&self) -> String {
        self.address.text.clone()
    }

    pub(in crate::rune_ui) fn address_dirty(&self) -> bool {
        self.address_dirty
    }

    pub(in crate::rune_ui) fn committed(&mut self) {
        self.address_dirty = false;
    }

    pub(in crate::rune_ui) fn rebase_address(&mut self, saved: &str) {
        self.address = TextEdit::new(saved.to_owned());
        self.address_dirty = false;
    }

    pub(in crate::rune_ui) fn checking(&self) -> bool {
        matches!(self.check, CheckState::Checking(_))
            || matches!(self.groq_check, CheckState::Checking(_))
            || matches!(self.gemini_check, CheckState::Checking(_))
    }

    pub(in crate::rune_ui) fn mark_copied(&mut self, key: &'static str) {
        self.copied = Some((key, Instant::now()));
    }

    pub(in crate::rune_ui) fn is_copied(&self, key: &'static str) -> bool {
        self.copied
            .is_some_and(|(k, at)| k == key && at.elapsed() < COPIED_FEEDBACK_DURATION)
    }
}

/// Writes changed keys now (leaving the pane or quitting), ignoring the
/// pause delay. False when a save failed, with `ui.error` saying why.
pub(in crate::rune_ui) fn flush_keys(ui: &mut Ui) -> bool {
    ui.server.keys_since = None;
    save_changed_keys(ui).1
}

/// Checks whether the selected local speech model file exists and is ready.
pub(in crate::rune_ui) fn probe_local(ui: &mut Ui) {
    let ready = ui.picker.selected_ready(&ui.settings);
    ui.server.local_probe = if ready {
        ProbeDot::Ok
    } else {
        ProbeDot::Failed
    };
}

/// Asks `GET /v1/status` with the typed address and access key on a worker
/// thread, so the UI never blocks on the network.
pub(in crate::rune_ui) fn start_server_check(ui: &mut Ui) {
    ui.server.server_probed_once = true;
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
            ui.server.server_probe = ProbeDot::Failed;
            ui.server.check =
                CheckState::Done(Err("Could not start the connection check.".to_owned()));
        }
    }
}

/// Asks `GET https://api.groq.com/openai/v1/models` with the typed Groq key
/// on a worker thread.
pub(in crate::rune_ui) fn start_groq_check(ui: &mut Ui) {
    ui.server.groq_probed_once = true;
    let api_key = ui.server.groq_api_key.text.clone();
    let (tx, rx) = channel();
    match std::thread::Builder::new()
        .name("awaz-groq-check".to_owned())
        .spawn(move || {
            let _ = tx.send(crate::groq_transcription::check_connection(&api_key));
        }) {
        Ok(_) => ui.server.groq_check = CheckState::Checking(rx),
        Err(_) => {
            ui.server.groq_probe = ProbeDot::Failed;
            ui.server.groq_check =
                CheckState::Done(Err("Could not start the connection check.".to_owned()));
        }
    }
}

/// Asks `GET /v1beta/models/gemini-2.5-flash` with the typed Gemini key on a
/// worker thread.
pub(in crate::rune_ui) fn start_gemini_check(ui: &mut Ui) {
    ui.server.gemini_probed_once = true;
    let api_key = ui.server.gemini_api_key.text.clone();
    let (tx, rx) = channel();
    match std::thread::Builder::new()
        .name("awaz-gemini-check".to_owned())
        .spawn(move || {
            let _ = tx.send(crate::gemini_transcription::check_connection(&api_key));
        }) {
        Ok(_) => ui.server.gemini_check = CheckState::Checking(rx),
        Err(_) => {
            ui.server.gemini_probe = ProbeDot::Failed;
            ui.server.gemini_check =
                CheckState::Done(Err("Could not start the connection check.".to_owned()));
        }
    }
}

fn poll_check(state: &mut CheckState, dot: &mut ProbeDot) -> bool {
    let CheckState::Checking(rx) = state else {
        return false;
    };
    match rx.try_recv() {
        Ok(outcome) => {
            *dot = if outcome.is_ok() {
                ProbeDot::Ok
            } else {
                ProbeDot::Failed
            };
            *state = CheckState::Done(outcome);
            true
        }
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            *dot = ProbeDot::Failed;
            *state = CheckState::Done(Err(
                "The connection check ended before answering.".to_owned()
            ));
            true
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => false,
    }
}

/// One-time migration: a saved Gemini key with cleanup Off means the user
/// already set Gemini up once, so select it as the cleanup provider. Runs
/// once (`cleanup_auto_select_done`) so turning cleanup Off afterwards stays
/// Off. Cleanup itself stays disabled until the user flips its toggle.
fn maybe_auto_select_cleanup_provider(ui: &mut Ui) -> bool {
    if ui.settings.server.cleanup_auto_select_done
        || ui.settings.server.cleanup_provider != crate::app_settings::CleanupProvider::Off
        || ui.server.gemini_api_key.text.trim().is_empty()
    {
        return false;
    }
    ui.update(|settings| {
        settings.server.cleanup_provider = crate::app_settings::CleanupProvider::Gemini;
        settings.server.cleanup_auto_select_done = true;
    })
}

/// Drains finished connection checks, expires copy feedback, and writes
/// changed keys once typing pauses. True when the pane changed what shows.
pub(in crate::rune_ui) fn poll(ui: &mut Ui) -> bool {
    let mut changed = false;
    changed |= maybe_auto_select_cleanup_provider(ui);
    changed |= poll_check(&mut ui.server.check, &mut ui.server.server_probe);
    changed |= poll_check(&mut ui.server.groq_check, &mut ui.server.groq_probe);
    changed |= poll_check(&mut ui.server.gemini_check, &mut ui.server.gemini_probe);
    if let Some((_, at)) = ui.server.copied
        && at.elapsed() >= COPIED_FEEDBACK_DURATION
    {
        ui.server.copied = None;
        changed = true;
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
