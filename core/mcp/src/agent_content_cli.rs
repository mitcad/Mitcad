// SPDX-License-Identifier: MIT
//! `mitcad-cli ai-content` (mitcad#6100): the review of a design's AI
//! assistant content where the application's window is not at hand, such as
//! a computer that runs only the headless server. It lists what waits for
//! review, shows one item and approves or revokes it, in the same store
//! ([`crate::agent_content::ApprovalStore`]) the application writes and the
//! headless server reads.
//!
//! An approval is a person's choice here as in the application: the item is
//! shown first, then `approve` typed at a terminal answers for it. Without
//! a terminal (a script, a pipe, an assistant's shell tool) nothing is
//! approved. No MCP tool, command or resource reaches this module: only
//! `mitcad-cli`'s own argument runs it (`core/ffi/src/agent_content.rs`).
//!
//! The text shown is another's: every character that could act on the
//! terminal or that a person would not see is written as its code
//! ([`terminal_text`]), and each of its lines starts with a bar, so that no
//! text can look like the command's own words.

use std::fs;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::agent_content::{
    ApprovalStore, Disclosure, INSTRUCTIONS_ITEM, SCOPE_DESIGN, SCOPE_PROJECT, review_items,
};

/// The lines of `mitcad-cli`'s usage.
pub const USAGE: &str = "  mitcad-cli ai-content <file.mitcad>
  mitcad-cli ai-content <file.mitcad> show|revoke ITEM [--images DIR]
  mitcad-cli ai-content <file.mitcad> approve ITEM [--images DIR]
      What AI assistants on this computer may read of a design: its and its
      project's instructions, comments, replies and resolutions, as the
      application's Review AI Assistant Content (docs/mcp.md). Lists each
      item with its status; show prints one; approve prints it and asks at
      the terminal before it is shared (never from a script); revoke prints
      it and takes the approval back. ITEM is a name the list gives:
      project-instructions, design-instructions, comment:C1, reply:C1/2,
      resolution:C1, page:… (a piece of a page) or file:NAME. An item with
      images is approved with --images: they are written into DIR to be
      looked at first.
";

/// What to do with a design's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    List,
    Show,
    Approve,
    Revoke,
}

/// The command as its arguments give it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub design: PathBuf,
    pub action: Action,
    /// The item's name as the list gives it; empty for the list.
    pub item: String,
    /// Where the item's images are written.
    pub images: Option<PathBuf>,
}

/// The arguments after `ai-content`.
pub fn parse(args: &[String]) -> Result<Request, String> {
    let mut words = Vec::new();
    let mut images = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "--images" {
            let folder = rest.next().ok_or("--images needs a folder")?;
            images = Some(PathBuf::from(folder));
        } else if arg.starts_with("--") {
            return Err(format!("unknown option {arg}"));
        } else {
            words.push(arg.as_str());
        }
    }
    let (design, action, item) = match words.as_slice() {
        [design] => (design, Action::List, ""),
        [design, "show", item] => (design, Action::Show, *item),
        [design, "approve", item] => (design, Action::Approve, *item),
        [design, "revoke", item] => (design, Action::Revoke, *item),
        _ => return Err("give a design, and show, approve or revoke with an item".to_owned()),
    };
    if action == Action::List && images.is_some() {
        return Err("--images goes with one item".to_owned());
    }
    Ok(Request {
        design: PathBuf::from(*design),
        action,
        item: item.to_owned(),
        images,
    })
}

/// A design's content as its file holds it.
pub trait Content {
    /// The design's name for the list's first line.
    fn title(&self) -> String;
    /// What the store lets assistants read of it.
    fn disclosure(&self, store: &ApprovalStore) -> Disclosure;
    /// The `comments` query's answer, every status.
    fn comments(&self) -> &Value;
    /// The `notebook_pieces` query's answer (mitcad#8137), when there is one.
    fn notebook(&self) -> Option<&Value> {
        None
    }
    /// The bytes of an image of a comment or of its replies, or with no
    /// comment of a picture of the Notebook.
    fn image(&self, comment: &str, image: &str) -> Result<Vec<u8>, String>;
}

/// Where the command reads and writes.
pub struct Terminal<'a> {
    pub input: &'a mut dyn BufRead,
    pub output: &'a mut dyn Write,
    /// Whether a person is at both ends.
    pub interactive: bool,
}

impl Terminal<'_> {
    fn line(&mut self, text: &str) -> Result<(), String> {
        writeln!(self.output, "{text}").map_err(|error| format!("cannot write: {error}"))
    }
}

/// `text` for a terminal: line ends and tabs as they are, every other
/// control character and every character that shows nothing or turns the
/// text around written as its code (`<U+202E>`).
pub fn terminal_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '\n' || c == '\t' || !(c.is_control() || unseen(c)) {
            out.push(c);
        } else {
            out.push_str(&format!("<U+{:04X}>", u32::from(c)));
        }
    }
    out
}

/// Whether a character shows nothing of itself or changes the order of the
/// others: soft hyphen, zero-width and direction characters, fillers,
/// variation selectors and tags.
fn unseen(c: char) -> bool {
    matches!(u32::from(c),
        0x00AD | 0x034F | 0x061C | 0x115F..=0x1160 | 0x17B4..=0x17B5 | 0x180B..=0x180F
        | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFE00..=0xFE0F
        | 0xFEFF | 0xFFA0 | 0xFFF9..=0xFFFB | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A
        | 0xE0000..=0xE0FFF)
}

/// A one-line value (an author, a file's name) for the terminal.
fn terminal_word(text: &str) -> String {
    terminal_text(text)
        .replace('\n', "<U+000A>")
        .replace('\t', "<U+0009>")
}

/// How much of a page's piece's digest its name in the list has.
const PIECE_NAME: usize = "page:".len() + 12;

/// An item's name in the list and the arguments.
fn name_of(item: &Value) -> String {
    let name = item["item"].as_str().unwrap_or("");
    if item["kind"] == "page" {
        return name.chars().take(PIECE_NAME).collect();
    }
    if name != INSTRUCTIONS_ITEM {
        return name.to_owned();
    }
    if item["scope"] == SCOPE_PROJECT {
        "project-instructions".to_owned()
    } else {
        "design-instructions".to_owned()
    }
}

/// A status in the review's words.
fn status_text(status: &str) -> &'static str {
    match status {
        "approved" => "shared with AI assistants",
        "changed" => "changed since approved",
        "disabled" => "disabled for this design",
        _ => "waiting for review",
    }
}

fn images_of(item: &Value) -> &[Value] {
    item["images"].as_array().map_or(&[], Vec::as_slice)
}

fn image_count(count: usize) -> String {
    if count == 1 {
        "1 image".to_owned()
    } else {
        format!("{count} images")
    }
}

/// Runs the command on `content`, the store in `store_path`. Whether what
/// was asked is done (an approval not confirmed is not).
pub fn run(
    request: &Request,
    content: &dyn Content,
    store_path: Option<&Path>,
    terminal: &mut Terminal,
) -> Result<bool, String> {
    let path = store_path.ok_or("no folder for the approvals is known on this computer")?;
    let store = ApprovalStore::load(path)?;
    let disclosure = content.disclosure(&store);
    let items = review_items(
        &disclosure,
        Some(content.comments()),
        content.notebook(),
        &store,
    );
    let items = items.as_array().map_or(&[][..], Vec::as_slice);
    if request.action == Action::List {
        list(&content.title(), items, terminal)?;
        return Ok(true);
    }
    let item = items
        .iter()
        .find(|item| name_of(item) == request.item)
        .ok_or_else(|| {
            format!(
                "the design has no item {}; run the command without one to list them",
                terminal_word(&request.item)
            )
        })?;
    let status = item["status"].as_str().unwrap_or("");
    if request.action == Action::Approve && status != "approved" {
        // Before anything is written: a script or an assistant's shell gets
        // no approval, whatever it answers.
        if !terminal.interactive {
            return Err(
                "an approval needs a person at a terminal: run the command there yourself"
                    .to_owned(),
            );
        }
        if !images_of(item).is_empty() && request.images.is_none() {
            return Err(format!(
                "the item has {}, shared with its text: add --images DIR to write them there and \
                 look at them first",
                image_count(images_of(item).len())
            ));
        }
    }
    show(item, content, request.images.as_deref(), terminal)?;
    let source = item["source"].as_str().unwrap_or("");
    let stored = item["item"].as_str().unwrap_or("");
    match request.action {
        Action::List | Action::Show => Ok(true),
        Action::Approve if status == "approved" => {
            terminal.line("It is shared with AI assistants already.")?;
            Ok(true)
        }
        Action::Approve => {
            write!(
                terminal.output,
                "Type approve to let AI assistants on this computer read it: "
            )
            .and_then(|()| terminal.output.flush())
            .map_err(|error| format!("cannot write: {error}"))?;
            let mut answer = String::new();
            terminal
                .input
                .read_line(&mut answer)
                .map_err(|error| format!("cannot read the answer: {error}"))?;
            if answer.trim() != "approve" {
                terminal.line("Not approved.")?;
                return Ok(false);
            }
            // The store read again: another MitCad may have written it
            // while the text was read. The content approved is the one
            // shown.
            let mut store = ApprovalStore::load(path)?;
            store.approve(
                source,
                stored,
                item["sha256"].as_str().unwrap_or(""),
                item["text"].as_str().unwrap_or(""),
            );
            if status == "disabled" {
                // For the design, and for its project where an older MitCad
                // disabled the whole project.
                let scope = item["scope"].as_str().unwrap_or(SCOPE_DESIGN);
                store.set_disabled(&disclosure.design_source, scope, false);
                if let Some(project) = &disclosure.project_source {
                    store.set_disabled(project, scope, false);
                }
            }
            store.save(path)?;
            terminal.line("Approved: AI assistants on this computer may read it as shown.")?;
            Ok(true)
        }
        Action::Revoke => {
            let mut store = ApprovalStore::load(path)?;
            if store.revoke(source, Some(stored)) == 0 {
                terminal.line("It has no approval to revoke.")?;
                return Ok(true);
            }
            store.save(path)?;
            terminal
                .line("Revoked: AI assistants get it no more. One keeps what it already read.")?;
            Ok(true)
        }
    }
}

/// The items with their statuses, one a line.
fn list(title: &str, items: &[Value], terminal: &mut Terminal) -> Result<(), String> {
    let title = terminal_word(title);
    if items.is_empty() {
        return terminal.line(&format!(
            "{title} has no instructions, comments or pages for AI assistants."
        ));
    }
    let shared = items
        .iter()
        .filter(|item| item["status"] == "approved")
        .count();
    let disabled = items
        .iter()
        .filter(|item| item["status"] == "disabled")
        .count();
    terminal.line(&format!(
        "{title}: {} waiting for review, {shared} shared with AI assistants",
        items.len() - shared - disabled
    ))?;
    for item in items {
        let images = images_of(item).len();
        let page = item["page"].as_str().unwrap_or("");
        terminal.line(&format!(
            "  {:<22}{}{}{}",
            terminal_word(&name_of(item)),
            status_text(item["status"].as_str().unwrap_or("")),
            if page.is_empty() {
                String::new()
            } else {
                format!(", on {}", terminal_word(page))
            },
            if images > 0 {
                format!(", {}", image_count(images))
            } else {
                String::new()
            }
        ))?;
    }
    Ok(())
}

/// Text of the design, each line behind a bar.
fn quoted(text: &str, terminal: &mut Terminal) -> Result<(), String> {
    for line in terminal_text(text).split('\n') {
        terminal.line(&format!("  | {line}"))?;
    }
    Ok(())
}

/// One item: its status, author, text, images and what was approved before.
fn show(
    item: &Value,
    content: &dyn Content,
    folder: Option<&Path>,
    terminal: &mut Terminal,
) -> Result<(), String> {
    let status = item["status"].as_str().unwrap_or("");
    let name = terminal_word(&name_of(item));
    terminal.line(&format!("{name}: {}", status_text(status)))?;
    let author = item["author"].as_str().unwrap_or("");
    if !author.is_empty() {
        terminal.line(&format!(
            "Written as: {} (as the design records it)",
            terminal_word(author)
        ))?;
    }
    quoted(item["text"].as_str().unwrap_or(""), terminal)?;
    let comment = item["comment"].as_str().unwrap_or("");
    for image in images_of(item) {
        let name = terminal_word(image["name"].as_str().unwrap_or(""));
        match folder {
            Some(folder) => {
                let written = write_image(content, comment, image, folder)?;
                terminal.line(&format!("Image {name}: {}", written.display()))?;
            }
            None => terminal.line(&format!("Image {name}: not shown (--images DIR writes it)"))?,
        }
    }
    if status == "changed" {
        terminal.line("Approved before:")?;
        quoted(item["approved_text"].as_str().unwrap_or(""), terminal)?;
    }
    Ok(())
}

/// Writes one image into `folder` under a name of its ids alone (its own
/// name is the design's text); a file there with other bytes is left and
/// refused.
fn write_image(
    content: &dyn Content,
    comment: &str,
    image: &Value,
    folder: &Path,
) -> Result<PathBuf, String> {
    let id = image["id"].as_str().unwrap_or("");
    // A picture of the Notebook is of no comment.
    let comment = if comment.is_empty() {
        "Notebook"
    } else {
        comment
    };
    if !plain_id(comment) || !plain_id(id) {
        return Err("an image of the item cannot be read".to_owned());
    }
    let bytes = content.image(if comment == "Notebook" { "" } else { comment }, id)?;
    let digest: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if image["sha256"] != digest.as_str() {
        return Err("an image of the item is not the one the design lists".to_owned());
    }
    let extension = if bytes.starts_with(&[0xFF, 0xD8]) {
        "jpg"
    } else {
        "png"
    };
    fs::create_dir_all(folder)
        .map_err(|error| format!("cannot make the folder for the images: {error}"))?;
    let path = folder.join(format!("{comment}-{id}.{extension}"));
    let new = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path);
    match new {
        Ok(mut file) => file
            .write_all(&bytes)
            .map_err(|error| format!("cannot write an image: {error}"))?,
        Err(_) if fs::read(&path).is_ok_and(|there| there == bytes) => {}
        Err(error) => {
            return Err(format!(
                "cannot write an image to {}: {error}",
                path.display()
            ));
        }
    }
    Ok(path)
}

/// An id the design gave (`C1`, `A2`): letters and digits only.
fn plain_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric())
}
