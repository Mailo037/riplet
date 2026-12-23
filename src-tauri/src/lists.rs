//! Turns "erstens … zweitens … drittens" into a numbered list, for Fast mode and for small
//! text models. Larger models do this and more themselves, see `prompt.rs`.

const COUNTS: [&[&str]; 2] = [
    &["erstens", "zweitens", "drittens", "viertens", "fünftens", "sechstens", "siebtens", "achtens", "neuntens", "zehntens"],
    &["firstly", "secondly", "thirdly", "fourthly", "fifthly", "sixthly"],
];

fn is_list_line(line: &str) -> bool {
    let line = line.trim_start();
    let after_digits = line.trim_start_matches(|letter: char| letter.is_ascii_digit());
    line.starts_with("- ")
        || line.starts_with("• ")
        || line.starts_with("* ")
        || (after_digits.len() < line.len() && after_digits.starts_with(". "))
}

/// Where the counting words stand, if they begin with the first and keep their order.
fn counted(text: &str, counts: &[&str]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut at = 0;
    for part in text.split_inclusive(|letter: char| !letter.is_alphabetic()) {
        let word = part.trim_end_matches(|letter: char| !letter.is_alphabetic());
        if counts.get(found.len()).is_some_and(|count| word.to_lowercase() == *count) {
            found.push((at, at + word.len()));
        }
        at += part.len();
    }
    found
}

fn without_and(text: &str) -> &str {
    let text = text.trim_end_matches([' ', ',', ';', '\n']);
    [" und", " and"]
        .iter()
        .find_map(|and| text.strip_suffix(and))
        .unwrap_or(text)
        .trim_end_matches([' ', ',', ';', '.', '\n'])
}

fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

pub fn numbered(text: &str) -> String {
    if text.lines().any(is_list_line) {
        return text.to_owned();
    }
    let Some(places) = COUNTS
        .iter()
        .map(|counts| counted(text, counts))
        .find(|places| places.len() >= 2)
    else {
        return text.to_owned();
    };
    let mut items = Vec::new();
    let mut rest = "";
    for (index, (_, start)) in places.iter().enumerate() {
        let last = index + 1 == places.len();
        let end = places.get(index + 1).map_or(text.len(), |next| next.0);
        let mut item = text[*start..end].trim_start_matches([' ', ',', ':', '.', '\n']);
        if last {
            // What follows the last sentence is no longer part of the list.
            let end = [". ", "! ", "? ", "\n"]
                .iter()
                .filter_map(|mark| item.find(mark).map(|at| at + 1))
                .min();
            if let Some(end) = end {
                (item, rest) = item.split_at(end);
            }
            item = item.trim_end_matches([' ', '.', '\n']);
        } else {
            item = without_and(item);
        }
        if item.is_empty() {
            return text.to_owned();
        }
        items.push(format!("{}. {}", index + 1, capitalized(item)));
    }
    let mut result = String::new();
    let before = text[..places[0].0].trim_end();
    if !before.is_empty() {
        result.push_str(before.trim_end_matches([' ', ',', ';', ':']));
        if !before.ends_with(['.', '!', '?']) {
            result.push(':');
        }
        result.push('\n');
    }
    result.push_str(&items.join("\n"));
    if !rest.trim().is_empty() {
        result.push_str("\n\n");
        result.push_str(rest.trim());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::numbered;

    #[test]
    fn counted_things_become_a_list() {
        for (spoken, written) in [
            (
                "Ich will, dass du drei Sachen machst: Erstens den Login fixen, zweitens das Menü schöner machen und drittens die Tests laufen lassen. Danach reden wir. Okay?",
                "Ich will, dass du drei Sachen machst:\n1. Den Login fixen\n2. Das Menü schöner machen\n3. Die Tests laufen lassen\n\nDanach reden wir. Okay?",
            ),
            (
                "mach bitte erstens das licht aus zweitens die tür zu",
                "mach bitte:\n1. Das licht aus\n2. Die tür zu",
            ),
            (
                "Zwei Gründe. Erstens: Es ist teuer. Zweitens: Es ist langsam!",
                "Zwei Gründe.\n1. Es ist teuer\n2. Es ist langsam!",
            ),
            (
                "Firstly, it is late, and secondly, I am tired.",
                "1. It is late\n2. I am tired",
            ),
        ] {
            assert_eq!(numbered(spoken), written);
            assert_eq!(numbered(written), written);
        }
    }

    #[test]
    fn other_text_stays() {
        for text in [
            "Erstens ist das zu teuer.",
            "Zweitens kommt vor erstens.",
            "Das ist der erste und der zweite Versuch.",
            "- Erstens das\n- zweitens dies",
            "erstens, zweitens",
            "",
        ] {
            assert_eq!(numbered(text), text);
        }
    }
}
