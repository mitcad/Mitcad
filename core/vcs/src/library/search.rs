// SPDX-License-Identifier: MIT
//! How a search finds components and which it puts first (mitcad#7929;
//! `core/model-api/src/reference/linked-designs.md`, "Searching
//! components"). The one implementation: `library_search` and
//! `library_build_candidates` use it on the fetched libraries, and
//! `library_match` on a list the application has (the Build tab's picker,
//! MitCad Cloud's components beside the installed ones).
//!
//! A text is read as words ([`words_of`]): a standard is one word however it
//! is written (`DIN912`, `din-912`), so is a size (`M5 × 20`), and a plain
//! word is its singular. Every word of the search has to be somewhere in the
//! component; where it is ([`Place`]) decides how good the match is
//! ([`Found::tier`]).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::manifest::{Manifest, ManifestComponent};
use super::own_words::{Language, Typed, spaced};
use crate::VcsError;
use crate::api::optional;

/// The letters that standards start with, in lower case.
const BODIES: [&str; 23] = [
    "iso", "iec", "en", "din", "bs", "nf", "sfs", "ss", "uni", "asme", "ansi", "astm", "nema",
    "aisc", "sae", "awwa", "mss", "api", "jis", "ks", "gb", "jb", "is",
];

/// The words after which a name tells what the component is for or has, not
/// what it is: `Cover cap for bracket 20`.
const ASIDES: [&str; 11] = [
    "for", "with", "without", "of", "to", "from", "by", "in", "on", "and", "incl",
];

/// The shortest word that a misspelling is looked for.
const LEAST_CORRECTED: usize = 4;

/// What a word is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Plain,
    /// It starts with a digit and is no size: `35`, `1/4-20`.
    Number,
    /// `M5`, `M5x20`, `3x3x3/16`.
    Size,
    /// `ISO 4762`: the bodies it names and its code, with the letter before
    /// the number and without (`B 1354`: `b1354`, `1354`).
    Standard {
        bodies: Vec<String>,
        codes: Vec<String>,
    },
}

/// A word of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Word {
    /// As it is compared: a plain word's singular, `iso4762`, `m5x20`.
    text: String,
    /// As it is written, in lower case.
    written: String,
    kind: Kind,
}

impl Word {
    fn of(written: &str) -> Self {
        let has_digit = written.contains(|c: char| c.is_ascii_digit());
        let kind = if !has_digit {
            Kind::Plain
        } else if is_size(written) {
            Kind::Size
        } else if written.starts_with(|c: char| c.is_ascii_digit()) {
            Kind::Number
        } else {
            Kind::Plain
        };
        Self {
            text: if has_digit {
                written.to_owned()
            } else {
                singular(written)
            },
            written: written.to_owned(),
            kind,
        }
    }

    /// A word of letters alone.
    fn is_plain(&self) -> bool {
        self.kind == Kind::Plain && !self.has_digit()
    }

    fn has_digit(&self) -> bool {
        self.text.contains(|c: char| c.is_ascii_digit())
    }

    /// How MitCad Cloud is asked for it, which finds words by their start:
    /// `DIN 912` in two words, and the singular where the word starts so.
    fn for_cloud(&self) -> String {
        match &self.kind {
            Kind::Standard { bodies, codes } => {
                let body = bodies.last().map_or("", String::as_str);
                let code = codes.last().map_or("", String::as_str);
                format!("{body} {code}")
            }
            _ if self.written.starts_with(&self.text) => self.text.clone(),
            _ => self.written.clone(),
        }
    }
}

/// `m5`, `m1.6x2.5`, `40x40`: a metric thread, or numbers with an x between.
fn is_size(word: &str) -> bool {
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let mut chars = word.chars();
    if chars.next() == Some('m') && digit(chars.next()) {
        return true;
    }
    word.match_indices('x')
        .any(|(at, _)| digit(word[..at].chars().last()) && digit(word[at + 1..].chars().next()))
}

/// A plain word's singular; the same rule for the search and for what is
/// searched, so that a word it gets wrong still finds itself.
fn singular(word: &str) -> String {
    if word == "feet" {
        return "foot".to_owned();
    }
    if word.chars().count() < 4 || !word.ends_with('s') {
        return word.to_owned();
    }
    if let Some(start) = word.strip_suffix("ies") {
        return format!("{start}y");
    }
    if ["ss", "us", "is"].iter().any(|end| word.ends_with(end)) {
        return word.to_owned();
    }
    if let Some(start) = word.strip_suffix("es")
        && ["s", "x", "z", "ch", "sh"]
            .iter()
            .any(|end| start.ends_with(end))
    {
        return start.to_owned();
    }
    word[..word.len() - 1].to_owned()
}

/// A text in lower case with `×` as x, a decimal comma as a point and
/// without quotation marks.
fn folded(text: &str) -> String {
    let lower: Vec<char> = text.to_lowercase().chars().collect();
    let digit = |at: Option<usize>| {
        at.and_then(|at| lower.get(at))
            .is_some_and(char::is_ascii_digit)
    };
    lower
        .iter()
        .enumerate()
        .filter_map(|(at, c)| match c {
            '×' | '✕' => Some('x'),
            '\'' | '"' => None,
            ',' if digit(at.checked_sub(1)) && digit(Some(at + 1)) => Some('.'),
            c => Some(*c),
        })
        .collect()
}

/// A size as MitCad Cloud's search keeps it too: folded, without spaces.
fn size_name(text: &str) -> String {
    folded(text).split_whitespace().collect()
}

/// The runs of letters and digits of a folded text; a point, a slash or a
/// hyphen between two digits belongs to its run (`1/4-20`, `1092-1`).
fn runs(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let digit = |at: Option<usize>| {
        at.and_then(|at| chars.get(at))
            .is_some_and(char::is_ascii_digit)
    };
    let mut out = Vec::new();
    let mut run = String::new();
    for (at, c) in chars.iter().enumerate() {
        let joins = matches!(c, '.' | '/' | '-') && digit(at.checked_sub(1)) && digit(Some(at + 1));
        if c.is_alphanumeric() || joins {
            run.push(*c);
        } else if !run.is_empty() {
            out.push(std::mem::take(&mut run));
        }
    }
    if !run.is_empty() {
        out.push(run);
    }
    out
}

fn is_body(run: &str) -> bool {
    BODIES.contains(&run)
}

fn is_letter(run: &str) -> bool {
    let mut chars = run.chars();
    chars.next().is_some_and(char::is_alphabetic) && chars.next().is_none()
}

/// The standard that starts at `runs[0]`, and how many runs it takes.
fn standard_at(runs: &[String]) -> Option<(Word, usize)> {
    if !is_body(runs.first()?) {
        return None;
    }
    let mut bodies = Vec::new();
    let mut letter = "";
    let mut at = 0;
    while let Some(run) = runs.get(at) {
        if is_body(run) {
            bodies.push(run.clone());
            letter = "";
        } else if is_letter(run) && letter.is_empty() {
            letter = run;
        } else {
            break;
        }
        at += 1;
    }
    let number = runs.get(at)?;
    // `4762`, `b18.2.1`, `a500`.
    let lettered = number.starts_with(|c: char| c.is_ascii_alphabetic());
    let digits = &number[usize::from(lettered)..];
    // (`DIN M5` names no standard.)
    if is_size(number) || !digits.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    // The T of GB/T says that it is recommended, no more.
    if bodies.last().is_some_and(|body| body == "gb") && letter == "t" {
        letter = "";
    }
    let mut codes = Vec::new();
    if !letter.is_empty() {
        codes.push(format!("{letter}{number}"));
    }
    codes.push(number.clone());
    let text = format!("{}{}", bodies.last()?, codes[0]);
    let written = runs[..=at].join(" ");
    let kind = Kind::Standard { bodies, codes };
    Some((
        Word {
            text,
            written,
            kind,
        },
        at + 1,
    ))
}

/// The words of a text.
pub(super) fn words_of(text: &str) -> Vec<Word> {
    // `din912` as `din 912`.
    let mut split = Vec::new();
    for run in runs(&folded(text)) {
        let letters = run
            .find(|c: char| c.is_ascii_digit())
            .filter(|at| is_body(&run[..*at]));
        match letters {
            Some(at) => split.extend([run[..at].to_owned(), run[at..].to_owned()]),
            None => split.push(run),
        }
    }
    let ends = |run: &str, end: usize| {
        run[..run.len() - end]
            .chars()
            .last()
            .is_some_and(|c| c.is_ascii_digit())
    };
    let starts = |run: &str| run.starts_with(|c: char| c.is_ascii_digit());
    let mut out: Vec<Word> = Vec::new();
    // Whether the last word may go on as a size: `M5 x 20`.
    let mut open = false;
    let mut at = 0;
    while at < split.len() {
        if let Some((standard, taken)) = standard_at(&split[at..]) {
            out.push(standard);
            open = false;
            at += taken;
            continue;
        }
        let run = split[at].as_str();
        let next = split.get(at + 1).map(String::as_str);
        at += 1;
        if run == "x" {
            if let Some(next) = next.filter(|next| open && starts(next)) {
                let joined = out.last().map(|last| format!("{}x{next}", last.text));
                if let (Some(joined), Some(last)) = (joined, out.last_mut()) {
                    *last = Word::of(&joined);
                }
                open = ends(next, 0);
                at += 1;
            } else if split.len() == 1 {
                out.push(Word::of(run));
            }
            continue;
        }
        if open
            && run.strip_prefix('x').is_some_and(starts)
            && let Some(last) = out.last_mut()
        {
            *last = Word::of(&format!("{}{run}", last.text));
            open = ends(run, 0);
            continue;
        }
        if run.len() > 1
            && run.ends_with('x')
            && ends(run, 1)
            && let Some(next) = next.filter(|next| starts(next))
        {
            out.push(Word::of(&format!("{run}{next}")));
            open = ends(next, 0);
            at += 1;
            continue;
        }
        out.push(Word::of(run));
        open = ends(run, 0);
    }
    out
}

/// A text's plain words as they are compared: no sizes, numbers or standards.
pub(super) fn plain_words(text: &str) -> Vec<String> {
    let words = words_of(text).into_iter();
    words.filter(Word::is_plain).map(|word| word.text).collect()
}

/// Whether a word only leads to what a component is for or has.
pub(super) fn is_aside(word: &str) -> bool {
    ASIDES.contains(&word)
}

/// How a word is in another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Hit {
    Whole,
    Start,
    Inside,
}

/// Whether `whole` goes on after its start `start` with something else than
/// the same number: `m5` starts `m5x20`, not `m50` or `m5.5`. A size of
/// several numbers is still being typed: `m5x2` starts `m5x20`.
fn starts_number(whole: &str, start: &str) -> bool {
    let Some(rest) = whole.strip_prefix(start) else {
        return false;
    };
    if !start.ends_with(|c: char| c.is_ascii_digit()) || start.contains('x') {
        return true;
    }
    let mut rest = rest.chars();
    match rest.next() {
        Some('.') => !rest.next().is_some_and(|c| c.is_ascii_digit()),
        Some(c) => !c.is_ascii_digit(),
        None => true,
    }
}

/// How `wanted` is in the word `there`.
fn hit(there: &Word, wanted: &Word) -> Option<Hit> {
    if let Kind::Standard { .. } = there.kind {
        return standard_hit(there, wanted);
    }
    if there.text == wanted.text {
        return Some(Hit::Whole);
    }
    if matches!(wanted.kind, Kind::Standard { .. }) {
        return None;
    }
    if wanted.has_digit() {
        return starts_number(&there.text, &wanted.text).then_some(Hit::Start);
    }
    if there.text.starts_with(&wanted.text) {
        return Some(Hit::Start);
    }
    (wanted.text.chars().count() >= 3 && there.text.contains(&wanted.text)).then_some(Hit::Inside)
}

/// How `wanted` names the standard `there`: itself, its number alone, or the
/// start of either while it is typed.
fn standard_hit(there: &Word, wanted: &Word) -> Option<Hit> {
    let Kind::Standard { bodies, codes } = &there.kind else {
        return None;
    };
    let by_code = |wanted: &str| {
        if codes.iter().any(|code| code == wanted) {
            Some(Hit::Whole)
        } else {
            codes
                .iter()
                .any(|code| code.starts_with(wanted))
                .then_some(Hit::Start)
        }
    };
    match &wanted.kind {
        Kind::Standard {
            bodies: asked,
            codes: numbers,
        } => {
            let same = asked.last().is_some_and(|body| bodies.contains(body))
                || bodies.last().is_some_and(|body| asked.contains(body));
            if same {
                numbers.iter().filter_map(|n| by_code(n)).min()
            } else {
                None
            }
        }
        _ if wanted.has_digit() => {
            by_code(&wanted.text).filter(|hit| *hit == Hit::Whole || wanted.text.len() >= 3)
        }
        _ => bodies.contains(&wanted.text).then_some(Hit::Start),
    }
}

/// Where in a component a word is, the best place first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    /// The word of the name that says what it is: `Hexagon nut`.
    Head,
    Name,
    Standard,
    Size,
    Keyword,
    Group,
    /// Told in the name of something else: `Castor 50, single bolt hole`;
    /// or only a part of a word there or of a keyword.
    Aside,
    /// Its description, its supplier, its library.
    Other,
}

/// A size of a component.
#[derive(Debug, Clone)]
struct Size {
    row: String,
    /// The row's name and its first option's value, as [`size_name`]s.
    names: Vec<String>,
    words: Vec<Word>,
}

impl Size {
    fn of(row: &str, first_option: Option<&str>) -> Self {
        let mut names = vec![size_name(row)];
        let mut words = words_of(row);
        if let Some(value) = first_option {
            let name = size_name(value);
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
                words.extend(words_of(value));
            }
        }
        Self {
            row: row.to_owned(),
            names,
            words,
        }
    }

    fn hit(&self, wanted: &Word) -> Option<Hit> {
        if self.names.contains(&wanted.text) {
            return Some(Hit::Whole);
        }
        if !wanted.has_digit() {
            return self
                .words
                .iter()
                .any(|word| word.text == wanted.text)
                .then_some(Hit::Start);
        }
        let named = self
            .names
            .iter()
            .any(|name| starts_number(name, &wanted.text));
        let numbered = || {
            self.words.iter().any(|word| {
                word.text == wanted.text || word.text.split('x').any(|part| part == wanted.text)
            })
        };
        (named || numbered()).then_some(Hit::Start)
    }
}

/// What of a component is searched.
#[derive(Default)]
pub(super) struct Fields<'a> {
    pub name: &'a str,
    pub id: &'a str,
    pub part_number: &'a str,
    pub standards: Vec<&'a str>,
    pub keywords: Vec<&'a str>,
    /// The rows' names, each with its first option's value.
    pub sizes: Vec<(&'a str, Option<&'a str>)>,
    pub other: Vec<&'a str>,
}

/// A component's texts read as words, made once.
#[derive(Debug, Clone)]
pub(super) struct Texts {
    name: Vec<(Word, Place)>,
    id: String,
    part_number: String,
    standards: Vec<Word>,
    sizes: Vec<Size>,
    keywords: Vec<Vec<Word>>,
    /// Everything but the sizes in lower case, as it is written and as words.
    all: String,
}

impl Texts {
    pub fn of(fields: &Fields<'_>) -> Self {
        let mut standards: Vec<Word> = Vec::new();
        for standard in &fields.standards {
            for word in words_of(standard) {
                if !standards.contains(&word) {
                    standards.push(word);
                }
            }
        }
        let mut all = String::new();
        let texts = [fields.name, fields.id, fields.part_number].into_iter();
        for text in texts
            .chain(fields.standards.iter().copied())
            .chain(fields.keywords.iter().copied())
            .chain(fields.other.iter().copied())
        {
            all.push_str(&folded(text));
            all.push('\n');
            for word in words_of(text) {
                all.push_str(&word.text);
                all.push(' ');
            }
            all.push('\n');
        }
        Self {
            name: name_words(fields.name),
            id: folded(fields.id),
            part_number: size_name(fields.part_number),
            standards,
            sizes: fields
                .sizes
                .iter()
                .map(|(row, first)| Size::of(row, *first))
                .collect(),
            keywords: fields.keywords.iter().map(|k| words_of(k)).collect(),
            all,
        }
    }

    /// Those of a library's component; `sizes` as the version's index has
    /// them beside the manifest's own rows.
    pub fn of_component(
        manifest: &Manifest,
        c: &ManifestComponent,
        sizes: &[(String, Option<String>)],
    ) -> Self {
        let rows = c.row_standards(&[]);
        let known: BTreeSet<&str> = sizes.iter().map(|(row, _)| row.as_str()).collect();
        let mut other = vec![
            c.description.as_str(),
            c.supplier.as_str(),
            manifest.name.as_str(),
            manifest.id.as_str(),
        ];
        other.extend(c.category_ids());
        Self::of(&Fields {
            name: &c.name,
            id: &c.id,
            part_number: &c.part_number,
            standards: std::iter::once(c.standard.as_str())
                .chain(rows.iter().map(String::as_str))
                .collect(),
            keywords: c.keywords.iter().map(String::as_str).collect(),
            sizes: sizes
                .iter()
                .map(|(row, first)| (row.as_str(), first.as_deref()))
                .chain(
                    c.rows
                        .keys()
                        .filter(|row| !known.contains(row.as_str()))
                        .map(|row| (row.as_str(), None)),
                )
                .collect(),
            other,
        })
    }

    /// Whether the text has the word anywhere.
    fn anywhere(&self, wanted: &Word) -> bool {
        if wanted.kind != Kind::Size {
            return self.all.contains(&wanted.text) || self.all.contains(&wanted.written);
        }
        self.all.match_indices(&wanted.text).any(|(at, _)| {
            let before = self.all[..at].chars().last();
            let digits = wanted.text.starts_with(|c: char| c.is_ascii_digit());
            before.is_none_or(|c| !c.is_alphanumeric() || (digits && c.is_alphabetic()))
                && starts_number(&self.all[at..], &wanted.text)
        })
    }

    /// The best place the word is in.
    fn place(&self, groups: &[Word], wanted: &Word) -> Option<(Place, Hit)> {
        let mut best: Option<(Place, Hit)> = None;
        let mut take = |place: Place, hit: Hit| {
            // Only a part of a word: a mention.
            let place = if hit == Hit::Inside {
                Place::Aside
            } else {
                place
            };
            if best.is_none_or(|known| (place, hit) < known) {
                best = Some((place, hit));
            }
        };
        for (word, place) in &self.name {
            if let Some(hit) = hit(word, wanted) {
                take(*place, hit);
            }
        }
        for word in &self.standards {
            if let Some(hit) = hit(word, wanted) {
                take(Place::Standard, hit);
            }
        }
        if let Some(hit) = self.sizes.iter().filter_map(|size| size.hit(wanted)).min() {
            take(Place::Size, hit);
        }
        for word in self.keywords.iter().flatten() {
            if let Some(hit) = hit(word, wanted) {
                take(Place::Keyword, hit);
            }
        }
        for word in groups {
            if let Some(hit) = hit(word, wanted) {
                take(Place::Group, hit);
            }
        }
        best.or_else(|| self.anywhere(wanted).then_some((Place::Other, Hit::Inside)))
    }
}

/// A name's words, each with its place: up to what says what the component
/// is for or has (after a comma, a bracket or [`ASIDES`]) its own, of which
/// the last before a number, a standard or a type is what it is.
fn name_words(name: &str) -> Vec<(Word, Place)> {
    let name = folded(name);
    let cut = [
        name.find([',', '(', ';', ':']),
        name.find(" - "),
        name.find(" – "),
    ]
    .into_iter()
    .flatten()
    .min()
    .unwrap_or(name.len());
    let mut out: Vec<(Word, Place)> = Vec::new();
    let mut head = None;
    // The words that say what it is have ended.
    let mut ended = false;
    let mut aside = false;
    for word in words_of(&name[..cut]) {
        aside = aside || (!out.is_empty() && ASIDES.contains(&word.written.as_str()));
        let names = word.kind == Kind::Plain && !word.has_digit() && word.text != "type";
        // Numbers before the first word are left out: `45° bracket`.
        ended = ended || aside || (!names && head.is_some());
        if names && !ended && word.text.chars().count() > 1 {
            head = Some(out.len());
        }
        out.push((word, if aside { Place::Aside } else { Place::Name }));
    }
    if let Some(at) = head {
        out[at].1 = Place::Head;
    }
    out.extend(
        words_of(&name[cut..])
            .into_iter()
            .map(|word| (word, Place::Aside)),
    );
    out
}

/// A component searched, with the words of its groups' names.
pub(super) struct Item<'a> {
    pub texts: &'a Texts,
    pub groups: &'a [Word],
    /// It was found by another search that knows more of it (MitCad Cloud's,
    /// which has its sizes): a word that is nowhere here is there.
    pub found: bool,
}

/// The order within a tier, the best first: whole words before the start of
/// one, the words side by side, a component to a standard, the shortest name.
type Fine = (bool, bool, bool, usize);

/// A component that a search found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Found {
    /// Its place in the list searched.
    pub at: usize,
    /// How good the match is, 0 the best: the exact name, standard or size;
    /// then what the component is, with all words in its name, standard or
    /// size; all words there; its keywords and groups; what its name only
    /// mentions; the rest.
    pub tier: u8,
    fine: Fine,
    /// The rows that the sizes in the search name, in their order.
    pub rows: Vec<String>,
}

/// A search read as words.
struct Query {
    words: Vec<Word>,
    /// All of it as a size's name and as an id.
    size: String,
    id: String,
}

impl Query {
    fn of(text: &str) -> Self {
        Self {
            words: words_of(text),
            size: size_name(text),
            id: folded(text.trim()),
        }
    }

    fn for_cloud(&self) -> String {
        let words: Vec<String> = self.words.iter().map(Word::for_cloud).collect();
        words.join(" ")
    }

    /// The component when every word is in it; `seen` gets the words that
    /// are, whether the others are or not.
    fn find(&self, at: usize, item: &Item<'_>, seen: &mut [bool]) -> Option<Found> {
        let texts = item.texts;
        let mut places = Vec::with_capacity(self.words.len());
        for (wanted, seen) in self.words.iter().zip(seen) {
            let place = texts.place(item.groups, wanted).or_else(|| {
                item.found.then_some(if wanted.has_digit() {
                    (Place::Size, Hit::Start)
                } else {
                    (Place::Other, Hit::Inside)
                })
            });
            *seen = *seen || place.is_some();
            places.push(place);
        }
        let places: Vec<(Place, Hit)> = places.into_iter().collect::<Option<_>>()?;
        // The sizes asked for are of one row.
        let sizes: Vec<&Word> = self
            .words
            .iter()
            .zip(&places)
            .filter(|(_, (place, _))| *place == Place::Size)
            .map(|(word, _)| word)
            .collect();
        let whole_size = |size: &Size| size.names.contains(&self.size);
        let mut rows: Vec<String> = Vec::new();
        if !sizes.is_empty() {
            let named = |size: &&Size| sizes.iter().all(|word| size.hit(word).is_some());
            let exact = |size: &&Size| {
                whole_size(size) || sizes.iter().any(|w| size.hit(w) == Some(Hit::Whole))
            };
            let all: Vec<&Size> = texts.sizes.iter().filter(named).collect();
            if all.is_empty() && !item.found {
                return None;
            }
            // The size itself before those it only starts: 2x2 and 2x2x1/8.
            let whole: Vec<&Size> = all.iter().copied().filter(exact).collect();
            let named = if whole.is_empty() { all } else { whole };
            rows = named.iter().map(|size| size.row.clone()).collect();
        }
        let head = places.iter().any(|(place, _)| *place == Place::Head);
        let worst = |place: Place| places.iter().any(|(p, _)| *p == place);
        let same_name = texts.name.len() == self.words.len()
            && texts
                .name
                .iter()
                .zip(&self.words)
                .all(|((word, _), wanted)| word.text == wanted.text);
        let exact = same_name
            || self.id == texts.id
            || (!self.size.is_empty() && self.size == texts.part_number)
            || texts.sizes.iter().any(whole_size)
            || (self.words.len() == 1
                && texts
                    .standards
                    .iter()
                    .any(|word| standard_hit(word, &self.words[0]) == Some(Hit::Whole)));
        let tier = if exact {
            0
        } else if worst(Place::Other) {
            5
        } else if worst(Place::Aside) && !head {
            4
        } else if worst(Place::Keyword) || worst(Place::Group) {
            3
        } else if head {
            1
        } else {
            2
        };
        let fine = (
            places.iter().any(|(_, hit)| *hit != Hit::Whole),
            !self.side_by_side(texts),
            texts.standards.is_empty(),
            texts.name.len(),
        );
        Some(Found {
            at,
            tier,
            fine,
            rows,
        })
    }

    /// Whether the plain words follow each other in the name or a keyword.
    fn side_by_side(&self, texts: &Texts) -> bool {
        let wanted: Vec<&str> = self
            .words
            .iter()
            .filter(|word| !word.has_digit())
            .map(|word| word.text.as_str())
            .collect();
        if wanted.len() < 2 {
            return true;
        }
        let there = |words: Vec<&str>| words.windows(wanted.len()).any(|some| some == wanted);
        there(texts.name.iter().map(|(w, _)| w.text.as_str()).collect())
            || texts
                .keywords
                .iter()
                .any(|words| there(words.iter().map(|w| w.text.as_str()).collect()))
    }
}

/// What a search found.
#[derive(Debug, Default)]
pub(super) struct Results {
    /// The best first; components as good in the order given.
    pub found: Vec<Found>,
    /// What was searched for in place of the text, which has a word that no
    /// component has: with the nearest known word.
    pub corrected: Option<String>,
    /// The English searches made beside the text as it is written, or the
    /// corrected one, in a language of the user's own.
    pub readings: Vec<String>,
}

impl Results {
    /// The fields of an answer to the search `text`.
    pub fn add_to(&self, answer: &mut Value, text: &str, language: Option<&Language>) {
        let corrected = self.corrected.as_deref();
        answer["cloud_text"] = json!(cloud_text(text));
        answer["corrected"] =
            json!(corrected.map(|corrected| {
                json!({"text": corrected, "cloud_text": cloud_text(corrected)})
            }));
        if let Some(language) = language {
            answer["language"] = json!(language.code);
            answer["cloud_texts"] = json!(cloud_texts(corrected.unwrap_or(text), &self.readings));
        }
    }
}

/// The searches that MitCad Cloud is asked for at most, each a question of
/// its own: its search wants every word of a question.
const MOST_CLOUD_TEXTS: usize = 5;

/// A search as MitCad Cloud is asked for it, the user's words first and then
/// their English ones; what another of them finds as well is left out.
fn cloud_texts(text: &str, readings: &[String]) -> Vec<String> {
    let mut texts = vec![cloud_text(text)];
    // Its search finds words by their start: `hex` finds `hexagon`.
    let finds = |wide: &str, narrow: &str| {
        let narrow: Vec<&str> = narrow.split(' ').collect();
        wide.split(' ')
            .all(|start| narrow.iter().any(|word| word.starts_with(start)))
    };
    for reading in readings {
        let reading = cloud_text(reading);
        if texts.iter().any(|known| finds(known, &reading)) {
            continue;
        }
        let first = texts[0].clone();
        texts.retain(|known| *known == first || !finds(&reading, known));
        texts.push(reading);
    }
    texts.truncate(MOST_CLOUD_TEXTS);
    texts
}

/// A search as MitCad Cloud is asked for it, whose own search finds words by
/// their start: the same components as here.
pub(super) fn cloud_text(text: &str) -> String {
    Query::of(text).for_cloud()
}

fn find(query: &Query, items: &[Item<'_>]) -> (Vec<Found>, Vec<bool>) {
    let mut seen = vec![false; query.words.len()];
    let mut found: Vec<Found> = items
        .iter()
        .enumerate()
        .filter_map(|(at, item)| query.find(at, item, &mut seen))
        .collect();
    found.sort_by_key(|one| (one.tier, one.fine, one.at));
    (found, seen)
}

/// What is found by the words of a user's own language that are English too
/// comes after what they are in English: its tiers follow the others.
const AFTER_ENGLISH: u8 = 6;

/// What a search finds, and for each of its words whether it is known: some
/// item has it, or it is one of the language.
struct Seen {
    found: Vec<Found>,
    words: Vec<bool>,
    readings: Vec<String>,
    /// The search is English, whatever its words are in the language.
    english: bool,
}

/// Searches the items for the text as it is written and, in a language of
/// the user's own, for each English search that it stands for (mitcad#7930):
/// a component has the best place that one of them gives it.
fn find_in(
    query: &Query,
    items: &[Item<'_>],
    known: &BTreeMap<&str, (&str, usize)>,
    language: Option<&Language>,
) -> Seen {
    let (found, mut words) = find(query, items);
    let Some(language) = language else {
        return Seen {
            found,
            words,
            readings: Vec::new(),
            english: true,
        };
    };
    let typed: Vec<Typed> = query
        .words
        .iter()
        .map(|word| Typed {
            written: word.written.clone(),
            word: word.is_plain(),
            listed: known.contains_key(word.text.as_str()),
        })
        .collect();
    let read = language.readings(&typed);
    for (seen, understood) in words.iter_mut().zip(&read.understood) {
        *seen = *seen || *understood;
    }
    let mut best: BTreeMap<usize, Found> = found.into_iter().map(|one| (one.at, one)).collect();
    for english in &read.texts {
        for mut one in find(&Query::of(english), items).0 {
            if read.after {
                one.tier += AFTER_ENGLISH;
            }
            let better = best
                .get(&one.at)
                .is_none_or(|known| (one.tier, one.fine) < (known.tier, known.fine));
            if better {
                best.insert(one.at, one);
            }
        }
    }
    let mut found: Vec<Found> = best.into_values().collect();
    found.sort_by_key(|one| (one.tier, one.fine, one.at));
    Seen {
        found,
        words,
        readings: read.texts,
        english: read.after,
    }
}

/// Searches the items for `text`, whose words may be of `language` or
/// English. A text without a word finds every item in the order given. With
/// `correct` a word that none of them has is taken for the nearest known one
/// with a letter or two wrong, when that finds any.
pub(super) fn search(
    text: &str,
    items: &[Item<'_>],
    correct: bool,
    language: Option<&Language>,
) -> Results {
    let in_language = language.map(|_| spaced(text));
    let text = in_language.as_deref().unwrap_or(text);
    let query = Query::of(text);
    if query.words.is_empty() {
        let every = |at| Found {
            at,
            tier: 0,
            fine: (false, false, false, 0),
            rows: Vec::new(),
        };
        return Results {
            // Signs alone name nothing.
            found: if text.trim().is_empty() {
                (0..items.len()).map(every).collect()
            } else {
                Vec::new()
            },
            corrected: None,
            readings: Vec::new(),
        };
    }
    let known = match language {
        Some(_) => known_words(items),
        None => BTreeMap::new(),
    };
    let seen = find_in(&query, items, &known, language);
    let results = Results {
        found: seen.found,
        corrected: None,
        readings: seen.readings,
    };
    if !correct || seen.words.iter().all(|seen| *seen) {
        return results;
    }
    let mut nearby = match language {
        Some(_) => known.clone(),
        None => known_words(items),
    };
    // A misspelled word of the language is the nearest of its own.
    if let Some(language) = language.filter(|_| !seen.english) {
        for (plain, written) in language.known() {
            nearby.entry(plain).or_insert((written, 0));
        }
    }
    let mut corrected = text.to_owned();
    for (word, _) in query
        .words
        .iter()
        .zip(&seen.words)
        .filter(|(_, seen)| !**seen)
    {
        let Some(better) = nearest(word, &nearby) else {
            return results;
        };
        corrected = replaced(&corrected, &word.written, better);
    }
    let seen = find_in(&Query::of(&corrected), items, &known, language);
    if seen.found.is_empty() {
        return results;
    }
    Results {
        found: seen.found,
        corrected: Some(corrected),
        readings: seen.readings,
    }
}

/// `text` with the word `written` (in lower case) as `better`.
fn replaced(text: &str, written: &str, better: &str) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let take = |word: &mut String, out: &mut String| {
        if word.to_lowercase() == written {
            out.push_str(better);
        } else {
            out.push_str(word);
        }
        word.clear();
    };
    for c in text.chars() {
        if c.is_alphanumeric() {
            word.push(c);
        } else {
            take(&mut word, &mut out);
            out.push(c);
        }
    }
    take(&mut word, &mut out);
    out
}

/// The words of the names, keywords and groups, by how they are compared:
/// how each is written and how often it is there.
fn known_words<'a>(items: &[Item<'a>]) -> BTreeMap<&'a str, (&'a str, usize)> {
    let mut known: BTreeMap<&str, (&str, usize)> = BTreeMap::new();
    for item in items {
        let words = item.texts.name.iter().map(|(word, _)| word);
        for word in words
            .chain(item.texts.keywords.iter().flatten())
            .chain(item.groups)
        {
            if word.kind == Kind::Plain && !word.has_digit() {
                let entry = known
                    .entry(word.text.as_str())
                    .or_insert((word.written.as_str(), 0));
                entry.1 += 1;
                if word.written.len() < entry.0.len() {
                    entry.0 = &word.written;
                }
            }
        }
    }
    known
}

/// The known word nearest to one with a letter or two wrong: one in a word
/// of four or five letters, two in a longer one; of those as near the one
/// that starts alike, then the most common.
fn nearest<'a>(word: &Word, known: &BTreeMap<&'a str, (&'a str, usize)>) -> Option<&'a str> {
    let letters: Vec<char> = word.text.chars().collect();
    if word.kind != Kind::Plain || word.has_digit() || letters.len() < LEAST_CORRECTED {
        return None;
    }
    let most = if letters.len() < 6 { 1 } else { 2 };
    known
        .iter()
        .filter_map(|(text, (written, count))| {
            let other: Vec<char> = text.chars().collect();
            if other.len() + 1 < LEAST_CORRECTED || letters.len().abs_diff(other.len()) > most {
                return None;
            }
            let wrong = letters_wrong(&letters, &other);
            (wrong <= most).then_some((
                (wrong, letters[0] != other[0], usize::MAX - count),
                *written,
            ))
        })
        .min()
        .map(|(_, written)| written)
}

/// How many letters are wrong between two words: one too many, missing or
/// another, or two side by side the wrong way round.
fn letters_wrong(a: &[char], b: &[char]) -> usize {
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let other = usize::from(a[i - 1] != b[j - 1]);
            let mut least = (last[j] + 1).min(row[j - 1] + 1).min(last[j - 1] + other);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                least = least.min(before[j - 2] + 1);
            }
            row.push(least);
        }
        before = std::mem::replace(&mut last, row);
    }
    last[b.len()]
}

/// The `language` of a command, whose words its `text` may have beside
/// English ones; none left out, for English and for one without words.
pub(super) fn language_of(command: &Value) -> Option<&'static Language> {
    optional(command, "language").and_then(Language::of)
}

/// `library_match`: the search on components the caller has, `items`, each
/// with those of `name`, `id`, `standard`, `standards`, `description`,
/// `keywords`, `groups` (names), `supplier`, `part_number`, `library`,
/// `library_name`, `designation`, `sizes` (names, or `[row, first option's
/// value]`), `other` (texts) that it has, and `found` for one that MitCad
/// Cloud's search gave. The words may be of the `language` given, as in
/// `library_search`. `found` in the answer: each one's place `at` in the
/// list, its `match` and the `found_rows`, the best first.
pub(super) fn match_command(command: &Value) -> Result<Value, VcsError> {
    let text = optional(command, "text").unwrap_or("");
    let given = command["items"]
        .as_array()
        .ok_or_else(|| VcsError::Command("library_match needs the list items".to_owned()))?;
    let list = |value: &Value, key: &str| -> Vec<String> {
        let texts = value[key].as_array().into_iter().flatten();
        texts
            .filter_map(|one| one.as_str().map(str::to_owned))
            .collect()
    };
    let read: Vec<(Texts, Vec<Word>, bool)> = given
        .iter()
        .map(|item| {
            let field = |key: &str| item[key].as_str().unwrap_or("");
            let (standards, keywords) = (list(item, "standards"), list(item, "keywords"));
            let more = list(item, "other");
            let mut other: Vec<&str> = [
                "description",
                "supplier",
                "library",
                "library_name",
                "designation",
            ]
            .map(field)
            .to_vec();
            other.extend(more.iter().map(String::as_str));
            let sizes = item["sizes"].as_array().into_iter().flatten();
            let texts = Texts::of(&Fields {
                name: field("name"),
                id: field("id"),
                part_number: field("part_number"),
                standards: std::iter::once(field("standard"))
                    .chain(standards.iter().map(String::as_str))
                    .collect(),
                keywords: keywords.iter().map(String::as_str).collect(),
                sizes: sizes
                    .filter_map(|size| {
                        let row = size.as_str().or_else(|| size[0].as_str())?;
                        Some((row, size[1].as_str()))
                    })
                    .collect(),
                other,
            });
            let groups = list(item, "groups");
            let groups = groups.iter().flat_map(|name| words_of(name)).collect();
            (texts, groups, item["found"] == true)
        })
        .collect();
    let items: Vec<Item<'_>> = read
        .iter()
        .map(|(texts, groups, found)| Item {
            texts,
            groups,
            found: *found,
        })
        .collect();
    let language = language_of(command);
    let results = search(text, &items, command["correct"] != false, language);
    let mut answer = json!({"found": results.found.iter().map(|one| {
        let mut entry = json!({"at": one.at, "match": one.tier});
        if !one.rows.is_empty() {
            entry["found_rows"] = json!(one.rows);
        }
        entry
    }).collect::<Vec<_>>()});
    results.add_to(&mut answer, text, language);
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(text: &str) -> Vec<String> {
        words_of(text).into_iter().map(|word| word.text).collect()
    }

    /// The words of a text: standards and sizes whole however they are
    /// written, the rest in the singular.
    #[test]
    fn a_text_is_read_as_standards_sizes_and_words() {
        for written in ["DIN912", "DIN 912", "din-912", "DIN EN 912"] {
            let wanted = &words_of(written)[0];
            assert_eq!(
                standard_hit(&words_of("DIN 912")[0], wanted),
                Some(Hit::Whole),
                "{written}"
            );
        }
        assert_eq!(texts("ISO 4762 / DIN 912"), ["iso4762", "din912"]);
        assert_eq!(texts("GB/T 119.1"), ["gb119.1"]);
        assert_eq!(texts("ANSI/ASME B18.2.1 bolts"), ["asmeb18.2.1", "bolt"]);
        for written in ["M5x20", "M5 x 20", "M5 × 20", "m5x 20", "M5 x20", "'M5×20'"] {
            assert_eq!(texts(written), ["m5x20"], "{written}");
        }
        assert_eq!(texts("3 x 3 x 3/16"), ["3x3x3/16"]);
        assert_eq!(
            texts("Hinges, boxes and bodies"),
            ["hinge", "box", "and", "body"]
        );
        assert_eq!(texts("8x1,5 glass"), ["8x1.5", "glass"]);
    }

    /// What a name says the component is, apart from what it is for.
    #[test]
    fn a_name_says_what_the_component_is() {
        for (name, head) in [
            ("Hexagon nut", "nut"),
            ("T-nut B-type slot 8", "nut"),
            ("Castor 50, single bolt hole", "castor"),
            ("Cover cap for bracket 20", "cap"),
            ("Flange nut DIN 6923", "nut"),
            ("45° angle bracket", "bracket"),
            ("M5 screws", "screw"),
        ] {
            let words = name_words(name);
            let found: Vec<&str> = words
                .iter()
                .filter(|(_, place)| *place == Place::Head)
                .map(|(word, _)| word.text.as_str())
                .collect();
            assert_eq!(found, [head], "{name}");
        }
    }

    #[test]
    fn wrong_letters_are_counted() {
        let wrong = |a: &str, b: &str| {
            letters_wrong(
                &a.chars().collect::<Vec<_>>(),
                &b.chars().collect::<Vec<_>>(),
            )
        };
        assert_eq!(wrong("scew", "screw"), 1);
        assert_eq!(wrong("higne", "hinge"), 1);
        assert_eq!(wrong("hinge", "flange"), 3);
    }

    /// Typing waits for no search (mitcad#7929): a thousand components with
    /// sixty sizes each, searched for a size, for words, for a standard and
    /// for a misspelled word.
    #[test]
    fn a_thousand_components_with_their_sizes_are_searched_at_once() {
        let names: Vec<String> = (0..60)
            .map(|n| format!("M{}x{}", 3 + n % 6, 5 * n))
            .collect();
        let texts: Vec<Texts> = (0..1000)
            .map(|n| {
                Texts::of(&Fields {
                    name: &format!("Hexagon socket head cap screw {n}"),
                    id: &format!("screw-{n}"),
                    standards: vec!["ISO 4762 / DIN 912"],
                    keywords: vec!["socket head", "cap screw", "allen"],
                    sizes: names.iter().map(|name| (name.as_str(), None)).collect(),
                    other: vec!["A screw of steel or stainless steel"],
                    ..Fields::default()
                })
            })
            .collect();
        let items: Vec<Item<'_>> = texts
            .iter()
            .map(|texts| Item {
                texts,
                groups: &[],
                found: false,
            })
            .collect();
        let start = std::time::Instant::now();
        for text in ["M5x160", "socket head M8", "DIN 912", "alen scews"] {
            assert_eq!(search(text, &items, true, None).found.len(), 1000, "{text}");
        }
        let took = start.elapsed();
        assert!(took < std::time::Duration::from_secs(8), "{took:?}");
    }
}
