// SPDX-License-Identifier: MIT
//! A page's sections (mitcad#8137): a heading with what is under it, down to
//! the next heading of its level or a higher one. A drawing's sheet shows one
//! of them by its heading's words.

use std::ops::Range;

use super::blocks::{Block, BlockKind, Span, blocks};

/// A heading of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    /// Its line in the page's text, from 0.
    pub line: usize,
    /// 1 to 6.
    pub level: usize,
    /// Its words as they read, a link by its name.
    pub text: String,
}

/// Why a page has no section of a heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoSection {
    /// No heading reads so.
    Gone,
    /// More than one does: none of them is taken for the other.
    Several,
}

fn words(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}

fn headings_of(blocks: &[Block]) -> Vec<Heading> {
    blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Heading)
        .map(|b| Heading {
            line: b.line,
            level: b.level,
            text: words(&b.spans).trim().to_owned(),
        })
        .collect()
}

/// The headings of a page's text, in order.
pub fn headings(text: &str) -> Vec<Heading> {
    headings_of(&blocks(text, true))
}

/// The lines of the section a heading begins.
pub fn section(text: &str, heading: &str) -> Result<Range<usize>, NoSection> {
    let all = headings(text);
    let heading = heading.trim();
    let mut found = all.iter().enumerate().filter(|(_, h)| h.text == heading);
    let Some((at, first)) = found.next() else {
        return Err(NoSection::Gone);
    };
    if found.next().is_some() {
        return Err(NoSection::Several);
    }
    let end = all[at + 1..]
        .iter()
        .find(|h| h.level <= first.level)
        .map_or_else(|| text.split('\n').count(), |h| h.line);
    Ok(first.line..end)
}

/// The headings an edit gave other words, each with its words before and
/// after, on a page that has as many headings as before.
pub(crate) fn renamed_headings(before: &str, after: &str) -> Vec<(String, String)> {
    let old: Vec<String> = headings(before).into_iter().map(|h| h.text).collect();
    let new: Vec<String> = headings(after).into_iter().map(|h| h.text).collect();
    if old == new || old.len() != new.len() {
        return Vec::new();
    }
    old.iter()
        .zip(&new)
        .filter(|(a, b)| a != b && !new.contains(a) && !old.contains(b) && !b.is_empty())
        .map(|(a, b)| (a.clone(), b.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "# Tests\nAll.\n## Loads\n10 kN\n### Case\none\n```\n# not one\n```\n\
                        ## Result\ngood\n# End";

    #[test]
    fn a_section_ends_at_the_next_heading_of_its_level() {
        assert_eq!(section(PAGE, "Loads"), Ok(2..9));
        assert_eq!(section(PAGE, "Case"), Ok(4..9));
        assert_eq!(section(PAGE, "Tests"), Ok(0..11));
        assert_eq!(section(PAGE, "End"), Ok(11..12));
        assert_eq!(section(PAGE, "not one"), Err(NoSection::Gone));
        let twice = format!("{PAGE}\n## Loads");
        assert_eq!(section(&twice, "Loads"), Err(NoSection::Several));
    }

    #[test]
    fn a_heading_written_anew_is_followed_and_a_moved_one_is_not_guessed() {
        let renamed = PAGE.replace("## Loads", "## Load **cases**");
        assert_eq!(
            renamed_headings(PAGE, &renamed),
            [("Loads".to_owned(), "Load cases".to_owned())]
        );
        // Two that changed places keep their words.
        let turned = PAGE
            .replace("## Loads", "## X")
            .replace("## Result", "## Loads")
            .replace("## X", "## Result");
        assert!(renamed_headings(PAGE, &turned).is_empty());
        assert!(renamed_headings(PAGE, &PAGE.replace("## Loads\n", "")).is_empty());
    }
}
