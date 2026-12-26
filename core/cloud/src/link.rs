// SPDX-License-Identifier: MIT
//! MitCad links (mitcad#2403): `mitcad://` links that a web page (the
//! Community's **Open in MitCad**) hands to the app through the operating
//! system, read by a strict parser before anything is fetched.
//!
//! A link only ever names ids. The app fetches from its own configured
//! MitCad Cloud service, with the signed-in account's rights; a link never
//! names a host, a path of the service, a file name or a command, and
//! nothing of it reaches a URL other than the service's API paths built
//! from the ids (each checked as one path segment by [`segment`]).
//!
//! The forms ([`FORMS`]), each `mitcad://<family>/<action>?<parameters>`:
//!
//! - `mitcad://cloud/open?project=<id>[&file=<id>[&version=<n>]]`: a
//!   project of MitCad Cloud, a design in it, a version of that design.
//! - `mitcad://cloud/tutorial?publication=<id>[&lesson=<id>]` (mitcad#2401):
//!   a tutorial course published in MitCad Cloud (mitcad-cloud#60) and a
//!   lesson of it (a tutorial's id, [`is_lesson`]); the course is installed
//!   from the service's package and the lesson started
//!   ([`crate::tutorial`]).
//! - `mitcad://library/insert?library=<id>&version=<v>&component=<id>[&row=<name>][&copy=1]`
//!   (mitcad#6182): a component of the Community library at a version, for
//!   Insert from Library, with the row of its size table and as a copy
//!   ([`crate::libraries`]). Only `row`, a name people wrote, may be
//!   percent-encoded, as the web page's form encoding writes it
//!   ([`row_name`]).
//!
//! The `cloud` forms take `&handoff=<id>` too (mitcad#2460): the one-off id the
//! "Opening … in MitCad" web page got from the service, 22 base64url
//! characters ([`is_handoff`]); MitCad reports to it what became of the
//! link (`link_handoff`, [`HANDOFF_STATES`]), so that the page can go back
//! to the project's page. It names nothing the app fetches.
//!
//! Anything else is refused ([`Refusal`]): another scheme, family or
//! path, a user name, password or port (`@`, `:`), a fragment, an
//! unknown, repeated or empty parameter, percent-encoding (but in a
//! component's `row`), a character outside printable ASCII, an id not in the service's id form (a UUID,
//! [`is_id`]), a version that is not a positive number, a version without
//! a design, a lesson not in a tutorial's id form, a hand-over id not of
//! 22 base64url characters, a library, version or component not in the
//! Community library's form, a `copy` other than 1, a link longer than
//! [`MAX_LINK`] bytes ([`MAX_LIBRARY_LINK`] for a component's, whose row's
//! name takes room when encoded). A new form is one more row of [`FORMS`] and one
//! more [`Link`] variant.
//!
//! The JSON commands (`core/model-api/src/reference/documents.md`, "MitCad Cloud:
//! links"): `link_parse` (no network), `link_target` (what the link opens
//! and its title and author, read from the service before the app asks),
//! `link_file` (no network: a design of a working copy by its file id) and
//! `link_version` (a version of a design written as a project folder of
//! its own) and `link_handoff` (what became of a link with a hand-over id,
//! reported to the service without a sign-in).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mitcad_model::file::{PROJECT_MARKER, write_atomically};
use mitcad_vcs::remote::Control;
use serde_json::{Value, json};

use crate::community;
use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Api, Service, client, failure, network, segment};
use crate::libraries;
use crate::session;
use crate::types::{ResourceKind, Role, Version};
use crate::workcopy::{WorkingCopy, sha256_hex};

/// The scheme of MitCad links.
pub const SCHEME: &str = "mitcad";
/// The longest link read, in bytes (the longest valid one is about 160).
pub const MAX_LINK: usize = 512;
/// The longest link to a library's component read, in bytes: a row's name
/// is up to [`MAX_ROW`] characters, each up to twelve bytes when encoded
/// (the longest valid link is about 1720). Below what a later start hands
/// over (`kMaxForwardedBytes`, app/cloud/CloudLinkData.hpp).
pub const MAX_LIBRARY_LINK: usize = 2000;
/// The longest name of a size table's row, in characters (the service's).
pub const MAX_ROW: usize = 120;
/// The highest version number a link may name.
pub const MAX_VERSION: u64 = 999_999_999;
/// How many folders above a design are followed to find its project.
const MAX_DEPTH: usize = 32;
/// How many pages of a design's versions are read to find one.
const MAX_VERSION_PAGES: usize = 50;
/// The length of a hand-over id: 16 bytes in base64url without padding.
pub const HANDOFF_LENGTH: usize = 22;
/// What MitCad reports of a link with a hand-over id (mitcad#2460):
/// `received` when it starts reading the link, `opened` when the project,
/// copy or lesson opened, `cancelled` when the user answered Cancel,
/// `failed` when it could not open (an error shown).
pub const HANDOFF_STATES: &[&str] = &["received", "opened", "cancelled", "failed"];
/// How long a report waits for the service: it is never retried, and a
/// link does not wait long for it.
const HANDOFF_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// What a parameter holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    /// An id of the service ([`is_id`]).
    Id,
    /// A positive number up to [`MAX_VERSION`].
    Number,
    /// A lesson of a tutorial course: a tutorial's id ([`is_lesson`]).
    Lesson,
    /// The web page's one-off hand-over id ([`is_handoff`], mitcad#2460).
    Handoff,
    /// A library of the Community library
    /// ([`crate::libraries::is_library`], mitcad#6182).
    Library,
    /// A library's version ([`crate::libraries::is_version`]).
    LibraryVersion,
    /// A library's component ([`crate::libraries::is_component`]).
    Component,
    /// The name of a size table's row, form-encoded ([`row_name`]).
    Row,
    /// `1` alone: the parameter is there or not.
    One,
}

impl Holds {
    /// Whether `value`, as written in the link, is such a value.
    fn takes(self, value: &str) -> bool {
        match self {
            Holds::Id => is_id(value),
            Holds::Number => number(value).is_some(),
            Holds::Lesson => is_lesson(value),
            Holds::Handoff => is_handoff(value),
            Holds::Library => libraries::is_library(value),
            Holds::LibraryVersion => libraries::is_version(value),
            Holds::Component => libraries::is_component(value),
            Holds::Row => row_name(value).is_some(),
            Holds::One => value == "1",
        }
    }

    /// The code of a refused value.
    fn refusal(self) -> &'static str {
        match self {
            Holds::Id => "id",
            Holds::Number | Holds::LibraryVersion => "version",
            Holds::Lesson => "lesson",
            Holds::Handoff => "handoff",
            Holds::Library => "library",
            Holds::Component => "component",
            Holds::Row => "row",
            Holds::One => "copy",
        }
    }
}

/// A parameter of a form.
#[derive(Debug, Clone, Copy)]
pub struct Parameter {
    pub name: &'static str,
    pub value: Holds,
    pub required: bool,
}

/// A form of link: `mitcad://<family>/<action>` and its parameters.
#[derive(Debug, Clone, Copy)]
pub struct Form {
    pub family: &'static str,
    pub action: &'static str,
    pub parameters: &'static [Parameter],
}

impl Form {
    /// `cloud/open`, the logs' name of the form.
    pub fn name(&self) -> String {
        format!("{}/{}", self.family, self.action)
    }
}

/// Every form the app opens.
pub const FORMS: &[Form] = &[
    Form {
        family: "cloud",
        action: "open",
        parameters: &[
            Parameter {
                name: "project",
                value: Holds::Id,
                required: true,
            },
            Parameter {
                name: "file",
                value: Holds::Id,
                required: false,
            },
            Parameter {
                name: "version",
                value: Holds::Number,
                required: false,
            },
            Parameter {
                name: "handoff",
                value: Holds::Handoff,
                required: false,
            },
        ],
    },
    // A tutorial course of MitCad Cloud and a lesson of it (mitcad#2401).
    Form {
        family: "cloud",
        action: "tutorial",
        parameters: &[
            Parameter {
                name: "publication",
                value: Holds::Id,
                required: true,
            },
            Parameter {
                name: "lesson",
                value: Holds::Lesson,
                required: false,
            },
            Parameter {
                name: "handoff",
                value: Holds::Handoff,
                required: false,
            },
        ],
    },
    // A component of the Community library for Insert from Library
    // (mitcad#6182).
    Form {
        family: "library",
        action: "insert",
        parameters: &[
            Parameter {
                name: "library",
                value: Holds::Library,
                required: true,
            },
            Parameter {
                name: "version",
                value: Holds::LibraryVersion,
                required: true,
            },
            Parameter {
                name: "component",
                value: Holds::Component,
                required: true,
            },
            Parameter {
                name: "row",
                value: Holds::Row,
                required: false,
            },
            Parameter {
                name: "copy",
                value: Holds::One,
                required: false,
            },
        ],
    },
];

/// A link read by [`parse`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Link {
    /// `mitcad://cloud/open`: a project, a design in it, a version of it.
    CloudOpen {
        project: String,
        file: Option<String>,
        version: Option<u64>,
        /// The web page's hand-over id (mitcad#2460).
        handoff: Option<String>,
    },
    /// `mitcad://cloud/tutorial`: a tutorial course and a lesson of it
    /// (mitcad#2401).
    CloudTutorial {
        publication: String,
        lesson: Option<String>,
        /// The web page's hand-over id (mitcad#2460).
        handoff: Option<String>,
    },
    /// `mitcad://library/insert`: a component of the Community library at
    /// a version, for Insert from Library (mitcad#6182).
    LibraryInsert {
        library: String,
        version: String,
        component: String,
        /// The row of its size table, decoded.
        row: Option<String>,
        /// Copy rather than Linked.
        copy: bool,
    },
}

impl Link {
    /// The form's name (`cloud/open`, `cloud/tutorial`, `library/insert`).
    pub fn form(&self) -> &'static str {
        match self {
            Link::CloudOpen { .. } => "cloud/open",
            Link::CloudTutorial { .. } => "cloud/tutorial",
            Link::LibraryInsert { .. } => "library/insert",
        }
    }

    /// The web page's hand-over id, when the link has one (mitcad#2460).
    pub fn handoff(&self) -> Option<&str> {
        match self {
            Link::CloudOpen { handoff, .. } | Link::CloudTutorial { handoff, .. } => {
                handoff.as_deref()
            }
            Link::LibraryInsert { .. } => None,
        }
    }

    /// The link as `link_parse` answers it; `handoff` only when the link
    /// has one.
    pub fn to_json(&self) -> Value {
        let mut value = match self {
            Link::CloudOpen {
                project,
                file,
                version,
                ..
            } => json!({"form": self.form(), "project": project, "file": file,
                        "version": version}),
            Link::CloudTutorial {
                publication,
                lesson,
                ..
            } => json!({"form": self.form(), "publication": publication, "lesson": lesson}),
            Link::LibraryInsert {
                library,
                version,
                component,
                row,
                copy,
            } => json!({"form": self.form(), "library": library, "version": version,
                        "component": component, "row": row, "copy": copy}),
        };
        if let Some(handoff) = self.handoff() {
            value["handoff"] = json!(handoff);
        }
        value
    }
}

/// Why a link was refused: a short code for the log (never shown to a
/// person; the app says one sentence for every refusal).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refusal {
    pub code: &'static str,
}

impl Refusal {
    const fn of(code: &'static str) -> Self {
        Self { code }
    }

    /// The refusal as the commands answer it: `invalid`, the code in the
    /// detail.
    pub fn error(self) -> CloudError {
        CloudError::new(ErrorClass::Invalid, "this is not a link MitCad opens")
            .with_detail(json!({"code": self.code}))
    }
}

/// Whether `text` is an id in the service's form: a UUID written as
/// 8-4-4-4-12 hexadecimal digits.
pub fn is_id(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

/// Whether `text` is a lesson of a course: a tutorial's id, 1 to 64 lower
/// case letters, digits and hyphens, not starting with a hyphen
/// (docs/tutorials.md, the same rule as the tutorials' own).
pub fn is_lesson(text: &str) -> bool {
    mitcad_vcs::library::tutorials::valid_id(text)
}

/// Whether `text` is a hand-over id of the web page (mitcad#2460): exactly
/// [`HANDOFF_LENGTH`] base64url characters (`A-Z`, `a-z`, `0-9`, `-`,
/// `_`), as the service makes them (16 random bytes, no padding).
pub fn is_handoff(text: &str) -> bool {
    text.len() == HANDOFF_LENGTH
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// The name of a size table's row as a link writes it: the form encoding
/// of the web page (`URLSearchParams`), so that a name as people write it
/// ("M5 × 16", "1/4-20") goes through. Letters, digits and `-._*~` stand for
/// themselves, `+` for a space, everything else is `%XX` of its UTF-8. None
/// for any other character, a broken encoding, a control character, a blank
/// name or one longer than [`MAX_ROW`] characters.
pub fn row_name(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'+' => b' ',
            b'%' => {
                let high = char::from(rest.next()?).to_digit(16)?;
                let low = char::from(rest.next()?).to_digit(16)?;
                u8::try_from(high * 16 + low).ok()?
            }
            b'-' | b'.' | b'_' | b'*' | b'~' => byte,
            _ if byte.is_ascii_alphanumeric() => byte,
            _ => return None,
        });
    }
    let name = String::from_utf8(bytes).ok()?;
    let good = !name.trim().is_empty()
        && name.chars().count() <= MAX_ROW
        && !name.chars().any(char::is_control);
    good.then_some(name)
}

/// The longest link of the form `text` seems to be.
fn longest(text: &str) -> usize {
    match text.split_once("://") {
        Some((_, rest)) if rest.starts_with("library/insert?") => MAX_LIBRARY_LINK,
        _ => MAX_LINK,
    }
}

fn number(text: &str) -> Option<u64> {
    if text.is_empty() || text.len() > 9 || text.starts_with('0') {
        return None;
    }
    if !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u64>()
        .ok()
        .filter(|n| (1..=MAX_VERSION).contains(n))
}

/// Reads a link; see the module's text for what is refused.
pub fn parse(text: &str) -> std::result::Result<Link, Refusal> {
    if text.len() > longest(text) {
        return Err(Refusal::of("too_long"));
    }
    if text.is_empty() {
        return Err(Refusal::of("empty"));
    }
    // Printable ASCII only: no spaces, controls or other characters.
    if !text.bytes().all(|byte| (0x21..=0x7e).contains(&byte)) {
        return Err(Refusal::of("characters"));
    }
    // The scheme is case-insensitive (RFC 3986); the rest is exact.
    let Some((scheme, rest)) = text.split_once(':') else {
        return Err(Refusal::of("scheme"));
    };
    if !scheme.eq_ignore_ascii_case(SCHEME) {
        return Err(Refusal::of("scheme"));
    }
    let Some(rest) = rest.strip_prefix("//") else {
        return Err(Refusal::of("form"));
    };
    if rest.contains('#') {
        return Err(Refusal::of("fragment"));
    }
    let (place, query) = match rest.split_once('?') {
        Some((place, query)) => (place, Some(query)),
        None => (rest, None),
    };
    let (family, action) = place.split_once('/').unwrap_or((place, ""));
    let form = FORMS
        .iter()
        .find(|form| form.family == family && form.action == action);
    // Encoded only in a form with a row's name, there in that name alone
    // (each other value below).
    let takes_row = form.is_some_and(|f| f.parameters.iter().any(|p| p.value == Holds::Row));
    if rest.contains('%') && !takes_row {
        return Err(Refusal::of("encoded"));
    }
    // A user name, password or port, or a host of any kind: never.
    if family.contains('@') || query.is_some_and(|q| q.contains('@')) {
        return Err(Refusal::of("user"));
    }
    if family.contains(':') {
        return Err(Refusal::of("port"));
    }
    let Some(form) = form else {
        return Err(Refusal::of("form"));
    };
    let Some(query) = query else {
        return Err(Refusal::of("missing"));
    };
    let mut values: BTreeMap<&'static str, &str> = BTreeMap::new();
    for pair in query.split('&') {
        let Some((name, value)) = pair.split_once('=') else {
            return Err(Refusal::of("parameter"));
        };
        let Some(parameter) = form.parameters.iter().find(|p| p.name == name) else {
            return Err(Refusal::of("unknown"));
        };
        if values.contains_key(parameter.name) {
            return Err(Refusal::of("repeated"));
        }
        if parameter.value != Holds::Row && value.contains('%') {
            return Err(Refusal::of("encoded"));
        }
        if !parameter.value.takes(value) {
            return Err(Refusal::of(parameter.value.refusal()));
        }
        values.insert(parameter.name, value);
    }
    if form
        .parameters
        .iter()
        .any(|p| p.required && !values.contains_key(p.name))
    {
        return Err(Refusal::of("missing"));
    }
    let id = |name: &str| values.get(name).map(|v| v.to_ascii_lowercase());
    // Base64url: its case is kept.
    let handoff = values.get("handoff").map(|v| (*v).to_owned());
    match (form.family, form.action) {
        ("cloud", "tutorial") => Ok(Link::CloudTutorial {
            publication: id("publication").unwrap_or_default(),
            // A tutorial's id is lower case already ([`is_lesson`]).
            lesson: values.get("lesson").map(|v| (*v).to_owned()),
            handoff,
        }),
        ("cloud", "open") => {
            let file = id("file");
            let version = values.get("version").copied().and_then(number);
            if version.is_some() && file.is_none() {
                return Err(Refusal::of("version_without_file"));
            }
            Ok(Link::CloudOpen {
                project: id("project").unwrap_or_default(),
                file,
                version,
                handoff,
            })
        }
        ("library", "insert") => {
            // As written: the library's ids are lower case already
            // ([`libraries::is_library`]), a component's keeps its case.
            let written = |name: &str| values.get(name).map(|v| (*v).to_owned());
            Ok(Link::LibraryInsert {
                library: written("library").unwrap_or_default(),
                version: written("version").unwrap_or_default(),
                component: written("component").unwrap_or_default(),
                row: values.get("row").copied().and_then(row_name),
                copy: values.contains_key("copy"),
            })
        }
        _ => Err(Refusal::of("form")),
    }
}

fn text<'a>(command: &'a Value, name: &str) -> Result<&'a str> {
    command
        .get(name)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| CloudError::invalid(format!("the command needs \"{name}\"")))
}

fn link_of(command: &Value) -> Result<Link> {
    parse(text(command, "link")?).map_err(Refusal::error)
}

fn not_found(message: &str) -> CloudError {
    CloudError::new(ErrorClass::NotFound, message)
}

fn absent(error: &CloudError) -> bool {
    matches!(error.class, ErrorClass::NotFound | ErrorClass::Forbidden)
}

/// The file name of a path of the service, without `.mitcad`.
fn design_title(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let lower = name.to_ascii_lowercase();
    match lower.strip_suffix(".mitcad") {
        Some(stem) => name[..stem.len()].to_owned(),
        None => name.to_owned(),
    }
}

/// The designs of a public project's page (its `.mitcad` files), sorted by
/// path: `id`, `path` and `name` (the file's name without `.mitcad`), as a
/// copy's `file` names its design (mitcad#2459).
fn copy_designs(files: &[Value]) -> Vec<Value> {
    let mut designs: Vec<(String, String)> = files
        .iter()
        .filter_map(|f| {
            let id = f["file_id"].as_str()?;
            let path = f["path"].as_str()?;
            let lower = path.to_ascii_lowercase();
            (lower.ends_with(".mitcad") && !lower.starts_with(".mitcad/"))
                .then(|| (path.to_owned(), id.to_owned()))
        })
        .collect();
    designs.sort();
    designs
        .into_iter()
        .map(|(path, id)| {
            let name = design_title(&path);
            json!({"id": id, "path": path, "name": name})
        })
        .collect()
}

/// A design's version `number`, read from its newest versions back.
fn find_version(api: &Api, file: &str, number: u64) -> Result<Version> {
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_VERSION_PAGES {
        let page = api.versions_page(file, 100, cursor.as_deref())?;
        if let Some(found) = page.items.iter().find(|v| v.number == number) {
            return Ok(found.clone());
        }
        // Newest first: once older than the number, it is not there.
        let older = page.items.last().is_some_and(|v| v.number < number);
        match page.next_cursor {
            Some(next) if !older && !page.items.is_empty() => cursor = Some(next),
            _ => break,
        }
    }
    Err(not_found("that version of the design is not there"))
}

/// The design `file` is in `project` (directly or in its folders).
fn in_project(api: &Api, project: &str, file: &crate::types::Resource) -> Result<bool> {
    let mut parent = file.parent_id.clone();
    for _ in 0..MAX_DEPTH {
        let Some(id) = parent else {
            return Ok(false);
        };
        if id == project {
            return Ok(true);
        }
        let resource = match api.resource(segment(&id)?) {
            Ok(resource) => resource,
            Err(error) if absent(&error) => return Ok(false),
            Err(error) => return Err(error),
        };
        if resource.kind != ResourceKind::Folder {
            return Ok(false);
        }
        parent = resource.parent_id;
    }
    Ok(false)
}

/// `link_target`: what the link opens, read from the service (no file is
/// fetched): `kind` `working_copy` (a project the account may edit, or
/// read without its being public: opened as File › Open from MitCad Cloud
/// does) or `copy` (someone else's public project: a copy, as Insert from
/// Community fetches one), its title and author as the service has them.
fn target(service: &Service, link: &Link) -> Result<Value> {
    let Link::CloudOpen {
        project,
        file,
        version,
        ..
    } = link
    else {
        return Err(CloudError::invalid("not a link to a project"));
    };
    let project = segment(project)?;
    // The project as the account sees it (an account's sign-in only: the
    // app's own identity has no projects).
    let mine = if community::has_account(service) {
        match session::with_api(service, |api| api.resource(project)) {
            Ok(resource) => Some(resource),
            Err(error) if absent(&error) => None,
            Err(error) => return Err(error),
        }
    } else {
        None
    };
    if mine
        .as_ref()
        .is_some_and(|r| r.kind != ResourceKind::Project)
    {
        return Err(not_found("the link does not name a project"));
    }
    let role = mine.as_ref().and_then(|r| r.access);
    // The public page: the author, and someone else's project's designs.
    let page: Option<Value> = match community::public(
        service,
        &format!("projects/{project}/public"),
        community::json_of::<Value>,
    ) {
        Ok(page) => Some(page),
        Err(error) if absent(&error) => None,
        // The project is the account's: its page gives only the author.
        Err(_) if role.is_some_and(Role::can_edit) => None,
        Err(error) => return Err(error),
    };
    let author = page
        .as_ref()
        .and_then(|p| p["owner"]["name"].as_str())
        .unwrap_or_default()
        .to_owned();
    let public = page
        .as_ref()
        .is_some_and(|p| p["public"].as_bool() != Some(false));
    let working_copy =
        role.is_some_and(Role::can_edit) || (!public && role.is_some_and(Role::can_read));
    if let (true, Some(resource)) = (working_copy, mine) {
        let (file_json, title) = match file {
            Some(file) => {
                let design = session::with_api(service, |api| {
                    let design = match api.resource(segment(file)?) {
                        Ok(design) => design,
                        Err(error) if absent(&error) => {
                            return Err(not_found("the design is not in that project"));
                        }
                        Err(error) => return Err(error),
                    };
                    if design.kind != ResourceKind::File || !in_project(api, project, &design)? {
                        return Err(not_found("the design is not in that project"));
                    }
                    Ok(design)
                })?;
                let title = design_title(&design.name);
                (json!({"id": design.id, "name": design.name}), title)
            }
            None => (Value::Null, resource.name.clone()),
        };
        let version_json = match (file, version) {
            (Some(file), Some(number)) => {
                let found = session::with_api(service, |api| find_version(api, file, *number))?;
                json!({"number": found.number, "id": found.id,
                       "author_name": found.author_name, "created_at": found.created_at})
            }
            _ => Value::Null,
        };
        let space_id = resource.space_id.clone().unwrap_or_default();
        let space = session::with_api(service, |api| api.spaces())
            .ok()
            .and_then(|spaces| spaces.into_iter().find(|s| s.id == space_id))
            .map(|s| s.name)
            .unwrap_or_default();
        let author = if author.is_empty() {
            space.clone()
        } else {
            author
        };
        return Ok(json!({"target": {
            "kind": "working_copy", "title": title, "author": author,
            "project": {"id": resource.id, "name": resource.name, "space_id": space_id,
                        "space": space, "role": role.map(Role::as_str)},
            "file": file_json, "version": version_json,
        }}));
    }
    let Some(page) = page.filter(|_| public) else {
        return Err(not_found(
            "the project is not there, or it is not shared with you",
        ));
    };
    let files = page["files"].as_array().cloned().unwrap_or_default();
    let file_json = match file {
        Some(file) => {
            let Some(found) = files.iter().find(|f| f["file_id"].as_str() == Some(file)) else {
                return Err(not_found("the design is not in that project"));
            };
            let path = found["path"].as_str().unwrap_or_default();
            json!({"id": file, "path": path, "name": design_title(path)})
        }
        None => Value::Null,
    };
    let name = page["name"].as_str().unwrap_or_default();
    let project_title = page["title"]
        .as_str()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or(name);
    let title = file_json["name"]
        .as_str()
        .map_or_else(|| project_title.to_owned(), str::to_owned);
    let publication = page["current_short_id"].as_str().unwrap_or_default();
    Ok(json!({"target": {
        "kind": "copy", "title": title, "author": author,
        "project": {"id": project, "name": name, "title": project_title},
        "licence": page["licence"], "publication": publication,
        "draft": publication.is_empty(),
        "file": file_json,
        // The designs the copy brings, for the app's panel to choose from
        // (mitcad#2459): nothing of them is fetched.
        "designs": copy_designs(&files),
        // A copy is of the design as it is published: a version is not
        // offered of someone else's project.
        "version": Value::Null, "version_left_out": version.is_some(),
    }}))
}

/// `link_file`: a design of the working copy at `root` by its file id
/// (no network).
fn file_path(command: &Value) -> Result<Value> {
    let copy = WorkingCopy::find(Path::new(text(command, "root")?))?;
    let file = text(command, "file")?;
    let found = copy
        .state
        .files
        .iter()
        .find(|(_, entry)| entry.file_id == file)
        .map(|(path, _)| path.clone());
    match found {
        Some(path) => Ok(json!({"path": path,
                                "absolute": copy.root.join(&path).to_string_lossy()})),
        None => Err(not_found(
            "the design is not in the project on this computer",
        )),
    }
}

/// Writes `data` (a design file or a B-rep file) at `relative` under
/// `folder`.
fn keep(folder: &Path, relative: &str, data: &[u8]) -> Result<PathBuf> {
    let path = folder.join(relative);
    write_atomically(&path, data).map_err(|e| CloudError::io("cannot write the version", &e))?;
    Ok(path)
}

/// `link_version`: version `version` of the design `file` of the working
/// copy at `root`, written as a project folder of its own in `dir` (new or
/// empty): its marker, the design under its name and the B-rep and 2D
/// drafting files it names, so that it opens as any design; nothing of the
/// working copy changes.
fn version_folder(command: &Value) -> Result<Value> {
    let copy = WorkingCopy::find(Path::new(text(command, "root")?))?;
    let file = segment(text(command, "file")?)?.to_owned();
    let number = command
        .get("version")
        .and_then(Value::as_u64)
        .filter(|n| (1..=MAX_VERSION).contains(n))
        .ok_or_else(|| CloudError::invalid("the command needs \"version\", a positive number"))?;
    let dir = PathBuf::from(text(command, "dir")?);
    if std::fs::read_dir(&dir).is_ok_and(|mut entries| entries.next().is_some()) {
        return Err(CloudError::invalid(
            "the folder for the version is not empty",
        ));
    }
    let path = copy
        .state
        .files
        .iter()
        .find(|(_, entry)| entry.file_id == file)
        .map(|(path, _)| path.clone())
        .ok_or_else(|| not_found("the design is not in the project on this computer"))?;
    let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
    let service = copy.service()?;
    let (version, content, blobs) = session::with_api(&service, |api| {
        let version = find_version(api, &file, number)?;
        let content = api.blob(&file, &version.id, &version.content.sha256)?;
        if sha256_hex(&content) != version.content.sha256 {
            return Err(CloudError::new(
                ErrorClass::Other,
                "the download of the version was damaged",
            ));
        }
        let mut blobs = Vec::new();
        for blob in &version.blob_refs {
            let stored = api.blob(&file, &version.id, &blob.sha256)?;
            if sha256_hex(&stored) != blob.sha256 {
                return Err(CloudError::new(
                    ErrorClass::Other,
                    "a file of the version was damaged in the download",
                ));
            }
            blobs.push(stored);
        }
        Ok((version, content, blobs))
    })?;
    keep(
        &dir,
        PROJECT_MARKER,
        b"{\"format\": \"mitcad-project\", \"version\": 1}\n",
    )?;
    let drafting = crate::stores::drafting_of(&content);
    for stored in blobs {
        let (relative, data) = crate::stores::unpack(stored, &drafting)?;
        keep(&dir, &relative, &data)?;
    }
    let design = keep(&dir, &name, &content)?;
    Ok(
        json!({"path": design.to_string_lossy(), "number": version.number,
              "author_name": version.author_name, "created_at": version.created_at}),
    )
}

/// `link_handoff` (mitcad#2460): `PUT /link-handoffs/{handoff}` with
/// `{"state"}`, without a sign-in (no token is sent: the id alone names
/// the hand-over). One try, never retried; the app logs a failure and
/// shows nothing.
fn report_handoff(command: &Value) -> Result<Value> {
    let service = Service::parse(text(command, "service")?)?;
    let handoff = text(command, "handoff")?;
    if !is_handoff(handoff) {
        return Err(CloudError::invalid("not a hand-over id of a MitCad link"));
    }
    let state = text(command, "state")?;
    if !HANDOFF_STATES.contains(&state) {
        return Err(CloudError::invalid(format!(
            "not a state of a hand-over: {state} (received, opened, cancelled or failed)"
        )));
    }
    let response = client()
        .put(service.url(&format!("link-handoffs/{handoff}"))?)
        .timeout(HANDOFF_TIMEOUT)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(json!({"state": state}).to_string())
        .send()
        .map_err(|e| network(&e))?;
    if !response.status().is_success() {
        return Err(failure(response));
    }
    Ok(json!({"reported": state}))
}

/// The links' commands.
pub(crate) fn command(name: &str, command: &Value, _control: Option<&Control>) -> Result<Value> {
    match name {
        "link_parse" => Ok(json!({"link": link_of(command)?.to_json()})),
        "link_target" => {
            // The link first: a refused one sends nothing.
            let link = link_of(command)?;
            let service = Service::parse(text(command, "service")?)?;
            match &link {
                // A course and its lesson (mitcad#2401).
                Link::CloudTutorial {
                    publication,
                    lesson,
                    ..
                } => crate::tutorial::target(&service, publication, lesson.as_deref()),
                Link::CloudOpen { .. } => target(&service, &link),
                // A component of the Community library (mitcad#6182).
                Link::LibraryInsert {
                    library,
                    version,
                    component,
                    row,
                    copy,
                } => libraries::link_target(
                    &service,
                    library,
                    version,
                    component,
                    row.as_deref(),
                    *copy,
                ),
            }
        }
        "link_file" => file_path(command),
        "link_version" => version_folder(command),
        "link_handoff" => report_handoff(command),
        _ => Err(CloudError::invalid(format!("not a links command: {name}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";
    const F: &str = "7c9e6679-7425-40de-944b-e07fc1f90ae7";

    fn refused(link: &str) -> &'static str {
        match parse(link) {
            Ok(parsed) => panic!("{link} was read as {parsed:?}"),
            Err(refusal) => refusal.code,
        }
    }

    #[test]
    fn the_cloud_form_is_read() {
        assert_eq!(
            parse(&format!("mitcad://cloud/open?project={P}")),
            Ok(Link::CloudOpen {
                project: P.to_owned(),
                file: None,
                version: None,
                handoff: None
            })
        );
        assert_eq!(
            parse(&format!(
                "MITCAD://cloud/open?version=12&file={}&project={P}",
                F.to_uppercase()
            )),
            Ok(Link::CloudOpen {
                project: P.to_owned(),
                file: Some(F.to_owned()),
                version: Some(12),
                handoff: None
            })
        );
    }

    #[test]
    fn everything_else_is_refused() {
        let open = |query: &str| format!("mitcad://cloud/open?{query}");
        let cases: Vec<(String, &str)> = vec![
            (String::new(), "empty"),
            (
                "https://cloud.mitcad.org/open?project=x".to_owned(),
                "scheme",
            ),
            ("mitcadx://cloud/open".to_owned(), "scheme"),
            ("mitcad:cloud/open".to_owned(), "form"),
            (format!("mitcad://evil.example/open?project={P}"), "form"),
            (format!("mitcad://cloud/open/?project={P}"), "form"),
            (format!("mitcad://cloud//open?project={P}"), "form"),
            (format!("mitcad://Cloud/open?project={P}"), "form"),
            (format!("mitcad://cloud/tutorial?project={P}"), "unknown"),
            (format!("mitcad://cloud/tutorials?publication={P}"), "form"),
            (format!("mitcad://user@cloud/open?project={P}"), "user"),
            (format!("mitcad://cloud:443/open?project={P}"), "port"),
            (open(&format!("project={P}@evil.example")), "user"),
            (open(&format!("project={P}#x")), "fragment"),
            (open(&format!("project={P}%26host")), "encoded"),
            ("mitcad://cloud/open".to_owned(), "missing"),
            (open(&format!("file={F}")), "missing"),
            (open(&format!("project={P}&host=evil.example")), "unknown"),
            (open(&format!("project={P}&url=https://x")), "unknown"),
            (open(&format!("project={P}&project={P}")), "repeated"),
            (open(&format!("project={P}&")), "parameter"),
            (open(&format!("project={P}&&file={F}")), "parameter"),
            (open("project"), "parameter"),
            (open("project=../../etc/passwd"), "id"),
            (open("project=1"), "id"),
            (open(&format!("project={P}0")), "id"),
            (open(&format!("project={}", P.replace('-', "_"))), "id"),
            (open(&format!("project={P}&file={F}&version=0")), "version"),
            (open(&format!("project={P}&file={F}&version=-1")), "version"),
            (open(&format!("project={P}&file={F}&version=01")), "version"),
            (
                open(&format!("project={P}&file={F}&version=1.5")),
                "version",
            ),
            (
                open(&format!("project={P}&file={F}&version=1000000000")),
                "version",
            ),
            (
                open(&format!("project={P}&version=3")),
                "version_without_file",
            ),
            (open(&format!("project={P} ")), "characters"),
            (open(&format!("project={P}\n")), "characters"),
            (open(&format!("project={P}&file=\u{e4}")), "characters"),
            (
                open(&format!("project={P}&file={F}&{}", "x".repeat(600))),
                "too_long",
            ),
        ];
        for (link, code) in &cases {
            assert_eq!(refused(link), *code, "{link}");
        }
    }

    /// The web page's two buttons (mitcad#6182): linked at its version,
    /// and as a copy, a row's name as `URLSearchParams` encodes it.
    #[test]
    fn the_library_form_is_read() {
        let insert = |row: Option<&str>, copy: bool| Link::LibraryInsert {
            library: "mitcad-parts".to_owned(),
            version: "2.0.0".to_owned(),
            component: "iso4762".to_owned(),
            row: row.map(str::to_owned),
            copy,
        };
        let start = "mitcad://library/insert?library=mitcad-parts&version=2.0.0&component=iso4762";
        assert_eq!(parse(start), Ok(insert(None, false)));
        assert_eq!(
            parse(&format!("{start}&row=M5x16")),
            Ok(insert(Some("M5x16"), false))
        );
        assert_eq!(parse(&format!("{start}&copy=1")), Ok(insert(None, true)));
        assert_eq!(
            parse(&format!("{start}&row=M5+%C3%97+16&copy=1")),
            Ok(insert(Some("M5 × 16"), true))
        );
        assert_eq!(
            parse(&format!("{start}&row=1%2F4-20+%26+50%25")),
            Ok(insert(Some("1/4-20 & 50%"), false))
        );
        // Any order, a component's case kept, a version with a label.
        let link = parse(
            "MITCAD://library/insert?copy=1&component=Hex_Bolt.2&version=v2.10-rc.1&library=b2",
        )
        .expect("read");
        assert_eq!(link.handoff(), None);
        assert_eq!(
            link.to_json(),
            json!({"form": "library/insert", "library": "b2", "version": "v2.10-rc.1",
                   "component": "Hex_Bolt.2", "row": null, "copy": true})
        );
        // The longest name a row has, every character encoded, is read.
        let longest = "\u{1f529}".repeat(MAX_ROW);
        let encoded = "%F0%9F%94%A9".repeat(MAX_ROW);
        assert_eq!(
            parse(&format!("{start}&row={encoded}")),
            Ok(insert(Some(&longest), false))
        );
    }

    #[test]
    fn hostile_library_links_are_refused() {
        let start = "mitcad://library/insert?library=bolts&version=1.0.0&component=hex";
        let with = |more: &str| format!("{start}{more}");
        let insert = |query: &str| format!("mitcad://library/insert?{query}");
        let cases: Vec<(String, &str)> = vec![
            // Another form, family or place.
            (
                "mitcad://library/open?library=bolts&version=1.0.0&component=hex".to_owned(),
                "form",
            ),
            (
                "mitcad://library/insert/?library=bolts&version=1.0.0&component=hex".to_owned(),
                "form",
            ),
            (
                "mitcad://cloud/insert?library=bolts&version=1.0.0&component=hex".to_owned(),
                "form",
            ),
            (
                "mitcad://library%2Finsert?library=bolts".to_owned(),
                "encoded",
            ),
            (
                "mitcad://ada@library/insert?library=bolts".to_owned(),
                "user",
            ),
            (
                "mitcad://library:80/insert?library=bolts".to_owned(),
                "port",
            ),
            // Missing, unknown and repeated parameters.
            ("mitcad://library/insert".to_owned(), "missing"),
            (insert("version=1.0.0&component=hex"), "missing"),
            (insert("library=bolts&component=hex"), "missing"),
            (insert("library=bolts&version=1.0.0"), "missing"),
            (with("&host=127.0.0.1"), "unknown"),
            (with("&url=https"), "unknown"),
            (with(&format!("&project={P}")), "unknown"),
            (with("&handoff=AAAAAAAAAAAAAAAAAAAAAA"), "unknown"),
            (with("&version=1.0.0"), "repeated"),
            (with("&row=a&row=b"), "repeated"),
            (with("&copy=1&copy=1"), "repeated"),
            (with("&copy"), "parameter"),
            (with("&"), "parameter"),
            // Values not in their form.
            (insert("library=B&version=1&component=hex"), "library"),
            (insert("library=../x&version=1&component=hex"), "library"),
            (insert("library=bolts&version=&component=hex"), "version"),
            (
                insert("library=bolts&version=latest&component=hex"),
                "version",
            ),
            (insert("library=bolts&version=1/2&component=hex"), "version"),
            (
                insert("library=bolts&version=1.0.0-&component=hex"),
                "version",
            ),
            (
                insert("library=bolts&version=1.2.3.4.5&component=hex"),
                "version",
            ),
            (insert("library=bolts&version=1&component=.."), "component"),
            (insert("library=bolts&version=1&component=a/b"), "component"),
            (
                insert(&format!(
                    "library=bolts&version=1&component={}",
                    "a".repeat(65)
                )),
                "component",
            ),
            (with("&copy=0"), "copy"),
            (with("&copy=true"), "copy"),
            // Encoded only in the row's name, and there only well.
            (insert("library=bol%74s&version=1&component=hex"), "encoded"),
            (insert("library=bolts&version=1&component=h%65x"), "encoded"),
            (with("&copy=%31"), "encoded"),
            (with("&row="), "row"),
            (with("&row=+"), "row"),
            (with("&row=M5/16"), "row"),
            (with("&row=a=b"), "row"),
            (with("&row=%"), "row"),
            (with("&row=%4"), "row"),
            (with("&row=%+4"), "row"),
            (with("&row=%zz"), "row"),
            (with("&row=%FF"), "row"),
            (with("&row=a%00"), "row"),
            (with("&row=a%0Ab"), "row"),
            (with(&format!("&row={}", "a".repeat(MAX_ROW + 1))), "row"),
            (with("&row=a@b"), "user"),
            (with("&row=a#b"), "fragment"),
            (with("&row=M5 16"), "characters"),
            (with("&row=\u{d7}"), "characters"),
            (
                with(&format!("&row={}", "a".repeat(MAX_LIBRARY_LINK))),
                "too_long",
            ),
        ];
        for (link, code) in &cases {
            assert_eq!(refused(link), *code, "{link}");
        }
        // The other forms keep their own length and take no encoding.
        assert_eq!(
            refused(&format!(
                "mitcad://cloud/open?project={P}&row={}",
                "a".repeat(600)
            )),
            "too_long"
        );
        assert_eq!(
            refused(&format!("mitcad://cloud/open?project={P}&row=a%20b")),
            "encoded"
        );
    }

    #[test]
    fn the_tutorial_form_is_read() {
        assert_eq!(
            parse(&format!("mitcad://cloud/tutorial?publication={P}")),
            Ok(Link::CloudTutorial {
                publication: P.to_owned(),
                lesson: None,
                handoff: None
            })
        );
        assert_eq!(
            parse(&format!(
                "mitcad://cloud/tutorial?lesson=sketch-extrude&publication={}",
                P.to_uppercase()
            )),
            Ok(Link::CloudTutorial {
                publication: P.to_owned(),
                lesson: Some("sketch-extrude".to_owned()),
                handoff: None
            })
        );
        let link = parse(&format!(
            "mitcad://cloud/tutorial?publication={P}&lesson=a1"
        ))
        .expect("read")
        .to_json();
        assert_eq!(link["form"], "cloud/tutorial");
        assert_eq!(link["lesson"], "a1");
    }

    #[test]
    fn hostile_tutorial_links_are_refused() {
        let tutorial = |query: &str| format!("mitcad://cloud/tutorial?{query}");
        let cases: Vec<(String, &str)> = vec![
            // Another form, family or place.
            (format!("mitcad://cloud/lesson?publication={P}"), "form"),
            (
                format!("mitcad://tutorial?source=https://example.invalid/x.git&publication={P}"),
                "form",
            ),
            (
                "mitcad://open?repo=https://example.invalid/x.git".to_owned(),
                "form",
            ),
            (format!("mitcad://cloud/tutorial/?publication={P}"), "form"),
            (format!("mitcad://Cloud/tutorial?publication={P}"), "form"),
            // A host, credentials or a port.
            (
                format!("mitcad://evil.example/tutorial?publication={P}"),
                "form",
            ),
            (
                format!("mitcad://user:pw@cloud/tutorial?publication={P}"),
                "user",
            ),
            (
                format!("mitcad://cloud:8443/tutorial?publication={P}"),
                "port",
            ),
            (tutorial(&format!("publication={P}@evil.example")), "user"),
            // Unknown, repeated, missing and empty parameters.
            (
                tutorial(&format!("publication={P}&source=https://x")),
                "unknown",
            ),
            (tutorial(&format!("publication={P}&repo=x")), "unknown"),
            (
                tutorial(&format!("publication={P}&host=127.0.0.1")),
                "unknown",
            ),
            (tutorial(&format!("publication={P}&project={P}")), "unknown"),
            (
                tutorial(&format!("publication={P}&publication={P}")),
                "repeated",
            ),
            (
                tutorial(&format!("publication={P}&lesson=a&lesson=b")),
                "repeated",
            ),
            (tutorial("lesson=sketch"), "missing"),
            ("mitcad://cloud/tutorial".to_owned(), "missing"),
            (tutorial(&format!("publication={P}&lesson")), "parameter"),
            (tutorial(&format!("publication={P}&")), "parameter"),
            // Bad ids.
            (tutorial("publication=hex-key-holder"), "id"),
            (tutorial("publication=../../tutorials"), "id"),
            (tutorial(&format!("publication={P}&lesson=")), "lesson"),
            (
                tutorial(&format!("publication={P}&lesson=Sketch")),
                "lesson",
            ),
            (
                tutorial(&format!("publication={P}&lesson=-sketch")),
                "lesson",
            ),
            (tutorial(&format!("publication={P}&lesson=a_b")), "lesson"),
            (tutorial(&format!("publication={P}&lesson=../x")), "lesson"),
            (tutorial(&format!("publication={P}&lesson=a/b")), "lesson"),
            (tutorial(&format!("publication={P}&lesson=a.b")), "lesson"),
            (
                tutorial(&format!("publication={P}&lesson={}", "a".repeat(65))),
                "lesson",
            ),
            // Encoded, fragments, characters, overlong.
            (
                tutorial(&format!("publication={P}&lesson=a%2Fb")),
                "encoded",
            ),
            (tutorial(&format!("publication={P}#lesson=a")), "fragment"),
            (
                tutorial(&format!("publication={P}&lesson=\u{e4}")),
                "characters",
            ),
            (
                tutorial(&format!("publication={P}&lesson=a b")),
                "characters",
            ),
            (
                tutorial(&format!("publication={P}&lesson={}", "a".repeat(600))),
                "too_long",
            ),
        ];
        for (link, code) in &cases {
            assert_eq!(refused(link), *code, "{link}");
        }
        assert!(is_lesson(&"a".repeat(64)));
        assert!(is_lesson("0-intro"));
    }

    /// A hand-over id as the service makes them (mitcad#2460).
    const H: &str = "Ab-_0123456789xyzXYZ-_";

    #[test]
    fn a_handoff_is_read_on_both_forms() {
        assert_eq!(H.len(), HANDOFF_LENGTH);
        assert_eq!(
            parse(&format!(
                "mitcad://cloud/open?project={P}&file={F}&version=2&handoff={H}"
            )),
            Ok(Link::CloudOpen {
                project: P.to_owned(),
                file: Some(F.to_owned()),
                version: Some(2),
                handoff: Some(H.to_owned())
            })
        );
        // In any place among the parameters; its case kept.
        let first = format!("mitcad://cloud/open?handoff={H}&project={P}");
        let open = parse(&first).expect("read");
        assert_eq!(open.handoff(), Some(H));
        assert_eq!(open.to_json()["handoff"], H);
        assert_eq!(
            parse(&format!(
                "mitcad://cloud/tutorial?publication={P}&lesson=a1&handoff={H}"
            )),
            Ok(Link::CloudTutorial {
                publication: P.to_owned(),
                lesson: Some("a1".to_owned()),
                handoff: Some(H.to_owned())
            })
        );
        // Without one, none in the answer.
        let none = format!("mitcad://cloud/open?project={P}");
        let plain = parse(&none).expect("read");
        assert_eq!(plain.handoff(), None);
        assert!(plain.to_json().get("handoff").is_none());
    }

    #[test]
    fn malformed_handoffs_are_refused() {
        let open = |query: &str| format!("mitcad://cloud/open?project={P}&{query}");
        let tutorial = |query: &str| format!("mitcad://cloud/tutorial?publication={P}&{query}");
        let cases: Vec<(String, &str)> = vec![
            (open("handoff="), "handoff"),
            (open(&format!("handoff={}", &H[1..])), "handoff"),
            (open(&format!("handoff={H}A")), "handoff"),
            (open(&format!("handoff={}=", &H[1..])), "handoff"),
            (open(&format!("handoff={}+", &H[1..])), "handoff"),
            (open(&format!("handoff={}/", &H[1..])), "handoff"),
            (open(&format!("handoff={}.", &H[1..])), "handoff"),
            (open(&format!("handoff={}%41", &H[3..])), "encoded"),
            (open(&format!("handoff={}\u{e4}", &H[2..])), "characters"),
            (open(&format!("handoff={H}&handoff={H}")), "repeated"),
            (open("handoff"), "parameter"),
            (open(&format!("handoffs={H}")), "unknown"),
            (open(&format!("Handoff={H}")), "unknown"),
            (tutorial("handoff="), "handoff"),
            (tutorial(&format!("handoff={}", "a".repeat(64))), "handoff"),
            (tutorial(&format!("handoff={H}&handoff={H}")), "repeated"),
            (
                format!("mitcad://cloud/tutorial?handoff={H}&lesson=a1"),
                "missing",
            ),
            (format!("mitcad://cloud/open?handoff={H}"), "missing"),
        ];
        for (link, code) in &cases {
            assert_eq!(refused(link), *code, "{link}");
        }
        assert!(is_handoff(H));
        assert!(!is_handoff(""));
        assert!(!is_handoff(&"A".repeat(23)));
    }

    #[test]
    fn ids_are_the_services_form() {
        assert!(is_id(P));
        assert!(is_id(&P.to_uppercase()));
        assert!(!is_id(&P[1..]));
        assert!(!is_id("0f8fad5b-d9cb-469f-a165-70867728950g"));
        assert!(!is_id("0f8fad5bd-9cb-469f-a165-70867728950e"));
        assert_eq!(number("7"), Some(7));
        assert_eq!(number("999999999"), Some(MAX_VERSION));
        assert_eq!(number("+7"), None);
    }

    #[test]
    fn a_title_is_the_designs_name() {
        assert_eq!(
            design_title("parts/Hex key holder.mitcad"),
            "Hex key holder"
        );
        assert_eq!(design_title("RING.MITCAD"), "RING");
        assert_eq!(design_title("notes.txt"), "notes.txt");
    }
}
