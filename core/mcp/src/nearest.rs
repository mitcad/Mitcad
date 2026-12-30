// SPDX-License-Identifier: MIT
//! The permitted names nearest to one the API lacks (mitcad#7465): by the
//! words in the name, their meaning and their spelling, so that
//! `delete_component` finds `delete_occurrence` and `build_remove`. An
//! error names the best few; `model_reference` lists them all.

/// The most names an error suggests.
const MOST: usize = 5;
/// The longest name that is compared, in characters: a longer one is no
/// command's.
const LONGEST: usize = 64;
/// Names whose whole spelling is this near are the same one with a slip.
const SLIP: f64 = 0.85;
/// Words this near are the same one with a slip.
const WORD_SLIP: f64 = 0.7;
/// Suggested only when at least about one word is the same.
const LEAST: f64 = 0.45;

/// Words that name the same thing or act in the commands.
const SAME: &[&[&str]] = &[
    &["delete", "remove", "erase"],
    &["component", "occurrence", "part", "build"],
    &["add", "create", "new", "insert"],
    &["edit", "change", "set", "update", "modify"],
];

/// The words of a name, in lower case and of one thing: `sketch.addLines`
/// is `sketch`, `add` and `line`, `bodies` is `body`.
fn words(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut fresh = true;
    let mut lower = false;
    for c in name.chars() {
        if !c.is_alphanumeric() {
            fresh = true;
            continue;
        }
        if fresh || (c.is_uppercase() && lower) {
            out.push(String::new());
        }
        fresh = false;
        lower = !c.is_uppercase();
        if let Some(word) = out.last_mut() {
            word.extend(c.to_lowercase());
        }
    }
    out.into_iter().map(single).collect()
}

/// A word without its plural ending.
fn single(word: String) -> String {
    if let Some(stem) = word.strip_suffix("ies") {
        format!("{stem}y")
    } else if word.len() > 3 && word.ends_with('s') && !word.ends_with("ss") {
        word[..word.len() - 1].to_owned()
    } else {
        word
    }
}

/// How alike two texts are spelled, 1 for the same: one less the share of
/// letters to add, drop or change.
fn alike(a: &str, b: &str) -> f64 {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    let mut length = 0;
    for (i, x) in a.chars().enumerate() {
        length = i + 1;
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let changed = corner + usize::from(x != *y);
            corner = row[j + 1];
            row[j + 1] = changed.min(row[j] + 1).min(corner + 1);
        }
    }
    let longest = length.max(b.len());
    if longest == 0 {
        return 1.0;
    }
    1.0 - row[b.len()] as f64 / longest as f64
}

/// How near one word is to another: 1 the same, less for one of the same
/// meaning or a slip, 0 for another.
fn word_match(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    if SAME
        .iter()
        .any(|group| group.contains(&a) && group.contains(&b))
    {
        return 0.6;
    }
    let near = alike(a, b);
    if near >= WORD_SLIP { 0.9 * near } else { 0.0 }
}

/// How near `name`, whose words are `wanted`, is to `known`.
fn score(name: &str, wanted: &[String], known: &str) -> f64 {
    let own = words(known);
    let best = |word: &String, others: &[String]| {
        others
            .iter()
            .map(|other| word_match(word, other))
            .fold(0.0, f64::max)
    };
    let shared: f64 = wanted.iter().map(|word| best(word, &own)).sum();
    let beside = own.iter().filter(|word| best(word, wanted) == 0.0).count();
    let by_words = shared - 0.1 * beside as f64;
    let whole = alike(name, known);
    if whole >= SLIP {
        by_words.max(2.0 * whole)
    } else {
        by_words
    }
}

/// The names of `known` nearest to `name`, best first, at most five; none
/// when nothing in them is like it.
pub(crate) fn nearest<'a>(name: &str, known: &'a [String]) -> Vec<&'a str> {
    if name.chars().nth(LONGEST).is_some() {
        return Vec::new();
    }
    let wanted = words(name);
    let name = name.to_lowercase();
    let mut found: Vec<(f64, &str)> = known
        .iter()
        .map(|known| (score(&name, &wanted, known), known.as_str()))
        .filter(|(score, _)| *score >= LEAST)
        .collect();
    // Of names as near, the order of the list.
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().take(MOST).map(|(_, name)| name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_model_api::classes::{external_commands, external_queries};

    fn owned(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn the_nearest_names_come_by_words_meaning_and_spelling() {
        let commands = owned(&external_commands());
        // No command deletes a component by that name: its places are
        // deleted, and a Build part is removed.
        let found = nearest("delete_component", &commands);
        assert_eq!(found[0], "delete_occurrence", "{found:?}");
        assert!(found.contains(&"build_remove"), "{found:?}");
        assert!(found.len() <= MOST);
        // A slip, joined words, capitals.
        assert_eq!(nearest("add_featrue", &commands)[0], "add_feature");
        assert_eq!(nearest("addfeature", &commands)[0], "add_feature");
        assert_eq!(nearest("sketch.addLine", &commands)[0], "sketch.add_line");
        let queries = owned(&external_queries());
        assert_eq!(nearest("get_faces", &queries)[0], "faces");
        assert_eq!(nearest("body", &queries)[0], "bodies");
        // Nothing like it.
        assert_eq!(nearest("zzzz", &queries), Vec::<&str>::new());
        assert_eq!(nearest("", &queries), Vec::<&str>::new());
        assert_eq!(
            nearest(&"add_feature".repeat(100_000), &commands),
            Vec::<&str>::new()
        );
    }
}
