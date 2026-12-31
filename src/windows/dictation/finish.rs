//! Finishing a Windows capture: the clip goes to the dictation worker as the
//! job its output stage reads.

use super::*;

/// What a finished capture became.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Submitted {
    /// The clip went to the dictation worker.
    pub job: bool,
    /// The clip was discarded and every sample was exactly zero: the stream
    /// runs but delivers digital silence (#3228).
    pub digital_silence: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn submit_capture(
    capture: &mut DictationCapture,
    ended_at: CaptureInstant,
    tail: Duration,
    engine: &TranscriptionEngine,
    jobs: &SyncSender<OutputJob>,
    events: &mut EventLog,
    pending: &mut usize,
    print: Option<PrintReply>,
    flavour: crate::dictation::DictationFlavour,
    by_shortcut: bool,
    context: crate::windows::context::PendingContext,
    stop_phrase: Option<String>,
    return_to: Option<crate::windows::paste::CaptureWindow>,
    realtime_typing: Option<super::realtime::RealtimeTypingHandle>,
    offline_session: Option<crate::offline_transcription::engine::OfflineLiveSession>,
) -> Result<Submitted> {
    let mut submitted = Submitted::default();
    let no_speech = |print: Option<PrintReply>| {
        if let Some(print) = print {
            print.send(PrintedTranscript::NoSpeech);
        }
    };
    match capture.finish_with_tail(ended_at, tail) {
        Finish::Discard => {
            no_speech(print);
            events.dictation(DictationPhase::Discarded, "")?
        }
        Finish::Transcribe(clip) if clip.is_near_silent() => {
            submitted.digital_silence = clip.is_digital_silence();
            no_speech(print);
            events.dictation(DictationPhase::Discarded, "")?
        }
        Finish::Transcribe(mut clip) => {
            let audio_ms = clip.duration_ms();
            let stream = clip.take_stream();
            let pause_chunks = clip.take_pause_chunks();
            let samples = clip.into_transcription_samples();
            let language = engine
                .held_selection()
                .unwrap_or_else(|| crate::app_settings::transcription_selection().1)
                .language;
            let recording = crate::history::Recording::keep(&samples);
            // Labs › Server mode: keep a second copy for a failed
            // dictation's History entry, even while Keep recordings is off.
            // A successful dictation never writes it; the failed entry does.
            let retry_recording = if crate::server_transcription::is_remote_dictation() {
                recording
                    .clone()
                    .or_else(|| crate::history::Recording::keep_for_failed_server_retry(&samples))
            } else {
                None
            };
            let transcript = match offline_session {
                Some(mut session) => {
                    let fed = session.fed_samples();
                    if fed < samples.len() {
                        session.push_16k(&samples[fed..]);
                    }
                    TranscriptSource::OfflineLive {
                        session,
                        fallback_clip: samples,
                    }
                }
                None => TranscriptSource::Engine(engine.finish(stream, pause_chunks, samples)?),
            };
            let job = OutputJob::Dictation(Box::new(Job {
                context,
                transcript,
                audio_ms,
                language,
                recording,
                retry_recording,
                print,
                flavour,
                by_shortcut,
                stop_phrase,
                return_to,
                realtime_typing,
            }));
            match jobs.try_send(job) {
                Ok(()) => {
                    *pending += 1;
                    submitted.job = true;
                    events.dictation(DictationPhase::Transcribing, "")?;
                }
                Err(TrySendError::Full(_)) => fail(events, "dictation queue is full")?,
                Err(TrySendError::Disconnected(_)) => {
                    return Err(eyre!("Windows dictation worker is unavailable"));
                }
            }
        }
    }
    Ok(submitted)
}
