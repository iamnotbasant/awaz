//! Silence auto-stop: while dictating, a silence that lasts the configured
//! seconds after speech ends the recording at once, so a finished sentence
//! transcribes without waiting for the hotkey release. OFF by default, so
//! mid-sentence pauses never cut a dictation.
//!
//! Only frames at the noise floor count as silence (`SpeechFrames::quiet`),
//! never merely quiet speech, and silence before the first speech never
//! triggers: a dictation that starts in a quiet room keeps recording until
//! the person speaks and then stops.

use crate::app_settings::SilenceAutoStop as Setting;
use crate::transcription::pause_segmenter::SpeechFrames;

/// How many 20 ms frames a second of silence is.
const FRAMES_PER_SECOND: usize = 50;

/// The live silence watch for one dictation recording. Frames are 20 ms at
/// the microphone's sample rate, so the threshold counts real seconds at any
/// rate.
pub(crate) struct SilenceAutoStop {
    /// Silent frames in a row that end the dictation; `None` is OFF.
    threshold_frames: Option<usize>,
    speech: SpeechFrames,
    frame: Vec<f32>,
    /// The sample rate the partial frame belongs to; a change drops it.
    rate: u32,
    heard_speech: bool,
    silent_frames: usize,
    triggered: bool,
}

impl SilenceAutoStop {
    pub(crate) fn new(setting: Setting) -> Self {
        Self {
            threshold_frames: setting
                .seconds()
                .map(|seconds| seconds as usize * FRAMES_PER_SECOND),
            speech: SpeechFrames::default(),
            frame: Vec::new(),
            rate: 0,
            heard_speech: false,
            silent_frames: 0,
            triggered: false,
        }
    }

    pub(crate) fn enabled(&self) -> bool {
        self.threshold_frames.is_some()
    }

    /// Feeds mono samples at `sample_rate` Hz; `true` once silence has
    /// lasted the configured seconds after speech. Stays `true` until
    /// [`Self::reset`] or a new speech frame, so a caller that finishes on
    /// it never sees it flicker.
    pub(crate) fn push(&mut self, mut samples: &[f32], sample_rate: u32) -> bool {
        if self.triggered {
            return true;
        }
        let Some(threshold) = self.threshold_frames else {
            return false;
        };
        if sample_rate != self.rate {
            // A new device (or a reopened stream) starts the frame fresh.
            self.rate = sample_rate;
            self.frame.clear();
        }
        let frame_samples = (sample_rate / 50).max(1) as usize;
        while !samples.is_empty() {
            let take = samples.len().min(frame_samples - self.frame.len());
            self.frame.extend_from_slice(&samples[..take]);
            samples = &samples[take..];
            if self.frame.len() == frame_samples {
                let level = self.speech.classify(&self.frame);
                self.frame.clear();
                if level.speech {
                    self.heard_speech = true;
                    self.silent_frames = 0;
                } else if level.quiet {
                    if self.heard_speech {
                        self.silent_frames += 1;
                        if self.silent_frames >= threshold {
                            self.triggered = true;
                            return true;
                        }
                    }
                } else {
                    // Between the floor and speech: room noise, not silence.
                    self.silent_frames = 0;
                }
            }
        }
        false
    }

    /// Forgets the dictation this watched: the next recording starts fresh.
    pub(crate) fn reset(&mut self) {
        self.speech = SpeechFrames::default();
        self.frame.clear();
        self.heard_speech = false;
        self.silent_frames = 0;
        self.triggered = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic noise at a target RMS level in dBFS.
    fn noise(duration_ms: usize, level_db: f32, seed: &mut u32) -> Vec<f32> {
        let amplitude = 10f32.powf(level_db / 20.0) * 3f32.sqrt();
        (0..duration_ms * 16)
            .map(|_| {
                *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                amplitude * ((*seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0)
            })
            .collect()
    }

    /// Speech-like bursts at -20 dBFS, separated by 60 ms dips to the room
    /// level, so the adaptive floor falls between bursts and the bursts read
    /// as speech (steady noise alone tracks the floor and never does).
    fn speech(duration_ms: usize, seed: &mut u32) -> Vec<f32> {
        let mut audio = Vec::new();
        let mut remaining = duration_ms;
        while remaining > 0 {
            let burst = remaining.min(240);
            audio.extend(noise(burst, -20.0, seed));
            remaining -= burst;
            if remaining > 0 {
                let dip = remaining.min(60);
                audio.extend(noise(dip, -70.0, seed));
                remaining -= dip;
            }
        }
        audio
    }

    fn feed(tracker: &mut SilenceAutoStop, samples: &[f32], chunk: usize) -> bool {
        samples
            .chunks(chunk)
            .any(|chunk| tracker.push(chunk, 16_000))
    }

    #[test]
    fn off_never_triggers() {
        let mut tracker = SilenceAutoStop::new(Setting::Off);
        assert!(!tracker.enabled());
        let mut seed = 7;
        let mut audio = speech(2_000, &mut seed);
        audio.extend(noise(10_000, -70.0, &mut seed));
        assert!(!feed(&mut tracker, &audio, 320));
    }

    #[test]
    fn triggers_once_silence_lasts_the_threshold_after_speech() {
        let mut tracker = SilenceAutoStop::new(Setting::Secs3);
        let mut seed = 7;
        assert!(!feed(&mut tracker, &speech(2_000, &mut seed), 320));
        let silence = noise(2_900, -70.0, &mut seed);
        assert!(!feed(&mut tracker, &silence, 320));
        let more = noise(200, -70.0, &mut seed);
        assert!(feed(&mut tracker, &more, 320));
        // Latched: further silence keeps reporting it.
        assert!(feed(&mut tracker, &noise(1_000, -70.0, &mut seed), 320));
    }

    #[test]
    fn leading_silence_alone_never_triggers() {
        let mut tracker = SilenceAutoStop::new(Setting::Secs3);
        let mut seed = 7;
        assert!(!feed(&mut tracker, &noise(10_000, -70.0, &mut seed), 320));
        assert!(!feed(&mut tracker, &[0.0; 16_000 * 5], 320));
    }

    #[test]
    fn speech_resets_the_silence_clock() {
        let mut tracker = SilenceAutoStop::new(Setting::Secs3);
        let mut seed = 7;
        assert!(!feed(&mut tracker, &speech(1_000, &mut seed), 320));
        assert!(!feed(&mut tracker, &noise(2_000, -70.0, &mut seed), 320));
        assert!(!feed(&mut tracker, &speech(500, &mut seed), 320));
        assert!(!feed(&mut tracker, &noise(2_000, -70.0, &mut seed), 320));
        assert!(feed(&mut tracker, &noise(1_000, -70.0, &mut seed), 320));
    }

    #[test]
    fn odd_chunk_sizes_frame_the_same() {
        let mut tracker = SilenceAutoStop::new(Setting::Secs5);
        let mut seed = 7;
        let mut audio = speech(2_000, &mut seed);
        audio.extend(noise(4_900, -70.0, &mut seed));
        assert!(!feed(&mut tracker, &audio, 147));
        assert!(feed(&mut tracker, &noise(200, -70.0, &mut seed), 147));
    }

    #[test]
    fn reset_forgets_the_previous_dictation() {
        let mut tracker = SilenceAutoStop::new(Setting::Secs3);
        let mut seed = 7;
        assert!(!feed(&mut tracker, &speech(1_000, &mut seed), 320));
        assert!(feed(&mut tracker, &noise(3_000, -70.0, &mut seed), 320));
        tracker.reset();
        assert!(!feed(&mut tracker, &noise(10_000, -70.0, &mut seed), 320));
    }
}
