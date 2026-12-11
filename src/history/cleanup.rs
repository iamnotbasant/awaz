//! Cleanup summaries for History: what AI cleanup did to an entry, how long
//! it took, and which prompt ran. Kept in its own module so `history.rs`
//! stays under the 1,500-line code-shape cap.

use super::{CleanupOutcomeKind, CleanupRecord};

/// The label shown for the built-in cleanup prompt in every provider.
pub const DEFAULT_CLEANUP_PROMPT_LABEL: &str = "Default cleanup prompt";

/// The label shown when cleanup ran with the user's edited prompt.
pub const CUSTOM_CLEANUP_PROMPT_LABEL: &str = "Custom cleanup prompt";

/// Word-level changes between `raw` and `cleaned`: words removed plus words
/// added, from a longest-common-subsequence word diff. Long texts fall back
/// to a positional count so the cost stays bounded.
pub fn cleanup_word_changes(raw: &str, cleaned: &str) -> u64 {
    let a: Vec<&str> = raw.split_whitespace().collect();
    let b: Vec<&str> = cleaned.split_whitespace().collect();
    if a.len() > 400 || b.len() > 400 {
        let shared = a.iter().zip(b.iter()).filter(|(x, y)| x == y).count();
        return (a.len() + b.len() - 2 * shared) as u64;
    }
    let mut prev = vec![0usize; b.len() + 1];
    let mut curr = vec![0usize; b.len() + 1];
    for word_a in &a {
        for (j, word_b) in b.iter().enumerate() {
            curr[j + 1] = if word_a == word_b {
                prev[j] + 1
            } else {
                prev[j + 1].max(curr[j])
            };
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    let lcs = prev[b.len()];
    (a.len() + b.len() - 2 * lcs) as u64
}

/// A measured cleanup duration as `2.3s`, or "—" when it was never recorded.
pub fn format_cleanup_duration(duration_ms: Option<u64>) -> String {
    match duration_ms {
        Some(ms) => format!("{:.1}s", ms as f64 / 1_000.0),
        None => "—".to_owned(),
    }
}

/// One-line cleanup summary for a History row: provider, measured time,
/// and what changed — or "—" where the entry never recorded it.
pub fn cleanup_summary(record: &CleanupRecord) -> String {
    match record.kind {
        CleanupOutcomeKind::Off => "Cleanup off".to_owned(),
        CleanupOutcomeKind::Failed => "Cleanup failed — raw text shown".to_owned(),
        CleanupOutcomeKind::Cleaned => {
            let provider = record.provider.as_deref().unwrap_or("Cleaned");
            let time = format_cleanup_duration(record.duration_ms);
            let result = match record.word_changes {
                Some(0) => "No changes".to_owned(),
                Some(n) => format!("{n} word changes"),
                None => "—".to_owned(),
            };
            format!("Cleanup: {provider} · {time} · {result}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_changes_counts_removed_plus_added_words() {
        assert_eq!(cleanup_word_changes("hello world", "hello world"), 0);
        assert_eq!(
            cleanup_word_changes(
                "um please schedule the design review for tomorrow at ten",
                "Please schedule the design review for tomorrow at 10:00 AM."
            ),
            6
        );
        assert_eq!(cleanup_word_changes("one two three", "one two"), 1);
        assert_eq!(cleanup_word_changes("", ""), 0);
    }

    #[test]
    fn summary_never_fakes_missing_data() {
        let cleaned = CleanupRecord {
            kind: CleanupOutcomeKind::Cleaned,
            provider: Some("Gemini".into()),
            error: None,
            duration_ms: Some(2_300),
            word_changes: Some(4),
            prompt_label: Some("Default cleanup prompt".into()),
            prompt_text: None,
        };
        assert_eq!(
            cleanup_summary(&cleaned),
            "Cleanup: Gemini · 2.3s · 4 word changes"
        );
        let unchanged = CleanupRecord {
            word_changes: Some(0),
            ..cleaned.clone()
        };
        assert!(cleanup_summary(&unchanged).ends_with("No changes"));
        // An old entry that never recorded a duration or a count shows "—".
        let legacy = CleanupRecord {
            duration_ms: None,
            word_changes: None,
            ..cleaned
        };
        assert_eq!(cleanup_summary(&legacy), "Cleanup: Gemini · — · —");
        assert_eq!(format_cleanup_duration(None), "—");
        assert_eq!(format_cleanup_duration(Some(2_300)), "2.3s");
    }
}
