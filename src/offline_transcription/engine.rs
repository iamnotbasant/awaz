//! Lazy cached TinyASR model owner, clip transcription, and live streaming
//! session emitting Roman Hinglish deltas into the shared realtime-typing
//! sink.

use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};

use super::NOT_DOWNLOADED_ERROR;
use super::download;
use super::transliterate::to_roman_hinglish;

const TINYASR_LANG: &str = "hi";
/// Bounded live-audio queue capacity (120 s at 16 kHz mono f32 ≈ 7.7 MB).
/// Full-clip capture remains lossless in `DictationCapture`, so an overflow
/// simply falls back to whole-clip transcription at finish.
const MAX_QUEUED_SAMPLES: usize = 16_000 * 120;
const CHUNK_SAMPLES: usize = 16_000 / 2;

static MODEL_CACHE: OnceLock<Mutex<Option<Arc<tinyasr::Models>>>> = OnceLock::new();

fn cache_lock() -> &'static Mutex<Option<Arc<tinyasr::Models>>> {
    MODEL_CACHE.get_or_init(|| Mutex::new(None))
}

/// Drops the cached in-memory TinyASR model (called when the user deletes the
/// model files from Models).
pub(crate) fn clear_cache() {
    *cache_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = None;
}

/// Loads TinyASR models once from disk, caching them for subsequent
/// dictations. Returns [`NOT_DOWNLOADED_ERROR`] if the files are missing.
pub(crate) fn load_models() -> Result<Arc<tinyasr::Models>, String> {
    if !download::is_downloaded() {
        clear_cache();
        return Err(NOT_DOWNLOADED_ERROR.to_owned());
    }
    let mut guard = cache_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if let Some(existing) = guard.as_ref() {
        return Ok(Arc::clone(existing));
    }
    let asr = download::asr_path()?;
    let vad = download::vad_path()?;
    let mut models = tinyasr::Models::load_file(&asr, &vad)
        .map_err(|error| format!("Could not load offline TinyASR model: {error}"))?;
    let threads = thread::available_parallelism()
        .map(|n| n.get().clamp(1, 4))
        .unwrap_or(1);
    models.set_threads(threads);
    let shared = Arc::new(models);
    *guard = Some(Arc::clone(&shared));
    Ok(shared)
}

/// Joins TinyASR words respecting `Word::join` and leading punctuation.
fn join_words(words: &[tinyasr::Word]) -> String {
    let mut out = String::new();
    for word in words {
        let piece = word.text.trim();
        if piece.is_empty() {
            continue;
        }
        let no_space = word.join
            || out.is_empty()
            || piece.starts_with([',', '.', '!', '?', ';', ':', '।', '॥']);
        if !no_space {
            out.push(' ');
        }
        out.push_str(piece);
    }
    out
}

#[derive(Default)]
struct TranscriptAccumulator {
    committed: Vec<tinyasr::Word>,
    open: Vec<tinyasr::Word>,
    tail: Vec<tinyasr::Word>,
}

impl TranscriptAccumulator {
    fn apply(&mut self, events: Vec<tinyasr::Event>) {
        for event in events {
            match event {
                tinyasr::Event::Commit(words) => {
                    self.committed.extend(words);
                    self.open.clear();
                    self.tail.clear();
                }
                tinyasr::Event::Replace(words) => {
                    self.committed = words;
                    self.open.clear();
                    self.tail.clear();
                }
                tinyasr::Event::Partial { open, tail } => {
                    self.open = open;
                    self.tail = tail;
                }
                tinyasr::Event::Eou { .. } => {}
            }
        }
    }

    fn raw_devanagari(&self) -> String {
        let mut all = Vec::with_capacity(self.committed.len() + self.open.len() + self.tail.len());
        all.extend_from_slice(&self.committed);
        all.extend_from_slice(&self.open);
        all.extend_from_slice(&self.tail);
        join_words(&all)
    }

    fn roman_hinglish(&self) -> String {
        let raw = self.raw_devanagari();
        if raw.is_empty() {
            return String::new();
        }
        let roman = to_roman_hinglish(&raw);
        crate::dictation::vocabulary::apply_sounds_like_text(&roman)
    }
}

/// Transcribes a complete 16 kHz mono `f32` clip offline into Roman Hinglish.
pub(crate) fn transcribe_clip_samples(samples: &[f32]) -> Result<String, String> {
    let models = load_models()?;
    let mut session = tinyasr::Session::new(&models, TINYASR_LANG, tinyasr::Options::default())
        .map_err(|error| format!("Could not start offline TinyASR session: {error}"))?;
    let mut acc = TranscriptAccumulator::default();
    for chunk in samples.chunks(CHUNK_SAMPLES) {
        acc.apply(session.push(chunk));
    }
    acc.apply(session.finish());
    Ok(acc.roman_hinglish())
}

struct LiveQueue {
    samples_16k: Vec<f32>,
    finished: bool,
    cancelled: bool,
    overflowed: bool,
}

struct LiveShared {
    queue: Mutex<LiveQueue>,
    wake: Condvar,
}

/// Live streaming TinyASR session fed 16 kHz mono `f32` audio during
/// recording. Emits cumulative Roman Hinglish snapshots through the shared
/// realtime-typing sink in `crate::server_transcription::streaming`.
pub(crate) struct OfflineLiveSession {
    fed_samples: usize,
    shared: Arc<LiveShared>,
    worker: Option<JoinHandle<Result<String, String>>>,
    consumed: bool,
}

impl OfflineLiveSession {
    /// Starts a live offline session for `session_id`. Returns `None` when the
    /// model is not downloaded yet (finish will then report
    /// [`NOT_DOWNLOADED_ERROR`]).
    #[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
    pub(crate) fn start(session_id: u64) -> Option<Self> {
        if !download::is_downloaded() {
            return None;
        }
        let shared = Arc::new(LiveShared {
            queue: Mutex::new(LiveQueue {
                samples_16k: Vec::new(),
                finished: false,
                cancelled: false,
                overflowed: false,
            }),
            wake: Condvar::new(),
        });
        let worker_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("awaz-offline-asr".to_owned())
            .spawn(move || run_live_worker(session_id, worker_shared))
            .ok()?;
        Some(Self {
            fed_samples: 0,
            shared,
            worker: Some(worker),
            consumed: false,
        })
    }

    #[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
    pub(crate) fn fed_samples(&self) -> usize {
        self.fed_samples
    }

    /// Feeds 16 kHz mono `f32` samples without blocking the audio loop.
    #[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
    pub(crate) fn push_16k(&mut self, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        self.fed_samples = self.fed_samples.saturating_add(samples.len());
        let mut queue = self
            .shared
            .queue
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if queue.cancelled || queue.finished || queue.overflowed {
            return;
        }
        if queue.samples_16k.len().saturating_add(samples.len()) > MAX_QUEUED_SAMPLES {
            queue.overflowed = true;
            queue.samples_16k.clear();
        } else {
            queue.samples_16k.extend_from_slice(samples);
        }
        self.shared.wake.notify_one();
    }

    /// Cancels the background worker without waiting for decoding to finish.
    #[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
    pub(crate) fn cancel(mut self) {
        self.consumed = true;
        let mut queue = self
            .shared
            .queue
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        queue.cancelled = true;
        queue.samples_16k.clear();
        self.shared.wake.notify_one();
    }

    /// Waits for `session.finish()` and returns the final Roman Hinglish
    /// transcript.
    #[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
    pub(crate) fn finish(mut self) -> Result<String, String> {
        self.consumed = true;
        {
            let mut queue = self
                .shared
                .queue
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            queue.finished = true;
            self.shared.wake.notify_one();
        }
        let Some(handle) = self.worker.take() else {
            return Err("Offline transcription worker stopped unexpectedly.".to_owned());
        };
        handle
            .join()
            .unwrap_or_else(|_| Err("Offline transcription worker panicked.".to_owned()))
    }
}

impl Drop for OfflineLiveSession {
    fn drop(&mut self) {
        if !self.consumed {
            let mut queue = self
                .shared
                .queue
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            queue.cancelled = true;
            queue.samples_16k.clear();
            self.shared.wake.notify_one();
        }
    }
}

fn run_live_worker(session_id: u64, shared: Arc<LiveShared>) -> Result<String, String> {
    let models = load_models()?;
    let mut session = tinyasr::Session::new(&models, TINYASR_LANG, tinyasr::Options::default())
        .map_err(|error| format!("Could not start offline TinyASR session: {error}"))?;
    let mut acc = TranscriptAccumulator::default();
    let mut last_emitted = String::new();
    loop {
        let (chunk, done, cancelled, overflowed) = {
            let mut queue = shared
                .queue
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            while queue.samples_16k.is_empty()
                && !queue.finished
                && !queue.cancelled
                && !queue.overflowed
            {
                queue = shared
                    .wake
                    .wait(queue)
                    .unwrap_or_else(|error| error.into_inner());
            }
            let chunk = std::mem::take(&mut queue.samples_16k);
            (chunk, queue.finished, queue.cancelled, queue.overflowed)
        };
        if cancelled {
            return Err("dictation was cancelled".to_owned());
        }
        if overflowed {
            return Err("Live offline buffer overflowed; falling back to full clip.".to_owned());
        }
        if !chunk.is_empty() {
            acc.apply(session.push(&chunk));
            let text = acc.roman_hinglish();
            if text != last_emitted {
                last_emitted = text.clone();
                crate::server_transcription::streaming::notify_realtime_snapshot(session_id, text);
            }
        }
        if done {
            acc.apply(session.finish());
            let final_text = acc.roman_hinglish();
            if final_text != last_emitted {
                crate::server_transcription::streaming::notify_realtime_snapshot(
                    session_id,
                    final_text.clone(),
                );
            }
            return Ok(final_text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_words_respects_join_flag_and_punctuation() {
        let words = vec![
            tinyasr::Word {
                text: "मेरा".into(),
                start: 0.0,
                end: 0.3,
                join: false,
            },
            tinyasr::Word {
                text: "नाम".into(),
                start: 0.3,
                end: 0.6,
                join: false,
            },
            tinyasr::Word {
                text: "।".into(),
                start: 0.6,
                end: 0.7,
                join: false,
            },
        ];
        assert_eq!(join_words(&words), "मेरा नाम।");
        assert_eq!(to_roman_hinglish(&join_words(&words)), "mera naam.");
    }
}
