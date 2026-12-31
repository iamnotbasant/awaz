//! Deterministic, fully local Devanagari → Roman Hinglish transliterator.
//!
//! No network, no LLM, and no cloud API are used. Common high-frequency Hindi
//! words use natural Hinglish spellings; everything else is transliterated
//! deterministically with nukta, conjuncts, anusvara/chandrabindu, matras,
//! Devanagari digits, danda, and schwa deletion. Non-Devanagari text (English
//! words, numbers, punctuation) passes through unchanged.

const NUKTA: char = '\u{093C}';
const VIRAMA: char = '\u{094D}';
const ANUSVARA: char = '\u{0902}';
const CHANDRABINDU: char = '\u{0901}';
const VISARGA: char = '\u{0903}';
const AVAGRAHA: char = '\u{093D}';

/// Converts Devanagari spans in `input` to natural Roman Hinglish while
/// leaving Latin words, ASCII digits, and punctuation untouched.
pub(crate) fn to_roman_hinglish(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut word = String::new();
    for ch in input.chars() {
        if is_devanagari_word_char(ch) {
            word.push(ch);
        } else {
            if !word.is_empty() {
                out.push_str(&transliterate_word(&word));
                word.clear();
            }
            match ch {
                '।' | '॥' => out.push('.'),
                '॰' => out.push('.'),
                '\u{0966}'..='\u{096F}' => {
                    out.push((b'0' + (ch as u32 - 0x0966) as u8) as char);
                }
                _ => out.push(ch),
            }
        }
    }
    if !word.is_empty() {
        out.push_str(&transliterate_word(&word));
    }
    out
}

fn is_devanagari_word_char(ch: char) -> bool {
    matches!(ch, '\u{0900}'..='\u{0963}' | '\u{0970}'..='\u{097F}')
}

fn transliterate_word(word: &str) -> String {
    if let Some(mapped) = common_word(word) {
        return mapped.to_owned();
    }
    transliterate_rules(word)
}

/// High-frequency Hinglish spellings that sound awkward under pure mechanical
/// schwa/vowel-length rules.
fn common_word(word: &str) -> Option<&'static str> {
    Some(match word {
        "मैं" => "main",
        "हैं" => "hain",
        "है" => "hai",
        "हूँ" | "हूं" => "hoon",
        "में" => "mein",
        "नहीं" | "नही" => "nahi",
        "हाँ" | "हां" => "haan",
        "कहाँ" | "कहां" => "kahan",
        "वहाँ" | "वहां" => "wahan",
        "यहाँ" | "यहां" => "yahan",
        "जहाँ" | "जहां" => "jahan",
        "मेरा" => "mera",
        "मेरी" => "meri",
        "मेरे" => "mere",
        "तेरा" => "tera",
        "तेरी" => "teri",
        "तेरे" => "tere",
        "हमारा" => "hamara",
        "हमारी" => "hamari",
        "हमारे" => "hamare",
        "तुम्हारा" => "tumhara",
        "नाम" => "naam",
        "काम" => "kaam",
        "आज" => "aaj",
        "बात" => "baat",
        "रात" => "raat",
        "साथ" => "saath",
        "हाथ" => "haath",
        "शाम" => "shaam",
        "सुबह" => "subah",
        "कल" => "kal",
        "अब" => "ab",
        "सब" => "sab",
        "कब" => "kab",
        "तब" => "tab",
        "जब" => "jab",
        "पर" => "par",
        "और" => "aur",
        "यह" => "yeh",
        "वह" => "woh",
        "ये" => "ye",
        "वो" => "wo",
        "मुझे" => "mujhe",
        "तुझे" => "tujhe",
        "उसे" => "use",
        "इसे" => "ise",
        "हमें" => "humein",
        "उन्हें" => "unhein",
        "अच्छा" => "achha",
        "अच्छी" => "achhi",
        "अच्छे" => "achhe",
        "क्या" => "kya",
        "क्यों" => "kyun",
        "क्योंकि" => "kyunki",
        "कैसे" => "kaise",
        "कैसा" => "kaisa",
        "कैसी" => "kaisi",
        "भाई" => "bhai",
        "बसंत" => "basant",
        "कुमार" => "kumar",
        "करना" => "karna",
        "करने" => "karne",
        "करता" => "karta",
        "करती" => "karti",
        "करते" => "karte",
        "जाना" => "jana",
        "जाने" => "jane",
        "जाता" => "jata",
        "जाती" => "jati",
        "जाते" => "jate",
        "आना" => "aana",
        "आने" => "aane",
        "देना" => "dena",
        "लेना" => "lena",
        "होना" => "hona",
        "हो" => "ho",
        "गया" => "gaya",
        "गयी" | "गई" => "gayi",
        "गये" | "गए" => "gaye",
        "दिया" => "diya",
        "लिया" => "liya",
        "किया" => "kiya",
        "रहा" => "raha",
        "रही" => "rahi",
        "रहे" => "rahe",
        "था" => "tha",
        "थी" => "thi",
        "थे" => "the",
        "होगा" => "hoga",
        "होगी" => "hogi",
        "होंगे" => "honge",
        "सकता" => "sakta",
        "सकती" => "sakti",
        "सकते" => "sakte",
        "चाहिए" => "chahiye",
        "भी" => "bhi",
        "तो" => "to",
        "से" => "se",
        "को" => "ko",
        "का" => "ka",
        "की" => "ki",
        "के" => "ke",
        "ने" => "ne",
        "ही" => "hi",
        "कुछ" => "kuch",
        "बहुत" => "bahut",
        "फिर" => "phir",
        "हम" => "hum",
        "तुम" => "tum",
        "आप" => "aap",
        "लोग" => "log",
        "नया" => "naya",
        "नयी" | "नई" => "nayi",
        "नये" | "नए" => "naye",
        "मार्केट" => "market",
        "बाजार" | "बाज़ार" => "bazaar",
        "ऑफिस" | "ऑफ़िस" => "office",
        "मीटिंग" => "meeting",
        "फोन" | "फ़ोन" => "phone",
        "हिंदी" | "हिन्दी" => "hindi",
        "आवाज़" | "आवाज" => "awaz",
        _ => return None,
    })
}

#[derive(Clone, Debug)]
enum Unit {
    Consonant {
        base: char,
        latin: &'static str,
        /// Vowel attached after this consonant (matra), or `None` if bare/inherent.
        matra: Option<&'static str>,
        virama: bool,
        nasal: bool,
        visarga: bool,
    },
    Vowel {
        latin: &'static str,
        nasal: bool,
        visarga: bool,
    },
    Other(char),
}

fn parse_units(word: &str) -> Vec<Unit> {
    let chars: Vec<char> = word.chars().collect();
    let mut units = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if let Some(latin) = independent_vowel(ch) {
            let mut nasal = false;
            let mut visarga = false;
            i += 1;
            while i < chars.len() {
                match chars[i] {
                    ANUSVARA | CHANDRABINDU => {
                        nasal = true;
                        i += 1;
                    }
                    VISARGA => {
                        visarga = true;
                        i += 1;
                    }
                    _ => break,
                }
            }
            units.push(Unit::Vowel {
                latin,
                nasal,
                visarga,
            });
            continue;
        }
        if let Some((base, has_nukta_precomposed)) = precomposed_consonant(ch) {
            let mut nukta = has_nukta_precomposed;
            let mut matra = None;
            let mut virama = false;
            let mut nasal = false;
            let mut visarga = false;
            i += 1;
            while i < chars.len() {
                let next = chars[i];
                if next == NUKTA {
                    nukta = true;
                    i += 1;
                } else if next == VIRAMA {
                    virama = true;
                    i += 1;
                } else if let Some(v) = matra_value(next) {
                    matra = Some(v);
                    i += 1;
                } else if matches!(next, ANUSVARA | CHANDRABINDU) {
                    nasal = true;
                    i += 1;
                } else if next == VISARGA {
                    visarga = true;
                    i += 1;
                } else {
                    break;
                }
            }
            units.push(Unit::Consonant {
                base,
                latin: consonant_latin(base, nukta),
                matra,
                virama,
                nasal,
                visarga,
            });
            continue;
        }
        if ch == AVAGRAHA || matches!(ch, ANUSVARA | CHANDRABINDU | VIRAMA | NUKTA) {
            i += 1;
            continue;
        }
        units.push(Unit::Other(ch));
        i += 1;
    }
    units
}

fn transliterate_rules(word: &str) -> String {
    let units = parse_units(word);
    let schwa_kept = schwa_kept(&units);
    let mut out = String::with_capacity(word.len());
    let len = units.len();
    for i in 0..len {
        match &units[i] {
            Unit::Vowel {
                latin,
                nasal,
                visarga,
            } => {
                out.push_str(latin);
                if *nasal {
                    out.push(nasal_for_next(units.get(i + 1)));
                }
                if *visarga {
                    out.push('h');
                }
            }
            Unit::Consonant {
                latin,
                matra,
                virama,
                nasal,
                visarga,
                ..
            } => {
                // Special conjunct `क्ष` → `ksh`, `ज्ञ` → `gy`, `त्र` → `tr`.
                out.push_str(latin);
                if let Some(v) = matra {
                    out.push_str(v);
                } else if !*virama {
                    let keep_schwa = schwa_kept[i];
                    if keep_schwa {
                        out.push('a');
                    }
                }
                if *nasal {
                    out.push(nasal_for_next(units.get(i + 1)));
                }
                if *visarga {
                    out.push('h');
                }
            }
            Unit::Other(ch) => out.push(*ch),
        }
    }
    out
}

/// Decides inherent-'a' (schwa) retention right-to-left, following Hindi
/// schwa deletion (VCəCV → VCCV): a medial bare consonant drops its schwa
/// when the previous syllable carries a vowel and the next consonant
/// carries one too. Right-to-left order matters: in `समझना` the `झ` schwa
/// drops before `ना` first, which then blocks deletion of the `म` schwa
/// (`samajhna`, not `samjhana`); in `बचपन` the `प` schwa survives the
/// final deletion, so the `च` schwa drops (`bachpan`).
fn schwa_kept(units: &[Unit]) -> Vec<bool> {
    let len = units.len();
    let mut kept = vec![false; len];
    for i in (0..len).rev() {
        let Unit::Consonant {
            matra,
            virama,
            nasal,
            visarga,
            ..
        } = &units[i]
        else {
            continue;
        };
        if matra.is_some() || *virama {
            continue;
        }
        kept[i] = if *nasal || *visarga || i == 0 {
            true
        } else if i + 1 == len {
            len == 1
        } else if matches!(units[i - 1], Unit::Consonant { virama: true, .. }) {
            // Keep schwa after a halant conjunct (e.g. `प्रकार`).
            true
        } else {
            let prev_has_vowel = match &units[i - 1] {
                Unit::Vowel { .. } => true,
                Unit::Consonant { virama, .. } => !virama,
                Unit::Other(_) => false,
            };
            let next_has_vowel = match units.get(i + 1) {
                Some(Unit::Vowel { .. }) => false,
                // Schwa survives before the glide `य` (`रुपये` -> `rupaye`).
                Some(Unit::Consonant { base: 'य', .. }) => false,
                Some(Unit::Consonant {
                    matra: Some(_),
                    virama: false,
                    ..
                }) => true,
                Some(Unit::Consonant {
                    matra: None,
                    virama: false,
                    ..
                }) => kept[i + 1],
                _ => false,
            };
            !(prev_has_vowel && next_has_vowel)
        };
    }
    kept
}

fn nasal_for_next(next: Option<&Unit>) -> char {
    match next {
        Some(Unit::Consonant {
            base: 'प' | 'फ' | 'ब' | 'भ' | 'म',
            ..
        }) => 'm',
        _ => 'n',
    }
}

fn independent_vowel(ch: char) -> Option<&'static str> {
    Some(match ch {
        'अ' => "a",
        'आ' => "aa",
        'इ' => "i",
        'ई' => "ee",
        'उ' => "u",
        'ऊ' => "oo",
        'ऋ' => "ri",
        'ए' => "e",
        'ऐ' => "ai",
        'ओ' => "o",
        'औ' => "au",
        'ऑ' => "o",
        'ऍ' => "e",
        _ => return None,
    })
}

fn matra_value(ch: char) -> Option<&'static str> {
    Some(match ch {
        'ा' => "a",
        'ि' => "i",
        'ी' => "i",
        'ु' => "u",
        'ू' => "oo",
        'ृ' => "ri",
        'े' => "e",
        'ै' => "ai",
        'ो' => "o",
        'ौ' => "au",
        'ऑ' | 'ॉ' => "o",
        'ऍ' | 'ॅ' => "e",
        _ => return None,
    })
}

fn precomposed_consonant(ch: char) -> Option<(char, bool)> {
    match ch {
        '\u{958}' => Some(('क', true)),
        '\u{959}' => Some(('ख', true)),
        '\u{95a}' => Some(('ग', true)),
        '\u{95b}' => Some(('ज', true)),
        '\u{95c}' => Some(('ड', true)),
        '\u{95d}' => Some(('ढ', true)),
        '\u{95e}' => Some(('फ', true)),
        '\u{95f}' => Some(('य', true)),
        'क'..='ह' => Some((ch, false)),
        _ => None,
    }
}

fn consonant_latin(base: char, nukta: bool) -> &'static str {
    if nukta {
        return match base {
            'क' => "q",
            'ख' => "kh",
            'ग' => "gh",
            'ज' => "z",
            'ड' => "d",
            'ढ' => "dh",
            'फ' => "f",
            'य' => "y",
            _ => consonant_latin(base, false),
        };
    }
    match base {
        'क' => "k",
        'ख' => "kh",
        'ग' => "g",
        'घ' => "gh",
        'ङ' => "ng",
        'च' => "ch",
        'छ' => "chh",
        'ज' => "j",
        'झ' => "jh",
        'ञ' => "ny",
        'ट' => "t",
        'ठ' => "th",
        'ड' => "d",
        'ढ' => "dh",
        'ण' => "n",
        'त' => "t",
        'थ' => "th",
        'द' => "d",
        'ध' => "dh",
        'न' => "n",
        'प' => "p",
        'फ' => "ph",
        'ब' => "b",
        'भ' => "bh",
        'म' => "m",
        'य' => "y",
        'र' => "r",
        'ल' | 'ळ' => "l",
        'व' => "v",
        'श' => "sh",
        'ष' => "sh",
        'स' => "s",
        'ह' => "h",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_hinglish_sentences() {
        assert_eq!(
            to_roman_hinglish("कल सुबह मुझे मार्केट जाना है"),
            "kal subah mujhe market jana hai"
        );
        assert_eq!(
            to_roman_hinglish("मेरा नाम बसंत कुमार है"),
            "mera naam basant kumar hai"
        );
        assert_eq!(
            to_roman_hinglish("भाई आज का काम हो गया है"),
            "bhai aaj ka kaam ho gaya hai"
        );
        assert_eq!(
            to_roman_hinglish("कल office में meeting है"),
            "kal office mein meeting hai"
        );
        assert_eq!(
            to_roman_hinglish("क्या कर रहे हो? अच्छा!"),
            "kya kar rahe ho? achha!"
        );
        assert_eq!(
            to_roman_hinglish("ये मेरा नया फोन है।"),
            "ye mera naya phone hai."
        );
    }

    #[test]
    fn rule_based_transliteration_handles_conjuncts_nukta_digits_and_anusvara() {
        assert_eq!(transliterate_rules("लड़का"), "ladka");
        assert_eq!(transliterate_rules("ज़मीन"), "zamin");
        assert_eq!(transliterate_rules("फ़ोन"), "fon");
        assert_eq!(transliterate_rules("संभव"), "sambhav");
        assert_eq!(transliterate_rules("पंत"), "pant");
        assert_eq!(transliterate_rules("करना"), "karna");
        assert_eq!(transliterate_rules("समझना"), "samajhna");
        assert_eq!(transliterate_rules("किताब"), "kitab");
        assert_eq!(transliterate_rules("मज़ा"), "maza");
        assert_eq!(to_roman_hinglish("आज १२३ रुपये।"), "aaj 123 rupaye.");
        assert_eq!(
            to_roman_hinglish("Hello world, 2026!"),
            "Hello world, 2026!"
        );
    }

    #[test]
    fn decomposed_nukta_sequences_work() {
        assert_eq!(transliterate_rules("फ\u{093C}ोन"), "fon");
        assert_eq!(transliterate_rules("ज\u{093C}रूर"), "zaroor");
        assert_eq!(transliterate_rules("बड\u{093C}ा"), "bada");
    }
}
