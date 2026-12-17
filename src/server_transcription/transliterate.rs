//! Devanagari-to-Roman Hinglish transliteration helpers for Server mode.

use crate::app_settings::{CleanupProvider, ServerSettings};

use super::{ServerCredentials, vocabulary_addendum};

const TRANSLITERATE_ONLY_PROMPT: &str = "Transliterate every Devanagari Hindi word in the text into Roman Hinglish letters. Do not translate to English, do not change meaning or words, keep English and Roman words as they are, and never output Devanagari script. Example: \"मेरा नाम बसंत कुमार है\" -> \"mera naam Basant Kumar hai\". Return only the transliterated text.";

/// True when `text` contains any code point in the Devanagari Unicode block
/// (`U+0900..=U+097F`).
pub(crate) fn contains_devanagari(text: &str) -> bool {
    text.chars().any(|ch| matches!(ch, '\u{0900}'..='\u{097F}'))
}

/// Builds the single transliterate-only retry prompt used when the first
/// cleanup pass still contains Devanagari characters.
pub(crate) fn build_transliterate_only_prompt(vocabulary_terms: &[String]) -> String {
    match vocabulary_addendum(vocabulary_terms) {
        Some(vocab) => format!("{TRANSLITERATE_ONLY_PROMPT}\n\n{vocab}"),
        None => TRANSLITERATE_ONLY_PROMPT.to_owned(),
    }
}

/// Runs the initial cleanup pass and, if the output still contains Devanagari,
/// retries the same cleanup provider ONCE with `transliterate_prompt`. Uses the
/// retry output only if it is non-empty and contains no Devanagari; otherwise
/// fails open to the first cleaned output so text is never lost.
#[cfg(test)]
pub(crate) fn polish_with_devanagari_guard(
    raw: &str,
    initial_prompt: &str,
    transliterate_prompt: &str,
    mut run_provider: impl FnMut(&str, &str) -> Result<String, String>,
) -> Result<String, String> {
    let first = run_provider(raw, initial_prompt)?;
    if !contains_devanagari(&first) {
        return Ok(first);
    }
    tracing::info!(
        "AI cleanup result still contained Devanagari; retrying once with transliterate-only prompt"
    );
    match run_provider(&first, transliterate_prompt) {
        Ok(retried) if !retried.trim().is_empty() && !contains_devanagari(&retried) => Ok(retried),
        Ok(_) | Err(_) => Ok(first),
    }
}

/// Resolves which provider should run the transliterate-only pass when text
/// still contains Devanagari. Reuses the configured cleanup provider even
/// when the AI Cleanup toggle is OFF, or falls back to any configured cleanup
/// credentials when `cleanup_provider` is `Off`.
pub(crate) fn resolve_transliterate_provider(
    settings: &ServerSettings,
    creds: &ServerCredentials,
) -> Option<CleanupProvider> {
    if settings.cleanup_provider != CleanupProvider::Off {
        return Some(settings.cleanup_provider);
    }
    if !creds.gemini_api_key.trim().is_empty()
        && !creds.access_key.trim().is_empty()
        && !settings.address.trim().is_empty()
    {
        return Some(CleanupProvider::Gemini);
    }
    if !creds.groq_api_key.trim().is_empty() {
        return Some(CleanupProvider::Groq);
    }
    settings
        .cleanup_custom_id
        .as_deref()
        .and_then(|id| {
            settings
                .custom_connectors
                .iter()
                .find(|c| c.id == id && c.kind.is_cleanup())
        })
        .map(|_| CleanupProvider::Custom)
}

/// Converts any remaining Devanagari (`U+0900..=U+097F`) to Roman Hinglish
/// using the transliterate-only prompt, independent of the AI Cleanup toggle.
/// Leaves non-Devanagari text untouched without calling any provider, and fails
/// open to `text` on any error or empty/still-Devanagari output.
pub(super) fn transliterate_devanagari_if_needed(
    text: String,
    provider: Option<CleanupProvider>,
    vocabulary_terms: &[String],
    run_provider: &mut impl FnMut(CleanupProvider, &str, &str) -> Result<String, String>,
) -> (String, bool) {
    if !contains_devanagari(&text) {
        return (text, false);
    }
    let Some(provider) = provider else {
        return (text, false);
    };
    let transliterate_prompt = build_transliterate_only_prompt(vocabulary_terms);
    tracing::info!(
        ?provider,
        "Transcript contains Devanagari; running Roman Hinglish transliteration"
    );
    match run_provider(provider, &text, &transliterate_prompt) {
        Ok(converted) if !converted.trim().is_empty() && !contains_devanagari(&converted) => {
            (converted, true)
        }
        Ok(_) | Err(_) => (text, false),
    }
}
