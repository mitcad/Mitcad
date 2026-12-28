// SPDX-License-Identifier: MIT
//! Sheet rules kept in libraries (mitcad#6984, GitHub mitcad/Mitcad#1968):
//! the rules of a material, thickness, process and tooling made once and
//! used in every design. They are in My library ([`RulesPlace::User`]), in
//! This project ([`RulesPlace::Project`]) and Built-in
//! ([`RulesPlace::BuiltIn`], read only, [`built_in`]).
//!
//! - **One file per item.** A place's rules are JSON files in the folder
//!   [`RULES_DIR`] of the user's library folder
//!   ([`crate::print_library::user_library`]) or of the project's
//!   ([`crate::print_library::project_library`]). A file has its `format`
//!   ([`FORMAT`]), its `schema` version ([`SCHEMA`]) and its `rules`: one
//!   item in a library's file, any number in an exported one, so that an
//!   exported file is read as a library's is.
//! - **An item** ([`RulesItem`]) has an id unique in its place, a version,
//!   a name unique in its place, a category and a material that may be left
//!   out, and every field of [`SheetRulesDef`] as fixed numbers (mm); a bend
//!   table is its rows, never a path or the name of a shipped table alone.
//! - **Loading** ([`load_place`]): a file that cannot be read, or whose id
//!   or name another file of the place has, is reported and left out; the
//!   others load.
//! - **Import** ([`plan_import`]): a file checked whole first; items whose
//!   id the place has with other values by one choice ([`ClashChoice`]).
//!
//! A design never reads a library to rebuild: its `sheet_rules` feature is
//! a full copy with its origin ([`RulesOrigin`]). The commands that write
//! the files and take updates are the document's
//! (`document/sheet_rules_library.rs`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::features::sheet::{Allowance, Relief, ReliefKind, SheetRulesDef};
use crate::sheet::SheetReferenceSide;
use crate::sheet::process::SheetProcess;
use crate::thread_library::{ClashChoice, MAX_ID, new_id, same_length, stamp, valid_id};

/// The folder of sheet rules in the user's and in a project's library.
pub const RULES_DIR: &str = "sheet-rules";
/// The `format` of a file of sheet rules.
pub const FORMAT: &str = "mitcad-sheet-rules";
/// The schema version this MitCad writes and reads up to.
pub const SCHEMA: u32 = 1;
/// The largest file read.
pub const MAX_FILE: u64 = 16 << 20;
/// The most characters a name, a category or a material's name may have.
pub const MAX_NAME: usize = 100;

/// Where library rules are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RulesPlace {
    BuiltIn,
    User,
    Project,
}

impl RulesPlace {
    /// Nearest the design first, as the managers list their places.
    pub const ALL: [RulesPlace; 3] = [RulesPlace::Project, RulesPlace::User, RulesPlace::BuiltIn];

    /// Its name in commands, queries and origins.
    pub fn id(self) -> &'static str {
        match self {
            RulesPlace::BuiltIn => "built_in",
            RulesPlace::User => "user",
            RulesPlace::Project => "project",
        }
    }

    /// The place a command names.
    pub fn parse(text: &str) -> Result<RulesPlace, String> {
        RulesPlace::ALL
            .into_iter()
            .find(|p| p.id() == text.trim())
            .ok_or_else(|| {
                "sheet rules are in My library (`user`), This project (`project`) or Built-in \
                 (`built_in`)"
                    .to_owned()
            })
    }

    /// Its title in the interface.
    pub fn title(self) -> &'static str {
        match self {
            RulesPlace::BuiltIn => "Built-in",
            RulesPlace::User => "My library",
            RulesPlace::Project => "This project",
        }
    }
}

/// Where a design's rules came from (mitcad#6984): the place, the item's id
/// and name and the version copied, and a newer version the design kept its
/// own values over ("Keep This Design's Settings"), not offered again until
/// the library's rules change again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesOrigin {
    pub library: String,
    pub id: String,
    /// Its name when it was copied: what a computer without the library
    /// shows.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declined: Option<u32>,
    /// Only in a command: its values are the library's as they are now, so
    /// that rules chosen again take their origin again whatever values the
    /// design had. Never kept or saved.
    #[serde(default, skip_serializing)]
    pub chosen: bool,
}

impl RulesOrigin {
    /// Whether it names the same version of the same item as `other`.
    pub fn same_version(&self, other: &RulesOrigin) -> bool {
        self.library == other.library && self.id == other.id && self.version == other.version
    }

    /// Checks it: a place, an id and a version of 1 or more.
    pub fn check(&self) -> Result<(), String> {
        RulesPlace::parse(&self.library)?;
        if !valid_id(&self.id) {
            return Err("the origin of sheet rules needs the id of the library's rules".to_owned());
        }
        if self.version == 0 {
            return Err("the origin of sheet rules needs the version copied, 1 or more".to_owned());
        }
        Ok(())
    }
}

/// The material rules are for: its id, as designs and libraries name it,
/// and its name. A label only: rules never set a body's material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesMaterial {
    pub id: String,
    pub name: String,
}

/// Sheet rules of a library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesItem {
    /// Unique in its place; nothing to do with the file's name.
    pub id: String,
    /// 1 when made, more for every change of its values.
    pub version: u32,
    /// Unique in its place.
    pub name: String,
    /// Free text the lists group by; empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<RulesMaterial>,
    pub rules: SheetRulesDef<f64>,
}

/// One line of at most [`MAX_NAME`] characters; `what` names it.
fn check_line(what: &str, text: &str) -> Result<(), String> {
    if text.chars().any(char::is_control) {
        return Err(format!("{what} must be one line of text"));
    }
    if text.chars().count() > MAX_NAME {
        return Err(format!("{what} may have at most {MAX_NAME} characters"));
    }
    Ok(())
}

impl RulesItem {
    /// The item as it is stored: outer spaces taken off, a bend table's
    /// shipped name or CSV text turned into its rows, no kerf written for a
    /// kerf of 0, and corner reliefs cut at flange corners as new rules do.
    pub fn settled(mut self) -> Result<Self, String> {
        for text in [&mut self.name, &mut self.category] {
            let trimmed = text.trim();
            if trimmed.len() != text.len() {
                *text = trimmed.to_owned();
            }
        }
        self.rules.allowance.settle()?;
        self.rules.kerf = self.rules.kerf.filter(|k| *k != 0.0);
        self.rules.manufacturing = self.rules.manufacturing.filter(|m| !m.is_empty());
        self.rules.flange_corner_relief.get_or_insert(true);
        Ok(self)
    }

    /// Checks the item: its id and version, a name, and rules that a design
    /// takes.
    pub fn check(&self) -> Result<(), String> {
        if !valid_id(&self.id) {
            return Err(format!(
                "the id of sheet rules is 1 to {MAX_ID} letters, digits, hyphens, underscores or \
                 dots"
            ));
        }
        if self.version == 0 {
            return Err("the version of sheet rules is 1 or more".to_owned());
        }
        if self.name.trim().is_empty() {
            return Err("sheet rules of a library need a name".to_owned());
        }
        check_line("the name of sheet rules", &self.name)?;
        check_line("the category of sheet rules", &self.category)?;
        if let Some(material) = &self.material {
            check_line("the material of sheet rules", &material.name)?;
        }
        if self.rules.standard_box.is_some() {
            return Err("the rules of a standard box are not kept in a library".to_owned());
        }
        if self.rules.origin.is_some() {
            return Err("library rules have no origin of their own".to_owned());
        }
        self.rules.validate()
    }

    /// Whether `other` has the same values: another name, category or
    /// material is no other value.
    pub fn same_values(&self, other: &RulesItem) -> bool {
        same_rules(&self.rules, &other.rules)
    }

    /// Whether it is for the material `id` named `name`.
    pub fn is_for(&self, id: &str, name: &str) -> bool {
        let name = name.trim();
        self.material.as_ref().is_some_and(|m| {
            m.id == id || (!name.is_empty() && m.name.trim().eq_ignore_ascii_case(name))
        })
    }
}

/// Whether two rules have the same values, in whatever units they were
/// given; where they came from and a standard box's options are no values.
pub fn same_rules(a: &SheetRulesDef<f64>, b: &SheetRulesDef<f64>) -> bool {
    let values = |rules: &SheetRulesDef<f64>| {
        let mut rules = rules.clone();
        rules.origin = None;
        rules.standard_box = None;
        rules.flange_corner_relief = None;
        rules.kerf = rules.kerf.filter(|k| *k != 0.0);
        // A default given is no other value than one left out (mitcad#7292).
        rules.manufacturing = Some(rules.manufacturing.unwrap_or_default().filled());
        serde_json::to_value(rules).unwrap_or(Value::Null)
    };
    same_value(&values(a), &values(b))
}

fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => match (a.as_f64(), b.as_f64()) {
            (Some(a), Some(b)) => same_length(a, b),
            _ => a == b,
        },
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_value(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, a)| b.get(key).is_some_and(|b| same_value(a, b)))
        }
        _ => a == b,
    }
}

/// A file of sheet rules.
#[derive(Serialize)]
struct RulesFile<'a> {
    format: &'static str,
    schema: u32,
    rules: &'a [RulesItem],
}

/// The text of a file with `items`.
pub fn file_text(items: &[RulesItem]) -> String {
    let file = RulesFile {
        format: FORMAT,
        schema: SCHEMA,
        rules: items,
    };
    let mut text = serde_json::to_string_pretty(&file).expect("sheet rules write as JSON");
    text.push('\n');
    text
}

/// The record an item of a file is, as problems name it.
fn record_name(index: usize, item: &Value) -> String {
    match item
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        Some(name) => format!("rules {} ({name})", index + 1),
        None => format!("rules {}", index + 1),
    }
}

/// A file read and checked whole: its items, or what is wrong with it.
pub fn parse_file(data: &[u8]) -> Result<Vec<RulesItem>, String> {
    let value: Value = serde_json::from_slice(data).map_err(|e| format!("not a JSON file: {e}"))?;
    let Some(object) = value.as_object() else {
        return Err("not a file of sheet rules".to_owned());
    };
    if object.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err("not a file of sheet rules".to_owned());
    }
    let schema = object.get("schema").and_then(Value::as_u64).unwrap_or(0);
    if schema == 0 {
        return Err("a file of sheet rules needs its schema version".to_owned());
    }
    if schema > u64::from(SCHEMA) {
        return Err("written by a newer MitCad: not loaded".to_owned());
    }
    if let Some(key) = object
        .keys()
        .find(|k| !matches!(k.as_str(), "format" | "schema" | "rules"))
    {
        return Err(format!("unknown field `{key}`"));
    }
    let records = object
        .get("rules")
        .and_then(Value::as_array)
        .ok_or_else(|| "its rules must be a list".to_owned())?;
    let mut items: Vec<RulesItem> = Vec::with_capacity(records.len());
    for (index, record) in records.iter().enumerate() {
        let problem = |message: String| format!("{}: {message}", record_name(index, record));
        let item: RulesItem =
            serde_json::from_value(record.clone()).map_err(|e| problem(e.to_string()))?;
        let item = item.settled().map_err(problem)?;
        item.check().map_err(problem)?;
        if items.iter().any(|i| i.id == item.id) {
            return Err(problem(
                "the file has other rules of the same id".to_owned(),
            ));
        }
        if items.iter().any(|i| i.name == item.name) {
            return Err(problem(
                "the file has other rules of the same name".to_owned(),
            ));
        }
        items.push(item);
    }
    Ok(items)
}

/// Rules of a place as they were read from their file.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredRules {
    pub item: RulesItem,
    pub file: PathBuf,
    /// The file's content told apart from another ([`stamp`]): a file
    /// changed outside MitCad since the window read it is not overwritten.
    pub stamp: String,
}

/// A file of a place that did not load, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct RulesProblem {
    pub file: PathBuf,
    pub message: String,
}

impl RulesProblem {
    /// One line: the file's name and the message.
    pub fn text(&self) -> String {
        let file = self
            .file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        format!("{file}: {}", self.message)
    }
}

/// A place's rules, and the files that did not load.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaceRules {
    pub place: RulesPlace,
    /// Its folder, when it has one (Built-in and no project: none).
    pub folder: Option<PathBuf>,
    /// By category, then by name.
    pub rules: Vec<StoredRules>,
    pub problems: Vec<RulesProblem>,
}

impl PlaceRules {
    fn empty(place: RulesPlace, folder: Option<&Path>) -> Self {
        Self {
            place,
            folder: folder.map(Path::to_path_buf),
            rules: Vec::new(),
            problems: Vec::new(),
        }
    }

    pub fn find(&self, id: &str) -> Option<&StoredRules> {
        self.rules.iter().find(|r| r.item.id == id)
    }

    fn has_name(&self, name: &str) -> bool {
        self.rules.iter().any(|r| r.item.name == name.trim())
    }

    /// Whether rules other than `except` have the name.
    pub fn name_taken(&self, name: &str, except: Option<&str>) -> bool {
        self.rules
            .iter()
            .any(|r| r.item.name == name.trim() && Some(r.item.id.as_str()) != except)
    }

    /// `name`, else `name (2)`, `name (3)`, ... the first the place does
    /// not have.
    pub fn free_name(&self, name: &str) -> String {
        numbered(name, |n| self.has_name(n))
    }

    /// An id the place does not have.
    pub fn free_id(&self) -> String {
        new_id(|id| self.find(id).is_some())
    }

    fn sort(&mut self) {
        self.rules.sort_by_cached_key(|r| {
            (
                r.item.category.to_lowercase(),
                r.item.name.to_lowercase(),
                r.item.id.clone(),
            )
        });
    }
}

/// `name`, else `name (2)`, `name (3)`, ... the first that is not taken; a
/// long name is cut so that it still has at most [`MAX_NAME`] characters.
pub(crate) fn numbered(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let name = name.trim();
    if !taken(name) {
        return name.to_owned();
    }
    (2..)
        .map(|n| {
            let end = format!(" ({n})");
            let start: String = name.chars().take(MAX_NAME - end.len()).collect();
            format!("{}{end}", start.trim_end())
        })
        .find(|candidate| !taken(candidate))
        .expect("a free name")
}

/// Loads a place's folder: each file with its one item. A file that cannot
/// be read, or whose id or name an earlier one has, is a problem.
pub fn load_place(place: RulesPlace, folder: Option<&Path>) -> PlaceRules {
    if place == RulesPlace::BuiltIn {
        let mut out = PlaceRules::empty(place, None);
        out.rules = built_in()
            .iter()
            .map(|item| StoredRules {
                item: item.clone(),
                file: PathBuf::new(),
                stamp: String::new(),
            })
            .collect();
        return out;
    }
    let mut out = PlaceRules::empty(place, folder);
    let Some(entries) = folder.and_then(|f| std::fs::read_dir(f).ok()) else {
        return out;
    };
    let mut files: Vec<(PathBuf, u64)> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let meta = e.metadata().ok().filter(std::fs::Metadata::is_file)?;
            Some((e.path(), meta.len()))
        })
        .filter(|(path, _)| {
            path.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("json"))
                && !path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .collect();
    files.sort();
    for (file, length) in files {
        let read = if length > MAX_FILE {
            Err("the file is too large".to_owned())
        } else {
            std::fs::read(&file)
                .map_err(|e| e.to_string())
                .and_then(|data| {
                    let mut items = parse_file(&data)?;
                    match (items.pop(), items.is_empty()) {
                        (Some(item), true) => Ok(StoredRules {
                            item,
                            file: file.clone(),
                            stamp: stamp(&data),
                        }),
                        _ => Err(
                            "a library's file holds one item: use Import for a file of several"
                                .to_owned(),
                        ),
                    }
                })
        };
        let read = read.and_then(|read| {
            if out.find(&read.item.id).is_some() {
                Err("another file of the library has rules of the same id".to_owned())
            } else if out.has_name(&read.item.name) {
                Err("another file of the library has rules of the same name".to_owned())
            } else {
                Ok(read)
            }
        });
        match read {
            Ok(read) => out.rules.push(read),
            Err(message) => out.problems.push(RulesProblem { file, message }),
        }
    }
    out.sort();
    out
}

/// The folders of the user's and the project's sheet rules.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RulesFolders {
    pub user: Option<PathBuf>,
    pub project: Option<PathBuf>,
}

impl RulesFolders {
    /// This computer's user library and the library of the project in
    /// `project` (its folder), when the design is in one.
    pub fn of(project: Option<&Path>) -> Self {
        Self {
            user: crate::print_library::user_library().map(|f| f.join(RULES_DIR)),
            project: project.map(|p| crate::print_library::project_library(p).join(RULES_DIR)),
        }
    }

    pub fn get(&self, place: RulesPlace) -> Option<&Path> {
        match place {
            RulesPlace::BuiltIn => None,
            RulesPlace::User => self.user.as_deref(),
            RulesPlace::Project => self.project.as_deref(),
        }
    }

    /// The folder a command writes in.
    pub fn writable(&self, place: RulesPlace) -> Result<&Path, String> {
        self.get(place).ok_or_else(|| match place {
            RulesPlace::BuiltIn => {
                "the built-in sheet rules are MitCad's and cannot change: duplicate them into My \
                 library or This project"
                    .to_owned()
            }
            RulesPlace::User => "there is no user library folder".to_owned(),
            RulesPlace::Project => {
                "the design is in no project: save it in a project folder first".to_owned()
            }
        })
    }
}

/// Every place loaded.
#[derive(Debug, Clone, PartialEq)]
pub struct RulesLibrary {
    /// In the order of [`RulesPlace::ALL`].
    pub places: Vec<PlaceRules>,
}

impl RulesLibrary {
    pub fn load(folders: &RulesFolders) -> Self {
        Self {
            places: RulesPlace::ALL
                .into_iter()
                .map(|place| load_place(place, folders.get(place)))
                .collect(),
        }
    }

    pub fn place(&self, place: RulesPlace) -> Option<&PlaceRules> {
        self.places.iter().find(|p| p.place == place)
    }

    pub fn find(&self, place: RulesPlace, id: &str) -> Option<&RulesItem> {
        self.place(place)?.find(id).map(|r| &r.item)
    }

    /// The library's item an origin names, whatever its version.
    pub fn of_origin(&self, origin: &RulesOrigin) -> Option<(RulesPlace, &RulesItem)> {
        let place = RulesPlace::parse(&origin.library).ok()?;
        Some((place, self.find(place, &origin.id)?))
    }
}

/// How a command names library rules: `{"library": "user", "id": "…"}`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesChoice {
    pub library: String,
    pub id: String,
}

/// A path in `folder` for new rules named `name`: the name in lower case
/// with `-` between words, a number added when a file or `taken` has it.
pub fn new_file(folder: &Path, name: &str, taken: &BTreeSet<PathBuf>) -> PathBuf {
    let base = match crate::print_profile::slug(name) {
        slug if slug.is_empty() || slug == "profile" => "rules".to_owned(),
        slug => slug,
    };
    std::iter::once(format!("{base}.json"))
        .chain((2..).map(|n| format!("{base}-{n}.json")))
        .map(|file| folder.join(file))
        .find(|path| !taken.contains(path) && !path.exists())
        .expect("a free file name")
}

/// What an import does: the files it writes and the names of the rules by
/// what happens to them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RulesImport {
    pub writes: Vec<(PathBuf, String)>,
    pub added: Vec<String>,
    pub replaced: Vec<String>,
    /// The place has them with the same values.
    pub matched: Vec<String>,
    /// Clashing rules left as the place has them (Keep Existing).
    pub kept: Vec<String>,
    /// The place has rules of their id with other values.
    pub clashes: Vec<String>,
}

/// Plans importing the file `data` into `place` (its folder `folder`):
/// checked whole first; nothing is written here. `known` is the newest
/// version a design has of an id of the place. Without `choice`, clashing
/// rules fail the plan.
pub fn plan_import(
    place: &PlaceRules,
    folder: &Path,
    data: &[u8],
    choice: Option<ClashChoice>,
    known: &dyn Fn(&str) -> u32,
) -> Result<RulesImport, String> {
    let items = parse_file(data)?;
    if items.is_empty() {
        return Err("the file has no sheet rules".to_owned());
    }
    let mut plan = RulesImport::default();
    let mut ids: BTreeSet<String> = place.rules.iter().map(|r| r.item.id.clone()).collect();
    ids.extend(items.iter().map(|i| i.id.clone()));
    let mut names: BTreeSet<String> = place.rules.iter().map(|r| r.item.name.clone()).collect();
    let mut files = BTreeSet::new();
    let mut add = |mut item: RulesItem, names: &mut BTreeSet<String>, plan: &mut RulesImport| {
        item.name = numbered(&item.name, |n| names.contains(n));
        names.insert(item.name.clone());
        let file = new_file(folder, &item.name, &files);
        files.insert(file.clone());
        plan.added.push(item.name.clone());
        plan.writes
            .push((file, file_text(std::slice::from_ref(&item))));
    };
    for item in items {
        let Some(existing) = place.find(&item.id) else {
            add(item, &mut names, &mut plan);
            continue;
        };
        let there = &existing.item;
        if there.same_values(&item) {
            plan.matched.push(there.name.clone());
            continue;
        }
        plan.clashes.push(there.name.clone());
        match choice {
            None => {}
            Some(ClashChoice::KeepExisting) => plan.kept.push(there.name.clone()),
            Some(ClashChoice::Replace) => {
                names.remove(&there.name);
                let name = numbered(&item.name, |n| names.contains(n));
                names.insert(name.clone());
                let version = there
                    .version
                    .max(item.version)
                    .max(known(&item.id))
                    .saturating_add(1);
                let replaced = RulesItem {
                    name,
                    version,
                    ..item
                };
                plan.replaced.push(replaced.name.clone());
                plan.writes.push((
                    existing.file.clone(),
                    file_text(std::slice::from_ref(&replaced)),
                ));
            }
            Some(ClashChoice::KeepBoth) => {
                let id = new_id(|id| ids.contains(id));
                ids.insert(id.clone());
                let both = RulesItem {
                    id,
                    version: 1,
                    ..item
                };
                add(both, &mut names, &mut plan);
            }
        }
    }
    if choice.is_none() && !plan.clashes.is_empty() {
        return Err(format!(
            "the library has these rules with other values ({}): choose Keep Existing, Replace or \
             Keep Both",
            plan.clashes.join(", ")
        ));
    }
    Ok(plan)
}

/// The built-in rules of a material: its id, its name, their category, and
/// the thicknesses with their inside radii (mm).
type MaterialRules = (
    &'static str,
    &'static str,
    &'static str,
    &'static [(f64, f64)],
);

const BUILT_IN: [MaterialRules; 3] = [
    (
        "aluminum",
        "Aluminum",
        "Aluminum",
        &[(1.0, 1.0), (1.5, 1.5), (2.0, 2.0), (3.0, 4.0)],
    ),
    (
        "stainless_steel",
        "Stainless steel",
        "Stainless Steel",
        &[(1.0, 1.0), (1.5, 2.0), (2.0, 3.0), (3.0, 4.0)],
    ),
    (
        "steel",
        "Steel",
        "Steel",
        &[(1.0, 1.0), (1.5, 1.5), (2.0, 2.0), (3.0, 3.0)],
    ),
];

/// The rules MitCad brings: common thicknesses of steel, stainless steel
/// and aluminum with their usual inside radius, the K-factor the shipped
/// bend tables have for that radius and thickness
/// ([`crate::sheet::allowance_table::BendTablePreset`]), and round reliefs
/// as wide as the sheet is thick that reach the bend's end. Starting
/// values: a shop's own are calibrated on its press.
pub fn built_in() -> &'static [RulesItem] {
    static ITEMS: LazyLock<Vec<RulesItem>> = LazyLock::new(|| {
        let mut items = Vec::new();
        for (material, material_name, category, sizes) in BUILT_IN {
            for &(thickness, radius) in sizes {
                let factor = (0.65 + 0.5 * (radius / thickness).log10()).clamp(0.0, 1.0);
                let relief = || Relief {
                    kind: ReliefKind::Round,
                    width: thickness,
                    depth: radius + thickness,
                };
                let tenths = (thickness * 10.0).round();
                items.push(RulesItem {
                    id: format!("mitcad-{}-{tenths}", material.replace('_', "-")),
                    version: 1,
                    name: format!("{category} {thickness} mm"),
                    category: category.to_owned(),
                    material: Some(RulesMaterial {
                        id: material.to_owned(),
                        name: material_name.to_owned(),
                    }),
                    rules: SheetRulesDef {
                        thickness,
                        bend_radius: radius,
                        allowance: Allowance::KFactor {
                            k: (factor * 500.0).round() / 1000.0,
                        },
                        reference_side: SheetReferenceSide::Front,
                        bend_relief: relief(),
                        corner_relief: relief(),
                        process: Some(SheetProcess::Metal),
                        kerf: None,
                        flute: None,
                        standard_box: None,
                        flange_corner_relief: Some(true),
                        origin: None,
                        manufacturing: None,
                    },
                });
            }
        }
        items
    });
    &ITEMS
}

#[cfg(test)]
#[path = "sheet_rules_library_tests.rs"]
mod tests;
