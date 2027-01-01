//! Incremental real-time typing state for streaming dictations.
//!
//! Live typing during recording is strictly **append-only**: once text is on
//! screen it is never deleted or rewritten until the single final correction
//! computed by [`diff_typed_to_final`] at finish.
//!
//! - [`SegmentStream`] buffers out-of-order Sarvam pause segments, tracks the
//!   logical chunk-joined transcript separately from the screen text so chunk
//!   seams never trigger live backspaces or duplicate words, and emits ordered
//!   append-only [`TextEditDelta`] updates in seal order.
//! - [`StablePrefixTyper`] consumes cumulative offline snapshots (e.g. TinyASR)
//!   and only appends words that survived one revision unchanged and sit behind
//!   a [`LIVE_HOLDBACK_WORDS`] tail holdback.

use std::collections::BTreeMap;

/// Trailing word kept untyped during live cumulative-snapshot typing so
/// revisions inside the active tail (ASR updates or local cleanup) settle
/// before appearing on screen.
pub(crate) const LIVE_HOLDBACK_WORDS: usize = 1;

/// Whether live real-time typing should start for a capture: only when the
/// user enabled `realtime_typing` and a target window was captured.
pub(crate) fn live_typing_starts(enabled: bool, has_target: bool) -> bool {
    enabled && has_target
}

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

/// Returns the byte length of the prefix of `s` leaving the last
/// `holdback_words` whitespace-delimited words untyped, trimmed of trailing
/// whitespace so successive appends carry their own leading separator without
/// leaving a dangling or doubled space.
fn holdback_prefix_bytes(s: &str, holdback_words: usize) -> usize {
    if holdback_words == 0 {
        return s.trim_end().len();
    }
    let mut word_starts: Vec<usize> = Vec::new();
    let mut in_word = false;
    for (idx, ch) in s.char_indices() {
        if ch.is_whitespace() {
            in_word = false;
        } else if !in_word {
            word_starts.push(idx);
            in_word = true;
        }
    }
    if word_starts.len() <= holdback_words {
        return 0;
    }
    let cutoff = word_starts[word_starts.len() - holdback_words];
    s[..cutoff].trim_end().len()
}

/// Append-only live typer for cumulative offline snapshots (TinyASR + local
/// cleanup).
///
/// A snapshot prefix is eligible to type only when it both:
/// 1. lies within the safe word-boundary common prefix of the previous and
///    current snapshots (survived one revision unchanged), and
/// 2. leaves the last [`LIVE_HOLDBACK_WORDS`] word untyped.
///
/// Typed text is trimmed of trailing whitespace so the next append supplies its
/// own leading space or attaches punctuation cleanly without doubled/dangling
/// spaces.
pub(crate) struct StablePrefixTyper {
    typed_text: String,
    prev_snapshot: Option<String>,
    aborted: bool,
}

impl StablePrefixTyper {
    pub(crate) fn new() -> Self {
        Self {
            typed_text: String::new(),
            prev_snapshot: None,
            aborted: false,
        }
    }

    /// Consumes a cumulative snapshot and returns an append-only delta
    /// (`backspaces == 0`) plus the updated full `typed_text` to commit via
    /// [`Self::commit_typed`] after OS typing succeeds, or `None` when nothing
    /// new is stable yet.
    pub(crate) fn push_snapshot(&mut self, snapshot: &str) -> Option<(TextEditDelta, String)> {
        if self.aborted {
            return None;
        }
        let prev = self.prev_snapshot.replace(snapshot.to_owned())?;
        let common_bytes = safe_common_prefix_bytes(&prev, snapshot);
        let holdback_bytes = holdback_prefix_bytes(snapshot, LIVE_HOLDBACK_WORDS);
        let stable = snapshot[..common_bytes.min(holdback_bytes)].trim_end();
        // Never backspace during live typing. If already-typed text was revised
        // (for example, local cleanup revising words that already passed the
        // holdback window), pause this round without deleting or duplicating;
        // later snapshots may realign, and finish() fixes any residue once.
        let remainder = stable.strip_prefix(&self.typed_text)?;
        if remainder.is_empty() {
            return None;
        }
        Some((
            TextEditDelta {
                backspaces: 0,
                insert: remainder.to_owned(),
            },
            stable.to_owned(),
        ))
    }

    pub(crate) fn commit_typed(&mut self, next_full: String) {
        self.typed_text = next_full;
    }

    pub(crate) fn mark_aborted(&mut self) {
        self.aborted = true;
    }

    pub(crate) fn is_aborted(&self) -> bool {
        self.aborted
    }

    pub(crate) fn typed_text(&self) -> &str {
        &self.typed_text
    }
}

/// Buffers out-of-order segment transcripts for one capture and emits ordered
/// append-only [`TextEditDelta`] updates as contiguous segments become
/// available.
///
/// Tracks the logical chunk-joined transcript separately from the exact text
/// typed on screen so a join revision (such as stripping a dangling period at a
/// seam) never sends live backspaces or duplicates words on later segments.
pub(crate) struct SegmentStream {
    next_seq: usize,
    pending: BTreeMap<usize, Result<String, String>>,
    logical_text: String,
    pending_logical: Option<String>,
    typed_text: String,
    aborted: bool,
    terms: Vec<String>,
}

impl SegmentStream {
    pub(crate) fn new(terms: Vec<String>) -> Self {
        Self {
            next_seq: 0,
            pending: BTreeMap::new(),
            logical_text: String::new(),
            pending_logical: None,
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

    /// Returns the next contiguous append-only delta (`backspaces == 0`) ready
    /// to type, along with the updated full screen `typed_text` value to pass
    /// to [`Self::commit_typed`] once the OS key events actually succeeded.
    pub(crate) fn next_ready(&mut self) -> Option<(TextEditDelta, String)> {
        while !self.aborted {
            let item = self.pending.remove(&self.next_seq)?;
            self.next_seq += 1;
            let Ok(piece) = item else {
                self.mark_aborted();
                return None;
            };
            let trimmed = piece.trim();
            if trimmed.is_empty() {
                continue;
            }
            let next_logical = if self.logical_text.is_empty() {
                trimmed.to_owned()
            } else {
                crate::transcription::engine::join_chunk_transcripts(
                    &[self.logical_text.clone(), trimmed.to_owned()],
                    &self.terms,
                )
            };
            // Diff against `logical_text` (not screen `typed_text`) to extract
            // only this segment's new contribution after any seam rewrite.
            let diff = diff_typed_to_final(&self.logical_text, &next_logical);
            if diff.insert.is_empty() {
                self.logical_text = next_logical;
                continue;
            }
            let delta = TextEditDelta {
                backspaces: 0,
                insert: diff.insert,
            };
            let next_typed = format!("{}{}", self.typed_text, delta.insert);
            self.pending_logical = Some(next_logical);
            return Some((delta, next_typed));
        }
        None
    }

    pub(crate) fn commit_typed(&mut self, next_typed: String) {
        self.typed_text = next_typed;
        if let Some(logical) = self.pending_logical.take() {
            self.logical_text = logical;
        }
    }

    pub(crate) fn mark_aborted(&mut self) {
        self.aborted = true;
        self.pending.clear();
        self.pending_logical = None;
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

    fn apply_delta(screen: &mut String, delta: &TextEditDelta) {
        let mut chars: Vec<char> = screen.chars().collect();
        let keep = chars.len().saturating_sub(delta.backspaces);
        chars.truncate(keep);
        screen.clear();
        screen.extend(chars);
        screen.push_str(&delta.insert);
    }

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

    #[test]
    fn segment_stream_join_revision_is_append_only_and_tracks_screen_text() {
        let mut stream = SegmentStream::new(Vec::new());
        let mut screen = String::new();

        // Segment 0 ends with a dangling period that joining with segment 1 strips.
        stream.push_result(0, Ok("we should do.".into()));
        let (d0, t0) = stream.next_ready().expect("seg 0");
        assert_eq!(d0.backspaces, 0);
        assert_eq!(d0.insert, "we should do.");
        apply_delta(&mut screen, &d0);
        stream.commit_typed(t0);

        stream.push_result(1, Ok("Onboarding audits.".into()));
        let (d1, t1) = stream.next_ready().expect("seg 1");
        assert_eq!(d1.backspaces, 0);
        assert_eq!(d1.insert, " onboarding audits.");
        apply_delta(&mut screen, &d1);
        stream.commit_typed(t1);
        assert_eq!(screen, "we should do. onboarding audits.");
        assert_eq!(stream.typed_text(), screen);

        // Segment 2 must join against logical text and never duplicate segment 1.
        stream.push_result(2, Ok("And review.".into()));
        let (d2, t2) = stream.next_ready().expect("seg 2");
        assert_eq!(d2.backspaces, 0);
        assert_eq!(d2.insert, " And review.");
        apply_delta(&mut screen, &d2);
        stream.commit_typed(t2);
        assert_eq!(screen, "we should do. onboarding audits. And review.");
        assert_eq!(stream.typed_text(), screen);

        // Final correction fixes the retained dangling period once.
        let final_text = "we should do onboarding audits. And review.";
        let final_delta = diff_typed_to_final(stream.typed_text(), final_text);
        apply_delta(&mut screen, &final_delta);
        assert_eq!(screen, final_text);
    }

    #[test]
    fn live_typing_starts_requires_setting_and_target() {
        assert!(!live_typing_starts(false, true));
        assert!(!live_typing_starts(false, false));
        assert!(!live_typing_starts(true, false));
        assert!(live_typing_starts(true, true));
    }

    #[test]
    fn stable_prefix_enforces_holdback_and_one_revision_survival() {
        let mut typer = StablePrefixTyper::new();

        // First snapshot >1 word only primes `prev_snapshot`.
        assert!(typer.push_snapshot("one two").is_none());
        assert_eq!(typer.typed_text(), "");

        // Same snapshot a second time: first word survived and sits behind the 1-word holdback.
        let (d1, t1) = typer.push_snapshot("one two").expect("first stable word");
        assert_eq!(d1.backspaces, 0);
        assert_eq!(d1.insert, "one");
        assert_eq!(t1, "one");
        assert!(!t1.ends_with(' '));
        typer.commit_typed(t1);

        // Repeating the identical snapshot emits nothing.
        assert!(typer.push_snapshot("one two").is_none());

        // Short snapshots (<= LIVE_HOLDBACK_WORDS) never type anything.
        let mut short = StablePrefixTyper::new();
        assert!(short.push_snapshot("one").is_none());
        assert!(short.push_snapshot("one").is_none());
        assert_eq!(short.typed_text(), "");

        // A word that changed before surviving one revision is not typed.
        let mut revised = StablePrefixTyper::new();
        assert!(revised.push_snapshot("one two").is_none());
        assert!(revised.push_snapshot("won two").is_none());
        assert_eq!(revised.typed_text(), "");
    }

    #[test]
    fn stable_prefix_absorbs_revising_shrinking_and_regrowing_partials() {
        let mut typer = StablePrefixTyper::new();
        let mut screen = String::new();
        let snapshots = [
            "aaj subah hum",
            "aaj subah hum park",
            "aaj subah hum park ga",
            "aaj subah hum park gaye aur",
            "aaj subah hum park gaye",
            "aaj subah hum park gaye aur chai",
            "aaj subah hum park gaye aur chai piya",
            "aaj subah hum park gaye aur chai piya tha",
        ];

        for snap in snapshots {
            if let Some((delta, next_full)) = typer.push_snapshot(snap) {
                assert_eq!(delta.backspaces, 0);
                assert!(next_full.starts_with(typer.typed_text()));
                assert!(!next_full.ends_with(' '));
                apply_delta(&mut screen, &delta);
                typer.commit_typed(next_full);
                assert_eq!(typer.typed_text(), screen);
                assert!(snap.starts_with(typer.typed_text()));
            }
        }

        let last = snapshots[snapshots.len() - 1];
        assert!(!typer.typed_text().is_empty());
        assert!(last.starts_with(typer.typed_text()));
        assert_eq!(typer.typed_text(), "aaj subah hum park gaye aur chai piya");

        let final_text = "Aaj subah hum park gaye aur chai piya tha.";
        let final_delta = diff_typed_to_final(typer.typed_text(), final_text);
        apply_delta(&mut screen, &final_delta);
        assert_eq!(screen, final_text);
    }

    #[test]
    fn stable_prefix_absorbs_local_cleanup_revisions_in_holdback() {
        // Simulates offline local cleanup revising capitalization, vocabulary
        // casing, and number words while still inside the 1-word holdback or
        // before surviving one revision.
        let mut typer = StablePrefixTyper::new();
        let mut screen = String::new();
        let snapshots = [
            "mera naam basant",
            "Mera naam Basant Kumar hai aur",
            "Mera naam Basant Kumar hai aur mujhe",
            "Mera naam Basant Kumar hai aur mujhe teen sau",
            "Mera naam Basant Kumar hai aur mujhe 300 rupaye",
            "Mera naam Basant Kumar hai aur mujhe 300 rupaye chahiye aaj",
            "Mera naam Basant Kumar hai aur mujhe 300 rupaye chahiye aaj hi",
        ];

        for snap in snapshots {
            if let Some((delta, next_full)) = typer.push_snapshot(snap) {
                assert_eq!(delta.backspaces, 0);
                apply_delta(&mut screen, &delta);
                typer.commit_typed(next_full);
                assert_eq!(typer.typed_text(), screen);
                assert!(snap.starts_with(typer.typed_text()));
            }
        }

        assert_eq!(
            typer.typed_text(),
            "Mera naam Basant Kumar hai aur mujhe 300 rupaye chahiye aaj"
        );
        let final_text = "Mera naam Basant Kumar hai aur mujhe 300 rupaye chahiye aaj hi.";
        let final_delta = diff_typed_to_final(typer.typed_text(), final_text);
        apply_delta(&mut screen, &final_delta);
        assert_eq!(screen, final_text);
    }

    #[test]
    fn stable_prefix_stalls_on_cleanup_revision_outside_holdback_and_finish_fixes_it() {
        // With a 1-word holdback, "teen sau" can be typed before local cleanup
        // turns it into "300". Live typing must stall without backspaces and
        // the final correction must rewrite it to the cleaned final text.
        let mut typer = StablePrefixTyper::new();
        let mut screen = String::new();

        assert!(typer.push_snapshot("mujhe teen sau rupaye").is_none());
        let (d0, t0) = typer
            .push_snapshot("mujhe teen sau rupaye")
            .expect("teen sau typed before cleanup");
        assert_eq!(d0.backspaces, 0);
        assert_eq!(d0.insert, "mujhe teen sau");
        apply_delta(&mut screen, &d0);
        typer.commit_typed(t0);

        // Local cleanup now rewrites the already-typed "teen sau" to "300".
        for snap in [
            "mujhe 300 rupaye",
            "mujhe 300 rupaye chahiye",
            "mujhe 300 rupaye chahiye aaj",
        ] {
            assert!(typer.push_snapshot(snap).is_none());
            assert_eq!(screen, "mujhe teen sau");
            assert_eq!(typer.typed_text(), "mujhe teen sau");
        }

        let final_text = "Mujhe 300 rupaye chahiye aaj.";
        let final_delta = diff_typed_to_final(typer.typed_text(), final_text);
        apply_delta(&mut screen, &final_delta);
        assert_eq!(screen, final_text);
    }

    #[test]
    fn stable_prefix_tail_jitter_is_monotonic_and_append_only() {
        let mut typer = StablePrefixTyper::new();
        let mut screen = String::new();
        let mut seen_prefixes = vec![String::new()];
        let snapshots = [
            "kal subah",
            "kal subha",
            "kal subah hum",
            "kal subah hum ja",
            "kal subah hum jaayenge",
            "kal subah hum jayenge",
            "kal subah hum jayenge office",
            "kal subah hum jayenge, office",
            "kal subah hum jayenge, office me",
            "kal subah hum jayenge, office mein",
            "kal subah hum jayenge, office mein meeting",
        ];

        for snap in snapshots {
            let before = typer.typed_text().to_owned();
            if let Some((delta, next_full)) = typer.push_snapshot(snap) {
                assert_eq!(delta.backspaces, 0);
                assert!(next_full.len() >= before.len());
                assert!(next_full.starts_with(&before));
                apply_delta(&mut screen, &delta);
                typer.commit_typed(next_full);
                assert_eq!(typer.typed_text(), screen);
                seen_prefixes.push(typer.typed_text().to_owned());
            }
            let current = typer.typed_text();
            assert!(
                snap.starts_with(current) || seen_prefixes.iter().any(|p| p == current),
                "typed text {current:?} is neither a prefix of {snap:?} nor a stalled prior prefix"
            );
        }

        let final_text = "Kal subah hum jayenge, office mein meeting hai.";
        let final_delta = diff_typed_to_final(typer.typed_text(), final_text);
        apply_delta(&mut screen, &final_delta);
        assert_eq!(screen, final_text);
    }

    #[test]
    fn stable_prefix_stalls_without_backspaces_on_divergence_and_can_realign() {
        let mut typer = StablePrefixTyper::new();
        let mut screen = String::new();

        assert!(typer.push_snapshot("mera naam basant hai yaar").is_none());
        let (d0, t0) = typer
            .push_snapshot("mera naam basant hai yaar")
            .expect("initial stable prefix");
        assert_eq!(d0.backspaces, 0);
        assert_eq!(d0.insert, "mera naam basant hai");
        apply_delta(&mut screen, &d0);
        typer.commit_typed(t0);

        // Already-typed text is revised ("mera" -> "Mera"): never backspace or duplicate.
        assert!(
            typer
                .push_snapshot("Mera naam Basant hai yaar aaj")
                .is_none()
        );
        assert!(
            typer
                .push_snapshot("Mera naam Basant hai yaar aaj kal")
                .is_none()
        );
        assert_eq!(screen, "mera naam basant hai");
        assert_eq!(typer.typed_text(), "mera naam basant hai");

        // If later snapshots realign to the typed prefix, appending resumes cleanly.
        assert!(
            typer
                .push_snapshot("mera naam basant hai yaar aaj")
                .is_none()
        );
        let (d1, t1) = typer
            .push_snapshot("mera naam basant hai yaar aaj")
            .expect("realigned append");
        assert_eq!(d1.backspaces, 0);
        assert_eq!(d1.insert, " yaar");
        apply_delta(&mut screen, &d1);
        typer.commit_typed(t1);
        assert_eq!(screen, "mera naam basant hai yaar");

        // Aborted typer emits nothing further.
        typer.mark_aborted();
        assert!(typer.is_aborted());
        assert!(
            typer
                .push_snapshot("mera naam basant hai yaar aaj kal")
                .is_none()
        );
        assert!(
            typer
                .push_snapshot("mera naam basant hai yaar aaj kal")
                .is_none()
        );
    }

    #[test]
    fn stable_prefix_handles_punctuation_and_unicode_without_splitting() {
        let mut typer = StablePrefixTyper::new();
        assert!(typer.push_snapshot("one two three four five").is_none());
        let (d0, t0) = typer.push_snapshot("one two three four five").unwrap();
        assert_eq!(d0.insert, "one two three four");
        typer.commit_typed(t0);

        // Comma added right after the last typed word attaches with no dangling space.
        assert!(typer.push_snapshot("one two three four, five").is_none());
        let (d1, t1) = typer.push_snapshot("one two three four, five six").unwrap();
        assert_eq!(d1.backspaces, 0);
        assert_eq!(d1.insert, ", five");
        typer.commit_typed(t1);
        assert_eq!(typer.typed_text(), "one two three four, five");

        // Devanagari combining cluster stays intact at word boundaries.
        let mut hi = StablePrefixTyper::new();
        assert!(hi.push_snapshot("किताब अच्छी है और वह").is_none());
        let (hd0, ht0) = hi.push_snapshot("किताब अच्छी है और वह").unwrap();
        assert_eq!(hd0.backspaces, 0);
        assert_eq!(hd0.insert, "किताब अच्छी है और");
        hi.commit_typed(ht0);
        // Partial syllable change inside an already-typed word stalls without deleting.
        assert!(hi.push_snapshot("किताब अच्छा है और वह").is_none());
        assert_eq!(hi.typed_text(), "किताब अच्छी है और");

        // Partial syllable change inside an untyped word does not split it.
        let mut hi2 = StablePrefixTyper::new();
        assert!(hi2.push_snapshot("किताब अच्छी है").is_none());
        let (hd1, ht1) = hi2.push_snapshot("किताब अच्छा है").unwrap();
        assert_eq!(hd1.backspaces, 0);
        assert_eq!(hd1.insert, "किताब");
        hi2.commit_typed(ht1);
        assert_eq!(hi2.typed_text(), "किताब");
    }
}
