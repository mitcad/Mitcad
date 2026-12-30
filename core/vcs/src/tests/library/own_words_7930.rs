// SPDX-License-Identifier: MIT
//! A search in the user's own language (mitcad#7930): a word finds what its
//! English word finds, in every interface language; inflected and compound
//! words, words without their accents, with a size or a standard, and mixed
//! with English ones; and an English search finds the same whatever the
//! language is.

use serde_json::{Value, json};

use super::{library_command, make_library};
use crate::library::LibraryCache;
use crate::library::own_words::Language;
use crate::tests::Scratch;
use crate::tests::remote::{slashes, system_git};

/// The interface's languages, beside English.
fn languages() -> Vec<&'static str> {
    include_str!("../../../../../app/translations/languages.txt")
        .lines()
        .filter_map(|line| line.split('#').next()?.split_whitespace().next())
        .filter(|code| *code != "en")
        .collect()
}

fn items() -> Value {
    json!([
        {"name": "Hexagon nut", "standard": "DIN 934", "keywords": ["hex nut"], "sizes": ["M6", "M8"]},
        {"name": "Flange nut", "standard": "DIN 6923", "sizes": ["M8"]},
        {"name": "Hexagon head screw", "standard": "DIN 933", "sizes": ["M8x20", "M10x20"]},
        {"name": "Countersunk head bolt", "sizes": ["M8x30"]},
        {"name": "Plain washer", "sizes": ["M6", "M8"]},
        {"name": "Deep groove ball bearing 608"},
        {"name": "Compression spring"},
        {"name": "Butt hinge", "keywords": ["door"]},
        {"name": "Roller chain"},
        {"name": "Spur gear, 20 teeth"},
        {"name": "Circulation pump"},
        {"name": "Ball valve", "keywords": ["brass"]},
        {"name": "Pipe flange", "keywords": ["steel"]},
        {"name": "Stainless steel hexagon nut", "sizes": ["M8"]},
        {"name": "Rubber seal"},
        {"name": "Ball joint"},
        {"name": "Cover cap for pipe"},
    ])
}

/// Searches a list of components.
struct Searches {
    cache: LibraryCache,
    items: Value,
    _scratch: Scratch,
}

impl Searches {
    fn new(name: &str) -> Self {
        let scratch = Scratch::new(name);
        Self {
            cache: LibraryCache::new(scratch.join("cache")),
            items: items(),
            _scratch: scratch,
        }
    }

    fn answer(&self, text: &str, language: Option<&str>, correct: bool) -> Value {
        let command = json!({"cmd": "library_match", "text": text, "items": self.items,
            "language": language, "correct": correct});
        library_command(&self.cache, None, command)
    }

    /// The places of what is found, the best first.
    fn found(&self, text: &str, language: Option<&str>) -> Vec<u64> {
        let answer = self.answer(text, language, false);
        let found = answer["found"].as_array().unwrap().iter();
        found.map(|one| one["at"].as_u64().unwrap()).collect()
    }
}

fn sorted(mut places: Vec<u64>) -> Vec<u64> {
    places.sort_unstable();
    places.dedup();
    places
}

/// Ten things in every language of the interface: the most usual word finds
/// what the English words of all that it means find, and in their order when
/// it means one thing.
#[test]
fn a_word_of_each_language_finds_what_its_english_word_finds() {
    let searches = Searches::new("own-words");
    let things = [
        "nut", "washer", "bearing", "spring", "hinge", "gear", "chain", "pump", "valve", "flange",
    ];
    for code in languages() {
        let language = Language::of(code).unwrap_or_else(|| panic!("no words in {code}"));
        assert_eq!(language.code, code);
        for thing in things {
            let word = language
                .word_for(thing)
                .unwrap_or_else(|| panic!("{code}: no word for {thing}"));
            let found = searches.found(&word, Some(code));
            let as_written = searches.found(&word, None);
            let meant: Vec<String> = language.things_called(&word).concat();
            assert!(meant.iter().any(|text| text == thing), "{code}: {word}");
            let mut wanted = as_written.clone();
            for text in &meant {
                wanted.extend(searches.found(text, None));
            }
            let what = format!("{code}: {word} for {thing}");
            assert!(!found.is_empty(), "{what}");
            assert_eq!(sorted(found.clone()), sorted(wanted), "{what}");
            if meant.len() == 1 && as_written.is_empty() {
                assert_eq!(found, searches.found(thing, None), "{what}");
            }
        }
    }
}

/// How people type: a plural or another case, a compound, no accents, half a
/// word, a size or a standard beside it, and English in the middle.
#[test]
fn words_are_found_as_people_type_them() {
    let searches = Searches::new("own-words-typed");
    for (code, typed, english) in [
        ("fi", "mutteri", "nut"),
        ("fi", "mutt", "nut"),
        ("fi", "mutterit", "nut"),
        ("fi", "kuusiomutteri", "hex nut"),
        ("fi", "hammaspyora", "gear"),
        ("fi", "mutteri M8", "nut M8"),
        ("fi", "kuusioruuvi DIN 933", "hex screw DIN 933"),
        ("fi", "hexagon mutteri", "hexagon nut"),
        ("de", "Sechskantmutter", "hex nut"),
        ("de", "Muttern", "nut"),
        ("de", "Zahnrader", "gear"),
        ("de", "Zahnraeder", "gear"),
        ("de", "Mutter M8", "nut M8"),
        ("de", "Sechskant nut", "hex nut"),
        ("fr", "écrous", "nut"),
        ("fr", "ecrou", "nut"),
        ("fr", "écrou hexagonal", "hex nut"),
        ("fr", "écrou à M8", "nut M8"),
        ("fr", "nut inox", "stainless nut"),
        ("es", "tuercas", "nut"),
        ("es", "valvula", "valve"),
        ("es", "tuerca hexagonal", "hex nut"),
        ("es", "tuerca M8", "nut M8"),
        ("es", "tuerca stainless", "stainless nut"),
        ("pl", "nakrętki", "nut"),
        ("pl", "nakretka", "nut"),
        ("pl", "nakrętka sześciokątna", "hex nut"),
        ("pl", "nakrętka M8", "nut M8"),
        ("pl", "nakrętka stainless", "stainless nut"),
        ("ja", "六角ナット", "hex nut"),
        ("ja", "ﾅｯﾄ", "nut"),
        ("ja", "ナットM8", "nut M8"),
        ("ja", "ナット stainless", "stainless nut"),
        ("zh_CN", "六角螺母", "hex nut"),
        ("zh_CN", "不锈钢螺母", "stainless nut"),
        ("zh_CN", "螺母M8", "nut M8"),
        ("zh_CN", "螺母 stainless", "stainless nut"),
        ("ko", "육각너트", "hex nut"),
        ("vi", "dai oc M8", "nut M8"),
    ] {
        let found = searches.found(typed, Some(code));
        let wanted = searches.found(english, None);
        assert!(!wanted.is_empty(), "{english}");
        assert_eq!(found.first(), wanted.first(), "{code}: {typed}");
        assert_eq!(sorted(found), sorted(wanted), "{code}: {typed}");
    }

    // A letter wrong in a word of the language, and said in it.
    let answer = searches.answer("muteri M8", Some("fi"), true);
    assert_eq!(answer["corrected"]["text"], "mutteri M8", "{answer}");
    assert_eq!(answer["found"].as_array().unwrap().len(), 3, "{answer}");

    // MitCad Cloud is asked with the words and with their English ones.
    let answer = searches.answer("kuusiomutteri M8", Some("fi"), true);
    assert_eq!(answer["corrected"], Value::Null, "{answer}");
    assert_eq!(
        answer["cloud_texts"],
        json!(["kuusiomutteri m8", "hex nut m8"])
    );
}

/// An English search finds the same in the same order in every language. A
/// word that is another one there too (the French *joint*, a gasket) is read
/// so only after what it is in English.
#[test]
fn an_english_search_is_the_same_in_every_language() {
    let searches = Searches::new("own-words-english");
    let general = [
        "hexagon nut",
        "nuts",
        "nut M8",
        "DIN 933",
        "ball valve brass",
        "cover cap for pipe",
        "roller chain",
        "doors",
    ];
    let mut friends = 0;
    for code in languages() {
        let language = Language::of(code).unwrap();
        // Of the things those whose English word is one of the language too.
        let mut texts = language.thing_names();
        texts.retain(|text| !language.things_called(text).is_empty());
        texts.extend(general);
        for text in texts {
            let english = searches.found(text, None);
            let found = searches.found(text, Some(code));
            assert_eq!(
                found.get(..english.len()),
                Some(&english[..]),
                "{code}: {text}"
            );
            if found.len() > english.len() {
                let own = text
                    .split(' ')
                    .any(|word| !language.things_called(word).is_empty());
                assert!(own, "{code}: {text}");
                friends += 1;
            }
        }
    }
    assert!(friends < 20, "{friends}");
    assert_eq!(searches.found("joint", None), [15]);
    assert_eq!(searches.found("joint", Some("fr")), [15, 14]);
    // Without a language the words are English ones only.
    assert_eq!(searches.found("mutteri", None), [0; 0]);
    assert_eq!(searches.found("mutteri", Some("en")), [0; 0]);
}

/// The fetched libraries by the same words. Skipped without git.
#[test]
fn the_libraries_are_searched_in_the_language_asked_for() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("own-words-library");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = make_library(&scratch, &cache);
    let fetch = json!({"cmd": "library_fetch", "url": slashes(&dir)});
    let fetched = library_command(&cache, Some(&cli), fetch);
    assert_eq!(fetched["error"], Value::Null, "{fetched}");
    let search = |language: Option<&str>| {
        let command = json!({"cmd": "library_search", "text": "Stift", "language": language});
        library_command(&cache, None, command)["components"].clone()
    };
    let found = search(Some("de"));
    assert_eq!(found[0]["name"], "Square pin", "{found}");
    assert_eq!(search(None), json!([]));
}
