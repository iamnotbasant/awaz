//! Streaming server transcription: sealed pause chunks go to the Awaz
//! server while the speaker keeps talking, each on its own thread, and are
//! joined in seal order at release — the Koto pattern
//! (`dictation-service.ts`: `handleAudioFrame` → `SpeechSegmenter.push` →
//! `transcribeWithRetry`, jobs awaited in order at finish).
//!
//! A sealed chunk is at most 28 s (the Worker's 30 s limit), so a longer
//! sealed piece is re-split at pauses first. Silence-only pieces are never
//! sent: [`segment_holds_speech`] is a port of Koto's `holdsSpeech`
//! (`speech-level.ts`). Retry/timeout behavior is unchanged — each job runs
//! the same [`super::transcribe_segment`] (Worker 25 s abort, app retries
//! after 0.8 s and 2.5 s); only *when* it is sent has moved.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, OnceLock, RwLock};
use std::thread;

use crate::app_settings::ServerScript;

use super::{PreparedSegment, TRANSCRIPTION_FAILED_ERROR};

type RealtimeSink = Sender<(u64, usize, Result<String, String>)>;
type RealtimeSnapshotSink = Sender<(u64, String)>;

static REALTIME_SINK: OnceLock<RwLock<Option<(u64, RealtimeSink)>>> = OnceLock::new();
static REALTIME_SNAPSHOT_SINK: OnceLock<RwLock<Option<(u64, RealtimeSnapshotSink)>>> =
    OnceLock::new();

fn realtime_sink_lock() -> &'static RwLock<Option<(u64, RealtimeSink)>> {
    REALTIME_SINK.get_or_init(|| RwLock::new(None))
}

fn realtime_snapshot_sink_lock() -> &'static RwLock<Option<(u64, RealtimeSnapshotSink)>> {
    REALTIME_SNAPSHOT_SINK.get_or_init(|| RwLock::new(None))
}

/// Registers a real-time typing receiver for `session` so finished segment
/// jobs forward their transcript immediately during recording.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) fn set_realtime_sink(session: u64, sink: RealtimeSink) {
    *realtime_sink_lock()
        .write()
        .unwrap_or_else(|error| error.into_inner()) = Some((session, sink));
}

/// Registers a cumulative snapshot receiver for live streaming providers
/// (Offline TinyASR) so word-level updates type through the same focus-guarded
/// realtime-typing worker.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) fn set_realtime_snapshot_sink(session: u64, sink: RealtimeSnapshotSink) {
    *realtime_snapshot_sink_lock()
        .write()
        .unwrap_or_else(|error| error.into_inner()) = Some((session, sink));
}

/// Clears the real-time typing receiver when `session` ends or cancels.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) fn clear_realtime_sink(session: u64) {
    let mut guard = realtime_sink_lock()
        .write()
        .unwrap_or_else(|error| error.into_inner());
    if guard.as_ref().is_some_and(|(id, _)| *id == session) {
        *guard = None;
    }
    let mut snap = realtime_snapshot_sink_lock()
        .write()
        .unwrap_or_else(|error| error.into_inner());
    if snap.as_ref().is_some_and(|(id, _)| *id == session) {
        *snap = None;
    }
}

/// Publishes the full cumulative live transcript so far for `session` (used by
/// Offline TinyASR streaming).
pub(crate) fn notify_realtime_snapshot(session: u64, text: String) {
    let sink = realtime_snapshot_sink_lock()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .as_ref()
        .filter(|(id, _)| *id == session)
        .map(|(_, sender)| sender.clone());
    if let Some(sender) = sink {
        let _ = sender.send((session, text));
    }
}

fn notify_realtime_sink(session: u64, seq: usize, result: &Result<String, String>) {
    let sink = realtime_sink_lock()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .as_ref()
        .filter(|(id, _)| *id == session)
        .map(|(_, sender)| sender.clone());
    if let Some(sender) = sink {
        let _ = sender.send((session, seq, result.clone()));
    }
}

/// One 100 ms speech-detection window, as in Koto's `holdsSpeech`.
const WINDOW_SAMPLES: usize = 16_000 / 10;
/// Loud speech is recognised above this RMS at most (Koto's
/// `LOUD_SPEECH_RMS`).
const LOUD_SPEECH_RMS: f32 = 0.02;
/// ... and never below this, whatever the room (Koto's
/// `QUIETEST_SPEECH_RMS`).
const QUIETEST_SPEECH_RMS: f32 = 0.008;
/// Speech is this many times louder than the room's background (Koto's
/// `SPEECH_OVER_NOISE`).
const SPEECH_OVER_NOISE: f32 = 3.0;

fn window_rms(samples: &[f32], start: usize) -> f32 {
    let window = &samples[start..start + WINDOW_SAMPLES];
    let mean_square =
        window.iter().map(|sample| sample * sample).sum::<f32>() / window.len() as f32;
    mean_square.sqrt()
}

/// True when the audio holds speech: any clearly loud 100 ms window, or at
/// least 0.2 s above the adaptive threshold (a single click or bump below the
/// loud level is not speech). A faithful port of Koto's `holdsSpeech`
/// (`speech-level.ts`): loud speech sat at 0.04–0.08 RMS on a laptop,
/// silence was digital zero, and a fixed 0.02 threshold dropped a real
/// one-second dictation — hence the adaptive floor.
pub(crate) fn segment_holds_speech(samples: &[f32]) -> bool {
    if samples.len() < WINDOW_SAMPLES {
        return samples.iter().any(|sample| sample.abs() > LOUD_SPEECH_RMS);
    }
    let mut levels = Vec::with_capacity(samples.len() / WINDOW_SAMPLES);
    let mut start = 0;
    while start + WINDOW_SAMPLES <= samples.len() {
        levels.push(window_rms(samples, start));
        start += WINDOW_SAMPLES;
    }
    if levels.iter().any(|level| *level > LOUD_SPEECH_RMS) {
        return true;
    }
    let mut sorted = levels.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let noise = if sorted.is_empty() {
        0.0
    } else {
        sorted[(sorted.len() - 1) / 10]
    };
    let threshold = LOUD_SPEECH_RMS.min(QUIETEST_SPEECH_RMS.max(noise * SPEECH_OVER_NOISE));
    levels.iter().filter(|level| **level > threshold).count() >= 2
}

/// Releases one in-flight chunk count when its server job ends, whatever
/// the path out — the local path's `InFlightGuard`, for a spawned thread.
struct InFlightRelease(Arc<AtomicUsize>);

impl Drop for InFlightRelease {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

enum SlotOutcome {
    /// Still transcribing on its own thread; joining waits for it.
    Pending(thread::JoinHandle<Result<String, String>>),
    /// Already resolved (silence-skipped, or run inline when no thread
    /// could start).
    Done(Result<String, String>),
}

/// One sealed chunk's server job, in seal order. A slot always accounts
/// for its audio (`covered_samples`), even when the chunk held only
/// silence and was never sent, so the finish-time coverage check still
/// proves the prefix covers the sealed audio contiguously.
pub(crate) struct RemoteSlot {
    pub(crate) covered_samples: usize,
    outcome: SlotOutcome,
}

impl RemoteSlot {
    /// An already-resolved slot (silence-skipped, or run inline); tests
    /// build ordered slots with it directly.
    pub(crate) fn done(covered_samples: usize, result: Result<String, String>) -> Self {
        Self {
            covered_samples,
            outcome: SlotOutcome::Done(result),
        }
    }

    fn pending(covered_samples: usize, handle: thread::JoinHandle<Result<String, String>>) -> Self {
        Self {
            covered_samples,
            outcome: SlotOutcome::Pending(handle),
        }
    }

    /// Waits for this chunk's transcript (already resolved for a
    /// silence-skipped slot). A thread that died counts as a failed chunk,
    /// so the finish falls back to transcribing the whole clip.
    pub(crate) fn take(self) -> Result<String, String> {
        match self.outcome {
            SlotOutcome::Done(result) => result,
            SlotOutcome::Pending(handle) => handle
                .join()
                .unwrap_or_else(|_| Err(TRANSCRIPTION_FAILED_ERROR.to_owned())),
        }
    }
}

/// The server call one segment job runs, in the shape of
/// [`super::transcribe_segment`]: a plain function pointer so tests can
/// substitute a fake without a server.
pub(crate) type SegmentTranscribe =
    fn(&PreparedSegment, &str, &[String], ServerScript) -> Result<String, String>;

/// Identifies one sealed segment within a capture for real-time ordering.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SegmentId {
    pub session: u64,
    pub seq: usize,
}

/// Sends one sealed chunk to the server on its own thread while capture
/// continues, returning its slot at once. Silence-only audio is never sent:
/// the slot resolves to an empty transcript immediately. `in_flight` is
/// released exactly once per call, on every path.
pub(crate) fn spawn_segment_job(
    segment: SegmentId,
    samples: Vec<f32>,
    language: String,
    keyterms: Vec<String>,
    script: ServerScript,
    transcribe: SegmentTranscribe,
    in_flight: Arc<AtomicUsize>,
) -> RemoteSlot {
    let covered = samples.len();
    if !segment_holds_speech(&samples) {
        in_flight.fetch_sub(1, Ordering::AcqRel);
        let empty = Ok(String::new());
        notify_realtime_sink(segment.session, segment.seq, &empty);
        return RemoteSlot::done(covered, empty);
    }
    let prepared = Arc::new(PreparedSegment::from_samples(&samples));
    let thread_prepared = prepared.clone();
    let thread_language = language.clone();
    let thread_keyterms = keyterms.clone();
    let thread_in_flight = in_flight.clone();
    let handle = thread::Builder::new()
        .name("awaz-server-segment".to_owned())
        .spawn(move || {
            let _release = InFlightRelease(thread_in_flight);
            let result = transcribe(&thread_prepared, &thread_language, &thread_keyterms, script);
            notify_realtime_sink(segment.session, segment.seq, &result);
            result
        });
    match handle {
        Ok(handle) => RemoteSlot::pending(covered, handle),
        Err(_) => {
            // No thread could start: run the call inline on this thread
            // rather than dropping the chunk.
            in_flight.fetch_sub(1, Ordering::AcqRel);
            let result = transcribe(&prepared, &language, &keyterms, script);
            notify_realtime_sink(segment.session, segment.seq, &result);
            RemoteSlot::done(covered, result)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcription::pause_segmenter::tests::{noise, utterance};

    #[test]
    fn holds_speech_for_real_utterances_and_not_for_silence() {
        let speech = utterance(&[(4_000, 800), (4_000, 0)], -70.0);
        assert!(segment_holds_speech(&speech));
        assert!(!segment_holds_speech(&vec![0.0; 16_000]));
        let mut seed = 3;
        assert!(!segment_holds_speech(&noise(4_000, -70.0, &mut seed)));
    }

    #[test]
    fn holds_speech_for_quiet_speech_above_the_room() {
        // Speech at -40 dBFS (~0.01 RMS) over a -70 dBFS room: below the
        // 0.02 loud level, but 3x the room, so the adaptive threshold
        // (0.008 floor) still hears it.
        let mut seed = 11;
        let mut audio = noise(2_000, -70.0, &mut seed);
        audio.extend(noise(2_000, -40.0, &mut seed));
        audio.extend(noise(2_000, -70.0, &mut seed));
        assert!(segment_holds_speech(&audio));
    }

    #[test]
    fn a_done_slot_returns_its_transcript_without_a_thread() {
        let slot = RemoteSlot::done(1_600, Ok("Hello.".into()));
        assert_eq!(slot.covered_samples, 1_600);
        assert_eq!(slot.take().unwrap(), "Hello.");
    }

    #[test]
    fn a_pending_slot_waits_for_its_thread() {
        let slot = RemoteSlot::pending(320, thread::spawn(|| Ok("Later.".to_string())));
        assert_eq!(slot.take().unwrap(), "Later.");
    }

    #[test]
    fn a_dead_thread_counts_as_a_failed_chunk() {
        let slot = RemoteSlot::pending(
            320,
            thread::spawn(|| -> Result<String, String> { panic!("boom") }),
        );
        assert_eq!(slot.take().unwrap_err(), TRANSCRIPTION_FAILED_ERROR);
    }

    #[test]
    fn silence_never_spawns_and_releases_in_flight() {
        let in_flight = Arc::new(AtomicUsize::new(1));
        let slot = spawn_segment_job(
            SegmentId { session: 1, seq: 0 },
            vec![0.0; 16_000],
            "en".into(),
            Vec::new(),
            ServerScript::Latin,
            |_, _, _, _| panic!("silence must never be sent"),
            in_flight.clone(),
        );
        assert_eq!(slot.covered_samples, 16_000);
        assert_eq!(slot.take().unwrap(), "");
        assert_eq!(in_flight.load(Ordering::Acquire), 0);
    }

    #[test]
    fn speech_spawns_a_job_that_runs_the_transcriber() {
        let (tx, rx) = std::sync::mpsc::channel();
        set_realtime_sink(42, tx);
        let in_flight = Arc::new(AtomicUsize::new(1));
        let speech = utterance(&[(2_000, 0)], -70.0);
        let slot = spawn_segment_job(
            SegmentId {
                session: 42,
                seq: 0,
            },
            speech,
            "en".into(),
            vec!["Basant".into()],
            ServerScript::Latin,
            |_, language, keyterms, _| {
                assert_eq!(language, "en");
                assert_eq!(keyterms, &["Basant".to_string()]);
                Ok("Hello.".into())
            },
            in_flight.clone(),
        );
        assert_eq!(slot.take().unwrap(), "Hello.");
        assert_eq!(in_flight.load(Ordering::Acquire), 0);
        assert_eq!(rx.try_recv().unwrap(), (42, 0, Ok("Hello.".to_owned())));
        clear_realtime_sink(42);
    }
}
