//! Writes spoken German and English numbers as digits: "fünfundzwanzig" becomes "25".
//! Small text models ignore such an instruction, so it is done here, also in Fast mode.
//! Words that only sometimes count something, such as "eins von beiden", stay as they are.

const GERMAN: [&str; 20] = [
    "null", "eins", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn",
    "elf", "zwölf", "dreizehn", "vierzehn", "fünfzehn", "sechzehn", "siebzehn", "achtzehn",
    "neunzehn",
];
const GERMAN_TENS: [&str; 8] = [
    "zwanzig", "dreißig", "vierzig", "fünfzig", "sechzig", "siebzig", "achtzig", "neunzig",
];
const ENGLISH: [&str; 20] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen",
    "nineteen",
];
const ENGLISH_TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];
const ENGLISH_ORDINALS: [&str; 20] = [
    "", "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
    "tenth", "eleventh", "twelfth", "thirteenth", "fourteenth", "fifteenth", "sixteenth",
    "seventeenth", "eighteenth", "nineteenth",
];
const GERMAN_MONTHS: [&str; 12] = [
    "januar", "februar", "märz", "april", "mai", "juni", "juli", "august", "september", "oktober",
    "november", "dezember",
];
const ENGLISH_MONTHS: [&str; 12] = [
    "january", "february", "march", "april", "may", "june", "july", "august", "september",
    "october", "november", "december",
];
/// Common words that show which language is spoken. None of them exists in both.
const GERMAN_SIGNS: [&str; 12] = [
    "der", "das", "und", "ich", "ist", "nicht", "wir", "mit", "uhr", "es", "ein", "um",
];
const ENGLISH_SIGNS: [&str; 18] = [
    "the", "and", "are", "you", "it", "this", "that", "with", "have", "need", "takes", "there",
    "they", "from", "what", "how", "about", "please",
];
/// After these, "eins" and "one" are numbers.
const LABELS: [&str; 24] = [
    "version", "nummer", "number", "kapitel", "chapter", "seite", "page", "schritt", "step",
    "level", "teil", "part", "stufe", "phase", "platz", "raum", "room", "option", "variante",
    "tag", "day", "um", "gegen", "release",
];
const FRACTIONS: [&str; 16] = [
    "drittel", "viertel", "fünftel", "sechstel", "achtel", "zehntel", "hundertstel", "thirds",
    "fourths", "quarters", "fifths", "sixths", "eighths", "tenths", "half", "einhalb",
];

#[derive(Clone, Copy, PartialEq)]
enum Tongue {
    German,
    English,
}
use Tongue::{English, German};

struct Word {
    start: usize,
    end: usize,
    text: String,
    /// Can be a number: not part of a name, an address or a word such as "Zwei-Faktor".
    free: bool,
    /// Only spaces between this word and the one before.
    joined: bool,
}

fn place(list: &[&str], word: &str) -> Option<u64> {
    list.iter().position(|item| *item == word).map(|at| at as u64)
}

fn german_below_100(word: &str) -> Option<u64> {
    if word == "ein" {
        return Some(1);
    }
    let word = word.replace("dreissig", "dreißig");
    if let Some(value) = place(&GERMAN, &word) {
        return Some(value);
    }
    GERMAN_TENS.iter().enumerate().find_map(|(at, tens)| {
        let tens_value = (at as u64 + 2) * 10;
        let rest = word.strip_suffix(tens)?;
        if rest.is_empty() {
            return Some(tens_value);
        }
        let unit = match rest.strip_suffix("und")? {
            "ein" => 1,
            unit => place(&GERMAN[2..10], unit)? + 2,
        };
        Some(tens_value + unit)
    })
}

/// `before` counts the hundreds or thousands, `after` follows them.
fn scaled(
    word: &str,
    name: &str,
    scale: u64,
    before: fn(&str) -> Option<u64>,
    after: fn(&str) -> Option<u64>,
) -> Option<u64> {
    let (count, rest) = word.split_once(name)?;
    let count = if count.is_empty() { 1 } else { before(count)? };
    let rest = rest.strip_prefix("und").unwrap_or(rest);
    let rest = if rest.is_empty() { 0 } else { after(rest)? };
    (count > 0).then_some(count * scale + rest)
}

fn german_below_1000(word: &str) -> Option<u64> {
    if word.contains("hundert") {
        scaled(word, "hundert", 100, german_below_100, german_below_100)
    } else {
        german_below_100(word)
    }
}

fn german(word: &str) -> Option<u64> {
    if word.contains("tausend") {
        scaled(word, "tausend", 1000, german_below_1000, german_below_1000)
    } else {
        german_below_1000(word)
    }
}

/// "vierzehnten" in front of a month.
fn german_ordinal(word: &str) -> Option<u64> {
    let stem = ["ten", "ter", "te"].iter().find_map(|end| word.strip_suffix(end))?;
    match stem {
        "ers" => Some(1),
        "drit" => Some(3),
        "sieb" => Some(7),
        "ach" => Some(8),
        _ => german_below_100(stem.strip_suffix('s').unwrap_or(stem)),
    }
    .filter(|day| (1..=31).contains(day))
}

fn ordinal(value: u64) -> String {
    let end = match (value % 100, value % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{value}{end}")
}

struct Reader<'a> {
    words: &'a [Word],
    tongue: Tongue,
}

impl Reader<'_> {
    fn text(&self, at: usize) -> &str {
        self.words.get(at).map_or("", |word| &word.text)
    }

    /// The word at `at` if it directly continues the one before.
    fn next(&self, at: usize) -> &str {
        self.words
            .get(at)
            .filter(|word| word.joined && word.free)
            .map_or("", |word| &word.text)
    }

    fn before(&self, at: usize) -> &str {
        if at > 0 && self.words[at].joined {
            self.text(at - 1)
        } else {
            ""
        }
    }

    fn digit(&self, word: &str) -> Option<u64> {
        place(if self.tongue == German { &GERMAN[..10] } else { &ENGLISH[..10] }, word)
    }

    fn english_below_100(&self, at: usize) -> Option<(u64, usize)> {
        let word = self.text(at);
        if let Some(value) = place(&ENGLISH, word) {
            return Some((value, at + 1));
        }
        let tens = (place(&ENGLISH_TENS, word)? + 2) * 10;
        Some(match place(&ENGLISH[..10], self.next(at + 1)) {
            Some(unit) if unit > 0 => (tens + unit, at + 2),
            _ => (tens, at + 1),
        })
    }

    fn english_rest(&self, at: usize, read: impl Fn(usize) -> Option<(u64, usize)>) -> (u64, usize) {
        let from = if self.next(at) == "and" { at + 1 } else { at };
        if self.next(from).is_empty() {
            return (0, at);
        }
        read(from).filter(|(value, _)| *value > 0).unwrap_or((0, at))
    }

    fn english_below_1000(&self, at: usize) -> Option<(u64, usize)> {
        let (count, next) = if self.text(at) == "a" {
            (1, at + 1)
        } else {
            self.english_below_100(at)?
        };
        if self.next(next) != "hundred" || count == 0 {
            return (self.text(at) != "a").then_some((count, next));
        }
        let (rest, end) = self.english_rest(next + 1, |at| self.english_below_100(at));
        Some((count * 100 + rest, end))
    }

    fn english(&self, at: usize) -> Option<(u64, usize)> {
        if self.text(at) == "a" && self.next(at + 1) == "thousand" {
            return Some((1000, at + 2));
        }
        let (count, next) = self.english_below_1000(at)?;
        if self.next(next) != "thousand" || count == 0 {
            return Some((count, next));
        }
        let (rest, end) = self.english_rest(next + 1, |at| self.english_below_1000(at));
        Some((count * 1000 + rest, end))
    }

    /// The speech model sometimes writes "zwei tausend sechsundzwanzig" in pieces.
    fn german(&self, at: usize) -> Option<(u64, usize)> {
        let word = self.text(at);
        if word == "ein" {
            return None;
        }
        let mut value = german(word)?;
        let mut next = at + 1;
        for (name, scale) in [("hundert", 100), ("tausend", 1000)] {
            if (1..scale).contains(&value) && self.next(next) == name {
                value *= scale;
                next += 1;
            }
        }
        for scale in [1000, 100] {
            if value == 0 || value % scale != 0 {
                continue;
            }
            let Some(mut rest) = german(self.next(next)).filter(|rest| (1..scale).contains(rest))
            else {
                continue;
            };
            next += 1;
            if rest < 10 && self.next(next) == "hundert" {
                rest *= 100;
                next += 1;
            }
            value += rest;
        }
        Some((value, next))
    }

    fn whole(&self, at: usize) -> Option<(u64, usize)> {
        let read = |at| match self.tongue {
            German => self.german(at),
            English => self.english(at),
        };
        let (value, next) = read(at)?;
        // "twenty twenty six" and "nineteen ninety nine" are years. German has only the first kind.
        if (value == 20 || (value == 19 && self.tongue == English)) && !self.next(next).is_empty() {
            if let Some((rest @ 10..=99, end)) = read(next) {
                return Some((value * 100 + rest, end));
            }
        }
        Some((value, next))
    }

    /// The digits after a decimal point: "eins vier" or "fünfundzwanzig".
    fn decimals(&self, at: usize) -> Option<(String, usize)> {
        let mut digits = String::new();
        let mut next = at;
        while let Some(digit) = self.digit(self.next(next)) {
            digits.push_str(&digit.to_string());
            next += 1;
        }
        if !digits.is_empty() {
            return Some((digits, next));
        }
        if self.next(at).is_empty() {
            return None;
        }
        self.whole(at)
            .filter(|(value, _)| *value < 100)
            .map(|(value, next)| (value.to_string(), next))
    }

    /// What to write for the words from `at` on, and the first word after them.
    fn number(&self, at: usize, follows_number: bool) -> Option<(String, usize)> {
        let word = self.text(at);
        let before = self.before(at);
        if self.tongue == German {
            if place(&GERMAN_MONTHS, self.next(at + 1)).is_some() {
                if let Some(day) = german_ordinal(word) {
                    return Some((format!("{day}."), at + 1));
                }
            }
            if let Some(count) = word.strip_suffix("einhalb").and_then(german_below_100) {
                return Some((format!("{count},5"), at + 1));
            }
        } else {
            let tens = place(&ENGLISH_TENS, word).map(|tens| (tens + 2) * 10);
            let unit = place(&ENGLISH_ORDINALS[..10], self.next(at + 1)).filter(|unit| *unit > 0);
            if let (Some(tens), Some(unit)) = (tens, unit) {
                return Some((ordinal(tens + unit), at + 2));
            }
            // "may first" is hardly ever a date.
            let dated = (before != "may" && place(&ENGLISH_MONTHS, before).is_some())
                || (self.next(at + 1) == "of"
                    && place(&ENGLISH_MONTHS, self.next(at + 2)).is_some());
            if let Some(day) = place(&ENGLISH_ORDINALS, word).filter(|day| *day > 0 && dated) {
                return Some((ordinal(day), at + 1));
            }
        }

        let (value, mut next) = self.whole(at)?;
        let mut text = value.to_string();
        let start = next;
        loop {
            let mark = match (self.tongue, self.next(next)) {
                (German, "komma") if next == start => ',',
                // Otherwise "Punkt" is the end of a sentence.
                (German, "punkt") if matches!(before, "version" | "release") => '.',
                (English, "point") => '.',
                _ => break,
            };
            let Some((digits, end)) = self.decimals(next + 1) else { break };
            text.push(mark);
            text.push_str(&digits);
            next = end;
        }
        if next > start {
            return Some((text, next));
        }
        if self.tongue == English
            && [self.next(next), self.next(next + 1), self.next(next + 2)] == ["and", "a", "half"]
        {
            return Some((format!("{value}.5"), next + 3));
        }
        // Capitalized nouns count here too: "zwei Drittel".
        let after = self.words.get(next).filter(|word| word.joined).map_or("", |word| &word.text);
        if FRACTIONS.contains(&after) {
            return None;
        }
        let sure = match word {
            "eins" | "one" | "null" | "zero" if next == at + 1 => {
                follows_number
                    || self.digit(after).is_some()
                    || (LABELS.contains(&before)
                        && !matches!(after, "von" | "der" | "davon" | "zu" | "of"))
            }
            "acht" => {
                !matches!(before, "außer" | "gib" | "gebt")
                    && !matches!(after, "geben" | "nehmen" | "nimmt")
            }
            "tausend" => after != "dank",
            _ => true,
        };
        sure.then_some((text, next))
    }
}

fn words(text: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let mut at = 0;
    while let Some(offset) = text[at..].find(char::is_alphabetic) {
        let start = at + offset;
        let end = text[start..]
            .find(|letter: char| !letter.is_alphabetic())
            .map_or(text.len(), |length| start + length);
        let gap = &text[at..start];
        // Nouns and names in a sentence are capitalized: "Formel Eins", "Twenty One Pilots".
        let begins = text[..start]
            .trim_end_matches([' ', '"', '„', '“', '«', '»', '(', '*', '-'])
            .chars()
            .next_back()
            .is_none_or(|letter| matches!(letter, '.' | '!' | '?' | ':' | ';' | '\n' | '\r' | '•'));
        let lower = !text[start..].starts_with(char::is_uppercase);
        let word = text[start..end].to_lowercase();
        let mark = matches!(word.as_str(), "punkt" | "komma")
            || place(&GERMAN_MONTHS, &word).is_some()
            || place(&ENGLISH_MONTHS, &word).is_some();
        let mut before = text[..start].chars().rev();
        let mut after = text[end..].chars();
        let inside = |letter: char| letter.is_alphanumeric() || "_@/\\#'’&-".contains(letter);
        let (left, right) = (before.next(), after.next());
        let address = |mark: Option<char>, letter: Option<char>| {
            mark == Some('.') && letter.is_some_and(char::is_alphanumeric)
        };
        let glued = left.is_some_and(inside)
            || right.is_some_and(inside)
            || address(left, before.next())
            || address(right, after.next());
        words.push(Word {
            start,
            end,
            text: word,
            free: !glued && (lower || begins || mark),
            joined: !words.is_empty() && !gap.is_empty() && gap.chars().all(|c| c == ' '),
        });
        at = end;
    }
    words
}

/// "twenty-five" is one number, "twenty-five-year" and "one-time" are not.
fn without_number_hyphens(text: &str) -> String {
    let mut result = text.to_owned();
    let words = words(text);
    for pair in words.windows(2) {
        let [tens, unit] = pair else { continue };
        let outside = text[..tens.start].ends_with('-') || text[unit.end..].starts_with('-');
        if !outside
            && &text[tens.end..unit.start] == "-"
            && place(&ENGLISH_TENS, &tens.text).is_some()
            && (place(&ENGLISH[1..10], &unit.text).is_some()
                || place(&ENGLISH_ORDINALS[1..10], &unit.text).is_some())
        {
            // The same length, so the other positions stay right.
            result.replace_range(tens.end..unit.start, " ");
        }
    }
    result
}

/// `language` is the code from the settings, or `auto`.
pub fn as_digits(text: &str, language: &str) -> String {
    let spaced = without_number_hyphens(text);
    let words = words(&spaced);
    let signs = |list: &[&str]| words.iter().filter(|word| list.contains(&word.text.as_str())).count();
    let auto = language == "auto";
    let (german_signs, english_signs) = (signs(&GERMAN_SIGNS), signs(&ENGLISH_SIGNS));
    let mut tongues = Vec::new();
    if auto || language.starts_with("de") {
        tongues.push(German);
    }
    // "ten" and "four" are other words in Polish and French.
    if language.starts_with("en") || (auto && english_signs > 0) {
        tongues.push(English);
    }
    let mut result = String::with_capacity(text.len());
    let (mut at, mut copied, mut number_end) = (0, 0, usize::MAX);
    while at < words.len() {
        let word = &words[at];
        let elves = word.text == "elf" && auto && (german_signs == 0 || english_signs > german_signs);
        let found = (word.free && !elves)
            .then(|| {
                tongues.iter().find_map(|tongue| {
                    let reader = Reader { words: &words, tongue: *tongue };
                    reader.number(at, number_end == at && word.joined)
                })
            })
            .flatten();
        let Some((number, next)) = found else {
            at += 1;
            continue;
        };
        result.push_str(&text[copied..word.start]);
        result.push_str(&number);
        copied = words[next - 1].end;
        number_end = next;
        at = next;
    }
    result.push_str(&text[copied..]);
    result
}

#[cfg(test)]
mod tests {
    use super::as_digits;

    fn check(language: &str, pairs: &[(&str, &str)]) {
        for (spoken, written) in pairs {
            assert_eq!(as_digits(spoken, language), *written, "{language}: {spoken}");
            // Cleaning up a second time changes nothing.
            assert_eq!(as_digits(written, language), *written);
        }
    }

    #[test]
    fn german_numbers_become_digits() {
        check("auto", &[
            ("Ich brauche drei neue Kisten und fünfundzwanzig Prozent mehr Speicher.", "Ich brauche 3 neue Kisten und 25 Prozent mehr Speicher."),
            ("Das Treffen ist am vierzehnten März um halb neun mit zwölf Leuten.", "Das Treffen ist am 14. März um halb 9 mit 12 Leuten."),
            ("das kostet neunzehn euro neunundneunzig und dauert zwei wochen", "das kostet 19 euro 99 und dauert 2 wochen"),
            ("Im Jahr zweitausendsechsundzwanzig hatten wir dreihundertfünfzig Nutzer.", "Im Jahr 2026 hatten wir 350 Nutzer."),
            ("zwei tausend sechsundzwanzig und drei hundert fünfzig", "2026 und 350"),
            ("zwei tausend drei hundert vier", "2304"),
            ("neunzehnhundertneunundneunzig, hunderteins, eintausend", "1999, 101, 1000"),
            ("zwanzig sechsundzwanzig, neunzehn zehn", "2026, 19 10"),
            ("drei komma eins vier und null komma fünf", "3,14 und 0,5"),
            ("version null punkt drei punkt zwei", "version 0.3.2"),
            ("zweieinhalb Stunden", "2,5 Stunden"),
            ("zwei millionen", "2 millionen"),
            ("eins zwei drei, Version eins, um eins", "1 2 3, Version 1, um 1"),
            ("Zwei Fragen: Drei Leute, elf Tage und das", "2 Fragen: 3 Leute, 11 Tage und das"),
            ("am ersten januar und am einunddreißigsten Dezember", "am 1. januar und am 31. Dezember"),
        ]);
    }

    #[test]
    fn english_numbers_become_digits() {
        check("auto", &[
            ("We need four servers and it takes about thirty minutes.", "We need 4 servers and it takes about 30 minutes."),
            ("the update has two hundred and fifty changes in version three point five", "the update has 250 changes in version 3.5"),
            ("this costs twenty-five dollars and a hundred more", "this costs 25 dollars and 100 more"),
            ("that was nineteen ninety nine, this is twenty twenty six", "that was 1999, this is 2026"),
            ("the twenty first century and the twenty-first of march", "the 21st century and the 21st of march"),
            ("it is on March fourteenth, step one", "it is on March 14th, step 1"),
            ("two and a half hours from the start", "2.5 hours from the start"),
            ("the three thousand four hundred and five", "the 3405"),
        ]);
        check("en-US", &[("ten apples", "10 apples"), ("drei", "drei")]);
    }

    #[test]
    fn words_that_do_not_count_stay() {
        for text in [
            "Mach es so, dass man eins von den beiden auswählen kann und vielleicht ein bisschen kleiner.",
            "Ich habe einen Fehler gefunden und eine Idee dazu.",
            "One of them is broken and I want a new one from the shop.",
            "Zwei-Faktor und the one-time code",
            "Formel Eins ist das, außer acht",
            "listen to Twenty One Pilots and the elf",
            "one.com und zwei_drei@vier.de, das ist null",
            "zwei drittel, zwei Drittel und tausend Dank",
            "you may first need the second one",
            "wir brauchen Dreirad, Vierer und Einsicht",
            "ten dom jest tam",
            "gâteau au four",
            "",
        ] {
            assert_eq!(as_digits(text, "auto"), text);
        }
        assert_eq!(as_digits("vier drei", "fr-FR"), "vier drei");
        assert_eq!(as_digits("wir nehmen drei punkt fünf leute", "de-DE"), "wir nehmen 3 punkt 5 leute");
    }
}
