// SPDX-License-Identifier: MIT
//! AI assistant content (mitcad#5776): what of a design's and its
//! project's own text an AI assistant may read, and the user's local
//! approvals that decide it.
//!
//! A design and its project carry text written by people (or agents) the
//! user may not trust: the project's and the design's instructions for AI
//! assistants, and the comments with their replies, resolutions and
//! images. Any of it can hold an indirect prompt injection. So none of it
//! reaches an assistant (MCP, the integrated chat) until the user approved
//! that exact content on this computer:
//!
//! - An **item** is one piece of content: the project's instructions
//!   (`instructions` of a project source), the design's instructions
//!   (`instructions` of a design source), a comment's text with its images
//!   (`comment:C1`), its resolution (`resolution:C1`) or one reply with its
//!   images (`reply:C1/2`). Its **digest** is the SHA-256 of its content
//!   ([`item_digest`]): text, author and each image's name and SHA-256. A
//!   change of any of them is new content.
//! - A **source** is where the content is on this computer
//!   ([`design_source`], [`project_source`]): the design's file or the
//!   project's folder, never an id the file itself names, so that no
//!   approval travels with a copy, a download or a publication.
//! - An **approval** ([`Approval`]) binds a source, an item and its digest;
//!   it is kept in the user's own store ([`ApprovalStore`], a file in the
//!   user's configuration folder, [`default_store_path`]), never in the
//!   design or the project. Only the application's review (a person) adds
//!   one; MCP has no tool or command that does. Changed content, an agent's
//!   edit that keeps the author, a synchronized change, a new reply or
//!   image: each has a digest no approval names, so it waits for review.
//!   Where the application's window is not at hand, `mitcad-cli ai-content`
//!   lists, approves and revokes at a terminal (`crate::agent_content_cli`,
//!   mitcad#6100), a person's choice too.
//!   A geometry edit changes no item, so approvals stay.
//! - A document's instruction scopes can be **disabled** ("Open Without AI
//!   Instructions"): kept out of chat and MCP whatever was approved, until
//!   the user enables them again in the review.
//!
//! [`Disclosure`] is what the application gives MCP of one open document:
//! its sources, the instructions' texts, the approvals of its sources and
//! the disabled scopes. MCP checks every answer that carries such content
//! against it at delivery ([`filter_comments`], [`attachment_allowed`],
//! [`instructions_answer`], [`design_instructions_answer`]): an item not
//! approved shows its status only (`pending`, `disabled`, `none`), never
//! its text, author, file names or images.
//!
//! Approval is permission to read, nothing more: it grants no tool, no
//! folder, no setting and no authority to act (`docs/mcp.md`, "AI
//! assistant content").

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

/// The live resource of the instructions that apply to the design a
/// connection uses: the project's and the design's, each scope apart, as
/// `model_query {"query": "agent_instructions"}` answers.
pub const PROJECT_INSTRUCTIONS_URI: &str = "mitcad://project/instructions";

/// The project's scope of instructions.
pub const SCOPE_PROJECT: &str = "project";
/// The design's scope of instructions.
pub const SCOPE_DESIGN: &str = "design";

/// The item of a scope's instructions within its source.
pub const INSTRUCTIONS_ITEM: &str = "instructions";

/// The store's file name in the user's configuration folder.
pub const STORE_FILE: &str = "agent-approvals.json";

/// The store's format.
const STORE_FORMAT: &str = "mitcad-agent-approvals";

/// The prefix of a design that has no file yet: its approvals live only as
/// long as the application runs (`ApprovalStore::save` leaves them out).
pub const UNSAVED_PREFIX: &str = "unsaved:";

/// The source of a design: its file, as this computer finds it (the
/// canonical path where it exists), or `unsaved:<key>` for a design
/// without a file, `key` unique to the running application (never a
/// document handle another run would give again).
pub fn design_source(path: Option<&Path>, unsaved_key: &str) -> String {
    match path {
        Some(path) => {
            let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
            format!("design:{}", path.to_string_lossy())
        }
        None => format!("{UNSAVED_PREFIX}{unsaved_key}"),
    }
}

/// The source of a project: its folder on this computer.
pub fn project_source(root: &Path) -> String {
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    format!("project:{}", root.to_string_lossy())
}

/// The store's default place: `MITCAD_AGENT_APPROVALS` when set, else
/// [`STORE_FILE`] in MitCad's folder of the user's configuration
/// (`%APPDATA%\MitCad` on Windows, `~/Library/Application Support/MitCad`
/// on macOS, `$XDG_CONFIG_HOME/MitCad` or `~/.config/MitCad` elsewhere).
/// None when no such folder is known: then nothing is approved.
pub fn default_store_path() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    if let Some(path) = var("MITCAD_AGENT_APPROVALS") {
        return Some(PathBuf::from(path));
    }
    let folder = if cfg!(windows) {
        var("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| var("HOME").map(|home| PathBuf::from(home).join(".config")))
    }?;
    Some(folder.join("MitCad").join(STORE_FILE))
}

/// The SHA-256 of `bytes`, hex.
fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// An item's digest: the SHA-256 of its content written in one fixed form
/// (`kind`, then each field as JSON in the order given), so that the same
/// content always has the same digest and any change another.
pub fn item_digest(kind: &str, fields: &[(&str, &Value)]) -> String {
    let mut text = String::from(kind);
    for (name, value) in fields {
        text.push('\n');
        text.push_str(name);
        text.push('=');
        text.push_str(&canonical(value));
    }
    sha256_hex(text.as_bytes())
}

/// JSON with object keys in order, whatever order the value keeps.
fn canonical(value: &Value) -> String {
    match value {
        Value::Object(fields) => {
            let sorted: BTreeMap<&String, String> = fields
                .iter()
                .map(|(key, value)| (key, canonical(value)))
                .collect();
            let parts: Vec<String> = sorted
                .into_iter()
                .map(|(key, value)| format!("{}:{value}", Value::String(key.clone())))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", parts.join(","))
        }
        other => other.to_string(),
    }
}

/// The digest of a scope's instructions.
pub fn instructions_digest(text: &str) -> String {
    item_digest("instructions", &[("text", &json!(text))])
}

/// Images as their content's part: each one's id, name and SHA-256, in
/// their order.
fn images_of(entry: &Value) -> Value {
    let images: Vec<Value> = entry["attachments"]
        .as_array()
        .map(|images| {
            images
                .iter()
                .map(|image| json!({"id": image["id"], "name": image["name"], "sha256": image["sha256"]}))
                .collect()
        })
        .unwrap_or_default();
    Value::Array(images)
}

/// A piece of a comment the user may approve, as the `comments` query
/// lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct CommentItem {
    /// `comment:C1`, `resolution:C1` or `reply:C1/2`.
    pub item: String,
    /// `comment`, `resolution` or `reply`.
    pub kind: &'static str,
    /// The comment's id (`C1`).
    pub comment: String,
    /// The reply's number, from 1.
    pub reply: Option<usize>,
    pub text: String,
    pub author: String,
    /// The images' `{"id", "name", "sha256"}`.
    pub images: Vec<Value>,
    pub digest: String,
}

/// Every piece of the comments a `comments` answer lists: each comment's
/// text with its images, its resolution where it has one, and each reply.
pub fn comment_items(answer: &Value) -> Vec<CommentItem> {
    let mut items = Vec::new();
    for comment in answer["comments"].as_array().into_iter().flatten() {
        let Some(id) = comment["id"].as_str() else {
            continue;
        };
        let images = images_of(comment);
        items.push(CommentItem {
            item: format!("comment:{id}"),
            kind: "comment",
            comment: id.to_owned(),
            reply: None,
            text: comment["text"].as_str().unwrap_or("").to_owned(),
            author: comment["author"].as_str().unwrap_or("").to_owned(),
            images: images.as_array().cloned().unwrap_or_default(),
            digest: item_digest(
                "comment",
                &[
                    ("text", &comment["text"]),
                    ("author", &comment["author"]),
                    ("images", &images),
                ],
            ),
        });
        if let Some(resolution) = comment["resolution"].as_str() {
            let by = comment.get("addressed_by").cloned().unwrap_or(Value::Null);
            items.push(CommentItem {
                item: format!("resolution:{id}"),
                kind: "resolution",
                comment: id.to_owned(),
                reply: None,
                text: resolution.to_owned(),
                author: by.as_str().unwrap_or("").to_owned(),
                images: Vec::new(),
                digest: item_digest(
                    "resolution",
                    &[("text", &json!(resolution)), ("author", &by)],
                ),
            });
        }
        for (i, reply) in comment["replies"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let images = images_of(reply);
            items.push(CommentItem {
                item: format!("reply:{id}/{}", i + 1),
                kind: "reply",
                comment: id.to_owned(),
                reply: Some(i + 1),
                text: reply["text"].as_str().unwrap_or("").to_owned(),
                author: reply["author"].as_str().unwrap_or("").to_owned(),
                images: images.as_array().cloned().unwrap_or_default(),
                digest: item_digest(
                    "reply",
                    &[
                        ("text", &reply["text"]),
                        ("author", &reply["author"]),
                        ("images", &images),
                    ],
                ),
            });
        }
    }
    items
}

/// One approval: the user read this content of this source and allowed AI
/// assistants to read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    pub source: String,
    pub item: String,
    pub digest: String,
    /// The text approved, so that the review can show what changed since.
    pub text: String,
    /// When, RFC 3339 UTC.
    pub approved: String,
}

impl Approval {
    fn to_json(&self) -> Value {
        json!({
            "source": self.source,
            "item": self.item,
            "sha256": self.digest,
            "text": self.text,
            "approved": self.approved,
        })
    }

    fn from_json(value: &Value) -> Option<Self> {
        let text = |name: &str| value[name].as_str().map(str::to_owned);
        Some(Self {
            source: text("source")?,
            item: text("item")?,
            digest: text("sha256")?,
            text: text("text").unwrap_or_default(),
            approved: text("approved").unwrap_or_default(),
        })
    }
}

/// The user's approvals on this computer, and the documents whose
/// instructions are disabled. Each source keeps at most one approval per
/// item: approving new content replaces the old.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApprovalStore {
    approvals: Vec<Approval>,
    /// Design source → the instruction scopes disabled for that document;
    /// a project source's scopes hold for every document of the project (as
    /// a MitCad Cloud project opened without AI instructions was kept before
    /// mitcad#6100; now each design has its own entry).
    disabled: BTreeMap<String, BTreeSet<String>>,
}

impl ApprovalStore {
    /// The store in `path`: empty when the file does not exist. A file
    /// that cannot be read or understood is an error; the caller then
    /// treats nothing as approved.
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(format!("the approvals could not be read: {error}")),
        };
        let value: Value = serde_json::from_slice(&bytes)
            .map_err(|_| "the approvals file is damaged".to_owned())?;
        if value["format"] != STORE_FORMAT {
            return Err("the approvals file is of another format".to_owned());
        }
        let mut store = Self::default();
        for approval in value["approvals"].as_array().into_iter().flatten() {
            if let Some(approval) = Approval::from_json(approval) {
                store.put(approval);
            }
        }
        if let Some(disabled) = value["disabled"].as_object() {
            for (source, scopes) in disabled {
                let scopes: BTreeSet<String> = scopes
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter(|scope| *scope == SCOPE_PROJECT || *scope == SCOPE_DESIGN)
                    .map(str::to_owned)
                    .collect();
                if !scopes.is_empty() {
                    store.disabled.insert(source.clone(), scopes);
                }
            }
        }
        Ok(store)
    }

    /// Writes the store to `path` (its folder made when missing), by a
    /// temporary file renamed over it. Approvals of designs without a file
    /// are left out.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let approvals: Vec<Value> = self
            .approvals
            .iter()
            .filter(|approval| !approval.source.starts_with(UNSAVED_PREFIX))
            .map(Approval::to_json)
            .collect();
        let disabled: Map<String, Value> = self
            .disabled
            .iter()
            .filter(|(source, _)| !source.starts_with(UNSAVED_PREFIX))
            .map(|(source, scopes)| (source.clone(), json!(scopes)))
            .collect();
        let value = json!({
            "format": STORE_FORMAT,
            "version": 1,
            "approvals": approvals,
            "disabled": disabled,
        });
        let mut text = serde_json::to_string_pretty(&value).expect("serializable");
        text.push('\n');
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)
                .map_err(|error| format!("the approvals could not be saved: {error}"))?;
        }
        let temporary = path.with_extension("json.part");
        fs::write(&temporary, text.as_bytes())
            .and_then(|()| fs::rename(&temporary, path))
            .map_err(|error| format!("the approvals could not be saved: {error}"))
    }

    fn put(&mut self, approval: Approval) {
        self.approvals
            .retain(|old| !(old.source == approval.source && old.item == approval.item));
        self.approvals.push(approval);
    }

    /// Approves `item` of `source` with this content (`digest`, and the
    /// `text` the review showed). Returns whether anything changed.
    pub fn approve(&mut self, source: &str, item: &str, digest: &str, text: &str) -> bool {
        if self.approvals.iter().any(|old| {
            old.source == source && old.item == item && old.digest == digest && old.text == text
        }) {
            return false;
        }
        self.put(Approval {
            source: source.to_owned(),
            item: item.to_owned(),
            digest: digest.to_owned(),
            text: text.to_owned(),
            approved: now(),
        });
        true
    }

    /// Revokes the approval of `item` of `source`, or of every item of it
    /// when `item` is None. Returns how many were revoked.
    pub fn revoke(&mut self, source: &str, item: Option<&str>) -> usize {
        let before = self.approvals.len();
        self.approvals
            .retain(|old| !(old.source == source && item.is_none_or(|item| old.item == item)));
        before - self.approvals.len()
    }

    /// Moves the approvals and the disabled scopes of `from` to `to`: a
    /// design without a file saved to one (its first save, where the user
    /// approved while writing). Returns whether anything moved.
    pub fn rename_source(&mut self, from: &str, to: &str) -> bool {
        if from == to {
            return false;
        }
        let mut moved = false;
        let taken: Vec<Approval> = self
            .approvals
            .iter()
            .filter(|old| old.source == from)
            .cloned()
            .collect();
        for mut approval in taken {
            approval.source = to.to_owned();
            self.put(approval);
            moved = true;
        }
        self.approvals.retain(|old| old.source != from);
        if let Some(scopes) = self.disabled.remove(from) {
            self.disabled.insert(to.to_owned(), scopes);
            moved = true;
        }
        moved
    }

    /// Disables (`on`) or enables an instruction scope for the document of
    /// `design_source`, or for every document of a project when it is a
    /// project's source ([`project_source`]). Returns whether it changed.
    pub fn set_disabled(&mut self, design_source: &str, scope: &str, on: bool) -> bool {
        if scope != SCOPE_PROJECT && scope != SCOPE_DESIGN {
            return false;
        }
        if on {
            self.disabled
                .entry(design_source.to_owned())
                .or_default()
                .insert(scope.to_owned())
        } else {
            let Some(scopes) = self.disabled.get_mut(design_source) else {
                return false;
            };
            let changed = scopes.remove(scope);
            if scopes.is_empty() {
                self.disabled.remove(design_source);
            }
            changed
        }
    }

    /// Open Without AI Instructions: the project's and the design's scope
    /// disabled for each of `designs` (design sources), other designs of
    /// their project as they were (mitcad#6100). Returns whether anything
    /// changed.
    pub fn disable_instructions(&mut self, designs: &[String]) -> bool {
        let mut changed = false;
        for design in designs {
            for scope in [SCOPE_PROJECT, SCOPE_DESIGN] {
                changed |= self.set_disabled(design, scope, true);
            }
        }
        changed
    }

    /// The approvals of `source`.
    pub fn approvals_of<'a>(&'a self, source: &'a str) -> impl Iterator<Item = &'a Approval> {
        self.approvals.iter().filter(move |a| a.source == source)
    }

    /// The scopes disabled for the document of `design_source`.
    pub fn disabled_of(&self, design_source: &str) -> BTreeSet<String> {
        self.disabled
            .get(design_source)
            .cloned()
            .unwrap_or_default()
    }

    /// Only the entries of designs without a file: what lives in memory
    /// alone, kept when the file is read again.
    pub fn unsaved_only(&self) -> ApprovalStore {
        ApprovalStore {
            approvals: self
                .approvals
                .iter()
                .filter(|approval| approval.source.starts_with(UNSAVED_PREFIX))
                .cloned()
                .collect(),
            disabled: self
                .disabled
                .iter()
                .filter(|(source, _)| source.starts_with(UNSAVED_PREFIX))
                .map(|(source, scopes)| (source.clone(), scopes.clone()))
                .collect(),
        }
    }

    /// Takes in what another copy of the store (the file another MitCad
    /// wrote meanwhile) has that this one lacks, this one's own entries
    /// winning.
    pub fn merge_from(&mut self, other: &ApprovalStore) {
        for approval in &other.approvals {
            if !self
                .approvals
                .iter()
                .any(|own| own.source == approval.source && own.item == approval.item)
            {
                self.approvals.push(approval.clone());
            }
        }
        for (source, scopes) in &other.disabled {
            self.disabled
                .entry(source.clone())
                .or_insert_with(|| scopes.clone());
        }
    }
}

/// Now, RFC 3339 UTC in whole seconds.
fn now() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    mitcad_model::file::utc_text(seconds)
}

/// What MCP knows of one open document's AI assistant content: its
/// sources, the instructions' texts and the user's approvals of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Disclosure {
    /// The document's handle (`D1`).
    pub document: String,
    pub design_source: String,
    /// None: the design is in no project.
    pub project_source: Option<String>,
    /// The project's instructions; empty when none.
    pub project_instructions: String,
    /// The design's instructions; empty when none.
    pub design_instructions: String,
    /// (source, item) → the digest approved.
    pub approved: BTreeMap<(String, String), String>,
    /// The instruction scopes disabled for this document.
    pub disabled: BTreeSet<String>,
}

impl Disclosure {
    /// The disclosure of a document from the store.
    pub fn from_store(
        store: &ApprovalStore,
        document: &str,
        design_source: &str,
        project_source: Option<&str>,
        project_instructions: &str,
        design_instructions: &str,
    ) -> Self {
        let mut approved = BTreeMap::new();
        for source in std::iter::once(design_source).chain(project_source) {
            for approval in store.approvals_of(source) {
                approved.insert(
                    (approval.source.clone(), approval.item.clone()),
                    approval.digest.clone(),
                );
            }
        }
        Self {
            document: document.to_owned(),
            design_source: design_source.to_owned(),
            project_source: project_source.map(str::to_owned),
            project_instructions: project_instructions.to_owned(),
            design_instructions: design_instructions.to_owned(),
            approved,
            // The document's own, and its project's for all its documents.
            disabled: std::iter::once(design_source)
                .chain(project_source)
                .flat_map(|source| store.disabled_of(source))
                .collect(),
        }
    }

    /// `{"document", "design_source", "project_source", "project_instructions",
    /// "design_instructions", "approved": [{"source", "item", "sha256"}],
    /// "disabled": [scope]}`: the form the application gives.
    pub fn to_json(&self) -> Value {
        let approved: Vec<Value> = self
            .approved
            .iter()
            .map(|((source, item), digest)| json!({"source": source, "item": item, "sha256": digest}))
            .collect();
        json!({
            "document": self.document,
            "design_source": self.design_source,
            "project_source": self.project_source,
            "project_instructions": self.project_instructions,
            "design_instructions": self.design_instructions,
            "approved": approved,
            "disabled": self.disabled,
        })
    }

    /// Reads [`Disclosure::to_json`]'s form.
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let text = |name: &str| -> Result<String, String> {
            match &value[name] {
                Value::Null => Ok(String::new()),
                Value::String(text) => Ok(text.clone()),
                _ => Err(format!("{name} must be text")),
            }
        };
        let document = text("document")?;
        if document.is_empty() {
            return Err("a disclosure needs its document".to_owned());
        }
        let design_source = text("design_source")?;
        if design_source.is_empty() {
            return Err("a disclosure needs its design's source".to_owned());
        }
        let project_source = Some(text("project_source")?).filter(|s| !s.is_empty());
        let mut approved = BTreeMap::new();
        for entry in value["approved"].as_array().into_iter().flatten() {
            let (Some(source), Some(item), Some(digest)) = (
                entry["source"].as_str(),
                entry["item"].as_str(),
                entry["sha256"].as_str(),
            ) else {
                return Err("an approval needs source, item and sha256".to_owned());
            };
            approved.insert((source.to_owned(), item.to_owned()), digest.to_owned());
        }
        let disabled = value["disabled"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|scope| *scope == SCOPE_PROJECT || *scope == SCOPE_DESIGN)
            .map(str::to_owned)
            .collect();
        Ok(Self {
            document,
            design_source,
            project_source,
            project_instructions: text("project_instructions")?,
            design_instructions: text("design_instructions")?,
            approved,
            disabled,
        })
    }

    /// Whether `item` of `source` is approved with exactly this digest.
    pub fn is_approved(&self, source: &str, item: &str, digest: &str) -> bool {
        self.approved
            .get(&(source.to_owned(), item.to_owned()))
            .is_some_and(|approved| approved == digest)
    }

    /// Whether `item` of `source` was approved with other content.
    fn changed_since(&self, source: &str, item: &str, digest: &str) -> bool {
        self.approved
            .get(&(source.to_owned(), item.to_owned()))
            .is_some_and(|approved| approved != digest)
    }

    /// A scope's answer: `{"status": "none" | "approved" | "pending" |
    /// "disabled"}`, with `text` when approved and `changed` when pending
    /// after an earlier approval.
    fn scope(&self, scope: &str) -> Value {
        let (source, text) = match scope {
            SCOPE_PROJECT => match &self.project_source {
                Some(source) => (source.as_str(), self.project_instructions.as_str()),
                None => return json!({"status": "none", "project": false}),
            },
            _ => (
                self.design_source.as_str(),
                self.design_instructions.as_str(),
            ),
        };
        if text.is_empty() {
            return json!({"status": "none"});
        }
        if self.disabled.contains(scope) {
            return json!({"status": "disabled"});
        }
        let digest = instructions_digest(text);
        if self.is_approved(source, INSTRUCTIONS_ITEM, &digest) {
            json!({"status": "approved", "text": text})
        } else if self.changed_since(source, INSTRUCTIONS_ITEM, &digest) {
            json!({"status": "pending", "changed": true})
        } else {
            json!({"status": "pending"})
        }
    }

    /// Whether a comments answer's piece is approved.
    fn comment_item_approved(&self, item: &CommentItem) -> bool {
        self.is_approved(&self.design_source, &item.item, &item.digest)
    }
}

/// The `agent_instructions` answer, also `mitcad://project/instructions`:
/// `{"document", "project": {...}, "design": {...}}`, each scope's status
/// and, approved, its text. Without a disclosure (the application gave
/// none, or no store): every scope withheld.
pub fn instructions_answer(disclosure: Option<&Disclosure>, document: &str) -> Value {
    match disclosure {
        Some(disclosure) => json!({
            "document": disclosure.document,
            "project": disclosure.scope(SCOPE_PROJECT),
            "design": disclosure.scope(SCOPE_DESIGN),
        }),
        None => json!({
            "document": document,
            "project": {"status": "unavailable"},
            "design": {"status": "unavailable"},
        }),
    }
}

/// The `design_instructions` query's answer as MCP gives it: the text only
/// when approved, otherwise its status.
pub fn design_instructions_answer(disclosure: Option<&Disclosure>) -> Value {
    match disclosure {
        Some(disclosure) => disclosure.scope(SCOPE_DESIGN),
        None => json!({"status": "unavailable"}),
    }
}

/// The fields of a comment, a resolution or a reply that carry its
/// content: left out while it is not approved.
const COMMENT_CONTENT: [&str; 3] = ["text", "author", "attachments"];

/// A `comments` answer as an assistant may read it: each comment's text,
/// author and images only when approved, its resolution and each reply
/// likewise; what is not approved keeps its id, status, target and place
/// and says `"content": "pending"` (`"changed": true` when approved before
/// with other content). `withheld` counts the pieces left out. Without a
/// disclosure every piece is withheld.
pub fn filter_comments(answer: &Value, disclosure: Option<&Disclosure>) -> Value {
    let mut out = answer.clone();
    let items = comment_items(answer);
    let approved = |item: &CommentItem| disclosure.is_some_and(|d| d.comment_item_approved(item));
    let changed = |item: &CommentItem| {
        disclosure.is_some_and(|d| d.changed_since(&d.design_source, &item.item, &item.digest))
    };
    let mut withheld = 0u64;
    let Some(comments) = out.get_mut("comments").and_then(Value::as_array_mut) else {
        return out;
    };
    for comment in comments {
        let Some(id) = comment["id"].as_str().map(str::to_owned) else {
            continue;
        };
        for item in items.iter().filter(|item| item.comment == id) {
            if approved(item) {
                continue;
            }
            withheld += 1;
            let mark = |entry: &mut Value| {
                if let Some(fields) = entry.as_object_mut() {
                    for field in COMMENT_CONTENT {
                        fields.remove(field);
                    }
                    fields.insert("content".to_owned(), json!("pending"));
                    if changed(item) {
                        fields.insert("changed".to_owned(), json!(true));
                    }
                }
            };
            match item.kind {
                "comment" => mark(comment),
                "resolution" => {
                    if let Some(fields) = comment.as_object_mut() {
                        fields.insert("resolution".to_owned(), Value::Null);
                        fields.remove("addressed_by");
                        fields.insert("resolution_content".to_owned(), json!("pending"));
                    }
                }
                _ => {
                    let n = item.reply.unwrap_or(0);
                    if let Some(reply) = comment["replies"]
                        .as_array_mut()
                        .and_then(|replies| replies.get_mut(n.wrapping_sub(1)))
                    {
                        mark(reply);
                    }
                }
            }
        }
    }
    out["withheld"] = json!(withheld);
    out
}

/// Whether the image `attachment` (`A2`) of comment `comment` may be read:
/// the comment's or the reply's content it belongs to is approved, as the
/// `comments` answer `comments` lists it. An image the answer does not
/// list is never allowed.
pub fn attachment_allowed(
    comments: Option<&Value>,
    comment: &str,
    attachment: &str,
    disclosure: Option<&Disclosure>,
) -> bool {
    let (Some(comments), Some(disclosure)) = (comments, disclosure) else {
        return false;
    };
    let attachment = attachment.trim();
    comment_items(comments).iter().any(|item| {
        item.comment == comment.trim()
            && item.images.iter().any(|image| image["id"] == attachment)
            && disclosure.comment_item_approved(item)
    })
}

/// The refusal of an image that is not approved.
pub const ATTACHMENT_WITHHELD: &str = "This image is withheld: the user has not approved sharing it with AI assistants on this computer. Ask the user to review it in MitCad (Review Content) if it is needed.";

/// How many pieces of each kind wait for review in a document: the
/// instructions of each scope (none when disabled or empty), comments,
/// replies, resolutions and images. `{"project_instructions",
/// "design_instructions", "comments", "replies", "resolutions", "images",
/// "total"}`.
pub fn pending_counts(disclosure: &Disclosure, comments: Option<&Value>) -> Value {
    let mut counts: BTreeMap<&str, u64> = BTreeMap::new();
    for scope in [SCOPE_PROJECT, SCOPE_DESIGN] {
        let pending = disclosure.scope(scope)["status"] == "pending";
        counts.insert(
            if scope == SCOPE_PROJECT {
                "project_instructions"
            } else {
                "design_instructions"
            },
            u64::from(pending),
        );
    }
    for kind in ["comments", "replies", "resolutions", "images"] {
        counts.insert(kind, 0);
    }
    if let Some(comments) = comments {
        for item in comment_items(comments) {
            if disclosure.comment_item_approved(&item) {
                continue;
            }
            let kind = match item.kind {
                "comment" => "comments",
                "reply" => "replies",
                _ => "resolutions",
            };
            *counts.entry(kind).or_default() += 1;
            *counts.entry("images").or_default() += item.images.len() as u64;
        }
    }
    let total: u64 = counts
        .iter()
        .filter(|(kind, _)| **kind != "images")
        .map(|(_, n)| n)
        .sum();
    let mut value = json!(counts);
    value["total"] = json!(total);
    value
}

/// Every piece of a document's content for the review: `[{"source",
/// "scope", "item", "kind", "sha256", "text", "author", "images",
/// "comment", "reply", "status", "approved_text"}]`; `status` is
/// `approved`, `pending`, `changed` (pending, approved before with other
/// content: `approved_text` is the text approved then) or `disabled`.
pub fn review_items(
    disclosure: &Disclosure,
    comments: Option<&Value>,
    store: &ApprovalStore,
) -> Value {
    let mut items = Vec::new();
    let approved_text = |source: &str, item: &str| {
        store
            .approvals_of(source)
            .find(|approval| approval.item == item)
            .map(|approval| approval.text.clone())
    };
    for scope in [SCOPE_PROJECT, SCOPE_DESIGN] {
        let (source, text) = match scope {
            SCOPE_PROJECT => match &disclosure.project_source {
                Some(source) => (source.clone(), disclosure.project_instructions.clone()),
                None => continue,
            },
            _ => (
                disclosure.design_source.clone(),
                disclosure.design_instructions.clone(),
            ),
        };
        if text.is_empty() {
            continue;
        }
        let digest = instructions_digest(&text);
        let status = if disclosure.disabled.contains(scope) {
            "disabled"
        } else if disclosure.is_approved(&source, INSTRUCTIONS_ITEM, &digest) {
            "approved"
        } else if disclosure.changed_since(&source, INSTRUCTIONS_ITEM, &digest) {
            "changed"
        } else {
            "pending"
        };
        items.push(json!({
            "source": source,
            "scope": scope,
            "item": INSTRUCTIONS_ITEM,
            "kind": format!("{scope}_instructions"),
            "sha256": digest,
            "text": text,
            "status": status,
            "approved_text": approved_text(&source, INSTRUCTIONS_ITEM),
        }));
    }
    if let Some(comments) = comments {
        for item in comment_items(comments) {
            let status = if disclosure.comment_item_approved(&item) {
                "approved"
            } else if disclosure.changed_since(&disclosure.design_source, &item.item, &item.digest)
            {
                "changed"
            } else {
                "pending"
            };
            items.push(json!({
                "source": disclosure.design_source,
                "scope": SCOPE_DESIGN,
                "item": item.item,
                "kind": item.kind,
                "sha256": item.digest,
                "text": item.text,
                "author": item.author,
                "images": item.images,
                "comment": item.comment,
                "reply": item.reply,
                "status": status,
                "approved_text": approved_text(&disclosure.design_source, &item.item),
            }));
        }
    }
    Value::Array(items)
}

/// Whether a `model_query` call asks `query`.
pub(crate) fn asks_query(name: &str, arguments: &Value, query: &str) -> bool {
    name == "model_query"
        && arguments.pointer("/query/query").and_then(Value::as_str) == Some(query)
}

/// The queries whose answers carry content an assistant may read only
/// when approved: MCP filters them at delivery.
pub(crate) const GUARDED_QUERIES: [&str; 4] = [
    "comments",
    "comment_attachment",
    "design_instructions",
    "agent_instructions",
];

/// A guarded query's tool result (`{"document", "result"}`) as the
/// assistant may read it: Err with the refusal for an image not approved.
/// `comments` is the document's whole `comments` answer when known (for
/// the images).
pub(crate) fn disclose_result(
    arguments: &Value,
    mut value: Value,
    disclosure: Option<&Disclosure>,
    comments: Option<&Value>,
) -> Result<Value, Value> {
    let query = arguments
        .pointer("/query/query")
        .and_then(Value::as_str)
        .unwrap_or("");
    let document = value["document"]
        .as_str()
        .or_else(|| arguments["document"].as_str())
        .unwrap_or("")
        .to_owned();
    match query {
        "comments" => {
            let filtered = filter_comments(&value["result"], disclosure);
            value["result"] = filtered;
        }
        "design_instructions" => value["result"] = design_instructions_answer(disclosure),
        "agent_instructions" => value["result"] = instructions_answer(disclosure, &document),
        "comment_attachment" => {
            let comment = value["result"]["comment"]
                .as_str()
                .or_else(|| arguments.pointer("/query/comment").and_then(Value::as_str))
                .unwrap_or("")
                .to_owned();
            let id = arguments
                .pointer("/query/id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if !attachment_allowed(comments, &comment, &id, disclosure) {
                return Err(json!({"document": document, "error": ATTACHMENT_WITHHELD}));
            }
        }
        _ => {}
    }
    Ok(value)
}
