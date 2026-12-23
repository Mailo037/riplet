//! Writes the words of the dictionary the way the person wants them, whatever the models did.
use crate::prompt::joins_word;
use crate::storage::DictionaryEntry;

/// The end of `phrase` in `text` if it starts at `start` and is not part of a longer word.
fn phrase_end(text: &str, start: usize, phrase: &str) -> Option<usize> {
    let mut rest = text[start..].char_indices();
    let mut end = start;
    for wanted in phrase.chars() {
        let (offset, found) = rest.next()?;
        if found != wanted && !found.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
        end = start + offset + found.len_utf8();
    }
    let cut = |inside: Option<char>, outside: Option<char>| {
        inside.is_some_and(joins_word) && outside.is_some_and(joins_word)
    };
    let split = cut(phrase.chars().next(), text[..start].chars().next_back())
        || cut(phrase.chars().next_back(), text[end..].chars().next());
    (!split).then_some(end)
}

pub fn apply(text: &str, dictionary: &[DictionaryEntry]) -> String {
    let mut entries: Vec<(&str, &str)> = dictionary
        .iter()
        .filter(|entry| entry.enabled)
        .map(|entry| (entry.phrase.trim(), entry.replacement.trim()))
        .filter(|(phrase, replacement)| !phrase.is_empty() && !replacement.is_empty())
        .collect();
    // "Riplet Pro" comes before "Riplet".
    entries.sort_by_key(|(phrase, _)| std::cmp::Reverse(phrase.chars().count()));
    let mut result = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(letter) = text[at..].chars().next() {
        // The text model may have written it already: "Visual Studio" must not grow again.
        let written = entries
            .iter()
            .filter(|(_, replacement)| text[at..].starts_with(replacement))
            .filter_map(|(_, replacement)| Some((phrase_end(text, at, replacement)?, *replacement)))
            .max_by_key(|(end, _)| *end);
        let spoken = entries.iter().find_map(|(phrase, replacement)| {
            Some((phrase_end(text, at, phrase)?, *replacement))
        });
        let found = match (written, spoken) {
            (Some(written), Some(spoken)) if spoken.0 > written.0 => Some(spoken),
            (Some(written), _) => Some(written),
            (None, spoken) => spoken,
        };
        if let Some((end, replacement)) = found {
            result.push_str(replacement);
            at = end;
        } else {
            result.push(letter);
            at += letter.len_utf8();
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(phrase: &str, replacement: &str, enabled: bool) -> DictionaryEntry {
        DictionaryEntry {
            id: 1,
            phrase: phrase.into(),
            replacement: replacement.into(),
            enabled,
        }
    }

    #[test]
    fn whole_phrases_get_their_spelling_once() {
        let words = [
            entry("rip let", "Riplet", true),
            entry("riplet", "Riplet", true),
            entry("riplet pro", "Riplet Pro Max", true),
            entry("studio", "Visual Studio", true),
            entry("BÄR", "Bär", true),
            entry("東京", "Tokyo", true),
            entry("aus", "never", false),
        ];
        for (spoken, written) in [
            ("ich mag rip let und RIPLET.", "ich mag Riplet und Riplet."),
            ("triplet, ripletto und aus", "triplet, ripletto und aus"),
            ("riplet pro im studio", "Riplet Pro Max im Visual Studio"),
            ("ein bär", "ein Bär"),
            ("明日は東京に", "明日はTokyoに"),
            ("", ""),
        ] {
            assert_eq!(apply(spoken, &words), written);
            assert_eq!(apply(written, &words), written);
        }
        assert_eq!(apply("rip let", &[]), "rip let");
    }
}
