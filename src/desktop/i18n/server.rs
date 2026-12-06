//! The Server mode rows' translated strings (Labs › Server mode and
//! General › Server), kept beside [`super::TRANSLATIONS`] so the main table
//! stays under the source cap.

/// Columns: Polish, Chinese (Simplified), Japanese, German, Spanish, Ukrainian.
#[rustfmt::skip]
pub(super) const TRANSLATIONS: &[(&str, [&str; 6])] = &[
    ("Dictation mode", ["Tryb dyktowania", "听写模式", "音声入力モード", "Diktiermodus", "Modo de dictado", "Режим диктування"]),
    ("Local", ["Lokalnie", "本地", "ローカル", "Lokal", "Local", "Локально"]),
    ("Offline", ["Offline", "离线", "オフライン", "Offline", "Sin conexión", "Офлайн"]),
    ("Online", ["Online", "在线", "オンライン", "Online", "En línea", "Онлайн"]),
    ("Server — Sarvam Saaras v4", ["Serwer — Sarvam Saaras v4", "服务器 — Sarvam Saaras v4", "サーバー — Sarvam Saaras v4", "Server — Sarvam Saaras v4", "Servidor — Sarvam Saaras v4", "Сервер — Sarvam Saaras v4"]),
    ("No download — dictation runs on your Awaz server", ["Bez pobierania — dyktowanie działa na twoim serwerze Awaz", "无需下载 — 听写在您的 Awaz 服务器上运行", "ダウンロード不要 — 音声入力は Awaz サーバーで実行されます", "Kein Download — das Diktat läuft auf deinem Awaz-Server", "Sin descarga — el dictado se ejecuta en tu servidor Awaz", "Без завантаження — диктування виконується на вашому сервері Awaz"]),
    ("Server mode", ["Tryb serwera", "服务器模式", "サーバーモード", "Servermodus", "Modo servidor", "Режим сервера"]),
    ("Send dictation to your remote Awaz server instead of running a speech model on this PC", ["Wysyłaj dyktowanie na zdalny serwer Awaz zamiast uruchamiać model mowy na tym komputerze", "将听写发送到远程 Awaz 服务器，而不是在这台电脑上运行语音模型", "この PC で音声モデルを実行する代わりに、リモートの Awaz サーバーに音声入力を送信します", "Diktat an deinen entfernten Awaz-Server senden, statt ein Sprachmodell auf diesem PC auszuführen", "Enviar el dictado a tu servidor remoto de Awaz en lugar de ejecutar un modelo de voz en este PC", "Надсилайте диктування на віддалений сервер Awaz замість запуску мовної моделі на цьому ПК"]),
    ("Server", ["Serwer", "服务器", "サーバー", "Server", "Servidor", "Сервер"]),
    ("Server address", ["Adres serwera", "服务器地址", "サーバーアドレス", "Serveradresse", "Dirección del servidor", "Адреса сервера"]),
    ("Access key", ["Klucz dostępu", "访问密钥", "アクセスキー", "Zugriffsschlüssel", "Clave de acceso", "Ключ доступу"]),
    ("Sarvam API key", ["Klucz API Sarvam", "Sarvam API 密钥", "Sarvam API キー", "Sarvam-API-Schlüssel", "Clave de API de Sarvam", "Ключ API Sarvam"]),
    ("Gemini API key (optional)", ["Klucz API Gemini (opcjonalnie)", "Gemini API 密钥（可选）", "Gemini API キー（任意）", "Gemini-API-Schlüssel (optional)", "Clave de API de Gemini (opcional)", "Ключ API Gemini (необов’язково)"]),
    ("Server script", ["Pismo serwera", "服务器文字", "サーバーの文字", "Schrift des Servers", "Escritura del servidor", "Писемність сервера"]),
    ("Tidy with Gemini", ["Porządkuj z Gemini", "使用 Gemini 整理", "Gemini で整える", "Mit Gemini aufräumen", "Ordenar con Gemini", "Прибирати за допомогою Gemini"]),
    ("Check connection", ["Sprawdź połączenie", "检查连接", "接続を確認", "Verbindung prüfen", "Comprobar la conexión", "Перевірити з’єднання"]),
    ("Connection", ["Połączenie", "连接", "接続", "Verbindung", "Conexión", "З’єднання"]),
    ("Keys are kept in Windows Credential Manager, never in settings", ["Klucze są przechowywane w Menedżerze poświadczeń Windows, nigdy w ustawieniach", "密钥保存在 Windows 凭据管理器中，绝不保存在设置里", "キーは Windows 資格情報マネージャーに保存され、設定には保存されません", "Schlüssel liegen im Windows-Anmeldeinformationsmanager, nie in den Einstellungen", "Las claves se guardan en el Administrador de credenciales de Windows, nunca en los ajustes", "Ключі зберігаються в диспетчері облікових даних Windows, а не в налаштуваннях"]),
];

/// Brazilian Portuguese, for the strings above.
#[rustfmt::skip]
pub(super) const PORTUGUESE: &[(&str, &str)] = &[
    ("Dictation mode", "Modo de ditado"),
    ("Local", "Local"),
    ("Offline", "Offline"),
    ("Online", "Online"),
    ("Server — Sarvam Saaras v4", "Servidor — Sarvam Saaras v4"),
    ("No download — dictation runs on your Awaz server", "Sem download — o ditado corre no seu servidor Awaz"),
    ("Server mode", "Modo servidor"),
    ("Send dictation to your remote Awaz server instead of running a speech model on this PC", "Enviar o ditado para o seu servidor remoto Awaz em vez de executar um modelo de voz neste PC"),
    ("Server", "Servidor"),
    ("Server address", "Endereço do servidor"),
    ("Access key", "Chave de acesso"),
    ("Sarvam API key", "Chave de API Sarvam"),
    ("Gemini API key (optional)", "Chave de API Gemini (opcional)"),
    ("Server script", "Escrita do servidor"),
    ("Tidy with Gemini", "Arrumar com o Gemini"),
    ("Check connection", "Verificar a ligação"),
    ("Connection", "Ligação"),
    ("Keys are kept in Windows Credential Manager, never in settings", "As chaves ficam no Gestor de Credenciais do Windows, nunca nas definições"),
];

/// French, for the strings above.
#[rustfmt::skip]
pub(super) const FRENCH: &[(&str, &str)] = &[
    ("Dictation mode", "Mode de dictée"),
    ("Local", "Local"),
    ("Offline", "Hors ligne"),
    ("Online", "En ligne"),
    ("Server — Sarvam Saaras v4", "Serveur — Sarvam Saaras v4"),
    ("No download — dictation runs on your Awaz server", "Aucun téléchargement — la dictée s’exécute sur votre serveur Awaz"),
    ("Server mode", "Mode serveur"),
    ("Send dictation to your remote Awaz server instead of running a speech model on this PC", "Envoyer la dictée vers votre serveur Awaz distant au lieu d’exécuter un modèle vocal sur ce PC"),
    ("Server", "Serveur"),
    ("Server address", "Adresse du serveur"),
    ("Access key", "Clé d’accès"),
    ("Sarvam API key", "Clé API Sarvam"),
    ("Gemini API key (optional)", "Clé API Gemini (facultatif)"),
    ("Server script", "Écriture du serveur"),
    ("Tidy with Gemini", "Nettoyer avec Gemini"),
    ("Check connection", "Vérifier la connexion"),
    ("Connection", "Connexion"),
    ("Keys are kept in Windows Credential Manager, never in settings", "Les clés sont conservées dans le Gestionnaire d’identifiants Windows, jamais dans les réglages"),
];

/// Russian, for the strings above.
#[rustfmt::skip]
pub(super) const RUSSIAN: &[(&str, &str)] = &[
    ("Dictation mode", "Режим диктовки"),
    ("Local", "Локально"),
    ("Offline", "Офлайн"),
    ("Online", "Онлайн"),
    ("Server — Sarvam Saaras v4", "Сервер — Sarvam Saaras v4"),
    ("No download — dictation runs on your Awaz server", "Без загрузки — диктовка выполняется на вашем сервере Awaz"),
    ("Server mode", "Режим сервера"),
    ("Send dictation to your remote Awaz server instead of running a speech model on this PC", "Отправлять диктовку на удалённый сервер Awaz вместо запуска речевой модели на этом ПК"),
    ("Server", "Сервер"),
    ("Server address", "Адрес сервера"),
    ("Access key", "Ключ доступа"),
    ("Sarvam API key", "Ключ API Sarvam"),
    ("Gemini API key (optional)", "Ключ API Gemini (необязательно)"),
    ("Server script", "Письменность сервера"),
    ("Tidy with Gemini", "Приводить в порядок с Gemini"),
    ("Check connection", "Проверить соединение"),
    ("Connection", "Соединение"),
    ("Keys are kept in Windows Credential Manager, never in settings", "Ключи хранятся в диспетчере учётных данных Windows, а не в настройках"),
];

/// Hungarian, for the strings above.
#[rustfmt::skip]
pub(super) const HUNGARIAN: &[(&str, &str)] = &[
    ("Dictation mode", "Diktálási mód"),
    ("Local", "Helyi"),
    ("Offline", "Offline"),
    ("Online", "Online"),
    ("Server — Sarvam Saaras v4", "Kiszolgáló — Sarvam Saaras v4"),
    ("No download — dictation runs on your Awaz server", "Letöltés nélkül — a diktálás az Awaz-kiszolgálón fut"),
    ("Server mode", "Kiszolgáló mód"),
    ("Send dictation to your remote Awaz server instead of running a speech model on this PC", "A diktálást a távoli Awaz-kiszolgálóra küldi, ahelyett hogy beszédmodellt futtatna ezen a PC-n"),
    ("Server", "Kiszolgáló"),
    ("Server address", "Kiszolgáló címe"),
    ("Access key", "Hozzáférési kulcs"),
    ("Sarvam API key", "Sarvam API-kulcs"),
    ("Gemini API key (optional)", "Gemini API-kulcs (nem kötelező)"),
    ("Server script", "Kiszolgáló írásmódja"),
    ("Tidy with Gemini", "Rendszerezés Geminivel"),
    ("Check connection", "Kapcsolat ellenőrzése"),
    ("Connection", "Kapcsolat"),
    ("Keys are kept in Windows Credential Manager, never in settings", "A kulcsok a Windows Hitelesítőadat-kezelőjében vannak, soha nem a beállításokban"),
];

/// Turkish, for the strings above.
#[rustfmt::skip]
pub(super) const TURKISH: &[(&str, &str)] = &[
    ("Dictation mode", "Dikte modu"),
    ("Local", "Yerel"),
    ("Offline", "Çevrimdışı"),
    ("Online", "Çevrimiçi"),
    ("Server — Sarvam Saaras v4", "Sunucu — Sarvam Saaras v4"),
    ("No download — dictation runs on your Awaz server", "İndirme yok — dikte, Awaz sunucunuzda çalışır"),
    ("Server mode", "Sunucu modu"),
    ("Send dictation to your remote Awaz server instead of running a speech model on this PC", "Dikteyi bu bilgisayarda bir konuşma modeli çalıştırmak yerine uzak Awaz sunucunuza gönderin"),
    ("Server", "Sunucu"),
    ("Server address", "Sunucu adresi"),
    ("Access key", "Erişim anahtarı"),
    ("Sarvam API key", "Sarvam API anahtarı"),
    ("Gemini API key (optional)", "Gemini API anahtarı (isteğe bağlı)"),
    ("Server script", "Sunucu yazısı"),
    ("Tidy with Gemini", "Gemini ile düzenle"),
    ("Check connection", "Bağlantıyı denetle"),
    ("Connection", "Bağlantı"),
    ("Keys are kept in Windows Credential Manager, never in settings", "Anahtarlar Windows Kimlik Bilgisi Yöneticisi'nde tutulur, asla ayarlarda değil"),
];
