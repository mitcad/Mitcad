// SPDX-License-Identifier: MIT
//! A page as a file of Markdown (mitcad#8137, Export Notebook and Import
//! Notebook): the to-dos without their markers and with what was said about
//! them, and the links and pictures other programs write.

use super::{TodoLine, code_lines, replace_todos, todo_lines, write_todo};
use crate::document::{Comment, CommentStatus};

/// What stands after a to-do that is to check, as other programs have only
/// open and done.
const TO_CHECK: &str = "*(To check)*";

/// Who a line about what was done names first.
const RESOLUTION: &str = "Resolution, ";

/// What stands under a to-do's line in an exported file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TodoSaid {
    /// Each reply's author and text.
    pub replies: Vec<(String, String)>,
    /// Who did it, and what was done.
    pub resolution: Option<(String, String)>,
    /// The names of its pictures' files.
    pub images: Vec<String>,
}

/// One saying under a to-do: `> **user:** why?`.
fn said(author: &str, text: &str) -> String {
    let mut lines = text.split('\n');
    let mut out = format!("> **{author}:** {}", lines.next().unwrap_or_default());
    for line in lines {
        out.push_str("\n> ");
        out.push_str(line);
    }
    out
}

/// A page's text for an exported file. `record` gives a to-do's comment, and
/// `images` the names its pictures have in the folder.
pub fn exported(
    text: &str,
    todos: bool,
    record: impl Fn(u32) -> Option<Comment>,
    images: impl Fn(&Comment) -> Vec<String>,
) -> String {
    if !todos {
        return text.to_owned();
    }
    replace_todos(text, |line| {
        let comment = line.id.and_then(&record);
        let (first, rest) = match line.text.split_once('\n') {
            Some((first, rest)) => (first, Some(rest)),
            None => (line.text.as_str(), None),
        };
        let (status, mut own) = if line.status == CommentStatus::Addressed {
            (CommentStatus::Open, format!("{first} {TO_CHECK}"))
        } else {
            (line.status, first.to_owned())
        };
        if let Some(rest) = rest {
            own.push('\n');
            own.push_str(rest);
        }
        if let Some(comment) = comment {
            for name in images(&comment) {
                own.push_str(&format!("\n> ![[{name}]]"));
            }
            for reply in &comment.replies {
                own.push('\n');
                own.push_str(&said(&reply.author, &reply.text));
            }
            if let Some(resolution) = &comment.resolution {
                let by = comment.addressed_by.as_deref().unwrap_or("user");
                own.push('\n');
                own.push_str(&said(&format!("{RESOLUTION}{by}"), resolution));
            }
        }
        Some(write_todo(&line.lead, status, &own, None))
    })
}

/// What a file's to-do says, taken apart: its own text and state, and what
/// stands under it.
fn taken_apart(line: &TodoLine) -> (CommentStatus, String, TodoSaid) {
    let mut found = TodoSaid::default();
    let mut own: Vec<&str> = Vec::new();
    let mut status = line.status;
    // The saying a line `> more` belongs to: its author and its text.
    let mut open: Option<(String, String)> = None;
    let close = |open: &mut Option<(String, String)>, found: &mut TodoSaid| {
        if let Some((author, text)) = open.take() {
            match author.strip_prefix(RESOLUTION) {
                Some(by) => found.resolution = Some((by.to_owned(), text)),
                None => found.replies.push((author, text)),
            }
        }
    };
    for (i, text) in line.text.split('\n').enumerate() {
        let begins = text
            .strip_prefix("> **")
            .and_then(|t| t.split_once(":**"))
            .filter(|(author, _)| !author.is_empty());
        if let Some((author, text)) = begins {
            close(&mut open, &mut found);
            open = Some((author.to_owned(), text.trim_start().to_owned()));
        } else if let Some(name) = text
            .strip_prefix("> ![[")
            .and_then(|t| t.strip_suffix("]]"))
            .filter(|_| open.is_none())
        {
            found.images.push(name.to_owned());
        } else if let Some((_, said)) = open.as_mut()
            && let Some(more) = text.strip_prefix('>')
        {
            said.push('\n');
            said.push_str(more.strip_prefix(' ').unwrap_or(more));
        } else {
            close(&mut open, &mut found);
            let checked = (i == 0 && status == CommentStatus::Open)
                .then(|| text.strip_suffix(TO_CHECK))
                .flatten();
            match checked {
                Some(words) => {
                    status = CommentStatus::Addressed;
                    own.push(words.trim_end());
                }
                None => own.push(text),
            }
        }
    }
    close(&mut open, &mut found);
    (status, own.join("\n"), found)
}

/// A file's text as a page has it, with what stands under each of its to-dos
/// in their order. `place` gives the name a relative address in the text (a
/// picture, a file, another page) has in the design; None leaves the text.
pub fn imported(
    text: &str,
    todos: bool,
    mut place: impl FnMut(&str) -> Option<String>,
) -> (String, Vec<TodoSaid>) {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = links_in(&text, &mut place);
    let mut all = Vec::new();
    if !todos {
        return (text, all);
    }
    let text = replace_todos(&text, |line| {
        let (status, own, found) = taken_apart(line);
        all.push(found);
        // A marker of another design's is none here.
        Some(write_todo(&line.lead, status, &own, None))
    });
    debug_assert_eq!(todo_lines(&text).len(), all.len());
    (text, all)
}

/// `[words](address)` and `![words](address)` with an address in the folder as
/// links of a page.
fn links_in(text: &str, place: &mut dyn FnMut(&str) -> Option<String>) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let code = code_lines(&lines);
    let lines: Vec<String> = lines
        .iter()
        .zip(code)
        .map(|(line, code)| {
            if code {
                (*line).to_owned()
            } else {
                links_in_line(line, place)
            }
        })
        .collect();
    lines.join("\n")
}

fn links_in_line(line: &str, place: &mut dyn FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(middle) = rest.find("](") {
        let before = &rest[..middle];
        let after = &rest[middle + 2..];
        // Words in single brackets, an address without spaces or in < >.
        let begin = before.rfind('[').filter(|b| !before[..*b].ends_with('['));
        let end = if after.starts_with('<') {
            after.find(">)").map(|e| e + 1)
        } else {
            after.find(')')
        };
        let (Some(begin), Some(end)) = (begin, end) else {
            out.push_str(&rest[..middle + 2]);
            rest = after;
            continue;
        };
        let words = &before[begin + 1..];
        let address = after[..end].trim();
        let address = match address.strip_prefix('<').and_then(|a| a.strip_suffix('>')) {
            Some(inside) => inside,
            None => address.split([' ', '\t']).next().unwrap_or_default(),
        };
        let picture = before[..begin].ends_with('!');
        match inside(address).and_then(|path| place(&path)) {
            Some(name) => {
                out.push_str(&before[..begin]);
                out.push_str("[[");
                out.push_str(&name);
                if !picture && !words.trim().is_empty() && words != name {
                    out.push('|');
                    out.push_str(&words.replace('|', "/"));
                }
                out.push_str("]]");
            }
            None => out.push_str(&rest[..middle + 2 + end + 1]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// An address that could be a file's beside the page, its `%20` read: none
/// for one on the web, a mail address or a place on the page.
fn inside(address: &str) -> Option<String> {
    let address = address.split('#').next().unwrap_or_default();
    let scheme = address
        .split_once(':')
        .is_some_and(|(s, _)| s.len() > 1 && s.chars().all(|c| c.is_ascii_alphanumeric()));
    if address.is_empty() || scheme || address.starts_with("//") {
        return None;
    }
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| address.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match code {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_of_other_programs_become_the_pages_own() {
        let mut asked = Vec::new();
        let (text, _) = imported(
            "![a b](pics/one%20two.png \"t\") and [see](<Other page.md>), \
             ![x](https://example.com/a.png) <img src=\"b.png\">\n```\n[no](no.md)\n```\n[[a]](b)",
            true,
            |path| {
                asked.push(path.to_owned());
                Some(path.rsplit('/').next().unwrap_or(path).to_owned())
            },
        );
        assert_eq!(asked, ["pics/one two.png", "Other page.md"]);
        assert_eq!(
            text,
            "![[one two.png]] and [[Other page.md|see]], \
             ![x](https://example.com/a.png) <img src=\"b.png\">\n```\n[no](no.md)\n```\n[[a]](b)"
        );
    }

    #[test]
    fn a_to_check_line_and_what_is_said_under_it_are_read_again() {
        let file = "- [ ] Make it 3 mm *(To check)*\n  or 4\n  > ![[a.png]]\n  > **user:** why?\n  > so\n  > **Resolution, agent:** done";
        let (text, said) = imported(file, true, |_| None);
        assert_eq!(text, "- [?] Make it 3 mm\n  or 4");
        assert_eq!(said.len(), 1);
        assert_eq!(said[0].images, ["a.png"]);
        assert_eq!(
            said[0].replies,
            [("user".to_owned(), "why?\nso".to_owned())]
        );
        assert_eq!(
            said[0].resolution,
            Some(("agent".to_owned(), "done".to_owned()))
        );
    }
}
