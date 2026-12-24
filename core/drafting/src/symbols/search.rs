// SPDX-License-Identifier: MIT
//! The Symbol Library's search (mitcad#6225): Add Symbol's filter, the
//! quick search, MCP and the CLI find a symbol by the same words, best
//! match first.
//!
//! A text is split at its spaces; every word of it must be found in the
//! symbol's name, its search words or its group, in any case. A name the
//! text begins comes first, then a word of the name, the search words, the
//! group, then a part inside a word. The names and groups are searched as
//! written and as the UI shows them in its language ([`Shown`]).

use std::collections::BTreeMap;

use super::Symbol;

/// What the UI shows for the MitCad library's English names, search words
/// and group names, in the UI's language; empty in English and for MCP
/// and the CLI.
pub type Shown = BTreeMap<String, String>;

/// How well a word matches a text: less is better; None when it does not.
fn word_in(text: &str, word: &str, base: u32) -> Option<u32> {
    let text = text.to_lowercase();
    if text == word {
        return Some(base);
    }
    if text.starts_with(word) {
        return Some(base + 1);
    }
    let begins = text
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| !w.is_empty() && w.starts_with(word));
    // A word with other letters in it (`5/2`) after a space.
    if begins || text.split_whitespace().any(|w| w.starts_with(word)) {
        return Some(base + 2);
    }
    text.contains(word).then_some(base + 20)
}

/// How well a symbol matches a text: less is better, 0 for an empty text;
/// None when a word of it is not found.
pub fn score(symbol: &Symbol, text: &str, shown: &Shown) -> Option<u32> {
    let as_shown = |t: &str| shown.get(t).cloned();
    let mut names = vec![symbol.name.clone()];
    names.extend(as_shown(&symbol.name));
    let mut words = vec![symbol.words.clone()];
    words.extend(as_shown(&symbol.words));
    let mut groups = vec![symbol.group.clone()];
    groups.extend(symbol.group.split('/').filter_map(as_shown));
    let whole = text.trim().to_lowercase();
    let mut total = 0;
    for word in whole.split_whitespace() {
        let best =
            |texts: &[String], base: u32| texts.iter().filter_map(|t| word_in(t, word, base)).min();
        total += [best(&names, 0), best(&words, 6), best(&groups, 12)]
            .into_iter()
            .flatten()
            .min()?;
    }
    // The whole text at the name's beginning beats its words one by one.
    if !whole.is_empty() && names.iter().any(|n| n.to_lowercase() == whole) {
        return Some(0);
    }
    Some(if whole.is_empty() { 0 } else { total + 1 })
}

/// The places of the symbols a text finds, best match first; equal ones
/// the last used first (`used`: how recently, 0 the last, None never),
/// then in the order given.
pub fn ranked<'a>(
    symbols: impl Iterator<Item = &'a Symbol>,
    text: &str,
    shown: &Shown,
    used: impl Fn(usize) -> Option<usize>,
) -> Vec<usize> {
    let mut found: Vec<(u32, usize, usize)> = symbols
        .enumerate()
        .filter_map(|(i, s)| Some((score(s, text, shown)?, used(i).unwrap_or(usize::MAX), i)))
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, _, i)| i).collect()
}
