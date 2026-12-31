//! State, Credential Manager persistence, and live probe workers for the
//! Models and AI Cleanup panes. Secret keys never touch `settings.json`;
//! they live in Windows Credential Manager and in-memory `Zeroizing` caches.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use rune::TextEdit;

use super::*;
use crate::app_settings::{AppSettings, ConnectorKind, CustomConnector};
use crate::custom_transcription::ConnectorSnapshot;
use crate::server_transcription::{
    CredentialSlot, load_credentials, read_custom_key, save_credential,
};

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
    Offline,
    Server,
    Groq,
    Gemini,
    GeminiLive,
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
    /// Gemini (`GET /v1beta/models/gemini-transcribe-1`) check in flight or outcome.
    pub(in crate::rune_ui) gemini_check: CheckState,
    /// Gemini 4 Live WebSocket (`BidiGenerateContent`) check in flight or outcome.
    pub(in crate::rune_ui) gemini_live_check: CheckState,
    /// Live session-only status dots (never persisted across restarts).
    pub(in crate::rune_ui) local_probe: ProbeDot,
    pub(in crate::rune_ui) server_probe: ProbeDot,
    pub(in crate::rune_ui) groq_probe: ProbeDot,
    pub(in crate::rune_ui) gemini_probe: ProbeDot,
    pub(in crate::rune_ui) gemini_live_probe: ProbeDot,
    pub(in crate::rune_ui) server_probed_once: bool,
    pub(in crate::rune_ui) groq_probed_once: bool,
    pub(in crate::rune_ui) gemini_probed_once: bool,
    pub(in crate::rune_ui) gemini_live_probed_once: bool,
    /// Which model card is currently expanded for editing in Models.
    pub(in crate::rune_ui) expanded: Option<ModelCard>,
    /// Built-in added card (Groq/Gemini/Whisper) whose Delete button is armed.
    pub(in crate::rune_ui) builtin_delete_armed: Option<ModelCard>,
    /// Live session-only probe status for custom connectors, by id.
    pub(in crate::rune_ui) custom_checks: HashMap<String, CheckState>,
    pub(in crate::rune_ui) custom_probes: HashMap<String, ProbeDot>,
    pub(in crate::rune_ui) custom_probed_once: HashSet<String>,
    /// The Add/Edit custom connector sheet's draft, while it is open.
    pub(in crate::rune_ui) custom_builder: Option<CustomBuilder>,
    /// The custom connector card currently expanded for editing in Models.
    pub(in crate::rune_ui) custom_expanded: Option<String>,
    /// The custom connector id whose Delete button is armed (second tap deletes).
    pub(in crate::rune_ui) custom_delete_armed: Option<String>,
    /// Which field's Copy icon recently showed a check mark.
    pub(in crate::rune_ui) copied: Option<(&'static str, Instant)>,
    /// Whether the address field holds typing the saved settings don't have.
    pub(in crate::rune_ui) address_dirty: bool,
    /// The AI Cleanup prompt editor's text: the saved edited prompt, or the
    /// built-in default while none is saved.
    pub(in crate::rune_ui) cleanup_prompt: TextEdit,
    /// Whether the cleanup prompt field holds typing the saved settings
    /// don't have.
    pub(in crate::rune_ui) cleanup_prompt_dirty: bool,
    /// Offline TinyASR Hindi model download state and fixture override.
    pub(in crate::rune_ui) offline_download: super::super::offline_model::OfflineDownloadState,
    pub(in crate::rune_ui) offline_installed: Option<bool>,
    pub(in crate::rune_ui) offline_delete_armed: bool,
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
            gemini_live_check: CheckState::Idle,
            local_probe: ProbeDot::Unchecked,
            server_probe: ProbeDot::Unchecked,
            groq_probe: ProbeDot::Unchecked,
            gemini_probe: ProbeDot::Unchecked,
            gemini_live_probe: ProbeDot::Unchecked,
            server_probed_once: false,
            groq_probed_once: false,
            gemini_probed_once: false,
            gemini_live_probed_once: false,
            expanded: None,
            builtin_delete_armed: None,
            custom_checks: HashMap::new(),
            custom_probes: HashMap::new(),
            custom_probed_once: HashSet::new(),
            custom_builder: None,
            custom_expanded: None,
            custom_delete_armed: None,
            copied: None,
            address_dirty: false,
            cleanup_prompt: TextEdit::new(
                settings.server.cleanup_prompt.clone().unwrap_or_else(|| {
                    crate::custom_transcription::CLEANUP_SYSTEM_PROMPT.to_owned()
                }),
            ),
            cleanup_prompt_dirty: false,
            offline_download: super::super::offline_model::OfflineDownloadState::Idle,
            offline_installed: None,
            offline_delete_armed: false,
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
        self.cleanup_prompt_dirty = false;
    }

    /// The edited cleanup prompt this field holds: `None` while it shows
    /// the built-in default (or nothing), so saving it restores the
    /// default instead of storing a copy of it.
    pub(in crate::rune_ui) fn project_cleanup_prompt(&self) -> Option<String> {
        let text = self.cleanup_prompt.text.trim().to_owned();
        if text.is_empty() || text == crate::custom_transcription::CLEANUP_SYSTEM_PROMPT {
            None
        } else {
            Some(text)
        }
    }

    pub(in crate::rune_ui) fn matches_saved_cleanup_prompt(&self, saved: &Option<String>) -> bool {
        &self.project_cleanup_prompt() == saved
    }

    pub(in crate::rune_ui) fn cleanup_prompt_dirty(&self) -> bool {
        self.cleanup_prompt_dirty
    }

    pub(in crate::rune_ui) fn rebase_cleanup_prompt(&mut self, effective: &str) {
        self.cleanup_prompt = TextEdit::new(effective.to_owned());
        self.cleanup_prompt_dirty = false;
    }

    /// Projects the prompt field into a candidate settings when it holds
    /// typing the saved settings don't have.
    pub(in crate::rune_ui) fn project_cleanup_prompt_if_dirty(
        &self,
        check_all: bool,
        saved: &Option<String>,
        candidate: &mut crate::app_settings::ServerSettings,
    ) {
        if (check_all || self.cleanup_prompt_dirty()) && !self.matches_saved_cleanup_prompt(saved) {
            candidate.cleanup_prompt = self.project_cleanup_prompt();
        }
    }

    /// Follows the saved prompt text after an external save, like the
    /// address does: only a saved text that actually changed resets the
    /// field, so an external save leaves its focus and caret alone.
    pub(in crate::rune_ui) fn follow_saved_cleanup_prompt(
        &mut self,
        service: &crate::app_settings::ServerSettings,
        saved: &crate::app_settings::ServerSettings,
    ) {
        if !self.cleanup_prompt_dirty() && service.cleanup_prompt != saved.cleanup_prompt {
            let effective = service
                .cleanup_prompt
                .clone()
                .unwrap_or_else(|| crate::custom_transcription::CLEANUP_SYSTEM_PROMPT.to_owned());
            self.rebase_cleanup_prompt(&effective);
        }
    }

    pub(in crate::rune_ui) fn rebase_address(&mut self, saved: &str) {
        self.address = TextEdit::new(saved.to_owned());
        self.address_dirty = false;
    }

    pub(in crate::rune_ui) fn checking(&self) -> bool {
        matches!(self.check, CheckState::Checking(_))
            || matches!(self.groq_check, CheckState::Checking(_))
            || matches!(self.gemini_check, CheckState::Checking(_))
            || matches!(self.gemini_live_check, CheckState::Checking(_))
            || self
                .custom_checks
                .values()
                .any(|state| matches!(state, CheckState::Checking(_)))
            || self
                .custom_builder
                .as_ref()
                .is_some_and(|builder| matches!(builder.test, CheckState::Checking(_)))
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

/// Asks `GET /v1beta/models/gemini-transcribe-1` with the typed Gemini key on a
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

/// Probes the Gemini 4 Live WebSocket (`BidiGenerateContent`) with the shared
/// Gemini key on a worker thread.
pub(in crate::rune_ui) fn start_gemini_live_check(ui: &mut Ui) {
    ui.server.gemini_live_probed_once = true;
    let api_key = ui.server.gemini_api_key.text.clone();
    let (tx, rx) = channel();
    match std::thread::Builder::new()
        .name("awaz-gemini-live-check".to_owned())
        .spawn(move || {
            let _ = tx.send(crate::gemini_live_transcription::check_connection(&api_key));
        }) {
        Ok(_) => ui.server.gemini_live_check = CheckState::Checking(rx),
        Err(_) => {
            ui.server.gemini_live_probe = ProbeDot::Failed;
            ui.server.gemini_live_check =
                CheckState::Done(Err("Could not start the connection check.".to_owned()));
        }
    }
}

/// The Add/Edit custom connector sheet's draft: an unsaved connector plus
/// its API key field and Test connection state. Nothing here is persisted
/// until Save.
pub(in crate::rune_ui) struct CustomBuilder {
    pub(in crate::rune_ui) id: Option<String>,
    pub(in crate::rune_ui) name: TextEdit,
    pub(in crate::rune_ui) kind: ConnectorKind,
    pub(in crate::rune_ui) base_url: TextEdit,
    pub(in crate::rune_ui) api_key: TextEdit,
    pub(in crate::rune_ui) model: TextEdit,
    pub(in crate::rune_ui) error: Option<String>,
    pub(in crate::rune_ui) test: CheckState,
    pub(in crate::rune_ui) test_probe: ProbeDot,
}

impl CustomBuilder {
    pub(in crate::rune_ui) fn new() -> Self {
        Self {
            id: None,
            name: TextEdit::new(String::new()),
            kind: ConnectorKind::Transcription,
            base_url: TextEdit::new(String::new()),
            api_key: TextEdit::new(String::new()),
            model: TextEdit::new(String::new()),
            error: None,
            test: CheckState::Idle,
            test_probe: ProbeDot::Unchecked,
        }
    }

    pub(in crate::rune_ui) fn edit(connector: &CustomConnector) -> Self {
        Self {
            id: Some(connector.id.clone()),
            name: TextEdit::new(connector.name.clone()),
            kind: connector.kind,
            base_url: TextEdit::new(connector.base_url.clone()),
            api_key: TextEdit::new(read_custom_key(&connector.id).to_string()),
            model: TextEdit::new(connector.model.clone()),
            error: None,
            test: CheckState::Idle,
            test_probe: ProbeDot::Unchecked,
        }
    }

    pub(in crate::rune_ui) fn snapshot(&self) -> ConnectorSnapshot {
        ConnectorSnapshot {
            kind: self.kind,
            base_url: self.base_url.text.trim().to_owned(),
            model: self.model.text.trim().to_owned(),
        }
    }
}

/// Asks `GET {base}/models` (or a tiny chat call for cleanup-only
/// connectors) with a saved connector's key on a worker thread.
pub(in crate::rune_ui) fn start_custom_check(ui: &mut Ui, id: &str) {
    let Some(connector) = ui.settings.custom_connector(id).cloned() else {
        return;
    };
    ui.server.custom_probed_once.insert(id.to_owned());
    let (tx, rx) = channel();
    match std::thread::Builder::new()
        .name("awaz-custom-check".to_owned())
        .spawn(move || {
            let _ = tx.send(crate::custom_transcription::check_connection(&connector));
        }) {
        Ok(_) => {
            ui.server
                .custom_checks
                .insert(id.to_owned(), CheckState::Checking(rx));
        }
        Err(_) => {
            ui.server
                .custom_probes
                .insert(id.to_owned(), ProbeDot::Failed);
            ui.server.custom_checks.insert(
                id.to_owned(),
                CheckState::Done(Err("Could not start the connection check.".to_owned())),
            );
        }
    }
}

/// Asks the draft connector's endpoint with the typed base URL and key on a
/// worker thread, so the builder never blocks on the network.
pub(in crate::rune_ui) fn start_builder_check(ui: &mut Ui) {
    let Some(builder) = ui.server.custom_builder.as_mut() else {
        return;
    };
    let snapshot = builder.snapshot();
    let api_key = builder.api_key.text.clone();
    let (tx, rx) = channel();
    match std::thread::Builder::new()
        .name("awaz-custom-check".to_owned())
        .spawn(move || {
            let _ = tx.send(crate::custom_transcription::check_connection_snapshot(
                &snapshot, &api_key,
            ));
        }) {
        Ok(_) => {
            builder.test = CheckState::Checking(rx);
        }
        Err(_) => {
            builder.test_probe = ProbeDot::Failed;
            builder.test =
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
    changed |= poll_check(
        &mut ui.server.gemini_live_check,
        &mut ui.server.gemini_live_probe,
    );
    for (id, state) in ui.server.custom_checks.iter_mut() {
        let dot = ui.server.custom_probes.entry(id.clone()).or_default();
        changed |= poll_check(state, dot);
    }
    if let Some(builder) = ui.server.custom_builder.as_mut() {
        changed |= poll_check(&mut builder.test, &mut builder.test_probe);
    }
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
