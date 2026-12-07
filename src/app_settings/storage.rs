//! Runtime storage toggles and defaults for transcripts and audio recordings.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::history::HistoryRetention;

static SAVE_TRANSCRIPTS: AtomicBool = AtomicBool::new(true);
static SAVE_RECORDINGS: AtomicBool = AtomicBool::new(false);

pub(super) const fn default_save_transcripts() -> bool {
    true
}

pub(super) const fn default_recording_retention() -> HistoryRetention {
    HistoryRetention::Month
}

pub(super) fn apply(save_transcripts: bool, save_recordings: bool) {
    SAVE_TRANSCRIPTS.store(save_transcripts, Ordering::Release);
    SAVE_RECORDINGS.store(save_recordings, Ordering::Release);
}

/// Whether finished dictation transcripts are persisted to History.
pub fn save_transcripts() -> bool {
    SAVE_TRANSCRIPTS.load(Ordering::Acquire)
}

/// Whether dictation audio recordings are persisted to disk.
pub fn save_recordings() -> bool {
    SAVE_RECORDINGS.load(Ordering::Acquire)
}
