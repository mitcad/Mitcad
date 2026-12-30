// SPDX-License-Identifier: MIT
//! A component search in the user's own language (mitcad#7930;
//! `docs/translations.md`, "Words of the component search"): what its words
//! are in English, the language that the components are named in. The words
//! are data, a catalogue for each language (`app/translations/search_<code>.ts`)
//! beside the interface's; `search_en.ts` lists the things they name.
//!
//! [`Language::readings`] gives the English searches that a search in the
//! language stands for. [`super::search`] makes each of them and keeps a
//! component's best place, so that a word finds what its English word finds,
//! in the same order.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use unicode_normalization::UnicodeNormalization;

/// The things that people search for, each with its English words.
const ENGLISH: &str = include_str!("../../../../app/translations/search_en.ts");

/// Each language's words for them, by its code.
const CATALOGUES: [(&str, &str); 30] = [
    (
        "bg",
        include_str!("../../../../app/translations/search_bg.ts"),
    ),
    (
        "cs",
        include_str!("../../../../app/translations/search_cs.ts"),
    ),
    (
        "da",
        include_str!("../../../../app/translations/search_da.ts"),
    ),
    (
        "de",
        include_str!("../../../../app/translations/search_de.ts"),
    ),
    (
        "el",
        include_str!("../../../../app/translations/search_el.ts"),
    ),
    (
        "es",
        include_str!("../../../../app/translations/search_es.ts"),
    ),
    (
        "et",
        include_str!("../../../../app/translations/search_et.ts"),
    ),
    (
        "fi",
        include_str!("../../../../app/translations/search_fi.ts"),
    ),
    (
        "fr",
        include_str!("../../../../app/translations/search_fr.ts"),
    ),
    (
        "ga",
        include_str!("../../../../app/translations/search_ga.ts"),
    ),
    (
        "hr",
        include_str!("../../../../app/translations/search_hr.ts"),
    ),
    (
        "hu",
        include_str!("../../../../app/translations/search_hu.ts"),
    ),
    (
        "it",
        include_str!("../../../../app/translations/search_it.ts"),
    ),
    (
        "ja",
        include_str!("../../../../app/translations/search_ja.ts"),
    ),
    (
        "ko",
        include_str!("../../../../app/translations/search_ko.ts"),
    ),
    (
        "lt",
        include_str!("../../../../app/translations/search_lt.ts"),
    ),
    (
        "lv",
        include_str!("../../../../app/translations/search_lv.ts"),
    ),
    (
        "mt",
        include_str!("../../../../app/translations/search_mt.ts"),
    ),
    (
        "nl",
        include_str!("../../../../app/translations/search_nl.ts"),
    ),
    (
        "pl",
        include_str!("../../../../app/translations/search_pl.ts"),
    ),
    (
        "pt_BR",
        include_str!("../../../../app/translations/search_pt_BR.ts"),
    ),
    (
        "pt_PT",
        include_str!("../../../../app/translations/search_pt_PT.ts"),
    ),
    (
        "ro",
        include_str!("../../../../app/translations/search_ro.ts"),
    ),
    (
        "sk",
        include_str!("../../../../app/translations/search_sk.ts"),
    ),
    (
        "sl",
        include_str!("../../../../app/translations/search_sl.ts"),
    ),
    (
        "sv",
        include_str!("../../../../app/translations/search_sv.ts"),
    ),
    (
        "tr",
        include_str!("../../../../app/translations/search_tr.ts"),
    ),
    (
        "uk",
        include_str!("../../../../app/translations/search_uk.ts"),
    ),
    (
        "vi",
        include_str!("../../../../app/translations/search_vi.ts"),
    ),
    (
        "zh_CN",
        include_str!("../../../../app/translations/search_zh_CN.ts"),
    ),
];

/// A catalogue's messages that are no things: the words that a search leaves
/// out, the letters between the parts of a compound (a language without them
/// writes its words apart), and more English words that a language could take
/// for its own.
const SMALL_WORDS: &str = "(small-words)";
const JOINING_LETTERS: &str = "(joining-letters)";
const OTHER_WORDS: &str = "(other-words)";

/// The English searches that one search stands for at most.
const MOST_READINGS: usize = 24;
/// The most parts of a compound.
const MOST_PARTS: usize = 4;

/// The messages of a catalogue, each source with its translation.
fn messages(catalogue: &str) -> Vec<(String, String)> {
    let inner = |message: &str, tag: &str| -> Option<String> {
        let open = message.find(&format!("<{tag}"))?;
        let start = open + message[open..].find('>')? + 1;
        let end = start + message[start..].find(&format!("</{tag}>"))?;
        let text = message[start..end]
            .replace("&apos;", "'")
            .replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&");
        Some(text)
    };
    catalogue
        .split("<message>")
        .skip(1)
        .filter_map(|message| Some((inner(message, "source")?, inner(message, "translation")?)))
        .collect()
}

/// The words of a translation, a comma between them.
fn listed(translation: &str) -> impl Iterator<Item = &str> {
    translation
        .split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty())
}

/// A text in lower case with its accents, however they are encoded.
fn lower(text: &str) -> String {
    text.to_lowercase().as_str().nfc().collect()
}

/// A lower-case text without its accents, `écrou` as `ecrou`, and with one
/// of the two syllabaries that Japanese writes the same word in.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.nfkd() {
        match c {
            '\u{300}'..='\u{36f}' => {}
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'ø' => out.push('o'),
            'ł' => out.push('l'),
            'đ' | 'ð' => out.push('d'),
            'ħ' => out.push('h'),
            'ı' => out.push('i'),
            'ς' => out.push('σ'),
            '\u{3041}'..='\u{3096}' => {
                out.extend(char::from_u32(u32::from(c) + 0x60));
            }
            c => out.push(c),
        }
    }
    out.as_str().nfc().collect()
}

/// A lower-case word as people write it on a keyboard without its letters:
/// `ue` for a u with two dots.
fn spelled_out(lower: &str) -> Option<String> {
    let mut out = String::with_capacity(lower.len());
    for c in lower.chars() {
        match c {
            '\u{e4}' => out.push_str("ae"),
            '\u{f6}' | '\u{f8}' => out.push_str("oe"),
            '\u{fc}' => out.push_str("ue"),
            '\u{e5}' => out.push_str("aa"),
            c => out.push(c),
        }
    }
    (out != lower).then(|| plain(&out))
}

/// The scripts that are written without spaces between words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Han,
    Hangul,
    Kana,
    /// Every other: its words have spaces between them.
    Letters,
}

impl Script {
    fn of(c: char) -> Self {
        match c {
            '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{3005}' => Self::Han,
            '\u{ac00}'..='\u{d7a3}' => Self::Hangul,
            '\u{3040}'..='\u{30ff}' => Self::Kana,
            _ => Self::Letters,
        }
    }

    /// The fewest letters of a word's beginning that stand for the word.
    fn least_begun(self) -> usize {
        match self {
            Self::Han => 1,
            Self::Hangul | Self::Kana => 2,
            Self::Letters => 3,
        }
    }

    /// The fewest letters of a compound's part.
    fn least_part(self) -> usize {
        match self {
            Self::Han | Self::Hangul => 1,
            Self::Kana => 2,
            Self::Letters => 3,
        }
    }
}

/// A search as its words are read: its accents in one piece, and a space
/// between a script without spaces and what is written beside it, so that the
/// size in a Chinese `nut` + `M8` is a word.
pub(super) fn spaced(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut before: Option<char> = None;
    for c in text.nfc() {
        // An apostrophe as the keyboard has it.
        let c = if c == '\u{2019}' { '\'' } else { c };
        if let Some(b) = before {
            let apart = (Script::of(b) == Script::Letters) != (Script::of(c) == Script::Letters);
            if apart && b.is_alphanumeric() && c.is_alphanumeric() {
                out.push(' ');
            }
        }
        out.push(c);
        before = Some(c);
    }
    out
}

/// A word as it is compared.
#[derive(Debug, Clone)]
struct Spelled {
    exact: String,
    plain: Vec<char>,
    spelled_out: Option<Vec<char>>,
}

impl Spelled {
    fn of(word: &str) -> Self {
        let exact = lower(word);
        Self {
            plain: plain(&exact).chars().collect(),
            spelled_out: spelled_out(&exact).map(|text| text.chars().collect()),
            exact,
        }
    }

    fn forms(&self) -> impl Iterator<Item = &Vec<char>> {
        std::iter::once(&self.plain).chain(self.spelled_out.as_ref())
    }
}

fn script_of(word: &[char]) -> Script {
    word.first().map_or(Script::Letters, |c| Script::of(*c))
}

/// How a typed word is a word of the language, the best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Exact,
    /// Without its accents.
    Plain,
    /// With another ending, so many letters off.
    Bent(usize),
    /// Its beginning.
    Begun,
}

/// How many letters are off when `typed` is `own` with another ending: a
/// plural, a case, a gender. Short words have to be nearly whole.
fn bent(own: &[char], typed: &[char]) -> Option<usize> {
    if script_of(own) != Script::Letters {
        return None;
    }
    let same = own.iter().zip(typed).take_while(|(a, b)| a == b).count();
    let (lost, added) = (own.len() - same, typed.len() - same);
    let fits = match own.len() {
        0..=3 => false,
        4 => (lost == 0 && added <= 2) || (lost == 1 && added <= 1),
        5 => lost <= 1 && added <= 3,
        _ => lost <= 2 && added <= 4,
    };
    fits.then_some(lost + added)
}

fn begins(own: &[char], typed: &[char]) -> bool {
    typed.len() >= script_of(typed).least_begun() && own.starts_with(typed)
}

fn fit(own: &Spelled, typed: &Spelled) -> Option<Fit> {
    if own.exact == typed.exact {
        return Some(Fit::Exact);
    }
    if own.forms().any(|form| *form == typed.plain) {
        return Some(Fit::Plain);
    }
    let bent = own
        .forms()
        .filter_map(|form| bent(form, &typed.plain))
        .min();
    if let Some(off) = bent {
        return Some(Fit::Bent(off));
    }
    own.forms()
        .any(|form| begins(form, &typed.plain))
        .then_some(Fit::Begun)
}

/// What people call a thing: one word, or several.
#[derive(Debug)]
struct Entry {
    words: Vec<Spelled>,
    /// The thing's place in [`Language::things`].
    thing: usize,
    /// Its place among the thing's words, the most usual first.
    place: usize,
}

/// The language's words for the things that components are.
#[derive(Debug)]
pub(crate) struct Language {
    pub code: &'static str,
    /// The English words of each thing.
    things: Vec<Vec<String>>,
    /// The words that are English, whatever they are in the language.
    english: BTreeSet<String>,
    entries: Vec<Entry>,
    /// The entries of one word, by its letters: the parts of compounds.
    stems: BTreeMap<Vec<char>, Vec<(usize, usize)>>,
    small: BTreeSet<String>,
    small_plain: BTreeSet<String>,
    /// The letters between the parts of a compound; none for a language that
    /// writes its words apart.
    joins: Option<Vec<Vec<char>>>,
    /// Its single words without their accents, and as they are written.
    known: Vec<(String, String)>,
}

/// A word of a search.
#[derive(Debug, Clone)]
pub(super) struct Typed {
    /// As it is written, in lower case.
    pub written: String,
    /// A word: no size, number or standard.
    pub word: bool,
    /// The components searched have it in their names, keywords or groups.
    pub listed: bool,
}

/// What a search in the language stands for in English.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Readings {
    /// The English searches, the most usual first; none for a search that
    /// has no word of the language.
    pub texts: Vec<String>,
    /// The search is English as it is, and these are what its words are in
    /// the language besides: they come after.
    pub after: bool,
    /// For each word whether it is one of the language.
    pub understood: Vec<bool>,
}

/// What some words of a search are.
struct Meaning {
    /// How many of the words.
    taken: usize,
    /// In English, the most usual first.
    texts: Vec<String>,
    /// Not only the beginning of a word.
    whole: bool,
}

/// The last part of a compound: a word, one with another ending, or its
/// beginning.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Last {
    Whole,
    Bent,
    Begun,
}

impl Language {
    /// The language of a code as the interface has it (`fi`, `pt_BR`); none
    /// for English and for a language without words.
    pub fn of(code: &str) -> Option<&'static Self> {
        static READ: [OnceLock<Language>; CATALOGUES.len()] =
            [const { OnceLock::new() }; CATALOGUES.len()];
        let code = code.replace('-', "_").to_lowercase();
        let base = code.split('_').next().unwrap_or("");
        let find = |code: &str| {
            CATALOGUES
                .iter()
                .position(|(known, _)| known.to_lowercase() == code)
        };
        // A region of its own first: pt_BR; then fi_FI as fi, pt as pt_PT.
        let at = find(&code).or_else(|| find(base)).or_else(|| match base {
            "pt" => find("pt_pt"),
            "zh" => find("zh_cn"),
            _ => None,
        })?;
        let (code, catalogue) = CATALOGUES[at];
        Some(READ[at].get_or_init(|| Self::read(code, catalogue)))
    }

    fn read(code: &'static str, catalogue: &str) -> Self {
        let mut english = BTreeSet::new();
        let mut things = Vec::new();
        let mut names = BTreeMap::new();
        for (source, translation) in messages(ENGLISH) {
            let texts: Vec<String> = listed(&translation).map(str::to_owned).collect();
            for text in &texts {
                english.extend(super::search::plain_words(text));
            }
            if source != OTHER_WORDS {
                names.insert(source, things.len());
                things.push(texts);
            }
        }
        let mut language = Self {
            code,
            things,
            english,
            entries: Vec::new(),
            stems: BTreeMap::new(),
            small: BTreeSet::new(),
            small_plain: BTreeSet::new(),
            joins: None,
            known: Vec::new(),
        };
        let mut entries = Vec::new();
        for (source, translation) in messages(catalogue) {
            match source.as_str() {
                SMALL_WORDS => language.small = listed(&translation).map(lower).collect(),
                JOINING_LETTERS => {
                    let joins = listed(&translation).map(|join| plain(join).chars().collect());
                    language.joins = Some(joins.collect());
                }
                name => {
                    if let Some(thing) = names.get(name) {
                        let words = listed(&translation).enumerate();
                        entries.extend(words.map(|(place, word)| (*thing, place, lower(word))));
                    }
                }
            }
        }
        language.small_plain = language.small.iter().map(|word| plain(word)).collect();
        for (thing, place, text) in entries {
            let mut words: Vec<Spelled> = spaced(&text)
                .replace('\'', "")
                .split(|c: char| !c.is_alphanumeric())
                .filter(|word| !word.is_empty())
                .map(Spelled::of)
                .collect();
            // `for welding` is searched for as `welding`.
            while words.len() > 1 && language.small.contains(&words[0].exact) {
                words.remove(0);
            }
            if let [word] = words.as_slice() {
                for form in word.forms() {
                    let things = language.stems.entry(form.clone()).or_default();
                    if !things.iter().any(|(known, _)| *known == thing) {
                        things.push((thing, place));
                    }
                }
                let letters = word.plain.iter().collect();
                language.known.push((letters, word.exact.clone()));
            }
            if !words.is_empty() {
                language.entries.push(Entry {
                    words,
                    thing,
                    place,
                });
            }
        }
        language
    }

    /// The English words of the things that the language calls `text`.
    #[cfg(test)]
    pub(crate) fn things_called(&self, text: &str) -> Vec<Vec<String>> {
        let wanted: Vec<Vec<char>> = text
            .split(' ')
            .map(|word| plain(&lower(word)).chars().collect())
            .collect();
        let named = |entry: &&Entry| {
            entry.words.len() == wanted.len()
                && std::iter::zip(&entry.words, &wanted)
                    .all(|(own, wanted)| own.forms().any(|form| form == wanted))
        };
        let entries = self.entries.iter().filter(named);
        let things: BTreeSet<usize> = entries.map(|entry| entry.thing).collect();
        let texts = things.into_iter().map(|thing| self.things[thing].clone());
        texts.collect()
    }

    /// The most usual word, or words, for the thing that is `name` in English.
    #[cfg(test)]
    pub(crate) fn word_for(&self, name: &str) -> Option<String> {
        let entries = self.entries.iter();
        let entry = entries
            .filter(|entry| self.things[entry.thing].iter().any(|text| text == name))
            .min_by_key(|entry| entry.place)?;
        let words: Vec<&str> = entry.words.iter().map(|word| word.exact.as_str()).collect();
        Some(words.join(" "))
    }

    /// The things, each by its first English word.
    #[cfg(test)]
    pub(crate) fn thing_names(&self) -> Vec<&str> {
        self.things.iter().map(|texts| texts[0].as_str()).collect()
    }

    /// Its single words, each without its accents and as it is written, for
    /// a misspelled one.
    pub fn known(&self) -> impl Iterator<Item = (&str, &str)> {
        self.known
            .iter()
            .map(|(plain, written)| (plain.as_str(), written.as_str()))
    }

    /// The English words of things, those that the word means first.
    fn texts_of(&self, things: &[(usize, usize)]) -> Vec<String> {
        let mut things = things.to_vec();
        things.sort_by_key(|(thing, place)| (*place, *thing));
        let mut texts: Vec<String> = Vec::new();
        for text in things.iter().flat_map(|(thing, _)| &self.things[*thing]) {
            if !texts.contains(text) {
                texts.push(text.clone());
            }
        }
        texts
    }

    fn is_small(&self, word: &Spelled) -> bool {
        self.small_plain
            .contains(&word.plain.iter().collect::<String>())
    }

    /// How the words at the start of `typed` are the entry's, and how many of
    /// them; a small word between them may be there or not.
    fn entry_at(&self, entry: &Entry, typed: &[(Spelled, bool)]) -> Option<(usize, Fit)> {
        let mut worst = Fit::Exact;
        let mut at = 0;
        let last = entry.words.len() - 1;
        for (n, own) in entry.words.iter().enumerate() {
            loop {
                let Some((word, is_word)) = typed.get(at) else {
                    // The rest of it is still to be typed.
                    return (n > 0).then_some((at, Fit::Begun));
                };
                let fits = if *is_word { fit(own, word) } else { None };
                // Only the last word may be half typed.
                if let Some(found) = fits.filter(|f| n == last || *f != Fit::Begun) {
                    worst = worst.max(found);
                    at += 1;
                    break;
                }
                if n > 0 && *is_word && self.is_small(word) {
                    at += 1;
                    continue;
                }
                if n > 0 && n < last && self.is_small(own) {
                    break;
                }
                return None;
            }
        }
        Some((at, worst))
    }

    /// What the words at the start of `typed` are: the longest of the
    /// language's words that is there, with `strict` only one as it is
    /// written; else the parts of a compound; else the word with another
    /// ending; else, with `begun`, what begins so.
    fn meaning(&self, typed: &[(Spelled, bool)], strict: bool, begun: bool) -> Option<Meaning> {
        let mut found: Vec<(usize, Fit, usize, usize)> = Vec::new();
        for entry in &self.entries {
            if let Some((taken, fit)) = self.entry_at(entry, typed) {
                found.push((taken, fit, entry.thing, entry.place));
            }
        }
        let best = |least: usize, wanted: &dyn Fn(Fit) -> bool, whole: bool| {
            let (taken, fit) = found
                .iter()
                .filter(|(taken, fit, _, _)| *taken >= least && wanted(*fit))
                .map(|(taken, fit, _, _)| (*taken, *fit))
                .min_by_key(|(taken, fit)| (usize::MAX - taken, *fit))?;
            let things: Vec<(usize, usize)> = found
                .iter()
                .filter(|one| one.0 == taken && one.1 == fit)
                .map(|one| (one.2, one.3))
                .collect();
            Some(Meaning {
                taken,
                texts: self.texts_of(&things),
                whole,
            })
        };
        let written = |fit: Fit| fit <= Fit::Plain;
        if strict {
            return best(1, &written, true);
        }
        let one = &typed.first()?.0.plain;
        let compound = |last: Last| {
            Some(Meaning {
                taken: 1,
                texts: self.compound(one, last)?,
                whole: last != Last::Begun,
            })
        };
        let whole = best(2, &|fit| fit < Fit::Begun, true)
            .or_else(|| best(1, &written, true))
            .or_else(|| compound(Last::Whole))
            .or_else(|| best(1, &|fit| fit < Fit::Begun, true))
            .or_else(|| compound(Last::Bent));
        if whole.is_some() || !begun {
            return whole;
        }
        best(1, &|fit| fit == Fit::Begun, false).or_else(|| compound(Last::Begun))
    }

    /// A compound's parts in English, one after the other.
    fn compound(&self, word: &[char], last: Last) -> Option<Vec<String>> {
        if self.joins.is_none() && script_of(word) == Script::Letters {
            return None;
        }
        let mut parts = Vec::new();
        self.split(word, last, &mut parts)
            .then(|| together(&parts, false))
    }

    /// Whether `rest` is words of the language one after the other, the
    /// longest first; `parts` gets what each of them is.
    fn split(&self, rest: &[char], last: Last, parts: &mut Vec<Vec<String>>) -> bool {
        if parts.len() >= MOST_PARTS {
            return false;
        }
        if !parts.is_empty()
            && let Some(things) = self.last_part(rest, last)
        {
            parts.push(self.texts_of(&things));
            return true;
        }
        let least = script_of(rest).least_part();
        for len in (least..rest.len()).rev() {
            let Some(things) = self.stems.get(&rest[..len]) else {
                continue;
            };
            parts.push(self.texts_of(things));
            let after = &rest[len..];
            if self.split(after, last, parts) {
                return true;
            }
            for join in self.joins.iter().flatten() {
                if let Some(next) = after.strip_prefix(join.as_slice())
                    && !next.is_empty()
                    && self.split(next, last, parts)
                {
                    return true;
                }
            }
            parts.pop();
        }
        false
    }

    fn last_part(&self, rest: &[char], last: Last) -> Option<Vec<(usize, usize)>> {
        let script = script_of(rest);
        match last {
            Last::Whole => self
                .stems
                .get(rest)
                .filter(|_| rest.len() >= script.least_part())
                .cloned(),
            Last::Bent => self
                .stems
                .iter()
                .filter_map(|(stem, things)| Some((bent(stem, rest)?, things)))
                .min_by_key(|(off, _)| *off)
                .map(|(_, things)| things.clone()),
            Last::Begun => {
                let mut begun: Vec<(usize, usize)> = Vec::new();
                for (stem, things) in &self.stems {
                    if begins(stem, rest) {
                        begun.extend(things);
                    }
                }
                (!begun.is_empty()).then_some(begun)
            }
        }
    }

    /// What a search stands for in English. A search in English is one when
    /// each of its words is English; a word of it that is another one in the
    /// language too (the French *joint*, a gasket) is read so only after.
    pub(super) fn readings(&self, typed: &[Typed]) -> Readings {
        let words: Vec<(Spelled, bool)> = typed
            .iter()
            .map(|one| (Spelled::of(&one.written), one.word))
            .collect();
        // English whatever else it is; what the components have is English
        // unless it is just so a word of the language: a keyword in it.
        let known: Vec<bool> = typed
            .iter()
            .enumerate()
            .map(|(at, one)| {
                let english = super::search::plain_words(&one.written);
                english.iter().any(|word| self.english.contains(word))
                    || (one.listed && self.meaning(&words[at..=at], true, false).is_none())
            })
            .collect();
        let english = typed
            .iter()
            .zip(&known)
            .all(|(one, known)| !one.word || *known || super::search::is_aside(&one.written));
        let mut readings = Readings {
            texts: Vec::new(),
            after: english,
            understood: vec![false; typed.len()],
        };
        let mut parts: Vec<Vec<String>> = Vec::new();
        // The parts that the language gave.
        let mut own = 0;
        let mut at = 0;
        while at < words.len() {
            let (word, is_word) = &words[at];
            if *is_word && !english && self.small.contains(&word.exact) {
                readings.understood[at] = true;
                at += 1;
                continue;
            }
            let meaning = if *is_word {
                self.meaning(&words[at..], english, !known[at])
            } else {
                None
            };
            let written = |taken: usize| {
                let written = typed[at..at + taken].iter();
                let written: Vec<&str> = written.map(|one| one.written.as_str()).collect();
                written.join(" ")
            };
            match meaning {
                // The same word in both languages.
                Some(meaning) if english && meaning.texts.contains(&written(meaning.taken)) => {
                    parts.push(vec![written(meaning.taken)]);
                    at += meaning.taken;
                }
                Some(mut meaning) => {
                    readings.understood[at..at + meaning.taken].fill(true);
                    let as_written = written(meaning.taken);
                    let uncertain = !meaning.whole || known[at];
                    if uncertain && !english && !meaning.texts.contains(&as_written) {
                        meaning.texts.push(as_written);
                    }
                    own += 1;
                    parts.push(meaning.texts);
                    at += meaning.taken;
                }
                None => {
                    if *is_word && !english && self.is_small(word) {
                        readings.understood[at] = true;
                    } else {
                        parts.push(vec![written(1)]);
                    }
                    at += 1;
                }
            }
        }
        if own > 0 {
            // `nut hexagon` is `hexagon nut` in English.
            readings.texts = together(&parts, own == 2 && parts.len() == 2);
        }
        readings
    }
}

/// Every way to take one text of each part, one after the other, the most
/// usual first; with `both_ways` also the other way round.
fn together(parts: &[Vec<String>], both_ways: bool) -> Vec<String> {
    let mut made: Vec<(usize, Vec<&str>)> = vec![(0, Vec::new())];
    for part in parts {
        let mut next = Vec::new();
        for (place, words) in &made {
            for (at, text) in part.iter().enumerate() {
                let mut words = words.clone();
                if !words.contains(&text.as_str()) {
                    words.push(text);
                }
                next.push((place + at, words));
            }
        }
        next.sort_by_key(|(place, _)| *place);
        next.truncate(MOST_READINGS);
        made = next;
    }
    let mut texts: Vec<String> = Vec::new();
    for (_, words) in &made {
        let mut ways = vec![words.join(" ")];
        if both_ways && words.len() == 2 {
            ways.push(format!("{} {}", words[1], words[0]));
        }
        for text in ways {
            if !text.is_empty() && !texts.contains(&text) {
                texts.push(text);
            }
        }
    }
    texts.truncate(MOST_READINGS);
    texts
}
