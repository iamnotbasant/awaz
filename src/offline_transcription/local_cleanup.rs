//! Deterministic, fully local post-transliteration cleanup for Offline
//! TinyASR mode.
//!
//! No network, no LLM, and no cloud API are ever used here. Online/cloud
//! cleanup is completely untouched.
//!
//! Rule order (each step feeds the next):
//! 1. **English/tech spelling fixes** — phrase fixes first, then single-word
//!    whole-word case-insensitive fixes (`tables::PHRASE_FIXES`,
//!    `tables::WORD_FIXES`).
//! 2. **Vocabulary canonicalization** — runs after spelling fixes so the
//!    user's saved spelling wins. First exact case-insensitive whole-word /
//!    phrase replacement (longest term first), then a conservative fuzzy pass
//!    for single-word terms of length ≥ 6 (word length ≥ 6, Levenshtein
//!    distance ≤ 2, unique strictly-closest match; skips exact matches,
//!    Step 1 outputs, and `tables::FUZZY_STOPLIST`). Caller passes empty
//!    `vocab_terms` when vocabulary boost is `Off`.
//! 3. **Hindi number words → digits** — conservative conversion of phrases
//!    containing `sau`/`hazaar`/`lakh`/`crore`, single words ≥ 21 (excluding
//!    `"saath"`/`"sath"` when alone), or `das`..=`bees` followed by
//!    `wala`/`vala`/`rupaye`/`baje`/`saal`. Never merges separate digit groups
//!    and never converts lone `1`..=`9`.
//! 4. **Question mark insertion** — closes trailing question tags (`ya nahi`,
//!    `hai kya`, `hoga kya`, `hogi kya`, `tha kya`, `thi kya`) even when
//!    followed by a comma splice, and marks sentences starting with an
//!    interrogative word (`kyunki` excluded). Leaves `?`/`!` untouched.
//! 5. **Sentence-start capitalization** — uppercases the first alphabetic
//!    character of the text and after `.`/`?`/`!` (+ whitespace) or newline
//!    (digits clear sentence-start state so `"99 wala"` keeps lowercase
//!    `"wala"`). Never lowercases anything else.
//!
//! Live-partial safety: every pass is deterministic and monotonic across
//! growing snapshots (numbers refine as scale/unit words arrive; `?` appears
//! at sentence end without flipping earlier words).

mod tables;

use std::collections::HashSet;

use tables::{
    PHRASE_FIXES, QUESTION_ENDERS, WORD_FIXES, is_ambiguous_lone_number, is_fuzzy_stopword,
    is_number_context_noun, is_question_starter, number_scale, number_unit,
};

#[derive(Clone, Copy)]
struct WordSpan {
    start: usize,
    end: usize,
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn word_spans(text: &str) -> Vec<WordSpan> {
    let mut spans = Vec::new();
    let mut start = None;
    for (idx, ch) in text.char_indices() {
        if is_word_char(ch) {
            if start.is_none() {
                start = Some(idx);
            }
        } else if let Some(s) = start.take() {
            spans.push(WordSpan { start: s, end: idx });
        }
    }
    if let Some(s) = start {
        spans.push(WordSpan {
            start: s,
            end: text.len(),
        });
    }
    spans
}

fn only_ascii_spaces(between: &str) -> bool {
    !between.is_empty() && between.chars().all(|ch| ch == ' ')
}

/// Applies the offline local cleanup pipeline to `input`, using `vocab_terms`
/// for canonical casing and conservative fuzzy matching.
pub(crate) fn clean(input: &str, vocab_terms: &[String]) -> String {
    if input.trim().is_empty() {
        return input.to_owned();
    }
    let (after_fixes, fixed_outputs) = apply_spelling_fixes(input);
    let after_vocab = apply_vocabulary(&after_fixes, vocab_terms, &fixed_outputs);
    let after_numbers = apply_hindi_numbers(&after_vocab);
    let after_questions = apply_question_marks(&after_numbers);
    apply_capitalization(&after_questions)
}

/// Step 1: phrase fixes first, then single-word fixes. Returns the rewritten
/// string and the lowercase set of replacement word pieces so the fuzzy pass
/// in Step 2 never rewrites a word Step 1 just corrected.
fn apply_spelling_fixes(text: &str) -> (String, HashSet<String>) {
    let spans = word_spans(text);
    if spans.is_empty() {
        return (text.to_owned(), HashSet::new());
    }
    let lowers: Vec<String> = spans
        .iter()
        .map(|s| text[s.start..s.end].to_lowercase())
        .collect();

    let mut out = String::with_capacity(text.len());
    let mut fixed_outputs = HashSet::new();
    let mut cursor = 0;
    let mut i = 0;
    while i < spans.len() {
        let mut matched = false;
        for (phrase, replacement) in PHRASE_FIXES {
            let len = phrase.len();
            if i + len <= spans.len() {
                let words_match = (0..len).all(|k| lowers[i + k] == phrase[k]);
                let spaces_ok = (0..len.saturating_sub(1))
                    .all(|k| only_ascii_spaces(&text[spans[i + k].end..spans[i + k + 1].start]));
                if words_match && spaces_ok {
                    out.push_str(&text[cursor..spans[i].start]);
                    out.push_str(replacement);
                    cursor = spans[i + len - 1].end;
                    record_replacement_words(replacement, &mut fixed_outputs);
                    i += len;
                    matched = true;
                    break;
                }
            }
        }
        if matched {
            continue;
        }
        if let Some((_, replacement)) = WORD_FIXES.iter().find(|(from, _)| *from == lowers[i]) {
            out.push_str(&text[cursor..spans[i].start]);
            out.push_str(replacement);
            cursor = spans[i].end;
            record_replacement_words(replacement, &mut fixed_outputs);
        }
        i += 1;
    }
    out.push_str(&text[cursor..]);
    (out, fixed_outputs)
}

fn record_replacement_words(replacement: &str, set: &mut HashSet<String>) {
    for span in word_spans(replacement) {
        set.insert(replacement[span.start..span.end].to_lowercase());
    }
}

/// Step 2: exact case-insensitive vocabulary canonicalization (longest term
/// first), followed by conservative fuzzy matching for single-word terms of
/// length ≥ 6 (unique strictly-best match within edit distance ≤ 2).
fn apply_vocabulary(text: &str, vocab_terms: &[String], fixed_outputs: &HashSet<String>) -> String {
    let mut terms: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for raw in vocab_terms {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_lowercase()) {
            terms.push(trimmed.to_owned());
        }
    }
    if terms.is_empty() {
        return text.to_owned();
    }
    terms.sort_by(|a, b| {
        b.chars()
            .count()
            .cmp(&a.chars().count())
            .then_with(|| a.cmp(b))
    });

    // 2a: exact whole-word/phrase matches (longest term first, non-overlapping).
    let (exact_text, exact_spans) = apply_exact_vocab(text, &terms);

    // 2b: conservative fuzzy pass for eligible single-word terms (len >= 6).
    let fuzzy_terms: Vec<(String, Vec<char>)> = terms
        .iter()
        .filter(|term| {
            !term.contains(char::is_whitespace)
                && term.chars().count() >= 6
                && term.chars().all(char::is_alphabetic)
        })
        .map(|term| (term.clone(), term.to_lowercase().chars().collect()))
        .collect();
    if fuzzy_terms.is_empty() {
        return exact_text;
    }

    let spans = word_spans(&exact_text);
    let mut out = String::with_capacity(exact_text.len());
    let mut cursor = 0;
    for span in spans {
        // Never touch spans written by 2a exact canonicalization.
        if exact_spans
            .iter()
            .any(|&(s, e)| span.start < e && s < span.end)
        {
            continue;
        }
        let word = &exact_text[span.start..span.end];
        if word.chars().count() < 6 || !word.chars().all(char::is_alphabetic) {
            continue;
        }
        let lower = word.to_lowercase();
        if is_fuzzy_stopword(&lower) || fixed_outputs.contains(&lower) {
            continue;
        }
        let word_chars: Vec<char> = lower.chars().collect();
        if let Some(best) = unique_fuzzy_match(&word_chars, &fuzzy_terms) {
            out.push_str(&exact_text[cursor..span.start]);
            out.push_str(best);
            cursor = span.end;
        }
    }
    out.push_str(&exact_text[cursor..]);
    out
}

fn apply_exact_vocab(text: &str, sorted_terms: &[String]) -> (String, Vec<(usize, usize)>) {
    let char_starts: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let chars: Vec<char> = text.chars().collect();
    let total_chars = chars.len();
    let lower_chars: Vec<char> = chars.iter().flat_map(|ch| ch.to_lowercase()).collect();
    // Map lowercase char indices back only when lengths match (common Latin/Devanagari case).
    let simple_case = lower_chars.len() == total_chars;

    let mut candidates: Vec<(usize, usize, usize)> = Vec::new();
    for (term_idx, term) in sorted_terms.iter().enumerate() {
        let term_lower: Vec<char> = term.to_lowercase().chars().collect();
        let term_len = term_lower.len();
        if term_len == 0 || term_len > total_chars {
            continue;
        }
        let search_end = total_chars - term_len;
        for pos in 0..=search_end {
            let prev_ok = pos == 0 || !is_word_char(chars[pos - 1]);
            let next_ok = pos + term_len == total_chars || !is_word_char(chars[pos + term_len]);
            if !prev_ok || !next_ok {
                continue;
            }
            let matches = if simple_case {
                lower_chars[pos..pos + term_len] == term_lower[..]
            } else {
                let start = char_starts[pos];
                let end = if pos + term_len == total_chars {
                    text.len()
                } else {
                    char_starts[pos + term_len]
                };
                text[start..end].to_lowercase() == term_lower.iter().collect::<String>()
            };
            if matches {
                let start = char_starts[pos];
                let end = if pos + term_len == total_chars {
                    text.len()
                } else {
                    char_starts[pos + term_len]
                };
                candidates.push((start, end, term_idx));
            }
        }
    }

    if candidates.is_empty() {
        return (text.to_owned(), Vec::new());
    }

    candidates.sort_by(|a, b| {
        (b.1 - b.0)
            .cmp(&(a.1 - a.0))
            .then_with(|| a.0.cmp(&b.0))
            .then_with(|| a.2.cmp(&b.2))
    });

    let mut selected: Vec<(usize, usize, usize)> = Vec::new();
    for cand in candidates {
        if selected.iter().any(|&(s, e, _)| cand.0 < e && s < cand.1) {
            continue;
        }
        selected.push(cand);
    }
    selected.sort_by_key(|&(s, _, _)| s);

    let mut out = String::with_capacity(text.len());
    let mut new_spans = Vec::with_capacity(selected.len());
    let mut cursor = 0;
    for (start, end, term_idx) in selected {
        out.push_str(&text[cursor..start]);
        let new_start = out.len();
        out.push_str(&sorted_terms[term_idx]);
        new_spans.push((new_start, out.len()));
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    (out, new_spans)
}

fn unique_fuzzy_match<'a>(word: &[char], terms: &'a [(String, Vec<char>)]) -> Option<&'a str> {
    let mut best_dist = 3usize;
    let mut best_term: Option<&'a str> = None;
    let mut tied = false;

    for (saved, term_chars) in terms {
        let len_diff = word.len().abs_diff(term_chars.len());
        if len_diff > 2 {
            continue;
        }
        let Some(dist) = levenshtein_bounded(word, term_chars, 2) else {
            continue;
        };
        if dist < best_dist {
            best_dist = dist;
            best_term = Some(saved.as_str());
            tied = false;
        } else if dist == best_dist {
            tied = true;
        }
    }

    if tied { None } else { best_term }
}

/// Levenshtein distance capped at `max_dist`; returns `None` when distance
/// strictly exceeds `max_dist`.
fn levenshtein_bounded(a: &[char], b: &[char], max_dist: usize) -> Option<usize> {
    let (m, n) = (a.len(), b.len());
    if m.abs_diff(n) > max_dist {
        return None;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for i in 1..=m {
        curr[0] = i;
        let mut row_min = curr[0];
        for j in 1..=n {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
            row_min = row_min.min(curr[j]);
        }
        if row_min > max_dist {
            return None;
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    (prev[n] <= max_dist).then_some(prev[n])
}

/// Step 3: conservative Hindi number words → ASCII digits.
fn apply_hindi_numbers(text: &str) -> String {
    let spans = word_spans(text);
    if spans.is_empty() {
        return text.to_owned();
    }
    let lowers: Vec<String> = spans
        .iter()
        .map(|s| text[s.start..s.end].to_lowercase())
        .collect();

    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut i = 0;
    while i < spans.len() {
        if let Some((consumed, value, has_scale)) = parse_number_run(text, &spans, &lowers, i) {
            let should_convert = if has_scale {
                true
            } else if consumed == 1 {
                let word = lowers[i].as_str();
                if is_ambiguous_lone_number(word) {
                    false
                } else if value >= 21 {
                    true
                } else if (10..=20).contains(&value) {
                    i + 1 < spans.len()
                        && only_ascii_spaces(&text[spans[i].end..spans[i + 1].start])
                        && is_number_context_noun(&lowers[i + 1])
                } else {
                    false
                }
            } else {
                false
            };

            if should_convert {
                out.push_str(&text[cursor..spans[i].start]);
                out.push_str(&value.to_string());
                cursor = spans[i + consumed - 1].end;
                i += consumed;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&text[cursor..]);
    out
}

/// Parses an Indian-numbering phrase starting at token `start`.
/// Returns `(consumed_tokens, value, has_scale)`.
fn parse_number_run(
    text: &str,
    spans: &[WordSpan],
    lowers: &[String],
    start: usize,
) -> Option<(usize, u64, bool)> {
    let mut total: u64 = 0;
    let mut hundreds: u64 = 0;
    let mut pending: u64 = 0;
    let mut last_scale: u64 = u64::MAX;
    let mut has_scale = false;
    let mut consumed = 0;

    let mut idx = start;
    while idx < spans.len() {
        if idx > start && !only_ascii_spaces(&text[spans[idx - 1].end..spans[idx].start]) {
            break;
        }
        let word = lowers[idx].as_str();
        if let Some(unit) = number_unit(word) {
            if pending != 0 {
                break;
            }
            pending = unit;
            consumed += 1;
            idx += 1;
        } else if let Some(scale) = number_scale(word) {
            if scale == 100 {
                if hundreds != 0 {
                    break;
                }
                let mult = if pending == 0 { 1 } else { pending };
                hundreds = mult * 100;
                pending = 0;
                has_scale = true;
                consumed += 1;
                idx += 1;
            } else {
                if scale >= last_scale {
                    break;
                }
                let mult = hundreds + pending;
                if mult == 0 {
                    break;
                }
                total += mult * scale;
                hundreds = 0;
                pending = 0;
                last_scale = scale;
                has_scale = true;
                consumed += 1;
                idx += 1;
            }
        } else {
            break;
        }
    }

    (consumed > 0).then_some((consumed, total + hundreds + pending, has_scale))
}

/// Step 4: inserts `?` at the end of interrogative sentences and after
/// question-closing tags (`ya nahi`, `hai kya`, `hoga kya`, `hogi kya`,
/// `tha kya`, `thi kya`), including comma-spliced tags like `"ya nahi, aaj"`.
fn apply_question_marks(text: &str) -> String {
    let with_tag_breaks = split_comma_question_tags(text);

    // Split into sentences preserving exact terminators (`.`, `!`, `?`, `\n`).
    let mut out = String::with_capacity(with_tag_breaks.len() + 4);
    let mut sent_start = 0;
    for (idx, ch) in with_tag_breaks.char_indices() {
        if matches!(ch, '.' | '!' | '?' | '\n') {
            let segment = &with_tag_breaks[sent_start..idx];
            if ch == '.' && is_question_sentence(segment) {
                out.push_str(segment);
                out.push('?');
            } else if ch == '\n' && is_question_sentence(segment) {
                out.push_str(&replace_trailing_punct_with_question(segment));
                out.push('\n');
            } else {
                out.push_str(segment);
                out.push(ch);
            }
            sent_start = idx + ch.len_utf8();
        }
    }
    let tail = &with_tag_breaks[sent_start..];
    if !tail.trim().is_empty() && is_question_sentence(tail) {
        out.push_str(&replace_trailing_punct_with_question(tail));
    } else {
        out.push_str(tail);
    }
    out
}

/// Turns a comma immediately after a question-closing tag (`"ya nahi,"`,
/// `"hai kya,"`, etc.) into `?`.
fn split_comma_question_tags(text: &str) -> String {
    let spans = word_spans(text);
    if spans.len() < 2 {
        return text.to_owned();
    }
    let lowers: Vec<String> = spans
        .iter()
        .map(|s| text[s.start..s.end].to_lowercase())
        .collect();

    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for i in 1..spans.len() {
        let pair = (lowers[i - 1].as_str(), lowers[i].as_str());
        if !QUESTION_ENDERS.contains(&pair) {
            continue;
        }
        let after = &text[spans[i].end..];
        let ws_len = after
            .char_indices()
            .find(|(_, ch)| !matches!(ch, ' ' | '\t'))
            .map_or(after.len(), |(idx, _)| idx);
        let punct_pos = spans[i].end + ws_len;
        if let Some(comma) = text[punct_pos..].chars().next()
            && comma == ','
        {
            out.push_str(&text[cursor..spans[i].end]);
            out.push('?');
            cursor = punct_pos + comma.len_utf8();
        }
    }
    out.push_str(&text[cursor..]);
    out
}

fn is_question_sentence(segment: &str) -> bool {
    let spans = word_spans(segment);
    if spans.is_empty() {
        return false;
    }
    let first = segment[spans[0].start..spans[0].end].to_lowercase();
    if is_question_starter(&first) {
        return true;
    }
    if spans.len() >= 2 {
        let n = spans.len();
        let prev = segment[spans[n - 2].start..spans[n - 2].end].to_lowercase();
        let last = segment[spans[n - 1].start..spans[n - 1].end].to_lowercase();
        if QUESTION_ENDERS.contains(&(prev.as_str(), last.as_str())) {
            return true;
        }
    }
    false
}

/// Replaces a trailing `.` or `,` (before optional trailing whitespace) with
/// `?`, or inserts `?` right after the last non-whitespace character.
fn replace_trailing_punct_with_question(segment: &str) -> String {
    let trimmed_end = segment.trim_end();
    let trailing_ws = &segment[trimmed_end.len()..];
    if let Some(stripped) = trimmed_end.strip_suffix(['.', ',']) {
        format!("{stripped}?{trailing_ws}")
    } else if trimmed_end.ends_with(['?', '!']) {
        segment.to_owned()
    } else {
        format!("{trimmed_end}?{trailing_ws}")
    }
}

/// Step 5: uppercases the first alphabetic character of the text and after
/// `.`/`?`/`!` (+ whitespace) or newline. Digits clear sentence-start state
/// so `"99 wala"` keeps `"wala"` lowercase. Never lowercases anything else.
fn apply_capitalization(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut capitalize_next = true;
    let mut saw_terminator = false;
    for ch in text.chars() {
        if ch == '\n' {
            capitalize_next = true;
            saw_terminator = false;
            out.push(ch);
        } else if matches!(ch, '.' | '?' | '!') {
            saw_terminator = true;
            out.push(ch);
        } else if ch.is_whitespace() {
            if saw_terminator {
                capitalize_next = true;
                saw_terminator = false;
            }
            out.push(ch);
        } else if ch.is_alphanumeric() {
            if capitalize_next {
                if ch.is_alphabetic() {
                    for upper in ch.to_uppercase() {
                        out.push(upper);
                    }
                } else {
                    out.push(ch);
                }
                capitalize_next = false;
            } else {
                out.push(ch);
            }
            saw_terminator = false;
        } else {
            saw_terminator = false;
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vocab(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn improves_real_user_offline_paragraph() {
        let input = "mera naam basant kumar hai aur main dhadriya charnan ganv se hoon. kal mujhe choron jana hai kyunki meri phis pe jama karni hai aur phone ka richarj bhi 35 hai. 99 vala khatm hone vala hai. kya tum subah 10 baje mere saath chaloge ya nahi, aaj main aavazeb mein offline mode test kiya aur mode se YouTube pej bhi kiya. laiptop par primiyar pro mein vidiyo editing karte hue taimlain bahut slow chal rahi thi. islie mainne socha pahle rectation test kar loon phir kaam shuroo karoon.";
        let terms = vocab(&["Basant Kumar", "Dhadhariya", "Churu", "Awaz", "Morphe"]);
        let expected = "Mera naam Basant Kumar hai aur main Dhadhariya charnan gaon se hoon. Kal mujhe choron jana hai kyunki meri fees pe jama karni hai aur phone ka recharge bhi 35 hai. 99 wala khatm hone wala hai. Kya tum subah 10 baje mere saath chaloge ya nahi? Aaj main Awaz app mein offline mode test kiya aur mode se YouTube patch bhi kiya. Laptop par Premiere Pro mein video editing karte hue timeline bahut slow chal rahi thi. Isliye maine socha pehle dictation test kar loon phir kaam shuru karoon.";
        assert_eq!(clean(input, &terms), expected);
    }

    #[test]
    fn spelling_fixes_handle_phrases_and_words() {
        assert_eq!(
            clean("primiyar pro mein vidiyo editing ki", &[]),
            "Premiere Pro mein video editing ki"
        );
        assert_eq!(
            clean("ophlain mode mein taimlain slo thi", &[]),
            "Offline mode mein timeline slow thi"
        );
        assert_eq!(
            clean(
                "mobail intarnet kampyutar softveyar apdet daunlod aplod skrin kibord maus",
                &[]
            ),
            "Mobile internet computer software update download upload screen keyboard mouse"
        );
        assert_eq!(
            clean(
                "foto kaimra betari chaarjar hedphon spikar vaifai blutooth yutub vatsap instagraam gugal krom vebsait imeil pasvard akaunt seting setings",
                &[]
            ),
            "Photo camera battery charger headphone speaker Wi-Fi Bluetooth YouTube WhatsApp Instagram Google Chrome website email password account setting settings"
        );
        // Never rewrite Hindi pronoun "aap" or normal English word "mode".
        assert_eq!(
            clean("aap offline mode mein ho", &[]),
            "Aap offline mode mein ho"
        );
    }

    #[test]
    fn vocab_exact_casing_and_saved_spelling_wins() {
        let terms = vocab(&["Basant Kumar", "Awaz", "Churu"]);
        assert_eq!(
            clean("basant kumar churu se awaz use karta hai", &terms),
            "Basant Kumar Churu se Awaz use karta hai"
        );
        // Lowercase saved spelling overrides Step 1 default casing.
        assert_eq!(
            clean("main aavaz app use karta hoon", &vocab(&["awaz"])),
            "Main awaz app use karta hoon"
        );
    }

    #[test]
    fn vocab_fuzzy_unique_match_and_guards() {
        let terms = vocab(&["Dhadhariya", "Churu", "Morphe"]);
        // "dhadriya" → "Dhadhariya" (distance 2, unique match, len >= 6)
        assert_eq!(
            clean("main dhadriya se hoon", &terms),
            "Main Dhadhariya se hoon"
        );
        // "choron" → "Churu" is distance 3 and term len 5 (< 6): untouched.
        assert_eq!(clean("kal choron jana hai", &terms), "Kal choron jana hai");
        // Ambiguous tie: neither matches.
        let tied = vocab(&["Abcdef", "Abcdeg"]);
        assert_eq!(clean("main abcdeh hoon", &tied), "Main abcdeh hoon");
        // Strictly closer winner (distance 1 < distance 2).
        let closer = vocab(&["Abcdef", "Abcdgh"]);
        assert_eq!(clean("main abcdez hoon", &closer), "Main Abcdef hoon");
        // Common Hindi/English stoplist word untouched.
        let risky = vocab(&["Kyunko"]);
        assert_eq!(clean("kyunki main gaya", &risky), "Kyunki main gaya");
    }

    #[test]
    fn hindi_numbers_convert_conservatively() {
        assert_eq!(clean("teen sau ninyaanve", &[]), "399");
        assert_eq!(clean("pandrah hazaar", &[]), "15000");
        assert_eq!(clean("do sau", &[]), "200");
        assert_eq!(clean("ek hazaar paanch sau", &[]), "1500");
        assert_eq!(clean("ninyaanve vala", &[]), "99 wala");
        assert_eq!(clean("das baje", &[]), "10 baje");
        assert_eq!(clean("bees rupaye", &[]), "20 rupaye");
        assert_eq!(clean("do lakh pachas hazaar", &[]), "250000");
        // Lone small numbers stay words.
        assert_eq!(clean("ek baat aur do din", &[]), "Ek baat aur do din");
        // "saath" means "with" — never converted alone, only in scale phrases.
        assert_eq!(clean("mere saath chalo", &[]), "Mere saath chalo");
        assert_eq!(clean("saath hazaar", &[]), "60000");
        // Unrelated digit groups never merge.
        assert_eq!(
            clean("richarj bhi 35 hai. 99 vala", &[]),
            "Recharge bhi 35 hai. 99 wala"
        );
    }

    #[test]
    fn question_marks_start_end_and_non_questions() {
        assert_eq!(clean("kya haal hai", &[]), "Kya haal hai?");
        assert_eq!(clean("kaise ho.", &[]), "Kaise ho?");
        assert_eq!(clean("tum chaloge ya nahi", &[]), "Tum chaloge ya nahi?");
        assert_eq!(
            clean("kya tum chaloge ya nahi, aaj dekhte hain", &[]),
            "Kya tum chaloge ya nahi? Aaj dekhte hain"
        );
        assert_eq!(clean("ja rahe ho hai kya", &[]), "Ja rahe ho hai kya?");
        // Already punctuated with ? or ! stays unchanged.
        assert_eq!(clean("kya haal hai?", &[]), "Kya haal hai?");
        assert_eq!(clean("kya baat hai!", &[]), "Kya baat hai!");
        // "kyunki" (because) and mid-sentence "kya" are not questions.
        assert_eq!(clean("kyunki main busy tha.", &[]), "Kyunki main busy tha.");
        assert_eq!(clean("pata nahi kya hua.", &[]), "Pata nahi kya hua.");
    }

    #[test]
    fn capitalization_and_edge_cases() {
        assert_eq!(
            clean("hello. world? test! next", &[]),
            "Hello. World? Test! Next"
        );
        // Proper nouns from fix list / vocab retain inner casing.
        assert_eq!(
            clean("vaifai on hai. primiyar pro kholo.", &[]),
            "Wi-Fi on hai. Premiere Pro kholo."
        );
        // Already-correct text is unchanged.
        let clean_text = "Mera naam Basant Kumar hai. Kya tum ready ho? Haan!";
        assert_eq!(clean(clean_text, &vocab(&["Basant Kumar"])), clean_text);
        // Empty / whitespace input.
        assert_eq!(clean("", &[]), "");
        assert_eq!(clean("   \n  ", &[]), "   \n  ");
    }
}
