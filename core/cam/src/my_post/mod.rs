// SPDX-License-Identifier: MIT
//! Posts of the user's own, "My Post" (mitcad#2838, GitHub
//! mitcad/Mitcad#895; docs/cam.md, "Posts of your own").
//!
//! *Save as My Post* copies a built-in dialect into data: every line the
//! dialect writes of its own (the header and the footer, the tool change
//! block, the move to the change position, the program's end, the spindle,
//! coolant and pause commands) as text with values in braces (`T{tool}
//! M6`), with the comments, the line numbers and the number format. The
//! copy ([`MyPost`]) is written by this module's own code from that data,
//! not by the dialect it was copied from, so a later revision of the
//! built-in dialect never changes what the copy writes. The parts every
//! post shares (the moves, the modal words, the notice that CAM is highly
//! experimental, the checks of the program) stay MitCad's.
//!
//! A turning copy also names the control it is written for (a Fanuc lathe
//! control or LinuxCNC on a lathe): the stock removal, finishing and
//! threading cycles, the live tools' polar and cylindrical interpolation
//! and the threads are written by this module's own frozen copy of those
//! codes as the copy's revision ([`POST_REVISION`]) defines them, and the
//! program is read back as that control reads it.
//!
//! A post file: `{"format": "mitcad-cam-post", "revision": 2, "version":
//! 2, "name": ..., "base": "grbl", "milling": {...}}` (or `"turning"`).
//! A revision newer than this MitCad's, a setting it does not know, a
//! value in braces it does not know: refused in words, before anything is
//! written.

mod compare;
mod mill;
mod turn;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use compare::{Comparison, LineChange, compare_lines};
pub use mill::{
    CommentMark, CycleMark, DrillLines, GENERIC, GENERIC_LABEL, MillChange, MillTemplate, TapLines,
    post_milling, post_milling_with_lines,
};
pub use turn::{TurnChange, TurnTemplate, post_turning};

/// The `format` of a post file.
pub const POST_FORMAT: &str = "mitcad-cam-post";
/// The revision of the posts this MitCad writes: what the data means and
/// how the frozen parts write. A later MitCad that changes either writes a
/// higher revision and keeps writing the earlier ones as they were.
///
/// - 1: the first (mitcad#2838).
/// - 2: a milling post's own lines for the drilling and tapping cycles and
///   at the start and end of each operation (GitHub #1977). One of revision 1
///   writes its cycles in MitCad's words, as it did.
pub const POST_REVISION: u32 = 2;
/// The revision of a new turning post: nothing of them has changed since.
const TURNING_REVISION: u32 = 1;
/// How a machine's controller names a post of the user's own: `my:<id>`.
pub const PREFIX: &str = "my:";
/// The longest name.
pub const MAX_NAME: usize = 120;
/// The most lines of one part of a post.
pub const MAX_LINES: usize = 64;
/// The longest line.
pub const MAX_LINE: usize = 200;

/// A post of the user's own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MyPost {
    pub format: String,
    pub revision: u32,
    /// The saves of this post: each save that changes it counts one up.
    #[serde(default)]
    pub version: u32,
    pub name: String,
    /// The built-in dialect it was copied from (its id), for the record:
    /// the copy is never written by it. Only the check of a changer's moves
    /// asks it what T does on its controller ([`post_milling_with_lines`]).
    #[serde(default)]
    pub base: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milling: Option<MillTemplate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turning: Option<TurnTemplate>,
}

/// The id a controller names a post of the user's own by (`my:<id>`).
pub fn post_id(controller: &str) -> Option<&str> {
    controller.strip_prefix(PREFIX)
}

/// Whether a text is a post's id: 1 to 64 ASCII letters, digits, `_` or
/// `-` (as a machine's).
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl MyPost {
    /// A post as a design or a file keeps it, checked: refused in words
    /// when it is no post, was saved by a newer MitCad, holds settings
    /// this MitCad does not know, or does not hold together.
    pub fn parse(value: &Value) -> Result<MyPost, String> {
        if value.get("format").and_then(Value::as_str) != Some(POST_FORMAT) {
            return Err("This is not a post of your own.".to_owned());
        }
        let revision = value.get("revision").and_then(Value::as_u64);
        match revision {
            Some(r) if r > u64::from(POST_REVISION) => {
                return Err(
                    "This post was saved by a newer MitCad, which writes programs in \
                            ways this MitCad does not know: it refuses to post with it rather \
                            than write the program differently."
                        .to_owned(),
                );
            }
            Some(r) if r >= 1 => {}
            _ => return Err("This post has no revision MitCad knows.".to_owned()),
        }
        let post: MyPost = serde_json::from_value(value.clone()).map_err(|_| {
            "This post holds settings this MitCad does not know or cannot read: it refuses to \
             post with it rather than write the program differently."
                .to_owned()
        })?;
        post.validate()?;
        Ok(post)
    }

    /// A post's text as its file holds it.
    pub fn parse_text(text: &str) -> Result<MyPost, String> {
        let value: Value = serde_json::from_str(text)
            .map_err(|_| "This post file is not readable JSON.".to_owned())?;
        Self::parse(&value)
    }

    /// The post as this MitCad's editor shows it: in this MitCad's revision,
    /// with the words a post saved before writes its cycles with as lines of
    /// its own. It writes what it wrote, but for the taps that
    /// `MillTemplate::completed` names.
    pub fn completed(mut self) -> MyPost {
        if let Some(m) = self.milling.take() {
            self.milling = Some(m.completed());
            self.revision = POST_REVISION;
        }
        self
    }

    /// How it taps, rigid or in a floating holder; none: it refuses to.
    pub fn tapping(&self, rigid: bool) -> Option<crate::post::Tapping> {
        use crate::post::PostProcessor;
        mill::MillPost(self.milling.as_ref()?).tapping(rigid)
    }

    /// A post's text as its file holds it, for [`Self::parse_text`].
    pub fn text(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("a post always serializes");
        text.push('\n');
        text
    }

    /// What is wrong with the post, in words.
    pub fn validate(&self) -> Result<(), String> {
        if self.format != POST_FORMAT {
            return Err("This is not a post of your own.".to_owned());
        }
        if self.revision == 0 || self.revision > POST_REVISION {
            return Err("This post has no revision this MitCad writes.".to_owned());
        }
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME {
            return Err(format!(
                "A post of your own needs a name of at most {MAX_NAME} characters."
            ));
        }
        match (&self.milling, &self.turning) {
            (Some(m), None) => m.validate(),
            (None, Some(t)) => t.validate(),
            _ => {
                Err("A post of your own is for milling or for turning, one of the two.".to_owned())
            }
        }
    }

    /// Whether it writes for lathes.
    pub fn is_lathe(&self) -> bool {
        self.turning.is_some()
    }

    /// Whether it probes the work zero when the setup asks (a milling
    /// post with lines for it, mitcad#2880).
    pub fn probes_work_zero(&self) -> bool {
        self.milling.as_ref().is_some_and(|m| !m.probe.is_empty())
    }

    /// The file name extension of its programs, without the dot.
    pub fn extension(&self) -> &str {
        match (&self.milling, &self.turning) {
            (Some(m), _) => &m.extension,
            (_, Some(t)) => &t.extension,
            _ => "nc",
        }
    }

    /// A copy of a built-in dialect (its id) as it writes today, named
    /// `name`; for [`GENERIC`] the plain post that is no controller's own.
    pub fn from_builtin(id: &str, name: &str) -> Result<MyPost, String> {
        let (milling, turning) = if let Some(m) = mill::template_of(id) {
            (Some(m), None)
        } else if let Some(t) = turn::template_of(id) {
            (None, Some(t))
        } else if let Some(d) = crate::post::dialect(id) {
            return Err(format!(
                "MitCad cannot yet copy the post for {} into a post of your own: it writes \
                 more of its program than a post of your own holds.",
                d.label()
            ));
        } else {
            return Err("MitCad does not write G-code for that controller.".to_owned());
        };
        let label = (id == GENERIC)
            .then(|| GENERIC_LABEL.to_owned())
            .or_else(|| crate::post::dialect(id).map(|d| d.label().to_owned()))
            .or_else(|| crate::turning::turning_dialect(id).map(|d| d.label().to_owned()))
            .unwrap_or_else(|| id.to_owned());
        let name = name.trim();
        Ok(MyPost {
            format: POST_FORMAT.to_owned(),
            revision: if turning.is_some() {
                TURNING_REVISION
            } else {
                POST_REVISION
            },
            version: 0,
            name: if name.is_empty() {
                format!("My {label}")
            } else {
                name.to_owned()
            },
            base: id.to_owned(),
            milling,
            turning,
        })
    }
}

/// The values a line of a post may name in braces, and the text a line
/// names one of them by.
pub(crate) fn placeholders(line: &str) -> Result<Vec<&str>, String> {
    let mut names = Vec::new();
    let mut rest = line;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            return Err("A line of the post has a brace that is not closed.".to_owned());
        };
        names.push(&after[..close]);
        rest = &after[close + 1..];
    }
    if rest.contains('}') {
        return Err("A line of the post has a closing brace without its opening one.".to_owned());
    }
    Ok(names)
}

/// What is wrong with the lines of one part of a post: too many, too
/// long, characters a controller does not read, or values in braces this
/// part does not have (`allowed`).
pub(crate) fn check_lines(lines: &[String], allowed: &[&str], part: &str) -> Result<(), String> {
    if lines.len() > MAX_LINES {
        return Err(format!(
            "The post's {part} has more than {MAX_LINES} lines."
        ));
    }
    for line in lines {
        check_line(line, allowed, part)?;
    }
    Ok(())
}

/// What is wrong with one line of a part of a post.
pub(crate) fn check_line(line: &str, allowed: &[&str], part: &str) -> Result<(), String> {
    if line.chars().count() > MAX_LINE {
        return Err(format!(
            "A line of the post's {part} is longer than {MAX_LINE} characters."
        ));
    }
    if line.chars().any(|c| !c.is_ascii() || c.is_ascii_control()) {
        return Err(format!(
            "A line of the post's {part} has a character a controller does not read (only \
             printable ASCII, no tabs)."
        ));
    }
    if line.trim() != "%" && line.contains('%') {
        return Err(format!(
            "A line of the post's {part} has a tape mark (%), which only stands alone on a line."
        ));
    }
    for name in placeholders(line).map_err(|e| format!("{e} ({part})"))? {
        if !allowed.contains(&name) {
            return Err(format!(
                "A line of the post's {part} names a value in braces that this part does not \
                 have."
            ));
        }
    }
    Ok(())
}

/// Text in quotes as RepRapFirmware's strings take it: printable ASCII,
/// a quote doubled.
pub(crate) fn quote_escaped(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii() && !c.is_ascii_control() {
                c
            } else {
                '?'
            }
        })
        .collect::<String>()
        .replace('"', "\"\"")
}

/// A code line without its comments, when comments are off: groups in
/// parentheses and what follows a semicolon.
pub(crate) fn strip_comments(line: &str) -> String {
    if !line.contains('(') && !line.contains(';') {
        return line.to_owned();
    }
    let mut out = String::new();
    let mut depth = 0usize;
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            ';' if depth == 0 => break,
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    // Without the spaces a comment leaves inside the line and at its end.
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text of a whole-line comment of a post (`(text)` or `; text`).
pub(crate) fn comment_text(line: &str) -> Option<&str> {
    if let Some(inner) = line.strip_prefix('(').and_then(|l| l.strip_suffix(')')) {
        return Some(inner);
    }
    line.strip_prefix(';').map(str::trim_start)
}
