//! The few words Windows shows for Riplet outside its own windows. Everything else is in `src/i18n`.
use std::sync::atomic::{AtomicUsize, Ordering};

/// The same codes as `appLanguages` in `src/i18n/index.ts`; a test below checks it.
pub const CODES: [&str; 10] = ["en", "de", "es", "fr", "it", "pl", "pt", "ru", "ja", "zh"];
/// For Windows, which wants a region too.
#[cfg(windows)]
const REGIONS: [&str; 10] = [
    "en-US", "de-DE", "es-ES", "fr-FR", "it-IT", "pl-PL", "pt-BR", "ru-RU", "ja-JP", "zh-CN",
];

#[rustfmt::skip]
const WORDS: &[[&str; 10]] = &[
    ["Open Riplet", "Riplet öffnen", "Abrir Riplet", "Ouvrir Riplet", "Apri Riplet", "Otwórz Riplet", "Abrir o Riplet", "Открыть Riplet", "Riplet を開く", "打开 Riplet"],
    ["Quit Riplet", "Riplet beenden", "Salir de Riplet", "Quitter Riplet", "Esci da Riplet", "Zakończ Riplet", "Sair do Riplet", "Выйти из Riplet", "Riplet を終了", "退出 Riplet"],
    ["Ready", "Bereit", "Listo", "Prêt", "Pronto", "Gotowe", "Pronto", "Готово", "準備完了", "就绪"],
    ["Starting", "Startet", "Iniciando", "Démarrage", "Avvio", "Uruchamianie", "Iniciando", "Запуск", "開始中", "正在启动"],
    ["Paused", "Pause", "En pausa", "En pause", "In pausa", "Wstrzymano", "Pausado", "Пауза", "一時停止中", "已暂停"],
    ["Recording", "Nimmt auf", "Grabando", "Enregistrement", "Registrazione", "Nagrywanie", "Gravando", "Запись", "録音中", "正在录音"],
    ["Processing", "Wird verarbeitet", "Procesando", "Traitement", "Elaborazione", "Przetwarzanie", "Processando", "Обработка", "処理中", "正在处理"],
    ["Inserting", "Wird eingefügt", "Insertando", "Insertion", "Inserimento", "Wstawianie", "Inserindo", "Вставка", "挿入中", "正在插入"],
    ["Review pending", "Bitte prüfen", "Por revisar", "À vérifier", "Da controllare", "Do sprawdzenia", "Para revisar", "Нужна проверка", "確認待ち", "待检查"],
    ["Cancelled", "Abgebrochen", "Cancelado", "Annulé", "Annullato", "Anulowano", "Cancelado", "Отменено", "キャンセル済み", "已取消"],
    ["Error", "Fehler", "Error", "Erreur", "Errore", "Błąd", "Erro", "Ошибка", "エラー", "错误"],
    ["Open audio", "Audio öffnen", "Abrir audio", "Ouvrir un audio", "Apri audio", "Otwórz dźwięk", "Abrir áudio", "Открыть аудио", "音声を開く", "打开音频"],
    ["Audio files", "Audiodateien", "Archivos de audio", "Fichiers audio", "File audio", "Pliki dźwiękowe", "Arquivos de áudio", "Аудиофайлы", "音声ファイル", "音频文件"],
];

static LANGUAGE: AtomicUsize = AtomicUsize::new(0);

/// `system` follows Windows. Windows languages that Riplet does not have become English.
pub fn supported(setting: &str) -> bool {
    setting == "system" || CODES.contains(&setting)
}

pub fn resolve(setting: &str) -> &'static str {
    let wanted = if setting == "system" {
        system()
    } else {
        setting
    };
    CODES
        .iter()
        .find(|code| **code == wanted)
        .copied()
        .unwrap_or("en")
}

#[cfg(windows)]
fn system() -> &'static str {
    // Riplet sets a language for its own process, so only the one of the user counts here.
    let language = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    match language & 0x3ff {
        0x04 => "zh",
        0x07 => "de",
        0x0a => "es",
        0x0c => "fr",
        0x10 => "it",
        0x11 => "ja",
        0x15 => "pl",
        0x16 => "pt",
        0x19 => "ru",
        _ => "en",
    }
}
#[cfg(not(windows))]
fn system() -> &'static str {
    "en"
}

pub fn set_language(setting: &str) {
    let code = resolve(setting);
    let index = CODES.iter().position(|item| *item == code).unwrap_or(0);
    LANGUAGE.store(index, Ordering::Relaxed);
    // The file picker belongs to Windows and takes its buttons from here, if Windows has the language.
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Globalization::{SetProcessPreferredUILanguages, MUI_LANGUAGE_NAME};
        // Windows expects a double-null-terminated list.
        let list: Vec<u16> = REGIONS[index].encode_utf16().chain([0, 0]).collect();
        let mut count = 0;
        SetProcessPreferredUILanguages(MUI_LANGUAGE_NAME, list.as_ptr(), &mut count);
    }
}

/// The word in the language of the app. An unknown one stays as it is.
pub fn word(english: &str) -> &str {
    find(english, LANGUAGE.load(Ordering::Relaxed))
}

fn find(english: &str, language: usize) -> &str {
    WORDS
        .iter()
        .find(|row| row[0] == english)
        .map_or(english, |row| row[language])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_are_found_and_unknown_ones_become_english() {
        assert_eq!(resolve("de"), "de");
        assert_eq!(resolve("nl"), "en");
        assert!(CODES.contains(&resolve("system")));
        assert!(supported("system") && supported("ja") && !supported("DE") && !supported(""));
        assert_eq!(find("Ready", 1), "Bereit");
        assert_eq!(find("Something else", 1), "Something else");
        assert!(WORDS.iter().flatten().all(|word| !word.trim().is_empty()));
    }

    #[test]
    fn interface_offers_the_same_languages() {
        let source = include_str!("../../src/i18n/index.ts");
        let mut offered: Vec<_> = source
            .lines()
            .filter_map(|line| line.trim().strip_prefix("{ code: '"))
            .filter_map(|line| line.split_once('\''))
            .map(|(code, _)| code)
            .collect();
        let mut codes = CODES.to_vec();
        offered.sort_unstable();
        codes.sort_unstable();
        assert_eq!(offered, codes);
    }

    #[test]
    fn translated_messages_exist_in_rust() {
        let sources = [
            include_str!("audio.rs"),
            include_str!("audio/import.rs"),
            include_str!("downloader.rs"),
            include_str!("inference.rs"),
            include_str!("lib.rs"),
            include_str!("model_config.rs"),
            include_str!("pieces.rs"),
            include_str!("remote.rs"),
            include_str!("scratchpad.rs"),
            include_str!("secrets.rs"),
            include_str!("storage.rs"),
            include_str!("streaming.rs"),
            include_str!("whisper.rs"),
            include_str!("windows.rs"),
            include_str!("windows/audio.rs"),
            include_str!("windows/desktop.rs"),
            include_str!("workflow.rs"),
        ]
        .concat();
        let messages = include_str!("../../src/i18n/messages.ts");
        let (from_rust, _) = messages.split_once("// From this side").unwrap();
        let mut checked = 0;
        for line in from_rust.lines() {
            let Some(text) = line
                .trim()
                .strip_prefix('\'')
                .and_then(|line| line.strip_suffix("',"))
            else {
                continue;
            };
            // `{reason}` has another name in Rust, so only the words around it are compared.
            for part in text.split(['{', '}']).step_by(2) {
                assert!(sources.contains(part), "Not in Rust any more: {text}");
            }
            checked += 1;
        }
        assert!(checked > 80);
    }
}
