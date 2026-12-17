//! Awaz 1.5.0 UI strings (Vocabulary discoverability, bulk add, and History
//! vocabulary usage note) across all interface languages.

/// Columns: Polish, Chinese (Simplified), Japanese, German, Spanish, Ukrainian.
#[rustfmt::skip]
pub(super) const TRANSLATIONS: &[(&str, [&str; 6])] = &[
    ("Names and words Awaz should spell right (people, places, apps)", ["Nazwy i słowa, które Awaz ma zapisywać poprawnie (osoby, miejsca, aplikacje)", "Awaz 应正确拼写的名称和词语（人名、地名、应用）", "Awaz に正しく綴らせたい名前や単語（人名、地名、アプリ）", "Namen und Wörter, die Awaz richtig schreiben soll (Personen, Orte, Apps)", "Nombres y palabras que Awaz debe escribir bien (personas, lugares, apps)", "Назви й слова, які Awaz має писати правильно (імена, місця, застосунки)"]),
    ("No words yet. Add names of people, places, or apps — for example: Basant Kumar, Dhadhariya, Awaz, Morphe.", ["Brak słów. Dodaj nazwy osób, miejsc lub aplikacji — np.: Basant Kumar, Dhadhariya, Awaz, Morphe.", "暂无词语。请添加人名、地名或应用名称，例如：Basant Kumar, Dhadhariya, Awaz, Morphe。", "まだ単語がありません。人名、地名、アプリ名などを追加してください（例: Basant Kumar, Dhadhariya, Awaz, Morphe）。", "Noch keine Wörter. Füge Namen von Personen, Orten oder Apps hinzu — z. B.: Basant Kumar, Dhadhariya, Awaz, Morphe.", "Aún no hay palabras. Añade nombres de personas, lugares o apps — por ejemplo: Basant Kumar, Dhadhariya, Awaz, Morphe.", "Ще немає слів. Додайте імена людей, назви місць або застосунків — наприклад: Basant Kumar, Dhadhariya, Awaz, Morphe."]),
    ("Quick add (comma or new line separated)", ["Szybkie dodawanie (oddzielone przecinkiem lub nową linią)", "快速添加（用逗号或换行分隔）", "一括追加（カンマまたは改行区切り）", "Schnell hinzufügen (komma- oder zeilengetrennt)", "Añadir rápido (separado por comas o saltos de línea)", "Швидке додавання (через кому або з нового рядка)"]),
    ("Bulk add vocabulary", ["Zbiorcze dodawanie słownictwa", "批量添加词汇", "単語を一括追加", "Vokabular gesammelt hinzufügen", "Añadir vocabulario en lote", "Масове додавання словника"]),
    ("e.g. Basant Kumar, Dhadhariya, Awaz, Morphe", ["np. Basant Kumar, Dhadhariya, Awaz, Morphe", "例如 Basant Kumar, Dhadhariya, Awaz, Morphe", "例: Basant Kumar, Dhadhariya, Awaz, Morphe", "z. B. Basant Kumar, Dhadhariya, Awaz, Morphe", "p. ej. Basant Kumar, Dhadhariya, Awaz, Morphe", "напр. Basant Kumar, Dhadhariya, Awaz, Morphe"]),
    ("Add all", ["Dodaj wszystko", "全部添加", "すべて追加", "Alle hinzufügen", "Añadir todo", "Додати все"]),
    ("Vocabulary holds at most {} terms", ["Słownik mieści maksymalnie {} terminów", "词汇表最多容纳 {} 个词条", "単語帳の上限は {} 件です", "Das Vokabular fasst höchstens {} Begriffe", "El vocabulario admite como máximo {} términos", "Словник вміщує щонайбільше {} термінів"]),
    ("All listed terms are already in your vocabulary", ["Wszystkie podane terminy są już w Twoim słowniku", "列出的所有词语已在您的词汇表中", "入力された単語はすべて既に登録されています", "Alle angegebenen Begriffe sind bereits im Vokabular", "Todos los términos indicados ya están en tu vocabulario", "Усі перелічені терміни вже є у вашому словнику"]),
    ("Added {added} terms (500-term limit reached)", ["Dodano {added} terminów (osiągnięto limit 500)", "已添加 {added} 个词条（已达 500 个上限）", "{added} 件を追加しました（上限 500 件に到達）", "{added} Begriffe hinzugefügt (Limit von 500 erreicht)", "Añadidos {added} términos (límite de 500 alcanzado)", "Додано {added} термінів (досягнуто ліміту 500)"]),
    ("Vocabulary: not used", ["Słownik: nieużyty", "词汇表：未使用", "単語帳: 未使用", "Vokabular: nicht verwendet", "Vocabulario: no usado", "Словник: не використано"]),
    ("Vocabulary: 1 word", ["Słownik: 1 słowo", "词汇表：1 个词", "単語帳: 1 語", "Vokabular: 1 Wort", "Vocabulario: 1 palabra", "Словник: 1 слово"]),
    ("Vocabulary: {} words", ["Słownik: {} słów", "词汇表：{} 个词", "単語帳: {} 語", "Vokabular: {} Wörter", "Vocabulario: {} palabras", "Словник: {} слів"]),
    ("Not used", ["Nieużyte", "未使用", "未使用", "Nicht verwendet", "No usado", "Не використано"]),
    ("1 word", ["1 słowo", "1 个词", "1 語", "1 Wort", "1 palabra", "1 слово"]),
    ("{} words", ["{} słów", "{} 个词", "{} 語", "{} Wörter", "{} palabras", "{} слів"]),
    ("Script: Devanagari → Roman Hinglish", ["Skrypt: dewanagari → łaciński hinglish", "文字：天城文 → 罗马体印英混合语", "文字: デーヴァナーガリー → ローマ字ヒングリッシュ", "Schrift: Devanagari → Lateinisches Hinglish", "Escritura: devanagari → hinglish latino", "Письмо: деванагарі → латинський гінгліш"]),
    ("Script", ["Skrypt", "文字", "文字", "Schrift", "Escritura", "Письмо"]),
    ("Devanagari → Roman Hinglish", ["Dewanagari → łaciński hinglish", "天城文 → 罗马体印英混合语", "デーヴァナーガリー → ローマ字ヒングリッシュ", "Devanagari → Lateinisches Hinglish", "Devanagari → hinglish latino", "Деванагарі → латинський гінгліш"]),
];

#[rustfmt::skip]
pub(super) const PORTUGUESE: &[(&str, &str)] = &[
    ("Names and words Awaz should spell right (people, places, apps)", "Nomes e palavras que o Awaz deve escrever certo (pessoas, lugares, apps)"),
    ("No words yet. Add names of people, places, or apps — for example: Basant Kumar, Dhadhariya, Awaz, Morphe.", "Nenhuma palavra ainda. Adicione nomes de pessoas, lugares ou apps — por exemplo: Basant Kumar, Dhadhariya, Awaz, Morphe."),
    ("Quick add (comma or new line separated)", "Adição rápida (separada por vírgula ou nova linha)"),
    ("Bulk add vocabulary", "Adicionar vocabulário em lote"),
    ("e.g. Basant Kumar, Dhadhariya, Awaz, Morphe", "ex. Basant Kumar, Dhadhariya, Awaz, Morphe"),
    ("Add all", "Adicionar tudo"),
    ("Vocabulary holds at most {} terms", "O vocabulário comporta no máximo {} termos"),
    ("All listed terms are already in your vocabulary", "Todos os termos listados já estão no seu vocabulário"),
    ("Added {added} terms (500-term limit reached)", "Adicionados {added} termos (limite de 500 atingido)"),
    ("Vocabulary: not used", "Vocabulário: não usado"),
    ("Vocabulary: 1 word", "Vocabulário: 1 palavra"),
    ("Vocabulary: {} words", "Vocabulário: {} palavras"),
    ("Not used", "Não usado"),
    ("1 word", "1 palavra"),
    ("{} words", "{} palavras"),
    ("Script: Devanagari → Roman Hinglish", "Escrita: devanágari → hinglish latino"),
    ("Script", "Escrita"),
    ("Devanagari → Roman Hinglish", "Devanágari → hinglish latino"),
];

#[rustfmt::skip]
pub(super) const FRENCH: &[(&str, &str)] = &[
    ("Names and words Awaz should spell right (people, places, apps)", "Noms et mots que Awaz doit écrire correctement (personnes, lieux, apps)"),
    ("No words yet. Add names of people, places, or apps — for example: Basant Kumar, Dhadhariya, Awaz, Morphe.", "Aucun mot pour l'instant. Ajoutez des noms de personnes, de lieux ou d'apps — par exemple : Basant Kumar, Dhadhariya, Awaz, Morphe."),
    ("Quick add (comma or new line separated)", "Ajout rapide (séparé par des virgules ou des retours à la ligne)"),
    ("Bulk add vocabulary", "Ajouter du vocabulaire en masse"),
    ("e.g. Basant Kumar, Dhadhariya, Awaz, Morphe", "ex. Basant Kumar, Dhadhariya, Awaz, Morphe"),
    ("Add all", "Tout ajouter"),
    ("Vocabulary holds at most {} terms", "Le vocabulaire contient au maximum {} termes"),
    ("All listed terms are already in your vocabulary", "Tous les termes indiqués sont déjà dans votre vocabulaire"),
    ("Added {added} terms (500-term limit reached)", "{added} termes ajoutés (limite de 500 atteinte)"),
    ("Vocabulary: not used", "Vocabulaire : non utilisé"),
    ("Vocabulary: 1 word", "Vocabulaire : 1 mot"),
    ("Vocabulary: {} words", "Vocabulaire : {} mots"),
    ("Not used", "Non utilisé"),
    ("1 word", "1 mot"),
    ("{} words", "{} mots"),
    ("Script: Devanagari → Roman Hinglish", "Écriture : devanagari → hinglish latin"),
    ("Script", "Écriture"),
    ("Devanagari → Roman Hinglish", "Devanagari → hinglish latin"),
];

#[rustfmt::skip]
pub(super) const RUSSIAN: &[(&str, &str)] = &[
    ("Names and words Awaz should spell right (people, places, apps)", "Имена и слова, которые Awaz должен писать правильно (люди, места, приложения)"),
    ("No words yet. Add names of people, places, or apps — for example: Basant Kumar, Dhadhariya, Awaz, Morphe.", "Слов пока нет. Добавьте имена людей, названия мест или приложений — например: Basant Kumar, Dhadhariya, Awaz, Morphe."),
    ("Quick add (comma or new line separated)", "Быстрое добавление (через запятую или с новой строки)"),
    ("Bulk add vocabulary", "Массовое добавление слов"),
    ("e.g. Basant Kumar, Dhadhariya, Awaz, Morphe", "напр., Basant Kumar, Dhadhariya, Awaz, Morphe"),
    ("Add all", "Добавить все"),
    ("Vocabulary holds at most {} terms", "Словарь вмещает не более {} терминов"),
    ("All listed terms are already in your vocabulary", "Все указанные термины уже есть в вашем словаре"),
    ("Added {added} terms (500-term limit reached)", "Добавлено {added} терминов (достигнут лимит 500)"),
    ("Vocabulary: not used", "Словарь: не использован"),
    ("Vocabulary: 1 word", "Словарь: 1 слово"),
    ("Vocabulary: {} words", "Словарь: {} слов"),
    ("Not used", "Не использован"),
    ("1 word", "1 слово"),
    ("{} words", "{} слов"),
    ("Script: Devanagari → Roman Hinglish", "Письмо: деванагари → латинский хинглиш"),
    ("Script", "Письмо"),
    ("Devanagari → Roman Hinglish", "Деванагари → латинский хинглиш"),
];

#[rustfmt::skip]
pub(super) const HUNGARIAN: &[(&str, &str)] = &[
    ("Names and words Awaz should spell right (people, places, apps)", "Nevek és szavak, amelyeket a Awaznak helyesen kell írnia (személyek, helyek, appok)"),
    ("No words yet. Add names of people, places, or apps — for example: Basant Kumar, Dhadhariya, Awaz, Morphe.", "Még nincsenek szavak. Adjon hozzá személy-, hely- vagy appneveket — például: Basant Kumar, Dhadhariya, Awaz, Morphe."),
    ("Quick add (comma or new line separated)", "Gyors hozzáadás (vesszővel vagy új sorral elválasztva)"),
    ("Bulk add vocabulary", "Szókincs tömeges hozzáadása"),
    ("e.g. Basant Kumar, Dhadhariya, Awaz, Morphe", "pl. Basant Kumar, Dhadhariya, Awaz, Morphe"),
    ("Add all", "Összes hozzáadása"),
    ("Vocabulary holds at most {} terms", "A szótár legfeljebb {} kifejezést tárolhat"),
    ("All listed terms are already in your vocabulary", "Minden megadott kifejezés már szerepel a szótárban"),
    ("Added {added} terms (500-term limit reached)", "{added} kifejezés hozzáadva (elérte az 500-as korlátot)"),
    ("Vocabulary: not used", "Szótár: nem használt"),
    ("Vocabulary: 1 word", "Szótár: 1 szó"),
    ("Vocabulary: {} words", "Szótár: {} szó"),
    ("Not used", "Nem használt"),
    ("1 word", "1 szó"),
    ("{} words", "{} szó"),
    ("Script: Devanagari → Roman Hinglish", "Írás: dévanágari → latin hinglish"),
    ("Script", "Írás"),
    ("Devanagari → Roman Hinglish", "Dévanágari → latin hinglish"),
];

#[rustfmt::skip]
pub(super) const TURKISH: &[(&str, &str)] = &[
    ("Names and words Awaz should spell right (people, places, apps)", "Awaz'ın doğru yazması gereken adlar ve kelimeler (kişiler, yerler, uygulamalar)"),
    ("No words yet. Add names of people, places, or apps — for example: Basant Kumar, Dhadhariya, Awaz, Morphe.", "Henüz kelime yok. Kişi, yer veya uygulama adları ekleyin — örneğin: Basant Kumar, Dhadhariya, Awaz, Morphe."),
    ("Quick add (comma or new line separated)", "Hızlı ekle (virgül veya yeni satırla ayrılmış)"),
    ("Bulk add vocabulary", "Toplu sözlük ekle"),
    ("e.g. Basant Kumar, Dhadhariya, Awaz, Morphe", "örn. Basant Kumar, Dhadhariya, Awaz, Morphe"),
    ("Add all", "Tümünü ekle"),
    ("Vocabulary holds at most {} terms", "Sözlük en fazla {} terim alabilir"),
    ("All listed terms are already in your vocabulary", "Listelenen tüm terimler zaten sözlüğünüzde"),
    ("Added {added} terms (500-term limit reached)", "{added} terim eklendi (500 sınırına ulaşıldı)"),
    ("Vocabulary: not used", "Sözlük: kullanılmadı"),
    ("Vocabulary: 1 word", "Sözlük: 1 kelime"),
    ("Vocabulary: {} words", "Sözlük: {} kelime"),
    ("Not used", "Kullanılmadı"),
    ("1 word", "1 kelime"),
    ("{} words", "{} kelime"),
    ("Script: Devanagari → Roman Hinglish", "Alfabe: Devanagari → Latin Hinglish"),
    ("Script", "Alfabe"),
    ("Devanagari → Roman Hinglish", "Devanagari → Latin Hinglish"),
];
