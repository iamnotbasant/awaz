//! Curated lookup tables for offline local Hinglish cleanup.
//!
//! Every spelling fix must be unambiguous: a Hindi speaker would not mean it
//! as a different Hindi word (for example, `"aap"` is the Hindi pronoun and
//! `"mode"` is a normal English word, so neither is mapped here).

/// Multi-word English/tech spelling fixes, matched whole-word and
/// case-insensitively before single-word fixes. Ordered longest first.
pub(super) const PHRASE_FIXES: &[(&[&str], &str)] = &[(&["primiyar", "pro"], "Premiere Pro")];

/// Single-word Hinglish/English/tech spelling fixes (matched whole-word,
/// case-insensitively; replacement carries exact output casing).
pub(super) const WORD_FIXES: &[(&str, &str)] = &[
    // Observed user-dictation misspellings (TinyASR Roman output).
    ("laiptop", "laptop"),
    ("vidiyo", "video"),
    ("vidio", "video"),
    ("taimlain", "timeline"),
    ("rectation", "dictation"),
    ("dikteshan", "dictation"),
    ("richarj", "recharge"),
    ("richaarj", "recharge"),
    ("phis", "fees"),
    ("pej", "patch"), // Note: kept as requested; could mean "page" in other dictations.
    ("primiyar", "Premiere"),
    ("aavazeb", "Awaz app"),
    ("aavaz", "Awaz"),
    ("ganv", "gaon"),
    ("islie", "isliye"),
    ("mainne", "maine"),
    ("shuroo", "shuru"),
    ("pahle", "pehle"),
    // Devanagari forms (ऑफलाइन / स्लो) transliterate to these.
    ("ophlain", "offline"),
    ("slo", "slow"),
    ("vala", "wala"),
    ("vali", "wali"),
    ("vale", "wale"),
    // Common Hinglish-tech words mangled by Devanagari transliteration.
    ("mobail", "mobile"),
    ("intarnet", "internet"),
    ("kampyutar", "computer"),
    ("softveyar", "software"),
    ("apdet", "update"),
    ("daunlod", "download"),
    ("aplod", "upload"),
    ("skrin", "screen"),
    ("kibord", "keyboard"),
    ("maus", "mouse"),
    ("foto", "photo"),
    ("kaimra", "camera"),
    ("betari", "battery"),
    ("batari", "battery"),
    ("baitari", "battery"),
    ("chaarjar", "charger"),
    ("charjar", "charger"),
    ("hedphon", "headphone"),
    ("hedfon", "headphone"),
    ("spikar", "speaker"),
    ("vaifai", "Wi-Fi"),
    ("waifai", "Wi-Fi"),
    ("blutooth", "Bluetooth"),
    ("blootooth", "Bluetooth"),
    ("yutub", "YouTube"),
    ("yootub", "YouTube"),
    ("vatsap", "WhatsApp"),
    ("vhatsap", "WhatsApp"),
    ("whatsap", "WhatsApp"),
    ("instagraam", "Instagram"),
    ("gugal", "Google"),
    ("krom", "Chrome"),
    ("vebsait", "website"),
    ("imeil", "email"),
    ("eemel", "email"),
    ("pasvard", "password"),
    ("akaunt", "account"),
    ("seting", "setting"),
    ("setings", "settings"),
];

/// Common Hindi/English words (length >= 6) that fuzzy vocabulary matching
/// must never rewrite into a saved term.
pub(super) const FUZZY_STOPLIST: &[&str] = &[
    // Common Hindi words
    "kyunki",
    "isliye",
    "chahiye",
    "chahte",
    "chaloge",
    "tumhara",
    "tumhari",
    "tumhare",
    "hamara",
    "hamari",
    "hamare",
    "humein",
    "unhein",
    "karoon",
    "karega",
    "karegi",
    "karenge",
    "samajh",
    "achha",
    "pahunch",
    "pahunche",
    "nikalna",
    "dekhna",
    "likhna",
    "puchhna",
    // Common English words that may appear in Hinglish dictation
    "offline",
    "online",
    "editing",
    "laptop",
    "mobile",
    "screen",
    "camera",
    "battery",
    "charger",
    "speaker",
    "headphone",
    "keyboard",
    "internet",
    "computer",
    "software",
    "update",
    "download",
    "upload",
    "website",
    "password",
    "account",
    "setting",
    "settings",
    "system",
    "window",
    "folder",
    "script",
    "history",
    "record",
    "stream",
    "result",
    "change",
    "changes",
    "message",
    "browser",
    "network",
    "backup",
    "meeting",
    "office",
    "market",
    "bazaar",
    "dictation",
    "timeline",
    "premiere",
    "recharge",
    "youtube",
    "whatsapp",
    "instagram",
    "google",
    "chrome",
    "bluetooth",
    "before",
    "better",
    "should",
    "please",
    "thanks",
    "people",
    "number",
    "second",
    "minute",
    "always",
    "called",
    "making",
    "working",
    "running",
    "moving",
    "taking",
    "coming",
    "having",
    "giving",
    "getting",
    "looking",
    "because",
    "without",
    "between",
    "through",
    "another",
    "nothing",
    "something",
    "someone",
    "anything",
    "everyone",
];

/// Returns `true` when `lower` must not be fuzzy-matched to a vocabulary term.
pub(super) fn is_fuzzy_stopword(lower: &str) -> bool {
    FUZZY_STOPLIST.contains(&lower)
}

/// Hindi number word value (1..=99), covering common Hinglish spellings and
/// the exact forms emitted by `transliterate::to_roman_hinglish`.
pub(super) fn number_unit(lower: &str) -> Option<u64> {
    Some(match lower {
        "ek" => 1,
        "do" => 2,
        "teen" | "tin" => 3,
        "chaar" | "char" => 4,
        "paanch" | "panch" => 5,
        "chhe" | "che" | "chhah" | "chah" => 6,
        "saat" | "sat" => 7,
        "aath" | "aat" => 8,
        "nau" => 9,
        "das" => 10,
        "gyaarah" | "gyarah" => 11,
        "baarah" | "barah" => 12,
        "terah" => 13,
        "chaudah" | "chodah" => 14,
        "pandrah" => 15,
        "solah" => 16,
        "satrah" => 17,
        "atharah" | "attharah" | "athrah" => 18,
        "unnees" | "unnis" => 19,
        "bees" | "bis" => 20,
        "ikkees" | "ikkis" | "ekees" => 21,
        "baaees" | "baees" | "bais" | "baais" => 22,
        "teees" | "teis" | "teais" => 23,
        "chaubees" | "chaubis" | "chobis" => 24,
        "pachchees" | "pachchis" | "pachis" | "pachees" => 25,
        "chhabbees" | "chhabbis" | "chabbis" => 26,
        "sattaaees" | "sattaees" | "sattais" | "satais" => 27,
        "athaaees" | "atthaees" | "atthais" | "athais" => 28,
        "untees" | "untis" => 29,
        "tees" | "tis" => 30,
        "iktees" | "iktis" | "ekatis" => 31,
        "battees" | "battis" => 32,
        "taintees" | "taintis" => 33,
        "chauntees" | "chauntis" => 34,
        "paintees" | "paintis" => 35,
        "chhattees" | "chhattis" | "chattis" => 36,
        "saintees" | "saintis" => 37,
        "adtees" | "adtis" => 38,
        "untaalees" | "untalis" => 39,
        "chaalees" | "chalis" => 40,
        "iktaalees" | "iktalis" => 41,
        "bayaalees" | "bayalis" => 42,
        "taintaalees" | "taintalis" => 43,
        "chavalees" | "chavalis" | "chawaalees" | "chawalis" => 44,
        "paintaalees" | "paintalis" => 45,
        "chhiyaalees" | "chhiyalis" | "chiyalis" => 46,
        "saintalees" | "saintaalees" | "saintalis" => 47,
        "adtaalees" | "adtalis" => 48,
        "unchaas" | "unchas" => 49,
        "pachaas" | "pachas" => 50,
        "ikyaavan" | "ikyavan" | "ekyavan" => 51,
        "baavan" | "bavan" => 52,
        "tirpan" => 53,
        "chauvan" | "chovan" => 54,
        "pachpan" => 55,
        "chhappan" | "chappan" => 56,
        "sattaavan" | "sattavan" => 57,
        "athaavan" | "atthavan" => 58,
        "unsath" => 59,
        "saath" | "sath" => 60,
        "iksath" | "eksath" => 61,
        "baasath" | "basath" => 62,
        "tirsath" => 63,
        "chausath" | "chaunsath" => 64,
        "painsath" => 65,
        "chhiyaasath" | "chhiyasath" => 66,
        "sadsath" => 67,
        "adsath" => 68,
        "unhattar" => 69,
        "sattar" => 70,
        "ikhattar" | "ekhattar" => 71,
        "bahattar" => 72,
        "tihattar" => 73,
        "chauhattar" => 74,
        "pachhattar" | "pachattar" => 75,
        "chhihattar" => 76,
        "sathattar" | "sattahattar" => 77,
        "athhattar" | "athahattar" => 78,
        "unaasee" | "unasi" => 79,
        "assee" | "assi" => 80,
        "ikyaasee" | "ikyasi" => 81,
        "bayaasee" | "bayasi" => 82,
        "tiraasee" | "tirasi" => 83,
        "chauraasee" | "chaurasi" => 84,
        "pachaasee" | "pachasi" => 85,
        "chhiyaasee" | "chhiyasi" => 86,
        "sataasee" | "satasi" => 87,
        "athaasee" | "atthasi" => 88,
        "nawaasee" | "navasi" => 89,
        "nabbe" => 90,
        "ikyaanve" | "ikyanve" | "ekyanve" => 91,
        "baanve" | "banve" => 92,
        "tiraanve" | "tiranve" => 93,
        "chauraanve" | "chauranve" => 94,
        "pachaanve" | "pachanve" => 95,
        "chhiyaanve" | "chhiyanve" => 96,
        "sataanve" | "sattanve" => 97,
        "athaanve" | "atthanve" => 98,
        "ninyaanve" | "ninyanve" | "ninyanbe" | "ninyaanbe" => 99,
        _ => return None,
    })
}

/// Hindi number scale word value (`sau`, `hazaar`, `lakh`, `crore`).
pub(super) fn number_scale(lower: &str) -> Option<u64> {
    Some(match lower {
        "sau" => 100,
        "hazaar" | "hazar" | "hajar" => 1_000,
        "lakh" | "laakh" => 100_000,
        "crore" | "karod" | "karor" | "kror" => 10_000_000,
        _ => return None,
    })
}

/// `"saath"` / `"sath"` means "with" (`साथ`) far more often than 60 (`साठ`),
/// so never convert it when standing alone.
pub(super) fn is_ambiguous_lone_number(lower: &str) -> bool {
    matches!(lower, "saath" | "sath")
}

/// Following words that disambiguate `das`..=`bees` as a numeric count.
pub(super) fn is_number_context_noun(lower: &str) -> bool {
    matches!(
        lower,
        "wala" | "vala" | "rupaye" | "rupay" | "rupaiye" | "baje" | "saal"
    )
}

/// Sentence-initial interrogative words (`kyunki` = "because" is excluded).
pub(super) fn is_question_starter(lower: &str) -> bool {
    matches!(
        lower,
        "kya"
            | "kaun"
            | "kab"
            | "kahan"
            | "kaha"
            | "kaise"
            | "kyun"
            | "kitna"
            | "kitni"
            | "kitne"
            | "kis"
            | "kisko"
            | "kiski"
            | "kiska"
            | "kaunsi"
    )
}

/// Two-word tags that mark the end of a Hindi/Hinglish question.
pub(super) const QUESTION_ENDERS: &[(&str, &str)] = &[
    ("ya", "nahi"),
    ("hai", "kya"),
    ("hoga", "kya"),
    ("hogi", "kya"),
    ("tha", "kya"),
    ("thi", "kya"),
];
