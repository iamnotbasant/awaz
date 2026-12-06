//! Transcribe again's workers: one entry's saved recording transcribed
//! again, either with a chosen local model or, for a failed Server entry,
//! against the Awaz server. Each run happens on a worker thread; the pane
//! picks the answer up and Replace swaps it into the entry.

use std::sync::mpsc::channel;

use super::{Again, Ui};
use crate::transcription::models::TranscriptionModelId;

/// Runs the pending model with its chosen language.
pub(super) fn transcribe_pending(ui: &mut Ui) {
    if let Some(pending) = ui.history.pending.take() {
        transcribe_again(
            ui,
            pending.id,
            pending.model,
            &pending.name,
            Some(&pending.language),
        );
    }
}

/// Starts transcribing entry `id`'s recording again with `model`, in
/// `language` for this run only, or the model's usual language.
pub(super) fn transcribe_again(
    ui: &mut Ui,
    id: u64,
    model: TranscriptionModelId,
    name: &str,
    language: Option<&str>,
) {
    ui.open = None;
    if ui
        .history
        .again
        .as_ref()
        .is_some_and(|again| again.worker.is_some())
    {
        return;
    }
    let Some(path) = ui
        .history
        .store
        .as_ref()
        .and_then(|store| store.recording_path(id))
    else {
        return;
    };
    let mut selection = ui.settings.transcription_for_model(model);
    if let Some(language) = language {
        selection.language = language.into();
    }
    let (sender, receiver) = channel();
    let waker = ui.modes.waker.clone();
    let started = std::thread::Builder::new()
        .name("hex-transcribe-again".into())
        .spawn(move || {
            let _ = sender.send(crate::history::recordings::retranscribe(&path, selection));
            if let Some(waker) = &waker {
                waker();
            }
        });
    ui.history.again = Some(Again {
        id,
        model: name.into(),
        language: language
            .filter(|language| *language != crate::transcription::models::AUTO_LANGUAGE)
            .map(str::to_owned),
        worker: started.is_ok().then_some(receiver),
        result: started.err().map(|error| Err(error.to_string())),
        copied: false,
    });
}

/// Labs › Server mode: retries a failed Server entry's recording against
/// the Awaz server, with no model choice — the server is the model. The
/// language is the one dictation runs in, the same value the live path
/// sends. Replace turns the entry back into a normal dictation.
pub(super) fn transcribe_again_server(ui: &mut Ui, id: u64) {
    ui.open = None;
    if ui
        .history
        .again
        .as_ref()
        .is_some_and(|again| again.worker.is_some())
    {
        return;
    }
    let Some(path) = ui
        .history
        .store
        .as_ref()
        .and_then(|store| store.recording_path(id))
    else {
        return;
    };
    let language = ui.settings.transcription.language.clone();
    let (sender, receiver) = channel();
    let waker = ui.modes.waker.clone();
    let value = language.clone();
    let started = std::thread::Builder::new()
        .name("awaz-transcribe-again-server".into())
        .spawn(move || {
            let _ = sender.send(crate::history::recordings::retranscribe_server(
                &path, &value,
            ));
            if let Some(waker) = &waker {
                waker();
            }
        });
    ui.history.again = Some(Again {
        id,
        model: crate::server_transcription::remote_model_label()
            .unwrap_or_else(|| crate::server_transcription::MODEL_LABEL.into()),
        language: (language != crate::transcription::models::AUTO_LANGUAGE).then_some(language),
        worker: started.is_ok().then_some(receiver),
        result: started.err().map(|error| Err(error.to_string())),
        copied: false,
    });
}
