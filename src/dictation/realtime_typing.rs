//! Incremental real-time typing state for streaming Server-mode dictations.
//!
//! Sealed pause segments arrive from background Sarvam calls in arbitrary
//! order. [`SegmentStream`] buffers out-of-order arrivals, emits sequential
//! [`TextEditDelta`] edits in seal order using the same chunk-join rules as the
//! final transcript, and [`diff_typed_to_final`] computes the minimal safe
//! backspace + retype edit once AI Cleanup produces the final text.

use std::collections::BTreeMap;

/// An incremental or final edit to apply to the focused app: send
/// `backspaces` Backspace presses, then type `insert`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TextEditDelta {
    pub backspaces: usize,
    pub insert: String,
}

/// Computes the minimal safe [`TextEditDelta`] to transform `current` (already
/// typed into the focused app) into `target` (the updated joined segments or
/// final AI-cleaned transcript).
///
/// Only reuses a shared prefix up to a safe word/sentence boundary so we never
/// split a word or a Unicode combining cluster mid-character with Backspace.
pub(crate) fn diff_typed_to_final(current: &str, target: &str) -> TextEditDelta {
    if current == target {
        return TextEditDelta {
            backspaces: 0,
            insert: String::new(),
        };
    }
    let prefix_bytes = safe_common_prefix_bytes(current, target);
    TextEditDelta {
        backspaces: current[prefix_bytes..].chars().count(),
        insert: target[prefix_bytes..].to_owned(),
    }
}

fn is_safe_separator_ahead(s: &str) -> bool {
    s.is_empty()
        || s.starts_with(|c: char| {
            c.is_ascii_whitespace() || matches!(c, '.' | ',' | '!' | '?' | ';' | ':')
        })
}

fn safe_common_prefix_bytes(a: &str, b: &str) -> usize {
    let mut last_safe = 0usize;
    let mut common_end = 0usize;
    for ((idx, ca), cb) in a.char_indices().zip(b.chars()) {
        if ca != cb {
            break;
        }
        common_end = idx + ca.len_utf8();
        if ca == ' ' || ca == '\t' || ca == '\n' {
            last_safe = common_end;
        }
    }
    if is_safe_separator_ahead(&a[common_end..]) && is_safe_separator_ahead(&b[common_end..]) {
        common_end
    } else {
        last_safe
    }
}

/// Buffers out-of-order segment transcripts for one capture and emits ordered
/// [`TextEditDelta`] updates as contiguous segments become available.
pub(crate) struct SegmentStream {
    next_seq: usize,
    pending: BTreeMap<usize, Result<String, String>>,
    typed_text: String,
    aborted: bool,
    terms: Vec<String>,
}

impl SegmentStream {
    pub(crate) fn new(terms: Vec<String>) -> Self {
        Self {
            next_seq: 0,
            pending: BTreeMap::new(),
            typed_text: String::new(),
            aborted: false,
            terms,
        }
    }

    pub(crate) fn push_result(&mut self, seq: usize, result: Result<String, String>) {
        if !self.aborted {
            self.pending.insert(seq, result);
        }
    }

    /// Returns the next contiguous delta ready to type, along with the full
    /// `typed_text` value to pass to [`Self::commit_typed`] once the OS key
    /// events actually succeeded.
    pub(crate) fn next_ready(&mut self) -> Option<(TextEditDelta, String)> {
        while !self.aborted {
            let item = self.pending.remove(&self.next_seq)?;
            self.next_seq += 1;
            let Ok(piece) = item else {
                self.aborted = true;
                self.pending.clear();
                return None;
            };
            let trimmed = piece.trim();
            if trimmed.is_empty() {
                continue;
            }
            let next_full = if self.typed_text.is_empty() {
                trimmed.to_owned()
            } else {
                crate::transcription::engine::join_chunk_transcripts(
                    &[self.typed_text.clone(), trimmed.to_owned()],
                    &self.terms,
                )
            };
            let delta = diff_typed_to_final(&self.typed_text, &next_full);
            return Some((delta, next_full));
        }
        None
    }

    pub(crate) fn commit_typed(&mut self, next_full: String) {
        self.typed_text = next_full;
    }

    pub(crate) fn mark_aborted(&mut self) {
        self.aborted = true;
        self.pending.clear();
    }

    pub(crate) fn is_aborted(&self) -> bool {
        self.aborted
    }

    pub(crate) fn typed_text(&self) -> &str {
        &self.typed_text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_reuses_common_word_prefix_and_handles_appends() {
        assert_eq!(
            diff_typed_to_final("Hello world", "Hello world"),
            TextEditDelta {
                backspaces: 0,
                insert: String::new(),
            }
        );
        assert_eq!(
            diff_typed_to_final("Hello world", "Hello world next."),
            TextEditDelta {
                backspaces: 0,
                insert: " next.".into(),
            }
        );
        assert_eq!(
            diff_typed_to_final("Aaj Basav Kumar aayega", "Aaj Basant Kumar aayega."),
            TextEditDelta {
                backspaces: "Basav Kumar aayega".chars().count(),
                insert: "Basant Kumar aayega.".into(),
            }
        );
        assert_eq!(
            diff_typed_to_final("we should do.", "we should do onboarding"),
            TextEditDelta {
                backspaces: 1,
                insert: " onboarding".into(),
            }
        );
        assert_eq!(
            diff_typed_to_final("कल आओ", "कल जाओ"),
            TextEditDelta {
                backspaces: "आओ".chars().count(),
                insert: "जाओ".into(),
            }
        );
    }

    #[test]
    fn segment_stream_orders_out_of_order_segments_and_skips_silence() {
        let mut stream = SegmentStream::new(vec!["Basant".into()]);
        // Segment 2 arrives before segment 0 and 1.
        stream.push_result(2, Ok("Basant will join.".into()));
        assert!(stream.next_ready().is_none());

        // Segment 1 is silence-skipped.
        stream.push_result(1, Ok(String::new()));
        assert!(stream.next_ready().is_none());

        // Segment 0 arrives: now 0, (skip 1), and 2 drain in order.
        stream.push_result(0, Ok("First sentence.".into()));
        let (d0, t0) = stream.next_ready().expect("seg 0");
        assert_eq!(
            d0,
            TextEditDelta {
                backspaces: 0,
                insert: "First sentence.".into(),
            }
        );
        stream.commit_typed(t0);

        let (d2, t2) = stream.next_ready().expect("seg 2");
        assert_eq!(
            d2,
            TextEditDelta {
                backspaces: 0,
                insert: " Basant will join.".into(),
            }
        );
        stream.commit_typed(t2);
        assert!(stream.next_ready().is_none());
        assert_eq!(stream.typed_text(), "First sentence. Basant will join.");
    }

    #[test]
    fn segment_stream_aborts_on_error_without_dropping_prior_typed_text() {
        let mut stream = SegmentStream::new(Vec::new());
        stream.push_result(0, Ok("First part.".into()));
        let (d0, t0) = stream.next_ready().unwrap();
        assert_eq!(d0.insert, "First part.");
        stream.commit_typed(t0);

        stream.push_result(1, Err("network error".into()));
        stream.push_result(2, Ok("Third part.".into()));
        assert!(stream.next_ready().is_none());
        assert!(stream.is_aborted());
        assert_eq!(stream.typed_text(), "First part.");
    }
}
