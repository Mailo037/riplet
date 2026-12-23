//! Languages Riplet understands. The recommended speech model transcribes all of them
//! without extra training, except those in `needs_whisper`.
//! `src/languages.ts` shows the same list. A test below keeps both in step.

pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
    /// Spoken comma, period, question mark, new line and new paragraph.
    pub punctuation: &'static str,
}

const fn language(code: &'static str, name: &'static str, punctuation: &'static str) -> Language {
    Language {
        code,
        name,
        punctuation,
    }
}

const ENGLISH: &str = "comma, period, question mark, new line, new paragraph";
const GERMAN: &str = "Komma, Punkt, Fragezeichen, neue Zeile, neuer Absatz";

pub const LANGUAGES: &[Language] = &[
    language(
        "af-ZA",
        "Afrikaans",
        "komma, punt, vraagteken, nuwe reël, nuwe paragraaf",
    ),
    language(
        "ar-AR",
        "Arabic",
        "فاصلة، نقطة، علامة استفهام، سطر جديد، فقرة جديدة",
    ),
    language(
        "bg-BG",
        "Bulgarian",
        "запетая, точка, въпросителен знак, нов ред, нов абзац",
    ),
    language("zh-CN", "Chinese", "逗号、句号、问号、换行、新段落"),
    language(
        "hr-HR",
        "Croatian",
        "zarez, točka, upitnik, novi red, novi odlomak",
    ),
    language(
        "cs-CZ",
        "Czech",
        "čárka, tečka, otazník, nový řádek, nový odstavec",
    ),
    language(
        "da-DK",
        "Danish",
        "komma, punktum, spørgsmålstegn, ny linje, nyt afsnit",
    ),
    language(
        "nl-NL",
        "Dutch",
        "komma, punt, vraagteken, nieuwe regel, nieuwe alinea",
    ),
    language("en-US", "English", ENGLISH),
    language(
        "et-EE",
        "Estonian",
        "koma, punkt, küsimärk, uus rida, uus lõik",
    ),
    language(
        "fi-FI",
        "Finnish",
        "pilkku, piste, kysymysmerkki, uusi rivi, uusi kappale",
    ),
    language(
        "fr-FR",
        "French",
        "virgule, point, point d’interrogation, à la ligne, nouveau paragraphe",
    ),
    language("de-DE", "German", GERMAN),
    language(
        "hi-IN",
        "Hindi",
        "अल्पविराम, पूर्णविराम, प्रश्नचिह्न, नई पंक्ति, नया अनुच्छेद",
    ),
    language(
        "hu-HU",
        "Hungarian",
        "vessző, pont, kérdőjel, új sor, új bekezdés",
    ),
    language(
        "it-IT",
        "Italian",
        "virgola, punto, punto interrogativo, a capo, nuovo paragrafo",
    ),
    language("ja-JP", "Japanese", "読点、句点、疑問符、改行、新しい段落"),
    language("ko-KR", "Korean", "쉼표, 마침표, 물음표, 줄 바꿈, 새 단락"),
    language(
        "nb-NO",
        "Norwegian",
        "komma, punktum, spørsmålstegn, ny linje, nytt avsnitt",
    ),
    language(
        "pl-PL",
        "Polish",
        "przecinek, kropka, znak zapytania, nowa linia, nowy akapit",
    ),
    language(
        "pt-BR",
        "Portuguese (Brazil)",
        "vírgula, ponto final, ponto de interrogação, nova linha, novo parágrafo",
    ),
    language(
        "pt-PT",
        "Portuguese (Portugal)",
        "vírgula, ponto final, ponto de interrogação, nova linha, novo parágrafo",
    ),
    language(
        "ro-RO",
        "Romanian",
        "virgulă, punct, semnul întrebării, rând nou, paragraf nou",
    ),
    language(
        "ru-RU",
        "Russian",
        "запятая, точка, вопросительный знак, новая строка, новый абзац",
    ),
    language(
        "sk-SK",
        "Slovak",
        "čiarka, bodka, otáznik, nový riadok, nový odsek",
    ),
    language(
        "es-ES",
        "Spanish",
        "coma, punto, signo de interrogación, nueva línea, nuevo párrafo",
    ),
    language(
        "sv-SE",
        "Swedish",
        "komma, punkt, frågetecken, ny rad, nytt stycke",
    ),
    language(
        "tr-TR",
        "Turkish",
        "virgül, nokta, soru işareti, yeni satır, yeni paragraf",
    ),
    language(
        "uk-UA",
        "Ukrainian",
        "кома, крапка, знак питання, новий рядок, новий абзац",
    ),
    language(
        "vi-VN",
        "Vietnamese",
        "dấu phẩy, dấu chấm, dấu chấm hỏi, xuống dòng, đoạn mới",
    ),
];

pub fn find(code: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|language| language.code == code)
}

/// These use the optional engine in `whisper.rs`, marked `extra` in the interface.
pub fn needs_whisper(code: &str) -> bool {
    code == "af-ZA"
}

pub fn supported(code: &str) -> bool {
    code == "auto" || find(code).is_some()
}

/// Tells the text model which language to keep and which spoken marks to expect.
pub fn cleanup_rule(code: &str) -> String {
    match find(code) {
        Some(language) => format!(
            "The transcript is in {0}. Write the final text in {0} and never translate it. Interpret spoken punctuation ({1}).",
            language.name, language.punctuation
        ),
        None => format!(
            "Write the final text in the language of the transcript and never translate it. When the speaker switches languages, keep every word in the language it was spoken in. Interpret spoken punctuation in that language, for example {ENGLISH} or {GERMAN}."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interface_offers_exactly_the_supported_languages() {
        let source = include_str!("../../src/languages.ts");
        let offered: Vec<_> = source
            .lines()
            .filter_map(|line| line.trim().strip_prefix("{ value: '"))
            .filter_map(|line| line.split_once('\''))
            .map(|(code, _)| code)
            .collect();
        let supported: Vec<_> = std::iter::once("auto")
            .chain(LANGUAGES.iter().map(|language| language.code))
            .collect();
        assert_eq!(offered, supported);
        for language in LANGUAGES {
            let line = source
                .lines()
                .find(|line| line.contains(&format!("'{}'", language.code)))
                .unwrap();
            assert!(line.contains(&format!("label: '{}'", language.name)));
            assert_eq!(line.contains("extra: true"), needs_whisper(language.code));
        }
    }

    #[test]
    fn unsupported_languages_are_rejected() {
        assert!(supported("auto") && supported("nl-NL"));
        for code in ["", "nl", "af", "el-GR", "AUTO"] {
            assert!(!supported(code), "{code}");
        }
    }
}
