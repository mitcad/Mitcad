// SPDX-License-Identifier: MIT
//! Which links of a page's new text are links it had before an edit
//! ([`kept_links`]). Two items may share a name, so a link is known again by
//! its place, never by its name alone: a line that stayed keeps its links,
//! also where it moved, and in a changed line the words around a link tell.
//!
//! The rest is a longest common subsequence of what both texts have: a line
//! that is there as often as before as a whole, any other as its words and
//! links. All of the best ways to lay the texts side by side count, not one of
//! them: where they differ in what a link was, it cannot be told, and that is
//! the answer ([`Kept::Unsure`]).

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use super::{PageLink, link_texts};

/// The most steps of the comparison, pieces of the one text times those of
/// the other. Beyond it nothing is told of the links that need it.
const MAX_STEPS: usize = 4_000_000;

/// What is known of a link of the new text.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Kept<'l> {
    /// It was not there.
    New,
    /// It is this one.
    Is(&'l PageLink),
    /// It is one of these, or with `new` perhaps none of them.
    Unsure { of: Vec<&'l PageLink>, new: bool },
}

/// A line with the numbers of its links.
struct Line<'a> {
    text: &'a str,
    links: Range<usize>,
    /// It has a link whose target was just chosen: no line of before.
    chosen: bool,
}

/// What the two texts are compared by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Token<'a> {
    Line(&'a str),
    Word(&'a str),
    Link(&'a str),
}

struct Piece<'a> {
    token: Token<'a>,
    weight: u32,
    links: Range<usize>,
}

/// A text's lines, and where in their line its links are.
struct Text<'a> {
    lines: Vec<Line<'a>>,
    places: Vec<Range<usize>>,
}

impl<'a> Text<'a> {
    fn new(text: &'a str, chosen: &BTreeSet<usize>) -> Self {
        let links = link_texts(text);
        let mut places = Vec::with_capacity(links.len());
        let mut start = 0;
        let lines = text
            .split('\n')
            .map(|line| {
                let first = places.len();
                while let Some(link) = links.get(places.len())
                    && link.start < start + line.len()
                {
                    places.push(link.start - start..link.end - start);
                }
                start += line.len() + 1;
                let links = first..places.len();
                Line {
                    text: line,
                    chosen: links.clone().any(|i| chosen.contains(&i)),
                    links,
                }
            })
            .collect();
        Self { lines, places }
    }

    /// Line `line` as its words and links, without the links just chosen.
    fn words(&self, line: &Line<'a>, chosen: &BTreeSet<usize>, out: &mut Vec<Piece<'a>>) {
        let mut at = 0;
        let words = |text: &'a str, out: &mut Vec<Piece<'a>>| {
            let words = text
                .split_whitespace()
                .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
                .filter(|w| !w.is_empty());
            out.extend(words.map(|word| Piece {
                token: Token::Word(word),
                weight: 1,
                links: 0..0,
            }));
        };
        for i in line.links.clone() {
            let place = self.places[i].clone();
            words(&line.text[at..place.start], out);
            if !chosen.contains(&i) {
                out.push(Piece {
                    token: Token::Link(&line.text[place.clone()]),
                    weight: 1,
                    links: i..i + 1,
                });
            }
            at = place.end;
        }
        words(&line.text[at..], out);
    }
}

/// What each link of the text `now` was in the text `before`, whose links are
/// `links`. The links of `now` in `chosen` have a target of their own by now:
/// they are new, and no other is taken for them.
pub(crate) fn kept_links<'l>(
    before: &str,
    links: &'l [PageLink],
    now: &str,
    chosen: &BTreeSet<usize>,
) -> Vec<Kept<'l>> {
    let none = BTreeSet::new();
    let old = Text::new(before, &none);
    let new = Text::new(now, chosen);
    let mut kept = vec![Kept::New; new.places.len()];
    if links.is_empty() || kept.is_empty() || old.places.len() != links.len() {
        return kept;
    }

    // The lines of each content, as they stand in both texts.
    let mut same: BTreeMap<&str, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for (i, line) in old.lines.iter().enumerate() {
        same.entry(line.text.trim()).or_default().0.push(i);
    }
    for (i, line) in new.lines.iter().enumerate().filter(|(_, l)| !l.chosen) {
        same.entry(line.text.trim()).or_default().1.push(i);
    }
    // A line that is there once in each is that line, and so is one of
    // several whose links are all about the same.
    let mut open: BTreeSet<usize> = (0..kept.len()).filter(|i| !chosen.contains(i)).collect();
    for (was, is) in same.values() {
        let Some(first) = was.first().map(|i| old.lines[*i].links.clone()) else {
            continue;
        };
        let alike = || {
            was.iter()
                .all(|i| links[old.lines[*i].links.clone()] == links[first.clone()])
        };
        if first.is_empty() || is.len() > was.len() || !alike() {
            continue;
        }
        for line in is {
            for (i, link) in new.lines[*line].links.clone().zip(&links[first.clone()]) {
                kept[i] = Kept::Is(link);
                open.remove(&i);
            }
        }
    }
    let names: BTreeSet<&str> = links.iter().map(|l| l.name.as_str()).collect();
    let mut name_of: Vec<&str> = Vec::with_capacity(kept.len());
    for line in &new.lines {
        for i in line.links.clone() {
            name_of.push(&line.text[new.places[i].clone()]);
        }
    }
    open.retain(|i| names.contains(name_of[*i]));
    if open.is_empty() {
        return kept;
    }

    let whole = |line: &Line<'_>| {
        !line.chosen
            && same
                .get(line.text.trim())
                .is_some_and(|(was, is)| was.len() == is.len())
    };
    let mut old = pieces(&old, &none, &whole);
    let mut new = pieces(&new, chosen, &whole);
    // What only one of them has is beside nothing.
    let (in_old, in_new) = (tokens(&old), tokens(&new));
    old.retain(|p| in_new.contains(&p.token));
    new.retain(|p| in_old.contains(&p.token));
    if old.iter().map(|p| p.token).eq(new.iter().map(|p| p.token)) {
        for (was, is) in old.iter().zip(&new) {
            for (a, b) in was.links.clone().zip(is.links.clone()) {
                if open.contains(&b) {
                    kept[b] = Kept::Is(&links[a]);
                }
            }
        }
        return kept;
    }
    if (old.len() + 1).saturating_mul(new.len() + 1) > MAX_STEPS {
        for i in open {
            let of = links.iter().filter(|l| l.name == name_of[i]).collect();
            kept[i] = Kept::Unsure { of, new: true };
        }
        return kept;
    }
    compared(&old, &new, links, &open, &mut kept);
    kept
}

/// Says of the links `open` what the best ways to lay `new` beside `old` tell.
fn compared<'l>(
    old: &[Piece<'_>],
    new: &[Piece<'_>],
    links: &'l [PageLink],
    open: &BTreeSet<usize>,
    kept: &mut [Kept<'l>],
) {
    let common = Common::new(old, new);
    for (j, piece) in new.iter().enumerate() {
        if !piece.links.clone().any(|i| open.contains(&i)) {
            continue;
        }
        let beside: Vec<usize> = (0..old.len())
            .filter(|i| common.may_match(old, new, *i, j))
            .collect();
        let alone = common.may_skip(j);
        for (k, i) in piece.links.clone().enumerate() {
            if !open.contains(&i) {
                continue;
            }
            let mut of: Vec<&PageLink> = Vec::new();
            for link in beside.iter().map(|a| &links[old[*a].links.start + k]) {
                if !of.contains(&link) {
                    of.push(link);
                }
            }
            kept[i] = match of.as_slice() {
                [] => Kept::New,
                [link] if !alone => Kept::Is(link),
                _ => Kept::Unsure { of, new: alone },
            };
        }
    }
}

fn tokens<'a>(of: &[Piece<'a>]) -> BTreeSet<Token<'a>> {
    of.iter().map(|p| p.token).collect()
}

/// A text as it is compared: the lines that `whole` tells as one piece each,
/// the others as their words and links. A line without a word is none.
fn pieces<'a>(
    text: &Text<'a>,
    chosen: &BTreeSet<usize>,
    whole: &dyn Fn(&Line<'_>) -> bool,
) -> Vec<Piece<'a>> {
    let mut out = Vec::new();
    for line in &text.lines {
        if !line.text.contains(char::is_alphanumeric) {
            continue;
        }
        if whole(line) {
            let words = line.text.split_whitespace().count();
            out.push(Piece {
                token: Token::Line(line.text.trim()),
                weight: u32::try_from(words)
                    .unwrap_or(u32::MAX >> 8)
                    .saturating_add(1),
                links: line.links.clone(),
            });
        } else {
            text.words(line, chosen, &mut out);
        }
    }
    out
}

/// The weight of the best common subsequence of every beginning of the two
/// texts, and of every end.
struct Common {
    width: usize,
    heads: Vec<u32>,
    tails: Vec<u32>,
}

impl Common {
    fn new(old: &[Piece<'_>], new: &[Piece<'_>]) -> Self {
        let width = new.len() + 1;
        let size = (old.len() + 1) * width;
        let (mut heads, mut tails) = (vec![0; size], vec![0; size]);
        for (i, was) in old.iter().enumerate() {
            for (j, is) in new.iter().enumerate() {
                let here = (i + 1) * width + j + 1;
                let mut best: u32 = heads[here - 1].max(heads[here - width]);
                if was.token == is.token {
                    best = best.max(heads[here - width - 1].saturating_add(was.weight));
                }
                heads[here] = best;
            }
        }
        for (i, was) in old.iter().enumerate().rev() {
            for (j, is) in new.iter().enumerate().rev() {
                let here = i * width + j;
                let mut best: u32 = tails[here + 1].max(tails[here + width]);
                if was.token == is.token {
                    best = best.max(tails[here + width + 1].saturating_add(was.weight));
                }
                tails[here] = best;
            }
        }
        Self {
            width,
            heads,
            tails,
        }
    }

    fn best(&self) -> u32 {
        self.tails[0]
    }

    /// Whether one of the best ways lays `old[i]` beside `new[j]`.
    fn may_match(&self, old: &[Piece<'_>], new: &[Piece<'_>], i: usize, j: usize) -> bool {
        let head = self.heads[i * self.width + j];
        let tail = self.tails[(i + 1) * self.width + j + 1];
        old[i].token == new[j].token
            && head.saturating_add(old[i].weight).saturating_add(tail) == self.best()
    }

    /// Whether one of the best ways leaves the new text's piece `j` alone.
    fn may_skip(&self, j: usize) -> bool {
        (0..self.heads.len() / self.width).any(|i| {
            let at = i * self.width + j;
            self.heads[at].saturating_add(self.tails[at + 1]) == self.best()
        })
    }
}
