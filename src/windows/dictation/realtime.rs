//! Windows real-time typing coordinator for streaming Server-mode dictations.
//!
//! Spawns a lightweight worker that receives completed pause-segment
//! transcripts from [`crate::server_transcription::streaming`] in arbitrary
//! order, types contiguous deltas into the focused window via `SendInput`
//! only while focus and user input remain untouched, and refines the typed
//! text to the final AI-cleaned transcript at finish.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;

use color_eyre::eyre::Result;

use crate::continuation::InputActivity;
use crate::dictation::realtime_typing::{SegmentStream, StablePrefixTyper, diff_typed_to_final};
use crate::windows::paste::{
    CaptureWindow, WindowsPaster, any_command_modifier_down, is_shell_target_now,
    send_backspaces_and_type, wait_for_typing_modifiers,
};

/// Starts the live Offline TinyASR session plus its realtime-typing handle
/// (when enabled and a target window is known) for one capture.
pub(super) fn start_offline_pair(
    session_id: u64,
    realtime_typing_enabled: bool,
    target_window: Option<CaptureWindow>,
    activity: InputActivity,
) -> (
    Option<crate::offline_transcription::engine::OfflineLiveSession>,
    Option<RealtimeTypingHandle>,
) {
    let offline_session =
        crate::offline_transcription::engine::OfflineLiveSession::start(session_id);
    let realtime_typing = if crate::dictation::realtime_typing::live_typing_starts(
        realtime_typing_enabled,
        target_window.is_some(),
    ) && offline_session.is_some()
    {
        target_window
            .and_then(|target| RealtimeTypingHandle::start_offline(session_id, target, activity))
    } else {
        None
    };
    (offline_session, realtime_typing)
}

/// Starts the online Server-mode realtime-typing handle when enabled and both
/// a pause-chunk session ID and target window are available.
pub(super) fn start_server_if_enabled(
    realtime_typing_enabled: bool,
    session_id: Option<u64>,
    target_window: Option<CaptureWindow>,
    activity: InputActivity,
) -> Option<RealtimeTypingHandle> {
    if !crate::dictation::realtime_typing::live_typing_starts(
        realtime_typing_enabled,
        target_window.is_some(),
    ) {
        return None;
    }
    let (Some(session_id), Some(target_window)) = (session_id, target_window) else {
        return None;
    };
    RealtimeTypingHandle::start(session_id, target_window, activity)
}

pub(super) enum RealtimeFinish {
    /// No segment was typed during recording (e.g. short <7 s clip); run the
    /// normal clipboard paste path.
    FallbackToPaste,
    /// Segments were already typed, then focus changed or user input occurred:
    /// stop without deleting anything and keep final text on the clipboard.
    AbortedCopyOnly,
    /// Typed text was cleanly refined to the final cleaned transcript in place.
    Corrected,
}

enum TypingState {
    Segments(SegmentStream),
    Snapshots(StablePrefixTyper),
}

impl TypingState {
    fn mark_aborted(&mut self) {
        match self {
            Self::Segments(stream) => stream.mark_aborted(),
            Self::Snapshots(typer) => typer.mark_aborted(),
        }
    }

    fn is_aborted(&self) -> bool {
        match self {
            Self::Segments(stream) => stream.is_aborted(),
            Self::Snapshots(typer) => typer.is_aborted(),
        }
    }

    fn typed_text(&self) -> &str {
        match self {
            Self::Segments(stream) => stream.typed_text(),
            Self::Snapshots(typer) => typer.typed_text(),
        }
    }
}

struct SessionInner {
    state: TypingState,
    finished: bool,
    target_window: CaptureWindow,
    initial_revision: u64,
    activity: InputActivity,
}

pub(super) struct RealtimeTypingHandle {
    session_id: u64,
    inner: Arc<Mutex<SessionInner>>,
    consumed: bool,
}

fn is_incremental_focus_intact(
    target_window: CaptureWindow,
    activity: &InputActivity,
    initial_revision: u64,
) -> bool {
    CaptureWindow::read() == Some(target_window)
        && activity.revision() == initial_revision
        && !is_shell_target_now()
        && !any_command_modifier_down()
}

fn is_finish_focus_intact(
    target_window: CaptureWindow,
    activity: &InputActivity,
    initial_revision: u64,
) -> bool {
    CaptureWindow::read() == Some(target_window)
        && activity.revision() == initial_revision
        && !is_shell_target_now()
}

impl RealtimeTypingHandle {
    pub(super) fn start(
        session_id: u64,
        target_window: CaptureWindow,
        activity: InputActivity,
    ) -> Option<Self> {
        if crate::labs::copy_only() || is_shell_target_now() {
            return None;
        }
        let initial_revision = activity.revision();
        if CaptureWindow::read() != Some(target_window) {
            return None;
        }
        let terms =
            crate::server_transcription::bounded_keyterms(crate::dictation::vocabulary::terms());
        let inner = Arc::new(Mutex::new(SessionInner {
            state: TypingState::Segments(SegmentStream::new(terms)),
            finished: false,
            target_window,
            initial_revision,
            activity,
        }));
        let (tx, rx) = mpsc::channel::<(u64, usize, Result<String, String>)>();
        crate::server_transcription::streaming::set_realtime_sink(session_id, tx);
        let thread_inner = inner.clone();
        if thread::Builder::new()
            .name("awaz-realtime-typing".to_owned())
            .spawn(move || run_worker(session_id, rx, thread_inner))
            .is_err()
        {
            crate::server_transcription::streaming::clear_realtime_sink(session_id);
            return None;
        }
        Some(Self {
            session_id,
            inner,
            consumed: false,
        })
    }

    /// Starts real-time typing for a live streaming Offline TinyASR session,
    /// receiving cumulative Roman Hinglish snapshots through the same
    /// focus-change / user-input / shell-target stop rules.
    pub(super) fn start_offline(
        session_id: u64,
        target_window: CaptureWindow,
        activity: InputActivity,
    ) -> Option<Self> {
        if crate::labs::copy_only() || is_shell_target_now() {
            return None;
        }
        let initial_revision = activity.revision();
        if CaptureWindow::read() != Some(target_window) {
            return None;
        }
        let inner = Arc::new(Mutex::new(SessionInner {
            state: TypingState::Snapshots(StablePrefixTyper::new()),
            finished: false,
            target_window,
            initial_revision,
            activity,
        }));
        let (tx, rx) = mpsc::channel::<(u64, String)>();
        crate::server_transcription::streaming::set_realtime_snapshot_sink(session_id, tx);
        let thread_inner = inner.clone();
        if thread::Builder::new()
            .name("awaz-realtime-typing".to_owned())
            .spawn(move || run_snapshot_worker(session_id, rx, thread_inner))
            .is_err()
        {
            crate::server_transcription::streaming::clear_realtime_sink(session_id);
            return None;
        }
        Some(Self {
            session_id,
            inner,
            consumed: false,
        })
    }

    pub(super) fn cancel(&mut self) {
        crate::server_transcription::streaming::clear_realtime_sink(self.session_id);
        let mut guard = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        guard.finished = true;
        guard.state.mark_aborted();
    }

    pub(super) fn finish(
        mut self,
        final_text: &str,
        paster: &mut WindowsPaster,
        send: bool,
        standalone: bool,
    ) -> Result<RealtimeFinish> {
        self.consumed = true;
        crate::server_transcription::streaming::clear_realtime_sink(self.session_id);
        let (typed_snapshot, aborted, target_window, initial_revision, activity) = {
            let mut guard = self.inner.lock().unwrap_or_else(|error| error.into_inner());
            guard.finished = true;
            (
                guard.state.typed_text().to_owned(),
                guard.state.is_aborted(),
                guard.target_window,
                guard.initial_revision,
                guard.activity.clone(),
            )
        };

        if typed_snapshot.is_empty() {
            return Ok(RealtimeFinish::FallbackToPaste);
        }
        if aborted || !is_finish_focus_intact(target_window, &activity, initial_revision) {
            return Ok(RealtimeFinish::AbortedCopyOnly);
        }

        wait_for_typing_modifiers();
        if !is_finish_focus_intact(target_window, &activity, initial_revision) {
            return Ok(RealtimeFinish::AbortedCopyOnly);
        }

        let delta = diff_typed_to_final(&typed_snapshot, final_text);
        let ok = send_backspaces_and_type(delta.backspaces, &delta.insert, &|| {
            is_finish_focus_intact(target_window, &activity, initial_revision)
        });
        if !ok {
            return Ok(RealtimeFinish::AbortedCopyOnly);
        }
        if !standalone {
            paster.record_typed_continuation(final_text);
        }
        if send {
            paster.press_return()?;
        }
        Ok(RealtimeFinish::Corrected)
    }
}

impl Drop for RealtimeTypingHandle {
    fn drop(&mut self) {
        if !self.consumed {
            self.cancel();
        }
    }
}

fn run_worker(
    session_id: u64,
    rx: mpsc::Receiver<(u64, usize, Result<String, String>)>,
    inner: Arc<Mutex<SessionInner>>,
) {
    while let Ok((sess, seq, result)) = rx.recv() {
        if sess != session_id {
            continue;
        }
        let mut guard = inner.lock().unwrap_or_else(|error| error.into_inner());
        if guard.finished || guard.state.is_aborted() {
            break;
        }
        let target_window = guard.target_window;
        let initial_revision = guard.initial_revision;
        let activity = guard.activity.clone();
        let TypingState::Segments(stream) = &mut guard.state else {
            break;
        };
        stream.push_result(seq, result);
        while let Some((delta, next_full)) = stream.next_ready() {
            if !is_incremental_focus_intact(target_window, &activity, initial_revision) {
                stream.mark_aborted();
                break;
            }
            let ok = send_backspaces_and_type(delta.backspaces, &delta.insert, &|| {
                is_incremental_focus_intact(target_window, &activity, initial_revision)
            });
            if !ok {
                stream.mark_aborted();
                break;
            }
            stream.commit_typed(next_full);
        }
    }
}

fn run_snapshot_worker(
    session_id: u64,
    rx: mpsc::Receiver<(u64, String)>,
    inner: Arc<Mutex<SessionInner>>,
) {
    while let Ok((sess, snapshot)) = rx.recv() {
        if sess != session_id {
            continue;
        }
        let mut guard = inner.lock().unwrap_or_else(|error| error.into_inner());
        if guard.finished || guard.state.is_aborted() {
            break;
        }
        let target_window = guard.target_window;
        let initial_revision = guard.initial_revision;
        let activity = guard.activity.clone();
        let TypingState::Snapshots(typer) = &mut guard.state else {
            break;
        };
        let Some((delta, next_full)) = typer.push_snapshot(&snapshot) else {
            continue;
        };
        if !is_incremental_focus_intact(target_window, &activity, initial_revision) {
            typer.mark_aborted();
            break;
        }
        let ok = send_backspaces_and_type(delta.backspaces, &delta.insert, &|| {
            is_incremental_focus_intact(target_window, &activity, initial_revision)
        });
        if !ok {
            typer.mark_aborted();
            break;
        }
        typer.commit_typed(next_full);
    }
}
