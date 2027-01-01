// SPDX-License-Identifier: MIT
//! A page's Markdown as blocks (mitcad#8137): what the page's panel shows
//! formatted, what a drawing's sheet draws, and what an assistant may be given
//! piece by piece. Headings, paragraphs, lists, to-dos, tables, code blocks,
//! note boxes, rules and the properties at the top. HTML is text like any
//! other, and nothing is loaded from the web.

use serde::Serialize;

use super::{code_lines, link_texts, list_sign, properties, todo_lines};
use crate::document::CommentStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Properties,
    Heading,
    Paragraph,
    ListItem,
    Todo,
    Table,
    Code,
    /// A line of a quotation, or of a note box (`> [!note]`).
    Note,
    Rule,
    /// An empty line.
    Blank,
}

/// A run of a block's text in one style.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Span {
    pub text: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub code: bool,
    /// The page's link it is, from 0 (`Page::links`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<usize>,
    /// `![[…]]`, or a picture `![…](name)`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub embed: bool,
    /// Where `[text](address)` leads, as it is written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Where its words stand in the page's text, in bytes, one range for
    /// each run without a sign between.
    #[serde(skip)]
    pub source: Vec<(usize, usize)>,
}

/// A block of a page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Block {
    pub kind: BlockKind,
    /// Its first line in the page's text, from 0, and how many it has.
    pub line: usize,
    pub lines: usize,
    /// A heading's level from 1; how deep a list item or a to-do is, from 0.
    #[serde(skip_serializing_if = "is_zero")]
    pub level: usize,
    /// Its words; a code block's lines as they are, one span each.
    pub spans: Vec<Span>,
    /// A numbered list item's number, as `3.`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// A note box's kind (`note`, `warning`), on its first line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<CommentStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub todo: Option<u32>,
    /// A table's rows of cells, the heading first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<Vec<Vec<Span>>>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's signature
fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// The reader of a line's words: `links` are where the page's links start.
struct Words<'a> {
    links: &'a [(usize, usize)],
}

impl Words<'_> {
    /// The spans of `text`, which stands at `offset` of the page.
    fn spans(&self, text: &str, offset: usize) -> Vec<Span> {
        let mut out: Vec<Span> = Vec::new();
        self.read(text, offset, (false, false), &mut out);
        out
    }

    fn read(&self, text: &str, offset: usize, style: (bool, bool), out: &mut Vec<Span>) {
        // A part of `text`: where it stands in the page.
        let place = |part: &str| {
            let from = offset + (part.as_ptr() as usize - text.as_ptr() as usize);
            (from, from + part.len())
        };
        let plain = |words: &str, out: &mut Vec<Span>| {
            if words.is_empty() {
                return;
            }
            let (from, to) = place(words);
            if let Some(last) = out.last_mut()
                && (last.bold, last.italic) == style
                && !last.code
                && last.link.is_none()
                && last.address.is_none()
            {
                last.text.push_str(words);
                match last.source.last_mut() {
                    Some(range) if range.1 == from => range.1 = to,
                    _ => last.source.push((from, to)),
                }
                return;
            }
            out.push(Span {
                text: words.to_owned(),
                bold: style.0,
                italic: style.1,
                source: vec![(from, to)],
                ..Span::default()
            });
        };
        let mut at = 0;
        while at < text.len() {
            let rest = &text[at..];
            let c = rest.chars().next().unwrap_or(' ');
            let next = rest[c.len_utf8()..].chars().next();
            if c == '\\' && next.is_some_and(|n| n.is_ascii_punctuation()) {
                plain(&rest[1..2], out);
                at += 2;
                continue;
            }
            if c == '`' {
                let run = rest.bytes().take_while(|b| *b == b'`').count();
                let fence = &rest[..run];
                if let Some(end) = rest[run..].find(fence) {
                    let words = rest[run..run + end].trim();
                    out.push(Span {
                        text: words.to_owned(),
                        source: vec![place(words)],
                        bold: style.0,
                        italic: style.1,
                        code: true,
                        ..Span::default()
                    });
                    at += run + end + run;
                } else {
                    plain(fence, out);
                    at += run;
                }
                continue;
            }
            let embed = rest.starts_with('!');
            let bracket = if embed { &rest[1..] } else { rest };
            let shift = usize::from(embed);
            if bracket.starts_with("[[")
                && let Some(end) = bracket.find("]]")
                && let Some(link) = self.links.iter().position(|(start, stop)| {
                    (offset + at + shift..offset + at + shift + end).contains(start)
                        && *stop <= offset + at + shift + end
                })
            {
                let inner = &bracket[2..end];
                let words = inner.split_once('|').map_or(inner, |(_, words)| words);
                let words = words.trim();
                out.push(Span {
                    text: words.to_owned(),
                    source: vec![place(words)],
                    bold: style.0,
                    italic: style.1,
                    link: Some(link),
                    embed,
                    ..Span::default()
                });
                at += shift + end + 2;
                continue;
            }
            if bracket.starts_with('[')
                && let Some(close) = bracket.find("](")
                && let Some(end) = bracket[close..].find(')')
            {
                let address = bracket[close + 2..close + end].trim();
                out.push(Span {
                    text: bracket[1..close].to_owned(),
                    source: vec![place(&bracket[1..close])],
                    bold: style.0,
                    italic: style.1,
                    embed,
                    address: Some(address.trim_matches(['<', '>']).to_owned()),
                    ..Span::default()
                });
                at += shift + close + end + 1;
                continue;
            }
            // `**bold**`, `*italic*`; `_` only at a word's edge, so that
            // part_number stays as it is.
            let before = text[..at].chars().next_back();
            let opened = ["**", "__", "*", "_"].into_iter().find_map(|sign| {
                let inner = rest.strip_prefix(sign)?;
                if inner.starts_with([' ', '\t']) || inner.is_empty() {
                    return None;
                }
                if sign.starts_with('_') && before.is_some_and(char::is_alphanumeric) {
                    return None;
                }
                let end = inner.match_indices(sign).map(|(i, _)| i).find(|i| {
                    let after = inner[i + sign.len()..].chars().next();
                    *i > 0
                        && !inner[..*i].ends_with([' ', '\t', '\\'])
                        && !(sign.starts_with('_') && after.is_some_and(char::is_alphanumeric))
                        && !(sign.len() == 1 && after == sign.chars().next())
                })?;
                Some((sign, end))
            });
            if let Some((sign, end)) = opened {
                let style = if sign.len() == 2 {
                    (true, style.1)
                } else {
                    (style.0, true)
                };
                let start = at + sign.len();
                self.read(&text[start..start + end], offset + start, style, out);
                at = start + end + sign.len();
                continue;
            }
            plain(&rest[..c.len_utf8()], out);
            at += c.len_utf8();
        }
    }
}

/// The cells of a table's line with where each begins in it, in bytes.
pub(super) fn table_cells(line: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut nested = 0_usize;
    let bytes = line.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        match b {
            b'[' => nested += 1,
            b']' => nested = nested.saturating_sub(1),
            b'|' if nested < 2 && (i == 0 || bytes[i - 1] != b'\\') => {
                found.push((start, &line[start..i]));
                start = i + 1;
            }
            _ => {}
        }
    }
    found.push((start, &line[start..]));
    if found.first().is_some_and(|(_, c)| c.trim().is_empty()) {
        found.remove(0);
    }
    if found.last().is_some_and(|(_, c)| c.trim().is_empty()) {
        found.pop();
    }
    found
}

/// Whether a line is a table's second: `|---|:--:|`.
fn table_rule(line: &str) -> bool {
    line.contains('|') && line.contains("--") && line.chars().all(|c| "|-: \t".contains(c))
}

fn is_rule(line: &str) -> bool {
    let signs: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    signs.len() >= 3
        && ["-", "*", "_"]
            .iter()
            .any(|s| signs.chars().all(|c| s.starts_with(c)))
}

/// How deep an indented list item is.
fn depth(indent: &str) -> usize {
    indent
        .chars()
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum::<usize>()
        / 2
}

/// The blocks of a page's text, in order; every line is in one.
/// `todos`: whether its checkboxes are to-dos (`Page::has_todos`).
pub fn blocks(text: &str, todos: bool) -> Vec<Block> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut offsets = Vec::with_capacity(lines.len());
    let mut offset = 0;
    for line in &lines {
        offsets.push(offset);
        offset += line.len() + 1;
    }
    let code = code_lines(&lines);
    let boxes = todo_lines(text);
    let links: Vec<(usize, usize)> = link_texts(text).iter().map(|l| (l.start, l.end)).collect();
    let words = Words { links: &links };
    let block = |kind, line, lines| Block {
        kind,
        line,
        lines,
        level: 0,
        spans: Vec::new(),
        number: None,
        note: None,
        status: None,
        todo: None,
        rows: Vec::new(),
    };
    // A part of line `i`, which is `part` of it.
    let at =
        |i: usize, part: &str| offsets[i] + (part.as_ptr() as usize - lines[i].as_ptr() as usize);
    let mut out: Vec<Block> = Vec::new();
    let mut i = 0;
    let closed = lines.iter().skip(1).position(|l| l.trim_end() == "---");
    if lines[0].trim_end() == "---"
        && let Some(end) = closed
    {
        let mut head = block(BlockKind::Properties, 0, end + 2);
        head.rows = properties(text)
            .into_iter()
            .map(|(name, value)| {
                [name, value]
                    .into_iter()
                    .map(|text| {
                        vec![Span {
                            text,
                            ..Span::default()
                        }]
                    })
                    .collect()
            })
            .collect();
        out.push(head);
        i = end + 2;
    }
    while i < lines.len() {
        let line = lines[i];
        let start = i;
        i += 1;
        if code[start] {
            while i < lines.len() && code[i] {
                // Two code blocks may follow each other: the second opens
                // where the first has closed.
                let sign = lines[i - 1].trim_start();
                let closed = i - 1 > start && (sign.starts_with("```") || sign.starts_with("~~~"));
                if closed {
                    break;
                }
                i += 1;
            }
            let mut new = block(BlockKind::Code, start, i - start);
            let last = lines[i - 1].trim_start();
            let fenced = i - start > 1 && (last.starts_with("```") || last.starts_with("~~~"));
            let end = if fenced { i - 1 } else { i };
            new.spans = lines[(start + 1).min(end)..end]
                .iter()
                .map(|l| Span {
                    text: (*l).to_owned(),
                    code: true,
                    ..Span::default()
                })
                .collect();
            out.push(new);
            continue;
        }
        let trimmed = line.trim();
        let indent = &line[..line.len() - line.trim_start().len()];
        if trimmed.is_empty() {
            out.push(block(BlockKind::Blank, start, 1));
            continue;
        }
        if let Some(found) = boxes.iter().find(|t| t.line == start) {
            i = start + found.lines;
            let mut new = block(BlockKind::Todo, start, found.lines);
            new.level = depth(indent);
            new.status = Some(found.status);
            new.todo = found.id.filter(|_| todos);
            let first = &line[found.lead.len() + 3..];
            let shown = match found.id {
                Some(id) => first
                    .trim_end()
                    .strip_suffix(&format!("^C{id}"))
                    .unwrap_or(first),
                None => first,
            };
            let part = shown.trim();
            new.spans = words.spans(part, at(start, part));
            for (n, more) in lines[start + 1..i].iter().enumerate() {
                new.spans.push(Span {
                    text: "\n".to_owned(),
                    ..Span::default()
                });
                let part = more.trim();
                if part != "\\" {
                    new.spans.extend(words.spans(part, at(start + 1 + n, part)));
                }
            }
            out.push(new);
            continue;
        }
        let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with([' ', '\t']) {
            let mut new = block(BlockKind::Heading, start, 1);
            new.level = hashes;
            let part = trimmed[hashes..].trim().trim_end_matches('#').trim_end();
            new.spans = words.spans(part, at(start, part));
            out.push(new);
            continue;
        }
        if is_rule(trimmed) {
            out.push(block(BlockKind::Rule, start, 1));
            continue;
        }
        if let Some(quoted) = trimmed.strip_prefix('>') {
            let mut new = block(BlockKind::Note, start, 1);
            let part = quoted.trim();
            let kind = part
                .strip_prefix("[!")
                .and_then(|p| p.split_once(']'))
                .filter(|(kind, _)| !kind.is_empty() && kind.chars().all(char::is_alphanumeric));
            let part = match kind {
                Some((kind, title)) => {
                    new.note = Some(kind.to_lowercase());
                    title.trim()
                }
                None => part,
            };
            new.spans = words.spans(part, at(start, part));
            out.push(new);
            continue;
        }
        if line.contains('|') && lines.get(i).is_some_and(|l| table_rule(l)) {
            let row = |i: usize| -> Vec<Vec<Span>> {
                table_cells(lines[i])
                    .into_iter()
                    .map(|(_, cell)| {
                        let part = cell.trim();
                        words.spans(part, at(i, part))
                    })
                    .collect()
            };
            let mut rows = vec![row(start)];
            i += 1;
            while i < lines.len() && lines[i].contains('|') && !code[i] {
                rows.push(row(i));
                i += 1;
            }
            let mut new = block(BlockKind::Table, start, i - start);
            new.rows = rows;
            out.push(new);
            continue;
        }
        if let Some(sign) = list_sign(&line[indent.len()..]) {
            let mut new = block(BlockKind::ListItem, start, 1);
            new.level = depth(indent);
            let mark = line[indent.len()..indent.len() + sign].trim();
            new.number = mark
                .starts_with(|c: char| c.is_ascii_digit())
                .then(|| mark.to_owned());
            let part = line[indent.len() + sign..].trim();
            new.spans = words.spans(part, at(start, part));
            out.push(new);
            continue;
        }
        // Lines of one paragraph stay lines: a page is written as it reads.
        let mut new = block(BlockKind::Paragraph, start, 1);
        new.spans = words.spans(trimmed, at(start, trimmed));
        while i < lines.len() && !code[i] {
            let next = lines[i].trim();
            let ends = next.is_empty()
                || next.starts_with(['#', '>'])
                || is_rule(next)
                || list_sign(&format!("{next} ")).is_some()
                || (next.contains('|') && lines.get(i + 1).is_some_and(|l| table_rule(l)));
            if ends {
                break;
            }
            new.spans.push(Span {
                text: "\n".to_owned(),
                ..Span::default()
            });
            new.spans.extend(words.spans(next, at(i, next)));
            i += 1;
        }
        new.lines = i - start;
        out.push(new);
    }
    out
}

/// A piece of a page an assistant may be given or not: a run of blocks that
/// belong together, or a to-do by its number. A new line in one leaves the
/// others as they were approved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub line: usize,
    pub lines: usize,
    pub todo: Option<u32>,
    /// Its lines, without a to-do's marker.
    pub text: String,
}

/// The pieces of a page's text: each paragraph with its heading, list, table,
/// code block, note box and the properties, and each to-do by itself.
pub fn pieces(text: &str, todos: bool) -> Vec<Piece> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<Piece> = Vec::new();
    let mut last: Option<BlockKind> = None;
    for block in blocks(text, todos) {
        if matches!(block.kind, BlockKind::Blank | BlockKind::Rule) {
            last = None;
            continue;
        }
        let own = lines[block.line..block.line + block.lines].join("\n");
        if block.kind == BlockKind::Todo {
            let own = match block.todo {
                Some(id) => own.replacen(&format!(" ^C{id}"), "", 1),
                None => own,
            };
            out.push(Piece {
                line: block.line,
                lines: block.lines,
                todo: block.todo,
                text: own,
            });
            last = None;
            continue;
        }
        let joins =
            last == Some(block.kind) && matches!(block.kind, BlockKind::ListItem | BlockKind::Note);
        if joins && let Some(piece) = out.last_mut() {
            piece.lines += block.lines;
            piece.text.push('\n');
            piece.text.push_str(&own);
        } else {
            out.push(Piece {
                line: block.line,
                lines: block.lines,
                todo: None,
                text: own,
            });
        }
        last = Some(block.kind);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(spans: &[Span]) -> String {
        spans.iter().map(|s| s.text.as_str()).collect()
    }

    #[test]
    fn every_line_of_a_page_is_in_one_block() {
        let page = "---\npart: 7\n---\n# Why *3 mm*\nThe [[Rib 3|rib]] was\n**too weak**.\n\n\
                    | a | b |\n|---|---|\n| [[X|y]] | 2 |\n- one\n  1. two\n- [?] do it ^C4\n  now\n\
                    > [!warning] Hot\n> really\n```rust\nlet a = 1;\n```\n---\n<b>part_number_x</b>";
        let read = blocks(page, true);
        let mut next = 0;
        for block in &read {
            assert_eq!(block.line, next, "{block:?}");
            next += block.lines;
        }
        assert_eq!(next, page.split('\n').count());
        let kinds: Vec<BlockKind> = read.iter().map(|b| b.kind).collect();
        use BlockKind::*;
        assert_eq!(
            kinds,
            [
                Properties, Heading, Paragraph, Blank, Table, ListItem, ListItem, Todo, Note, Note,
                Code, Rule, Paragraph
            ]
        );
        assert_eq!(words(&read[2].spans), "The rib was\ntoo weak.");
        assert_eq!(read[2].spans[1].link, Some(0));
        assert_eq!(read[4].rows[1][0][0].link, Some(1));
        assert_eq!(
            (words(&read[7].spans).as_str(), read[7].todo),
            ("do it\nnow", Some(4))
        );
        assert_eq!(read[8].note.as_deref(), Some("warning"));
        assert_eq!(words(&read[12].spans), "<b>part_number_x</b>");
    }

    #[test]
    fn a_new_line_leaves_the_other_pieces_as_they_were() {
        let before = pieces("One.\n\n- a\n- b\n- [ ] do ^C1\n\nTwo.", true);
        let after = pieces("One.\n\nNew.\n\n- a\n- b\n- [ ] do ^C1\n\nTwo.", true);
        let texts = |p: &[Piece]| p.iter().map(|p| p.text.clone()).collect::<Vec<_>>();
        assert_eq!(texts(&before), ["One.", "- a\n- b", "- [ ] do", "Two."]);
        for text in texts(&before) {
            assert!(texts(&after).contains(&text));
        }
    }
}
