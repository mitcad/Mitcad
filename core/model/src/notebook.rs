// SPDX-License-Identifier: MIT
//! The Notebook (mitcad#8137): pages of Markdown kept in the design, per
//! component, with to-dos, links into the model, Named Places, pictures and
//! attached files.
//!
//! This file holds what a page is and how its text is read: the lines that
//! are to-dos ([`todo_lines`]), the links ([`link_texts`]) and the properties
//! at the top ([`properties`]). What ties them to the rest of the design is
//! in `document/notebook.rs`.
//!
//! **A to-do is a line of a page.** `- [ ] Make the rib 3 mm ^C12`: its state
//! (`[ ]` open, `[?]` to check, `[x]` done), its text and the marker that
//! names its record among the design's comments. A comment of several lines
//! goes on under its line, indented by two more spaces; a line of it that
//! Markdown would read as a list item, and an empty one, begin with a
//! backslash. So every text a comment may have is written and read back as it
//! was.
//!
//! **A link is `[[Rib 3]]`** (`![[Rib 3]]` shows it in place, `[[Rib 3|this
//! rib]]` with words of its own). The text holds the name only; what it is
//! about stands beside the text ([`PageLink`]), one entry for each link in the
//! order of the text. A line of a code block and code
//! between backquotes hold neither to-dos nor links.

mod blocks;
mod editor;
mod folder;
mod sections;
mod ties;

pub use blocks::{Block, BlockKind, Piece, Span, blocks, pieces};
pub use editor::{LineMarks, MarkRun, marks, tie_markers, unmarked};
pub use folder::{TodoSaid, exported, imported};
pub(crate) use sections::renamed_headings;
pub use sections::{Heading, NoSection, headings, section};
pub(crate) use ties::{Kept, kept_links};

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::appearance::ImageData;
use crate::datum::Vec3;
use crate::document::{Comment, CommentStatus, CommentTarget};
use crate::drawing::def::DrawingUid;
use crate::features::is_false;
use crate::ids::ComponentUid;

/// The longest text of a page, in bytes.
pub const MAX_PAGE_TEXT: usize = 2 << 20;

/// The longest name of a page, a folder, a Named Place or a file, in
/// characters.
pub const MAX_NOTEBOOK_NAME: usize = 200;

/// The largest file a page may have attached.
pub const MAX_NOTEBOOK_FILE: usize = 32 << 20;

/// The largest picture a page keeps: a larger one is scaled down first.
pub const MAX_NOTEBOOK_PICTURE: usize = 4 << 20;

/// The name of the page that takes the to-dos nobody wrote on a page.
pub const TODOS_PAGE: &str = "To-dos";

/// The design's pages, Named Places and files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notebook {
    /// In the order they are listed. Shared by the states undo keeps.
    #[serde(default, with = "shared", skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<Arc<Page>>,
    /// Folders, also those without a page, in the order they are listed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<PageFolder>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<NamedPlace>,
    /// Pictures and attached files.
    #[serde(default, with = "shared", skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<Arc<NotebookFile>>,
    /// The components whose Notebook's pins are hidden by its eye.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_pins: Vec<ComponentUid>,
    /// To-dos pinned to a whole component. Their records name the design as
    /// the target, which every version reads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub component_todos: Vec<ComponentTodo>,
    /// The annotations' numbers and how they are shown, as a design file
    /// keeps them; a design in memory has them on its annotations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<AnnotationMark>,
    /// The numbers the next annotation, page, place and file take: never
    /// given again.
    #[serde(default = "first", skip_serializing_if = "is_first")]
    pub next_annotation: u32,
    #[serde(default = "first", skip_serializing_if = "is_first")]
    pub next_page: u32,
    #[serde(default = "first", skip_serializing_if = "is_first")]
    pub next_place: u32,
    #[serde(default = "first", skip_serializing_if = "is_first")]
    pub next_file: u32,
    /// Records whose lines were cut from a page, so that pasting the line on
    /// another page brings its replies and images along. Not saved.
    #[serde(skip)]
    pub cut: Vec<Comment>,
}

impl Default for Notebook {
    fn default() -> Self {
        Self {
            pages: Vec::new(),
            folders: Vec::new(),
            places: Vec::new(),
            files: Vec::new(),
            hidden_pins: Vec::new(),
            component_todos: Vec::new(),
            annotations: Vec::new(),
            next_annotation: first(),
            next_page: first(),
            next_place: first(),
            next_file: first(),
            cut: Vec::new(),
        }
    }
}

/// Entries that the states undo keeps share, written as a plain list.
mod shared {
    use std::sync::Arc;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<T: Serialize, S: Serializer>(
        entries: &[Arc<T>],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(entries.iter().map(AsRef::as_ref))
    }

    pub fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<Arc<T>>, D::Error> {
        let entries = Vec::<T>::deserialize(deserializer)?;
        Ok(entries.into_iter().map(Arc::new).collect())
    }
}

fn first() -> u32 {
    1
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's signature
fn is_first(n: &u32) -> bool {
    *n == 1
}

/// A page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    /// The number of its id `N<n>`.
    pub id: u32,
    pub name: String,
    /// The component whose Notebook has it; the root's is left out.
    #[serde(default = "root", skip_serializing_if = "is_root")]
    pub component: ComponentUid,
    /// Its folder's path (`Tests/Loads`), empty at the top.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
    /// The page that takes the component's to-dos nobody wrote on a page.
    #[serde(default, skip_serializing_if = "is_false")]
    pub todos: bool,
    /// Markdown, line ends as `\n`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// One for each link of the text, in its order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<PageLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<PagePin>,
}

fn root() -> ComponentUid {
    ComponentUid::ROOT
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's signature
fn is_root(component: &ComponentUid) -> bool {
    component.is_root()
}

impl Page {
    /// Its id, `N3`.
    pub fn name_id(&self) -> String {
        format!("N{}", self.id)
    }

    /// Whether its checkboxes are to-dos: not with `todos: off` in the
    /// properties at its top. The To-dos page's always are.
    pub fn has_todos(&self) -> bool {
        self.todos || !todos_off(&self.text)
    }
}

/// A folder of a component's Notebook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageFolder {
    #[serde(default = "root", skip_serializing_if = "is_root")]
    pub component: ComponentUid,
    pub path: String,
}

/// What a page's pin shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinShows {
    #[default]
    FirstLines,
    Title,
    Pin,
}

/// Where a page is pinned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PagePin {
    pub target: LinkTarget,
    #[serde(default)]
    pub shows: PinShows,
    /// The last place its target was found, design coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Vec3>,
    /// Its target is gone: it stays at its last place.
    #[serde(default, skip_serializing_if = "is_false")]
    pub lost: bool,
}

/// What a link is about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkTarget {
    /// A body, a feature, a parameter or whatever else a comment may be on.
    Item(Box<CommentTarget>),
    Component(ComponentUid),
    /// An annotation, a Named Place, a to-do, a page and a file by their
    /// numbers, which are never given again.
    Annotation(u32),
    Place(u32),
    Todo(u32),
    Page(u32),
    File(u32),
    Drawing(DrawingUid),
}

/// A link of a page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageLink {
    /// The name in the text, between the brackets and before a `|`.
    pub name: String,
    /// None while no item, or more than one, has the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<LinkTarget>,
    /// The target was deleted. The link stays broken: an item made later with
    /// the same name is another one.
    #[serde(default, skip_serializing_if = "is_false")]
    pub broken: bool,
}

/// A name for a face, an edge, a vertex or a point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedPlace {
    /// The number of its id `P<n>`.
    pub id: u32,
    /// Unique within its component.
    pub name: String,
    #[serde(default = "root", skip_serializing_if = "is_root")]
    pub component: ComponentUid,
    pub target: CommentTarget,
    /// Its label is not shown in the view.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Vec3>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub lost: bool,
}

impl NamedPlace {
    /// Its id, `P3`.
    pub fn name_id(&self) -> String {
        format!("P{}", self.id)
    }
}

/// A to-do pinned to a whole component ([`Notebook::component_todos`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentTodo {
    pub todo: u32,
    pub component: ComponentUid,
}

/// How an annotation is shown on the model. Drawings and STEP files have the
/// whole one whatever this says.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationShows {
    #[default]
    Full,
    Name,
    Number,
}

/// An annotation's number and how it is shown, in a design file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnnotationMark {
    /// The annotation, by its name.
    pub name: String,
    pub number: u32,
    #[serde(default)]
    pub shows: AnnotationShows,
}

/// A picture or another file kept with the pages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotebookFile {
    pub id: u32,
    /// Its file's name without a folder, unique in the design.
    pub name: String,
    /// The file's bytes in base64.
    pub data: ImageData,
}

/// A design file's Notebook, each entry as a command could have made it.
pub(crate) fn read(value: serde_json::Value) -> Result<Notebook, String> {
    let notebook: Notebook = serde_json::from_value(value).map_err(|e| e.to_string())?;
    let once = |what: &str, ids: Vec<u32>| {
        let mut seen = std::collections::BTreeSet::new();
        match ids.iter().find(|id| **id == 0 || !seen.insert(**id)) {
            Some(id) => Err(format!("{what} {id} is listed more than once")),
            None => Ok(()),
        }
    };
    once("page", notebook.pages.iter().map(|p| p.id).collect())?;
    once("place", notebook.places.iter().map(|p| p.id).collect())?;
    once("file", notebook.files.iter().map(|f| f.id).collect())?;
    for page in &notebook.pages {
        if page.name.trim().is_empty() || page.text.len() > MAX_PAGE_TEXT {
            return Err(format!(
                "page {} has no name or is too long",
                page.name_id()
            ));
        }
        if let Some(PagePin {
            target: LinkTarget::Item(item),
            ..
        }) = &page.pin
        {
            item.kind()
                .map_err(|e| format!("the pin of page {}: {e}", page.name_id()))?;
        }
    }
    for place in &notebook.places {
        place
            .target
            .kind()
            .map_err(|e| format!("place {}: {e}", place.name_id()))?;
    }
    Ok(notebook)
}

/// Whether a file's name says that it is a picture pages show.
pub fn is_picture(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg"].iter().any(|e| name.ends_with(e))
}

/// Whether a file could run something when it is opened: it can only be
/// saved. A name without an extension counts, as nobody can tell.
pub fn is_program(name: &str) -> bool {
    const PROGRAMS: &[&str] = &[
        "exe",
        "com",
        "bat",
        "cmd",
        "msi",
        "msp",
        "scr",
        "pif",
        "cpl",
        "ps1",
        "psm1",
        "vbs",
        "vbe",
        "js",
        "jse",
        "wsf",
        "wsh",
        "hta",
        "jar",
        "lnk",
        "url",
        "reg",
        "inf",
        "dll",
        "sys",
        "sh",
        "bash",
        "zsh",
        "fish",
        "csh",
        "ksh",
        "command",
        "tool",
        "workflow",
        "app",
        "pkg",
        "dmg",
        "deb",
        "rpm",
        "run",
        "bin",
        "appimage",
        "desktop",
        "py",
        "pyw",
        "pyc",
        "pl",
        "rb",
        "php",
        "lua",
        "scpt",
        "applescript",
        "action",
        "elf",
        "so",
        "dylib",
        "apk",
        "gadget",
        "msc",
        "docm",
        "xlsm",
        "pptm",
        "dotm",
        "xltm",
        "html",
        "htm",
        "xhtml",
        "svg",
        "chm",
        "iso",
        "img",
        "vhd",
        "vhdx",
        "appref-ms",
        "application",
        "settingcontent-ms",
    ];
    let name = name.trim_end_matches(['.', ' ']);
    match name.rsplit_once('.') {
        Some((_, extension)) => PROGRAMS.contains(&extension.to_ascii_lowercase().as_str()),
        None => true,
    }
}

/// A to-do as a page's text has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoLine {
    /// Its checkbox's line, from 0, and how many lines it takes.
    pub line: usize,
    pub lines: usize,
    /// What stands before the checkbox: the indentation and the list's sign.
    pub lead: String,
    pub status: CommentStatus,
    /// Empty for a checkbox with nothing written yet, which is no to-do.
    pub text: String,
    /// The number of its record, from the marker.
    pub id: Option<u32>,
}

/// The sign of a state between the brackets.
fn status_sign(status: CommentStatus) -> char {
    match status {
        CommentStatus::Open => ' ',
        CommentStatus::Addressed => '?',
        CommentStatus::Resolved => 'x',
    }
}

/// The length of a list item's sign at the start of `text`, with the space
/// after it: `- `, `* `, `+ `, `12. `, `3) `.
fn list_sign(text: &str) -> Option<usize> {
    if ["- ", "* ", "+ "].iter().any(|s| text.starts_with(s)) {
        return Some(2);
    }
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let rest = &text[digits..];
    (digits > 0 && digits < 10 && (rest.starts_with(". ") || rest.starts_with(") ")))
        .then_some(digits + 2)
}

/// A checkbox line: what stands before it, its state and the rest.
fn checkbox(line: &str) -> Option<(&str, CommentStatus, &str)> {
    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
    let lead = indent + list_sign(&line[indent..])?;
    let rest = line[lead..].strip_prefix('[')?;
    let mut chars = rest.chars();
    let status = match chars.next()? {
        ' ' => CommentStatus::Open,
        '?' => CommentStatus::Addressed,
        'x' | 'X' => CommentStatus::Resolved,
        _ => return None,
    };
    let rest = chars.as_str().strip_prefix(']')?;
    (rest.is_empty() || rest.starts_with([' ', '\t'])).then(|| (&line[..lead], status, rest.trim()))
}

/// A to-do's first line without its marker, and the marker's number.
fn split_marker(text: &str) -> (&str, Option<u32>) {
    let (before, last) = match text.rsplit_once([' ', '\t']) {
        Some((before, last)) => (before.trim_end(), last),
        None => ("", text),
    };
    let id = last
        .strip_prefix("^C")
        .filter(|n| !n.is_empty() && !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|n| n.parse().ok());
    if id.is_some() {
        (before, id)
    } else {
        (text, None)
    }
}

/// Which lines are in a code block, its fences too.
fn code_lines(lines: &[&str]) -> Vec<bool> {
    let mut fence: Option<(char, usize)> = None;
    lines
        .iter()
        .map(|line| {
            let text = line.trim_start();
            let sign = text.chars().next().filter(|c| *c == '`' || *c == '~');
            let run = sign.map_or(0, |s| text.chars().take_while(|c| *c == s).count());
            match fence {
                Some((open, length)) => {
                    if sign == Some(open) && run >= length && text[run..].trim().is_empty() {
                        fence = None;
                    }
                    true
                }
                None => {
                    let opens = run >= 3 && !(sign == Some('`') && text[run..].contains('`'));
                    if opens {
                        fence = sign.map(|s| (s, run));
                    }
                    opens
                }
            }
        })
        .collect()
}

/// A line of a to-do's text under its first, as the page has it.
fn continued(line: &str) -> String {
    let text = line.trim_start();
    if text.is_empty() {
        return "\\".to_owned();
    }
    let indent = &line[..line.len() - text.len()];
    let fenced = text.starts_with("```") || text.starts_with("~~~");
    if text.starts_with('\\') || list_sign(&format!("{text} ")).is_some() || fenced {
        format!("{indent}\\{text}")
    } else {
        line.to_owned()
    }
}

/// A to-do's text as a page can hold it: line ends as `\n`, no spaces at the
/// ends of lines.
pub fn todo_text(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.trim().split('\n').map(str::trim_end).collect();
    lines.join("\n")
}

/// The lines of a to-do on a page: `lead` is what stands before its
/// checkbox (`- `).
pub fn write_todo(lead: &str, status: CommentStatus, text: &str, id: Option<u32>) -> String {
    let text = todo_text(text);
    let mut lines = text.split('\n');
    let mut out = format!(
        "{lead}[{}] {}",
        status_sign(status),
        lines.next().unwrap_or_default().trim_start()
    );
    if let Some(id) = id {
        out.push_str(&format!(" ^C{id}"));
    }
    let indent = &lead[..lead.len() - lead.trim_start().len()];
    for line in lines {
        out.push('\n');
        out.push_str(indent);
        out.push_str("  ");
        out.push_str(&continued(line));
    }
    out
}

/// The checkboxes of a page's text, in order, those in code blocks left out.
pub fn todo_lines(text: &str) -> Vec<TodoLine> {
    let lines: Vec<&str> = text.split('\n').collect();
    let code = code_lines(&lines);
    let mut found = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let line = at;
        at += 1;
        if code[line] {
            continue;
        }
        let Some((lead, status, rest)) = checkbox(lines[line]) else {
            continue;
        };
        let (first, id) = split_marker(rest);
        let indent = &lead[..lead.len() - lead.trim_start().len()];
        let mut text = first.to_owned();
        while at < lines.len() && !code[at] {
            let Some(more) = lines[at]
                .strip_prefix(indent)
                .and_then(|l| l.strip_prefix("  "))
            else {
                break;
            };
            let words = more.trim_start();
            if words.is_empty() || list_sign(&format!("{words} ")).is_some() {
                break;
            }
            text.push('\n');
            let space = &more[..more.len() - words.len()];
            match words.strip_prefix('\\') {
                Some(rest) => {
                    if !rest.is_empty() {
                        text.push_str(space);
                    }
                    text.push_str(rest.trim_end());
                }
                None => text.push_str(more.trim_end()),
            }
            at += 1;
        }
        found.push(TodoLine {
            line,
            lines: at - line,
            lead: lead.to_owned(),
            status,
            text: text.trim().to_owned(),
            id,
        });
    }
    found
}

/// `text` with the to-dos `with` tells changed: for each checkbox, the lines
/// that take its place, an empty text to take it out, or None to keep it.
pub fn replace_todos(text: &str, mut with: impl FnMut(&TodoLine) -> Option<String>) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut at = 0;
    for todo in todo_lines(text) {
        out.extend(lines[at..todo.line].iter().map(|l| (*l).to_owned()));
        at = todo.line + todo.lines;
        match with(&todo) {
            None => out.extend(lines[todo.line..at].iter().map(|l| (*l).to_owned())),
            Some(new) if new.is_empty() => {}
            Some(new) => out.push(new),
        }
    }
    out.extend(lines[at..].iter().map(|l| (*l).to_owned()));
    out.join("\n")
}

/// The properties at the top of a page: `name: value` lines between two
/// lines `---`, the first of which is the page's first.
pub fn properties(text: &str) -> Vec<(String, String)> {
    let mut lines = text.split('\n');
    if lines.next().map(str::trim_end) != Some("---") {
        return Vec::new();
    }
    let mut found = Vec::new();
    for line in lines {
        if line.trim_end() == "---" {
            return found;
        }
        if let Some((name, value)) = line.split_once(':') {
            found.push((name.trim().to_owned(), value.trim().to_owned()));
        }
    }
    Vec::new() // never closed: a line across the page, and text
}

/// Whether the checkboxes of a page with this text are to-dos.
pub fn keeps_todos(text: &str) -> bool {
    !todos_off(text)
}

fn todos_off(text: &str) -> bool {
    properties(text).iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("todos")
            && ["off", "false", "no"]
                .iter()
                .any(|off| value.eq_ignore_ascii_case(off))
    })
}

/// A link as a page's text has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkText {
    /// Where its name stands in the text, in bytes.
    pub start: usize,
    pub end: usize,
    /// `![[…]]`: shown in place.
    pub embed: bool,
}

impl LinkText {
    /// The name in the text it was found in.
    pub fn name<'a>(&self, text: &'a str) -> &'a str {
        &text[self.start..self.end]
    }
}

/// The links of a page's text, in order, those in code left out.
pub fn link_texts(text: &str) -> Vec<LinkText> {
    let lines: Vec<&str> = text.split('\n').collect();
    let code = code_lines(&lines);
    let mut found = Vec::new();
    let mut offset = 0;
    for (line, code) in lines.iter().zip(code) {
        if !code {
            links_of_line(line, offset, &mut found);
        }
        offset += line.len() + 1;
    }
    found
}

fn links_of_line(line: &str, offset: usize, found: &mut Vec<LinkText>) {
    let bytes = line.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'`' => {
                // Code between as many backquotes as open it.
                let run = bytes[at..].iter().take_while(|b| **b == b'`').count();
                let mut end = at + run;
                let mut closed = None;
                while end < bytes.len() {
                    let next = bytes[end..].iter().take_while(|b| **b == b'`').count();
                    if next == run {
                        closed = Some(end + run);
                        break;
                    }
                    end += next.max(1);
                }
                at = closed.unwrap_or(at + run);
            }
            b'[' if bytes.get(at + 1) == Some(&b'[') => {
                let start = at + 2;
                let Some(length) = line[start..].find("]]") else {
                    return;
                };
                let inner = &line[start..start + length];
                let name = inner.split('|').next().unwrap_or_default();
                let trimmed = name.trim();
                if !trimmed.is_empty() && !inner.contains("[[") {
                    let begin = start + (name.len() - name.trim_start().len());
                    found.push(LinkText {
                        start: offset + begin,
                        end: offset + begin + trimmed.len(),
                        embed: at > 0 && bytes[at - 1] == b'!',
                    });
                    at = start + length + 2;
                } else {
                    at = start;
                }
            }
            _ => at += 1,
        }
    }
}

/// `text` with new names for some of its links: `with` gives the name for
/// the n-th link, or None to keep it.
pub fn rename_links(text: &str, with: impl Fn(usize) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (i, link) in link_texts(text).iter().enumerate() {
        if let Some(name) = with(i) {
            out.push_str(&text[at..link.start]);
            out.push_str(&name);
            at = link.end;
        }
    }
    out.push_str(&text[at..]);
    out
}

/// The number of an id with `prefix` (`N3`, `P2`), if the text is one.
pub fn notebook_number(text: &str, prefix: &str) -> Option<u32> {
    crate::ids::parse_number::<u32>(text.trim(), prefix).filter(|n| *n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever a comment says is written on a page and read back as it was,
    /// also text that looks like a list, a to-do, code or a marker.
    #[test]
    fn a_todos_text_is_read_back_as_it_was() {
        for text in [
            "Make the rib 3 mm",
            "two\nlines",
            "a list:\n- one\n- [ ] two\n1. three\n\n  indented\n\\ slash",
            "ends like a marker ^C7",
            "```\ncode\n```",
            "-",
            "a\n-\n*",
        ] {
            for lead in ["- ", "  * ", "\t12. "] {
                let page = format!(
                    "before\n{}\n\nafter\n- [ ] next",
                    write_todo(lead, CommentStatus::Addressed, text, Some(12))
                );
                let read = todo_lines(&page);
                assert_eq!(read.len(), 2, "{page}");
                assert_eq!(read[0].text, text, "{page}");
                assert_eq!(read[0].id, Some(12));
                assert_eq!(read[0].status, CommentStatus::Addressed);
                assert_eq!((read[1].text.as_str(), read[1].id), ("next", None));
                assert_eq!(replace_todos(&page, |_| None), page);
            }
        }
    }

    #[test]
    fn code_holds_neither_todos_nor_links() {
        let page = "```\n- [ ] no\n[[no]]\n```\n- [x] yes `[[no]]` [[ Rib 3 |this]] ![[Width]]\n~~~\n[[no]]";
        assert_eq!(todo_lines(page).len(), 1);
        let links = link_texts(page);
        let names: Vec<_> = links.iter().map(|l| (l.name(page), l.embed)).collect();
        assert_eq!(names, [("Rib 3", false), ("Width", true)]);
        let renamed = rename_links(page, |i| (i == 0).then(|| "Rib 4".to_owned()));
        assert!(renamed.contains("[[ Rib 4 |this]] ![[Width]]"), "{renamed}");
        assert!(renamed.contains("`[[no]]`"), "{renamed}");
    }

    #[test]
    fn todos_off_stands_in_the_properties_at_the_top() {
        assert!(todos_off("---\nTodos: off\n---\n- [ ] plain"));
        assert!(!todos_off("text\n---\ntodos: off\n---"));
        assert!(!todos_off("---\ntodos: off"));
    }
}
