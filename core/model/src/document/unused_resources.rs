// SPDX-License-Identifier: MIT
//! Optimize Design (mitcad#5143): the resources a design keeps that
//! nothing in it uses, with what each adds to the design file, and their
//! removal in one undo step (`reference/app-and-agents.md`, "Optimize Design: unused
//! resources").
//!
//! The kinds ([`ResourceKind`]): the texture sets fetched for library
//! appearances, the design's appearances, materials, printer and process
//! profiles, sketch blocks, own property types, CAM machines, posts of the
//! user's own and tool holders, tables and user parameters.
//!
//! **What uses an item.** One use finder per kind ([`Analysis::uses`]),
//! read from two sources: the design's file form as it is written
//! ([`crate::file::single_file`]), so that every place that names an item
//! counts, also one added later (a body's or a face's appearance, a
//! component's, a material's list, an occurrence's look, a linked body's
//! record, a Flex item, a filament change, a plastic rule, a binding's
//! expression, a parameter's, a table cell or a configuration value naming
//! it), and the model's own checks of the kinds whose uses are no names in
//! the file (a sketch block's instances, a property type's properties, a
//! user parameter's users and dependents, a table's readers). A text names
//! an appearance, a material or a library look when it is its id or its
//! name, or has it as a quoted literal (`'Oak'`, an expression that can
//! evaluate to it); a table or a user parameter when it holds its name as
//! a word of an expression. When unsure, an item counts as used: a name
//! that only happens to match keeps an item, which is harmless. The
//! design's own copy of the default material is always used (it stands
//! for every body without a material). So are the property types the print
//! settings keep for themselves, which are never listed.
//!
//! A use from inside another item of the kinds (a material's list naming
//! an appearance, a parameter's formula naming a parameter or a table, a
//! block holding another, a machine's tools naming a holder) is a use by
//! that item: once it is removed too, the use is gone. The listing repeats
//! until nothing more is freed, so an appearance used only by an unused
//! material is listed with it ([`UnusedResource::freed_by`]).
//!
//! **A material's look** (mitcad#5654, mitcad#6411). A library look's set
//! that only materials name is used while a body shows the look
//! ([`Document::looks_shown`]): a body made of such a material (its own, a
//! component's up its path, or the default material for one with none)
//! without an appearance of its own or its component's covering it, nor
//! one on every face. That is read from the evaluated design with the
//! model's own resolution of a body's material and look, also with
//! suppressed, failed or rolled-back features (mitcad#5692). So a name of
//! a material (a body's, a component's, a filament change's) is no use of
//! its looks, and neither is the entry of a design's own material that
//! something names: not its look, nor the others it offers. Two such
//! names do count: the entry of an own material that nothing names (an
//! unused item, which the file keeps with what it lists), and, while a
//! body's material follows an expression, a text that can give it another
//! material (a quoted literal, a table's cell): that material's look.
//! Where it is not known what the bodies show (a feature after the
//! timeline marker that may make bodies, the design not evaluated, edited
//! in place, a state read from a file alone), every material the file
//! names, and the default one, uses its looks.
//!
//! **The save uses the same finder** (mitcad#5156): the sets of library
//! looks the file leaves out (mitcad#5142,
//! [`DocState::library_looks_in_use`]) are those [`library_looks_used`]
//! does not find used: nothing is removed together with them, so a use
//! from inside an item that is unused itself still keeps a set, as that
//! item stays in the file.
//!
//! **Sizes.** What an item adds to the file as its file form writes it:
//! its entry, pretty-printed where the file has it, and the images only it
//! uses, as base64 (an image shared with an item that stays is not
//! counted; one shared by several listed items counts with the first). A
//! material's hand-set purge volumes go with it and count with it. A
//! library look's set that the save leaves out because nothing uses its
//! look (mitcad#5142) is not listed: the file does not hold it, so it
//! frees nothing (it stays in the open design for undo and is gone once
//! the design is reopened). A set only unused items use is in the file
//! and is listed with them.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::Value;

use super::{DocState, Document, ModelError, invalid};
use crate::cam::engine::my_post::PREFIX as MY_POST;
use crate::cam::library::HolderFile;
use crate::expr::ParamKind;
use crate::features::FeatureDef;
use crate::ids::{BodyUid, ComponentUid};
use crate::kernel::Kernel;
use crate::material;
use crate::parameters::ParamId;
use crate::print_profile::ProfileKind;
use crate::properties::same_name;
use crate::recompute::FeatureStatus;

/// The kinds of resources Optimize Design lists, in the order it lists
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResourceKind {
    /// A texture set fetched for a library appearance (mitcad#4092), by
    /// the library appearance's id.
    LibraryTexture,
    /// A design's own appearance.
    Appearance,
    /// A design's own material.
    Material,
    /// A printer or process profile.
    PrintProfile,
    /// A sketch block, by its number.
    SketchBlock,
    /// An own property type, by its name.
    PropertyType,
    /// A CAM machine.
    CamMachine,
    /// A CAM post of the user's own the design keeps.
    CamPost,
    /// A tool holder of the user's own the design keeps.
    CamHolder,
    /// A table, by its name.
    Table,
    /// A user parameter, by its name.
    Parameter,
}

impl ResourceKind {
    pub const ALL: [ResourceKind; 11] = [
        ResourceKind::LibraryTexture,
        ResourceKind::Appearance,
        ResourceKind::Material,
        ResourceKind::PrintProfile,
        ResourceKind::SketchBlock,
        ResourceKind::PropertyType,
        ResourceKind::CamMachine,
        ResourceKind::CamPost,
        ResourceKind::CamHolder,
        ResourceKind::Table,
        ResourceKind::Parameter,
    ];

    /// The kind's key in the API (`library_texture`, `appearance`, …).
    pub const fn key(self) -> &'static str {
        match self {
            ResourceKind::LibraryTexture => "library_texture",
            ResourceKind::Appearance => "appearance",
            ResourceKind::Material => "material",
            ResourceKind::PrintProfile => "print_profile",
            ResourceKind::SketchBlock => "sketch_block",
            ResourceKind::PropertyType => "property_type",
            ResourceKind::CamMachine => "cam_machine",
            ResourceKind::CamPost => "cam_post",
            ResourceKind::CamHolder => "cam_holder",
            ResourceKind::Table => "table",
            ResourceKind::Parameter => "parameter",
        }
    }

    /// The kind of an API key, None for another text.
    pub fn from_key(key: &str) -> Option<ResourceKind> {
        ResourceKind::ALL.into_iter().find(|kind| kind.key() == key)
    }

    /// The kind in words, for messages.
    pub const fn words(self) -> &'static str {
        match self {
            ResourceKind::LibraryTexture => "texture of the library appearance",
            ResourceKind::Appearance => "appearance",
            ResourceKind::Material => "material",
            ResourceKind::PrintProfile => "print profile",
            ResourceKind::SketchBlock => "sketch block",
            ResourceKind::PropertyType => "property type",
            ResourceKind::CamMachine => "CAM machine",
            ResourceKind::CamPost => "CAM post",
            ResourceKind::CamHolder => "tool holder",
            ResourceKind::Table => "table",
            ResourceKind::Parameter => "user parameter",
        }
    }
}

/// An item of a resource kind: its kind and its id (a parameter's, a
/// table's and a property type's name, a sketch block's number).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResourceRef {
    pub kind: ResourceKind,
    pub id: String,
}

/// An item nothing in the design uses ([`Document::unused_resources`]).
#[derive(Debug, Clone, PartialEq)]
pub struct UnusedResource {
    pub kind: ResourceKind,
    pub id: String,
    /// Its name as the design shows it.
    pub name: String,
    /// What it adds to the design file.
    pub bytes: u64,
    /// The listed items whose removal frees it: it is used only by them,
    /// so it can go only with them. Empty for an item nothing uses.
    pub freed_by: Vec<ResourceRef>,
}

/// What [`Document::remove_unused_resources`] removed.
#[derive(Debug, Clone, PartialEq)]
pub struct RemovedResources {
    /// The items, in the order of the kinds and the design.
    pub removed: Vec<ResourceRef>,
    /// What they added to the design file.
    pub bytes: u64,
}

/// The undo step's name.
const UNDO_LABEL: &str = "Optimize Design";

impl<K: Kernel> Document<K> {
    /// The resources nothing in the design uses, by kind in the order of
    /// [`ResourceKind::ALL`], each kind's in the design's order, with what
    /// each adds to the design file. Nothing changes.
    pub fn unused_resources(&self) -> Vec<UnusedResource> {
        let Some(file) = design_file(&self.state) else {
            return Vec::new();
        };
        let shown = self.looks_shown(&self.state);
        let analysis = Analysis::new(&self.state, &file, shown.as_ref());
        let unused = analysis.unused();
        let sizes = analysis.sizes(&self.state, &unused);
        // A library look's set the file does not hold is not listed: the
        // save leaves it out already (mitcad#5142).
        let mut listed: Vec<UnusedResource> = unused
            .iter()
            .filter(|&&i| analysis.stored(i))
            .map(|&i| {
                let candidate = &analysis.candidates[i];
                UnusedResource {
                    kind: candidate.kind,
                    id: candidate.id.clone(),
                    name: candidate.name.clone(),
                    bytes: sizes.get(&i).copied().unwrap_or(0),
                    freed_by: analysis.uses[i]
                        .by
                        .iter()
                        .map(|&j| analysis.candidates[j].reference())
                        .collect(),
                }
            })
            .collect();
        listed.sort_by_key(|item| item.kind);
        listed
    }

    /// Removes resources nothing uses, as one undo step (`Optimize
    /// Design`) that recomputes nothing. Each item is checked now: one
    /// that something uses (other than the items removed with it), an
    /// unknown one, or no item at all is refused in words, and nothing is
    /// removed. A material takes its hand-set purge volumes with it, as
    /// `delete_material` does; a library look's set goes as
    /// `embed_library_texture` with none takes it away, but as an undo
    /// step. Returns the items and what they added to the design file.
    pub fn remove_unused_resources(
        &mut self,
        items: &[ResourceRef],
    ) -> Result<RemovedResources, ModelError> {
        if items.is_empty() {
            return Err(invalid("Choose at least one unused item to remove."));
        }
        let file = design_file(&self.state)
            .ok_or_else(|| invalid("The design cannot be read to find what it uses."))?;
        let shown = self.looks_shown(&self.state);
        let analysis = Analysis::new(&self.state, &file, shown.as_ref());
        let mut chosen: BTreeSet<usize> = BTreeSet::new();
        for item in items {
            let index = analysis.index(item).ok_or_else(|| {
                invalid(format!(
                    "The design has no {} {}.",
                    item.kind.words(),
                    item.id
                ))
            })?;
            chosen.insert(index);
        }
        for &i in &chosen {
            let uses = &analysis.uses[i];
            if uses.other || !uses.by.iter().all(|j| chosen.contains(j)) {
                let candidate = &analysis.candidates[i];
                return Err(invalid(format!(
                    "The {} {} is in use: nothing was removed.",
                    candidate.kind.words(),
                    candidate.name
                )));
            }
        }
        let sizes = analysis.sizes(&self.state, &chosen);
        let mut removed: Vec<(ResourceRef, usize)> = chosen
            .iter()
            .map(|&i| (analysis.candidates[i].reference(), i))
            .collect();
        removed.sort_by(|(a, i), (b, j)| a.kind.cmp(&b.kind).then(i.cmp(j)));
        let removed: Vec<ResourceRef> = removed.into_iter().map(|(item, _)| item).collect();
        let bytes = sizes.values().sum();
        let taken = removed.clone();
        self.apply_with(move |state| {
            remove_from(state, &taken)?;
            Ok((UNDO_LABEL.to_owned(), (), false))
        })?;
        Ok(RemovedResources { removed, bytes })
    }

    /// The library looks with an embedded set that a body of the design
    /// shows (mitcad#5654, mitcad#6411), for `state`, the state a save
    /// writes or Optimize Design reads: the look of a body, placed
    /// anywhere or in a component placed nowhere, linked bodies and
    /// machined pieces included ([`Self::body_look`]: its own appearance,
    /// that of a body it was made from or of the component whose default
    /// material it takes, else that of the material it is made of), on at
    /// least one face: a body whose every face has an appearance of its
    /// own shows none of its material's look (mitcad#5692). So is the look
    /// a face keeps of the body it came from (Keep Appearances,
    /// [`Self::kept_face_looks`]), which can be that body's material's.
    ///
    /// Read from the evaluation of `state`'s timeline, which holds every
    /// body the design shows (mitcad#5692): a suppressed feature makes no
    /// body, and a failed one leaves the bodies it was given as they were,
    /// which the evaluation holds. A feature after the timeline marker is
    /// not evaluated, but the file keeps it, so the bodies it would make
    /// matter: one that makes no body and puts none in a new component (a
    /// sketch, a construction feature, a fillet, a move without copies)
    /// changes no body's look, any other may.
    ///
    /// None when it is not known, and then every material the design names
    /// counts as shown:
    /// - a feature after the marker, not suppressed, that may make bodies
    ///   ([`may_make_bodies`]): a body the evaluation does not hold could
    ///   show the look once the marker passes it;
    /// - the evaluation is not of `state` (not every feature has its
    ///   result, in the timeline's order, with the status the marker and
    ///   the suppression of `state` give it: the design opened and not yet
    ///   evaluated, or a state other than the document's);
    /// - the design is edited in place: its bodies are those of the edit;
    /// - `state` gives the bodies other materials or looks than the
    ///   document, which the document's resolution would not read.
    ///
    /// Also None when the design holds no set: nothing is decided by it
    /// then.
    pub(crate) fn looks_shown(&self, state: &DocState) -> Option<BTreeSet<String>> {
        let embedded: BTreeSet<&str> = state
            .library_looks
            .iter()
            .filter(|look| look.texture.is_some())
            .map(|look| look.id.as_str())
            .collect();
        if embedded.is_empty() {
            return None;
        }
        let marker = state.marker.min(state.features.len());
        let evaluated = self.result.results.len() == state.features.len()
            && self
                .result
                .results
                .iter()
                .zip(&state.features)
                .enumerate()
                .all(|(position, (result, entry))| {
                    result.uid == entry.uid
                        && match &result.status {
                            FeatureStatus::Ok | FeatureStatus::Failed(_) => {
                                position < marker && !entry.suppressed
                            }
                            FeatureStatus::Suppressed => position < marker && entry.suppressed,
                            FeatureStatus::RolledBack => {
                                position >= marker
                                    && (entry.suppressed || !may_make_bodies(&entry.def))
                            }
                        }
                });
        let same_looks = std::ptr::eq(state, &self.state)
            || state.materials == self.state.materials
                && state.body_attributes == self.state.body_attributes
                && state.component_materials == self.state.component_materials
                && state.component_appearances == self.state.component_appearances
                && state.feature_appearances == self.state.feature_appearances;
        if self.in_place.is_some() || !evaluated || !same_looks {
            return None;
        }
        // Each placement by its path (a component up it may give another
        // material), then every body by its own component and the root's
        // (also one of a component placed nowhere).
        let placed = self.instances();
        let bodies = placed
            .iter()
            .map(|i| (i.body, Some(i.path.as_slice())))
            .chain(self.result.bodies.keys().map(|uid| (*uid, None)));
        let mut shown: BTreeSet<String> = BTreeSet::new();
        let mut read: BTreeSet<BodyUid> = BTreeSet::new();
        for (uid, path) in bodies {
            if shown.len() == embedded.len() {
                break;
            }
            // A machined piece goes by the body it stands for (mitcad#2131);
            // its cut faces have no appearance of their own.
            let machined = self.result.machined.replaced_by(uid);
            let uid = machined.unwrap_or(uid);
            if read.insert(uid) {
                for kept in self.kept_face_looks(uid) {
                    if embedded.contains(kept.appearance.as_str()) {
                        shown.insert(kept.appearance);
                    }
                }
            }
            if let Some(look) = self.body_look(uid, path)
                && embedded.contains(look)
                && !shown.contains(look)
                && (machined.is_some() || !self.every_face_painted(uid))
            {
                shown.insert(look.to_owned());
            }
        }
        Some(shown)
    }

    /// Whether every face of a body at the marker has an appearance of its
    /// own that the design has (mitcad#5692, as
    /// [`Self::face_appearance_indices`] finds the faces): then none shows
    /// the body's look. False for a body without faces or not at the
    /// marker.
    fn every_face_painted(&self, uid: BodyUid) -> bool {
        let painted = self.face_appearance_indices(uid);
        if painted.is_empty() {
            return false;
        }
        let Some(count) = self
            .body_shape(uid)
            .and_then(|shape| self.kernel().faces(shape).ok())
            .map(|faces| faces.len())
            .filter(|&count| count > 0)
        else {
            return false;
        };
        let mut covered = vec![false; count];
        for (appearance, faces) in &painted {
            if self.appearance(appearance).is_none() {
                continue;
            }
            for &face in faces {
                if let Some(slot) = covered.get_mut(face) {
                    *slot = true;
                }
            }
        }
        covered.iter().all(|&c| c)
    }
}

/// Whether a feature after the timeline marker may give the design a body
/// the evaluation at the marker does not hold, or move one into a new
/// component (whose material it then takes), once the marker passes it
/// (mitcad#5692): a feature that can create bodies
/// ([`crate::features::FeatureInfo::creates_bodies`]: a new body, pieces
/// of a split, copies), one that makes a new component, and a base
/// feature (bodies stored in it, or the components of a linked design).
fn may_make_bodies(def: &FeatureDef) -> bool {
    matches!(def, FeatureDef::Base(_)) || def.info().creates_bodies() || def.info().new_component()
}

/// The design file of `state` as its file form writes it, read; None
/// when it cannot be read (never: the writer writes JSON).
fn design_file(state: &DocState) -> Option<Value> {
    serde_json::from_str(&crate::file::single_file(state)).ok()
}

/// Whether an own property type is one the print settings keep for
/// themselves (a profile choice, `Print printer profile`, or a print
/// key's choice, `Print <key>`): the design keeps it in step with its
/// profiles and keys, so it is never listed.
fn print_made_type(name: &str) -> bool {
    ProfileKind::ALL
        .iter()
        .any(|kind| same_name(kind.choice_type(), name))
        || name
            .trim()
            .strip_prefix("Print ")
            .is_some_and(|key| crate::print_keys::key(key.trim()).is_some())
}

/// An item of the design that could be unused.
struct Candidate {
    kind: ResourceKind,
    id: String,
    name: String,
}

impl Candidate {
    fn reference(&self) -> ResourceRef {
        ResourceRef {
            kind: self.kind,
            id: self.id.clone(),
        }
    }
}

/// Every item of the kinds the design has, in the kinds' order.
fn candidates(state: &DocState) -> Vec<Candidate> {
    let mut out = Vec::new();
    let mut push = |kind: ResourceKind, id: &str, name: &str| {
        out.push(Candidate {
            kind,
            id: id.to_owned(),
            name: if name.trim().is_empty() { id } else { name }.to_owned(),
        });
    };
    for look in &state.library_looks {
        if look.texture.is_some() {
            push(ResourceKind::LibraryTexture, &look.id, &look.name);
        }
    }
    for appearance in &state.appearances {
        push(ResourceKind::Appearance, &appearance.id, &appearance.name);
    }
    for material in &state.materials {
        push(ResourceKind::Material, &material.id, &material.name);
    }
    for profile in &state.print_profiles {
        push(ResourceKind::PrintProfile, &profile.id, &profile.name);
    }
    for block in &state.sketch_blocks {
        push(
            ResourceKind::SketchBlock,
            &block.id.to_string(),
            &block.name,
        );
    }
    for ty in &state.properties.types {
        if !print_made_type(&ty.name) {
            push(ResourceKind::PropertyType, &ty.name, &ty.name);
        }
    }
    for machine in &state.cam.machines {
        push(ResourceKind::CamMachine, &machine.id, &machine.machine.name);
    }
    for post in &state.cam.posts {
        let name = post.post.get("name").and_then(Value::as_str).unwrap_or("");
        push(ResourceKind::CamPost, &post.id, name);
    }
    for holder in &state.cam.holders {
        let name = holder
            .holder
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("");
        push(ResourceKind::CamHolder, &holder.id, name);
    }
    for table in state.tables.iter() {
        push(ResourceKind::Table, &table.name, &table.name);
    }
    for parameter in state.parameters.iter() {
        if parameter.kind() == ParamKind::User {
            push(ResourceKind::Parameter, parameter.name(), parameter.name());
        }
    }
    out
}

/// Texts longer than this are data (a B-rep, an image, a point cloud),
/// never a name or an expression: not read.
const LONG_TEXT: usize = 64 * 1024;

/// The top-level fields of the file that name no item: its format, the
/// images' data, the statistics, the trial that saved it, the preview, the
/// saved conversation, the purge volumes and nozzle assignments, which go
/// with their materials, the names linked designs gave their joints and
/// which of their components are from libraries or files, what failed in them, what was taken through them, how
/// the components linking them were named, the masses given in them, what components with options were
/// when they last built, what the rows of copied library parts set, which
/// directions follow their bodies, and the order of the browser's folders.
const NOT_READ: [&str; 20] = [
    "format",
    "version",
    "images",
    "statistics",
    "written_by",
    "preview",
    "conversation",
    "purge_volumes",
    "nozzle_assignments",
    "linked_feature_names",
    "linked_library_parts",
    "linked_nested_files",
    "linked_through",
    "directions_before_moves",
    "linked_failures",
    "linked_component_names",
    "linked_masses",
    "last_built_parts",
    "library_row_dimensions",
    "folder_order",
];

/// Whether a field of the file holds a material by its id or name (a
/// body's, a component's, a filament change's, a plastic rule's, the stock
/// of a CAM setup), never an appearance (mitcad#6411): `copper`,
/// `cast_iron` and some woods are the id of a material and of a look.
fn names_material(field: &str) -> bool {
    matches!(
        field,
        "material" | "materials" | "stock_material" | "tool_material"
    )
}

/// The texts of a part of the design file.
#[derive(Default)]
struct Texts<'a> {
    /// Every text value, but those of `materials`.
    values: HashSet<&'a str>,
    /// The text values of the fields that hold a material
    /// ([`names_material`]).
    materials: HashSet<&'a str>,
    /// Every key of an object (maps keyed by an id).
    keys: HashSet<&'a str>,
    /// The texts holding a quote, whose quoted literals (`'Oak'`, `"Oak"`
    /// of an expression) can name an item ([`quotes`]).
    quoting: Vec<&'a str>,
    /// The words of the text values (and of the keys where `keys_are_names`
    /// was given): the names an expression refers to.
    tokens: HashSet<&'a str>,
    /// The words are not collected: no kind found needs them (only tables
    /// and user parameters do).
    no_words: bool,
}

impl<'a> Texts<'a> {
    /// Collects the texts of `value`, but not a `based_on` (where a copy
    /// came from, no use) and no image's data.
    fn collect(&mut self, value: &'a Value, keys_are_names: bool) {
        match value {
            Value::String(text) => self.add(text),
            Value::Array(items) => {
                for item in items {
                    self.collect(item, keys_are_names);
                }
            }
            Value::Object(map) => {
                for (key, item) in map {
                    if key == "based_on" || (key == "data" && item.is_string()) {
                        continue;
                    }
                    self.keys.insert(key);
                    if keys_are_names {
                        // A key can be a parameter's name, also `material`.
                        self.add_tokens(key);
                        self.collect(item, true);
                    } else {
                        self.collect_field(key, item);
                    }
                }
            }
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }

    /// The value of the field `key`: a material's id or name (alone, in a
    /// list, or by face in `face_materials`) is told apart from the other
    /// texts.
    fn collect_field(&mut self, key: &str, value: &'a Value) {
        match value {
            Value::String(text) if names_material(key) => self.add_material(text),
            Value::Array(items) if names_material(key) => {
                for item in items {
                    self.collect_field(key, item);
                }
            }
            Value::Object(faces) if key == "face_materials" => {
                for (face, material) in faces {
                    self.keys.insert(face);
                    self.collect_field("material", material);
                }
            }
            _ => self.collect(value, false),
        }
    }

    /// An item's own entry: as [`Texts::collect`], but its own `id` and
    /// `name` are who it is, not a use of another item of that name.
    fn collect_entry(&mut self, entry: &'a Value) {
        match entry {
            Value::Object(map) => {
                for (key, item) in map {
                    if matches!(key.as_str(), "id" | "name") && !item.is_object() {
                        continue;
                    }
                    if key == "based_on" || (key == "data" && item.is_string()) {
                        continue;
                    }
                    self.keys.insert(key);
                    self.collect_field(key, item);
                }
            }
            other => self.collect(other, false),
        }
    }

    fn add(&mut self, text: &'a str) {
        if text.len() > LONG_TEXT {
            return;
        }
        self.values.insert(text);
        self.add_parts(text);
    }

    /// The text of a field that holds a material.
    fn add_material(&mut self, text: &'a str) {
        if text.len() > LONG_TEXT {
            return;
        }
        self.materials.insert(text);
        self.add_parts(text);
    }

    /// The quoted literals and the words of a text.
    fn add_parts(&mut self, text: &'a str) {
        if text.contains(['\'', '"']) {
            self.quoting.push(text);
        }
        self.add_tokens(text);
    }

    /// Every text value, the materials' too.
    fn all_values(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.values.iter().chain(&self.materials).copied()
    }

    fn add_tokens(&mut self, text: &'a str) {
        if self.no_words || text.len() > LONG_TEXT {
            return;
        }
        for word in text.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
            if !word.is_empty() {
                self.tokens.insert(word);
            }
        }
    }

    /// Whether a text is `name` or quotes it.
    fn literal(&self, name: &str) -> bool {
        self.literal_besides_materials(name) || (!name.is_empty() && self.materials.contains(name))
    }

    /// [`Texts::literal`] without the fields that hold a material: a text
    /// that can name an appearance, or from which an expression can take a
    /// name.
    fn literal_besides_materials(&self, name: &str) -> bool {
        !name.is_empty()
            && (self.values.contains(name)
                || self.keys.contains(name)
                || self.quoting.iter().any(|text| quotes(text, name)))
    }

    /// Whether a text or a key is `name`.
    fn exact(&self, name: &str) -> bool {
        !name.is_empty()
            && (self.values.contains(name)
                || self.materials.contains(name)
                || self.keys.contains(name))
    }
}

/// Whether `text` has `name` between two equal quotes (`'name'` or
/// `"name"`), anywhere in it: also where an apostrophe before it leaves
/// the quotes unpaired, so a doubt keeps the item.
fn quotes(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        matches!(before, Some('\'' | '"')) && before == after
    })
}

/// A part of the design file: an item's own entry, or the rest of one of
/// its top-level fields.
struct Region<'a> {
    /// The candidate whose entry it is; None for the rest of the design.
    owner: Option<usize>,
    /// The top-level field it is in (`cam` for the machines', posts' and
    /// holders' entries).
    section: &'a str,
    texts: Texts<'a>,
}

/// What uses an item.
#[derive(Default)]
struct Uses {
    /// Something that is no item of the kinds uses it, or a use that
    /// cannot be told apart: it stays.
    other: bool,
    /// The items that use it (indices of the candidates).
    by: BTreeSet<usize>,
}

impl Uses {
    /// Notes a use of the item `item` in the part of the file of `owner`:
    /// none in its own entry.
    fn note(&mut self, owner: Option<usize>, item: usize) {
        match owner {
            None => self.other = true,
            Some(owner) if owner != item => {
                self.by.insert(owner);
            }
            Some(_) => {}
        }
    }
}

/// The design's items, their uses and their entries in the file.
struct Analysis<'a> {
    candidates: Vec<Candidate>,
    /// The candidates by kind and id (the first of an id), but the
    /// property types, which are found by a name free of case.
    by_id: HashMap<ResourceKind, HashMap<String, usize>>,
    regions: Vec<Region<'a>>,
    /// Each candidate's entry in the file and its depth there.
    entries: Vec<Option<(&'a Value, usize)>>,
    uses: Vec<Uses>,
    file: &'a Value,
    /// Whether the texts' words are collected: for the tables' and user
    /// parameters' uses.
    words: bool,
    /// The library looks with a set that the bodies show
    /// ([`Document::looks_shown`]); None: not known, the materials' looks
    /// count as shown.
    looks_shown: Option<&'a BTreeSet<String>>,
}

impl<'a> Analysis<'a> {
    /// The uses of every item of the design.
    fn new(state: &DocState, file: &'a Value, looks_shown: Option<&'a BTreeSet<String>>) -> Self {
        Self::of(state, file, looks_shown, &ResourceKind::ALL)
    }

    /// The uses of the items of `kinds` alone; those of the others are not
    /// looked for (left empty), but their entries are told apart from the
    /// rest of the file.
    fn of(
        state: &DocState,
        file: &'a Value,
        looks_shown: Option<&'a BTreeSet<String>>,
        kinds: &[ResourceKind],
    ) -> Self {
        let candidates = candidates(state);
        let mut by_id: HashMap<ResourceKind, HashMap<String, usize>> = HashMap::new();
        for (i, c) in candidates.iter().enumerate() {
            by_id
                .entry(c.kind)
                .or_default()
                .entry(c.id.clone())
                .or_insert(i);
        }
        // Only the tables' and user parameters' uses need the words (the
        // save's analysis of the library looks does not, mitcad#5156).
        let words = candidates.iter().any(|c| {
            matches!(c.kind, ResourceKind::Table | ResourceKind::Parameter)
                && kinds.contains(&c.kind)
        });
        let mut analysis = Analysis {
            entries: vec![None; candidates.len()],
            by_id,
            candidates,
            regions: Vec::new(),
            uses: Vec::new(),
            file,
            words,
            looks_shown,
        };
        analysis.read_regions();
        analysis.uses = (0..analysis.candidates.len())
            .map(|i| {
                if kinds.contains(&analysis.candidates[i].kind) {
                    analysis.find_uses(state, i)
                } else {
                    Uses::default()
                }
            })
            .collect();
        analysis
    }

    fn index(&self, item: &ResourceRef) -> Option<usize> {
        if item.kind == ResourceKind::PropertyType {
            return self
                .candidates
                .iter()
                .position(|c| c.kind == item.kind && same_name(&c.id, &item.id));
        }
        self.by_id.get(&item.kind)?.get(item.id.trim()).copied()
    }

    /// Empty texts of a part of the file, to collect.
    fn texts(&self) -> Texts<'a> {
        Texts {
            no_words: !self.words,
            ..Texts::default()
        }
    }

    /// The candidate of `kind` an entry of the file is, by its field
    /// `field`.
    fn candidate_of(&self, kind: ResourceKind, entry: &Value, field: &str) -> Option<usize> {
        let id = match entry.get(field)? {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            _ => return None,
        };
        self.index(&ResourceRef { kind, id })
    }

    /// Splits the file into the candidates' entries and the rest.
    fn read_regions(&mut self) {
        let file: &'a Value = self.file;
        let Some(top) = file.as_object() else {
            return;
        };
        for (key, value) in top {
            if NOT_READ.contains(&key.as_str()) {
                continue;
            }
            if key == "cam"
                && let Value::Object(cam) = value
            {
                let mut rest = self.texts();
                for (field, item) in cam {
                    let kind = match field.as_str() {
                        "machines" => Some(ResourceKind::CamMachine),
                        "posts" => Some(ResourceKind::CamPost),
                        "holders" => Some(ResourceKind::CamHolder),
                        _ => None,
                    };
                    match (kind, item) {
                        (Some(kind), Value::Array(entries)) => {
                            for entry in entries {
                                match self.candidate_of(kind, entry, "id") {
                                    Some(i) => self.add_entry(i, key, entry, 3),
                                    None => rest.collect(entry, false),
                                }
                            }
                        }
                        _ => {
                            rest.keys.insert(field);
                            rest.collect(item, false);
                        }
                    }
                }
                self.regions.push(Region {
                    owner: None,
                    section: key,
                    texts: rest,
                });
                continue;
            }
            let kind = match key.as_str() {
                "library_textures" => Some((ResourceKind::LibraryTexture, "appearance")),
                "appearances" => Some((ResourceKind::Appearance, "id")),
                "materials" => Some((ResourceKind::Material, "id")),
                "print_profiles" => Some((ResourceKind::PrintProfile, "id")),
                "sketch_blocks" => Some((ResourceKind::SketchBlock, "id")),
                "property_types" => Some((ResourceKind::PropertyType, "name")),
                "tables" => Some((ResourceKind::Table, "name")),
                "parameters" => Some((ResourceKind::Parameter, "name")),
                _ => None,
            };
            let mut rest = self.texts();
            match (kind, value) {
                (Some((kind, field)), Value::Array(entries)) => {
                    for entry in entries {
                        match self.candidate_of(kind, entry, field) {
                            Some(i) => self.add_entry(i, key, entry, 2),
                            // A set that is no candidate names nothing.
                            None if kind == ResourceKind::LibraryTexture => {}
                            None => rest.collect(entry, false),
                        }
                    }
                }
                // A configuration's values are keyed by the parameters
                // they set.
                _ => rest.collect(value, key == "configurations"),
            }
            self.regions.push(Region {
                owner: None,
                section: key,
                texts: rest,
            });
        }
    }

    fn add_entry(&mut self, i: usize, section: &'a str, entry: &'a Value, depth: usize) {
        let mut texts = self.texts();
        texts.collect_entry(entry);
        self.entries[i] = Some((entry, depth));
        self.regions.push(Region {
            owner: Some(i),
            section,
            texts,
        });
    }

    /// Whether a part of the file names candidate `c`.
    fn names(c: &Candidate, region: &Region) -> bool {
        let texts = &region.texts;
        match c.kind {
            ResourceKind::LibraryTexture | ResourceKind::Appearance | ResourceKind::Material => {
                texts.literal(&c.id) || texts.literal(&c.name)
            }
            // The profile choice types list every profile.
            ResourceKind::PrintProfile => region.section != "property_types" && texts.exact(&c.id),
            ResourceKind::CamMachine => texts.exact(&c.id),
            ResourceKind::CamPost => texts.exact(&format!("{MY_POST}{}", c.id)),
            // A tool names its holder by name, case and spaces free.
            ResourceKind::CamHolder => {
                let key = HolderFile::key(&c.name);
                region.section == "cam"
                    && texts
                        .all_values()
                        .any(|text| text.len() < 512 && HolderFile::key(text) == key)
            }
            // The properties of a type are counted by the store
            // (`uses_of`); their keys and values are no use of it.
            ResourceKind::PropertyType => {
                region.section != "properties"
                    && texts.all_values().any(|text| same_name(text, &c.name))
            }
            ResourceKind::Table | ResourceKind::Parameter => texts.tokens.contains(c.id.as_str()),
            // Blocks are named by number: their instances are counted.
            ResourceKind::SketchBlock => false,
        }
    }

    /// The uses of candidate `i`: the parts of the file that name it, and
    /// the model's own checks of its kind.
    fn find_uses(&self, state: &DocState, i: usize) -> Uses {
        let c = &self.candidates[i];
        if c.kind == ResourceKind::LibraryTexture {
            return match self.looks_shown {
                Some(shown) => self.look_uses(state, i, shown),
                None => self.look_uses_by_name(state, i),
            };
        }
        let mut uses = Uses::default();
        for region in &self.regions {
            if region.owner != Some(i) && Self::names(c, region) {
                uses.note(region.owner, i);
            }
        }
        match c.kind {
            ResourceKind::SketchBlock => {
                let Ok(id) = c.id.parse::<u32>() else {
                    uses.other = true;
                    return uses;
                };
                for entry in &state.features {
                    if let FeatureDef::Sketch(def) = &entry.def
                        && def.blocks.iter().any(|b| b.block == id)
                    {
                        uses.other = true;
                    }
                }
                for block in &state.sketch_blocks {
                    if block.instances.iter().any(|b| b.block == id) {
                        let owner = self.index(&ResourceRef {
                            kind: ResourceKind::SketchBlock,
                            id: block.id.to_string(),
                        });
                        uses.note(owner, i);
                    }
                }
            }
            // The design's own copy of the default material takes its
            // place for every body without a material.
            ResourceKind::Material if c.id == material::DEFAULT_MATERIAL => {
                uses.other = true;
            }
            ResourceKind::PropertyType => {
                if !state.properties.uses_of(&c.id).is_empty() {
                    uses.other = true;
                }
            }
            ResourceKind::Parameter => {
                let Some(id) = state.parameters.find(&c.id) else {
                    uses.other = true;
                    return uses;
                };
                if !state.param_users(id).is_empty()
                    || !state.configurations.rules_using(&c.id).is_empty()
                    || state.configurations.is_option(&c.id)
                    || state.configurations.parameters.contains(&c.id)
                {
                    uses.other = true;
                }
                for dependent in state.parameters.table().dependents(id) {
                    uses.note(self.user_parameter(state, dependent), i);
                }
            }
            ResourceKind::Table => {
                for reader in state.parameters.table_users(&c.id) {
                    uses.note(self.user_parameter(state, reader), i);
                }
                if state.table_patterns(&c.id).next().is_some()
                    || !state.configurations.table_users(&c.id).is_empty()
                {
                    uses.other = true;
                }
            }
            _ => {}
        }
        uses
    }

    /// The uses of a library look's set (candidate `i`) while it is known
    /// which looks the bodies show (mitcad#6411, `shown`): a body that
    /// shows it, and every text that names the look itself. A material is
    /// no use of its looks by being named (see the module).
    fn look_uses(&self, state: &DocState, i: usize, shown: &BTreeSet<String>) -> Uses {
        let look = &self.candidates[i];
        let mut uses = Uses {
            other: shown.contains(&look.id),
            by: BTreeSet::new(),
        };
        for region in &self.regions {
            let texts = &region.texts;
            if region.owner != Some(i)
                && (texts.literal_besides_materials(&look.id)
                    || texts.literal_besides_materials(&look.name))
                && !region.owner.is_some_and(|j| self.material_in_use(j))
            {
                uses.note(region.owner, i);
            }
        }
        // A body whose material follows an expression can get another one
        // from any text, and with it that material's look.
        if state
            .body_attributes
            .values()
            .any(|a| a.material_expr.is_some())
        {
            let built_in = material::built_in()
                .iter()
                .filter(|m| state.materials.iter().all(|own| own.id != m.id));
            for made_of in state.materials.iter().chain(built_in) {
                if made_of.appearance.as_deref() != Some(look.id.as_str()) {
                    continue;
                }
                let entry = self.index(&ResourceRef {
                    kind: ResourceKind::Material,
                    id: made_of.id.clone(),
                });
                for region in &self.regions {
                    let texts = &region.texts;
                    if (entry.is_none() || region.owner != entry)
                        && (texts.literal_besides_materials(&made_of.id)
                            || texts.literal_besides_materials(&made_of.name))
                    {
                        uses.note(region.owner, i);
                    }
                }
            }
        }
        uses
    }

    /// Whether candidate `j` is a material of the design that something
    /// names besides its own entry: a body, a component, a feature… The
    /// design's copy of the default material always is.
    fn material_in_use(&self, j: usize) -> bool {
        let c = &self.candidates[j];
        c.kind == ResourceKind::Material
            && (c.id == material::DEFAULT_MATERIAL
                || self.regions.iter().any(|region| {
                    region.owner != Some(j)
                        // The save reads the file without the sets.
                        && region.section != "library_textures"
                        && Self::names(c, region)
                }))
    }

    /// The uses of a library look's set (candidate `i`) while it is not
    /// known what the bodies show: every text that names the look or a
    /// material that has it, and the default material.
    fn look_uses_by_name(&self, state: &DocState, i: usize) -> Uses {
        let look = &self.candidates[i];
        let is_default = state
            .material(material::DEFAULT_MATERIAL)
            .is_some_and(|m| m.appearance.as_deref() == Some(look.id.as_str()));
        let mut uses = Uses {
            other: is_default,
            by: BTreeSet::new(),
        };
        // A built-in material the design names (and does not replace with
        // its own) uses its appearances, which the file does not list.
        let having: Vec<&material::Material> = material::built_in()
            .iter()
            .filter(|m| m.offers(&look.id) && state.materials.iter().all(|own| own.id != m.id))
            .collect();
        for region in &self.regions {
            if Self::names(look, region)
                || having
                    .iter()
                    .any(|m| region.texts.literal(&m.id) || region.texts.literal(&m.name))
            {
                uses.note(region.owner, i);
            }
        }
        uses
    }

    /// The candidate of a parameter, None for one that is no user
    /// parameter (a feature's).
    fn user_parameter(&self, state: &DocState, id: ParamId) -> Option<usize> {
        let parameter = state.parameters.get(id)?;
        if parameter.kind() != ParamKind::User {
            return None;
        }
        self.index(&ResourceRef {
            kind: ResourceKind::Parameter,
            id: parameter.name().to_owned(),
        })
    }

    /// Whether the design file holds candidate `i`. The save writes a
    /// library look's set only while something uses the look, also an
    /// item that is unused itself (mitcad#5142); every other item is in
    /// the file.
    fn stored(&self, i: usize) -> bool {
        self.candidates[i].kind != ResourceKind::LibraryTexture
            || self.uses[i].other
            || !self.uses[i].by.is_empty()
    }

    /// The candidates nothing uses: those whose uses are only by others
    /// found unused, again until nothing more is freed. A cycle of items
    /// that use only each other stays.
    fn unused(&self) -> BTreeSet<usize> {
        let mut unused: BTreeSet<usize> = BTreeSet::new();
        loop {
            let freed: Vec<usize> = (0..self.candidates.len())
                .filter(|i| !unused.contains(i))
                .filter(|&i| {
                    let uses = &self.uses[i];
                    !uses.other && uses.by.iter().all(|j| unused.contains(j))
                })
                .collect();
            if freed.is_empty() {
                return unused;
            }
            unused.extend(freed);
        }
    }

    /// What each of `removed` adds to the design file: its entry, a
    /// material's purge volumes, and the images only removed items use
    /// (with the first of them).
    fn sizes(&self, state: &DocState, removed: &BTreeSet<usize>) -> HashMap<usize, u64> {
        let mut sizes: HashMap<usize, u64> = HashMap::new();
        for &i in removed {
            // An item the file leaves out (a set the save drops because
            // nothing uses its look, mitcad#5142) adds nothing to it.
            let own = self.entries[i].map_or(0, |(entry, depth)| entry_bytes(entry, depth));
            sizes.insert(i, own);
        }
        // A material's purge volumes set by hand.
        if let Some(Value::Array(volumes)) = self.file.get("purge_volumes") {
            for volume in volumes {
                let mut texts = self.texts();
                texts.collect(volume, false);
                let first = removed.iter().copied().find(|&i| {
                    let c = &self.candidates[i];
                    c.kind == ResourceKind::Material && texts.exact(&c.id)
                });
                if let Some(i) = first {
                    *sizes.entry(i).or_default() += entry_bytes(volume, 2);
                }
            }
        }
        // The images: those the file lists by their digest (none of a set
        // the file leaves out); a design appearance's in its own texture
        // are in its entry already.
        let mut listed: HashMap<&str, u64> = HashMap::new();
        if let Some(Value::Array(images)) = self.file.get("images") {
            for image in images {
                if let Some(digest) = image.get("sha256").and_then(Value::as_str) {
                    listed.insert(digest, entry_bytes(image, 2));
                }
            }
        }
        let digests = |kind: ResourceKind, id: &str| -> Vec<(String, u64)> {
            let texture = match kind {
                ResourceKind::Appearance => state
                    .appearances
                    .iter()
                    .find(|a| a.id == id)
                    .and_then(|a| a.texture.as_ref()),
                ResourceKind::LibraryTexture => state
                    .library_looks
                    .iter()
                    .find(|a| a.id == id)
                    .and_then(|a| a.texture.as_ref()),
                _ => None,
            };
            texture.map_or_else(Vec::new, |texture| {
                texture
                    .images()
                    .map(|(_, data)| {
                        let digest = data.sha256().to_owned();
                        let bytes = listed.get(digest.as_str()).copied().unwrap_or(0);
                        (digest, bytes)
                    })
                    .collect()
            })
        };
        let mut kept: HashSet<String> = HashSet::new();
        for (i, c) in self.candidates.iter().enumerate() {
            if !removed.contains(&i) {
                kept.extend(digests(c.kind, &c.id).into_iter().map(|(d, _)| d));
            }
        }
        // A look without a set, and an appearance no item is: none here.
        let mut counted: HashSet<String> = HashSet::new();
        for &i in removed {
            let c = &self.candidates[i];
            for (digest, bytes) in digests(c.kind, &c.id) {
                if !kept.contains(&digest) && counted.insert(digest) {
                    *sizes.entry(i).or_default() += bytes;
                }
            }
        }
        sizes
    }
}

/// The bytes a value takes in the pretty-printed file at `depth` (two
/// spaces a level), with its separator and line end.
fn entry_bytes(value: &Value, depth: usize) -> u64 {
    let text = serde_json::to_string_pretty(value).unwrap_or_default();
    let lines = text.lines().count();
    (text.len() + lines * 2 * depth + 2) as u64
}

/// Takes the items out of `state` (the caller checked that nothing else
/// uses them): the parameters after those that refer to them, the tables
/// after the parameters that read them.
fn remove_from(state: &mut DocState, items: &[ResourceRef]) -> Result<(), ModelError> {
    let of = |kind: ResourceKind| -> Vec<&str> {
        items
            .iter()
            .filter(|item| item.kind == kind)
            .map(|item| item.id.as_str())
            .collect()
    };
    // The parameters, those no remaining one refers to first.
    let mut parameters: Vec<ParamId> = of(ResourceKind::Parameter)
        .into_iter()
        .filter_map(|name| state.parameters.find(name))
        .collect();
    while !parameters.is_empty() {
        let free: Vec<ParamId> = parameters
            .iter()
            .copied()
            .filter(|id| state.parameters.table().dependents(*id).is_empty())
            .collect();
        if free.is_empty() {
            return Err(invalid(
                "The parameters refer to each other: nothing was removed.",
            ));
        }
        for id in free {
            state.parameters.remove(id)?;
            state.parameter_forms.remove(&id);
            parameters.retain(|p| *p != id);
        }
    }
    for name in of(ResourceKind::Table) {
        state.delete_table(name)?;
    }
    for id in of(ResourceKind::LibraryTexture) {
        state.library_looks.retain(|look| look.id != id);
    }
    for id in of(ResourceKind::Material) {
        // As `delete_material`: a copy of a built-in material leaves the
        // built-in one in its place, with what names it.
        let keep = material::built_in_material(id).is_some();
        state.materials.retain(|m| m.id != id);
        if !keep {
            for attributes in state.body_attributes.values_mut() {
                attributes.face_materials.retain(|_, m| m != id);
                if attributes.material.as_deref() == Some(id) {
                    attributes.material = None;
                }
            }
            state.body_attributes.retain(|_, a| !a.is_default());
            let gone: Vec<ComponentUid> = state
                .component_materials
                .iter()
                .filter(|(_, m)| m.as_str() == id)
                .map(|(c, _)| *c)
                .collect();
            for c in gone {
                state.component_appearances.remove(&c);
            }
            state.component_materials.retain(|_, m| m != id);
            state.drop_purge_overrides_of(id);
            state.drop_nozzles_of_material(id);
        }
    }
    for id in of(ResourceKind::Appearance) {
        // As `delete_appearance`.
        state.appearances.retain(|a| a.id != id);
        for attributes in state.body_attributes.values_mut() {
            if attributes.appearance.as_deref() == Some(id) {
                attributes.appearance = None;
            }
            attributes.face_appearances.retain(|_, a| a != id);
            attributes.retain_face_materials();
        }
        state.body_attributes.retain(|_, a| !a.is_default());
        for material in &mut state.materials {
            material.appearances.retain(|a| a != id);
        }
        state.component_appearances.retain(|_, a| a != id);
        state.feature_appearances.retain(|_, a| a != id);
    }
    let profiles = of(ResourceKind::PrintProfile);
    if !profiles.is_empty() {
        state
            .print_profiles
            .retain(|p| !profiles.contains(&p.id.as_str()));
        state.sync_profile_types();
    }
    let blocks = of(ResourceKind::SketchBlock);
    state
        .sketch_blocks
        .retain(|b| !blocks.contains(&b.id.to_string().as_str()));
    let types = of(ResourceKind::PropertyType);
    state
        .properties
        .types
        .retain(|t| !types.iter().any(|name| same_name(&t.name, name)));
    let machines = of(ResourceKind::CamMachine);
    let posts = of(ResourceKind::CamPost);
    let holders = of(ResourceKind::CamHolder);
    if !machines.is_empty() || !posts.is_empty() || !holders.is_empty() {
        let cam = &mut state.cam;
        cam.machines.retain(|m| !machines.contains(&m.id.as_str()));
        cam.posts.retain(|p| !posts.contains(&p.id.as_str()));
        cam.holders.retain(|h| !holders.contains(&h.id.as_str()));
    }
    Ok(())
}

/// Whether anything of `file` uses each of the library looks with an
/// embedded set, in the order of `library_looks` (mitcad#5142, the sets the
/// save keeps): the same uses Optimize Design finds, but a use by an item
/// that is unused itself counts, as the file keeps that item.
/// `looks_shown` as [`Document::looks_shown`] gives it for `state` (None:
/// not known, the materials' looks count as shown).
pub(super) fn library_looks_used(
    state: &DocState,
    file: &Value,
    looks_shown: Option<&BTreeSet<String>>,
) -> Vec<bool> {
    let analysis = Analysis::of(state, file, looks_shown, &[ResourceKind::LibraryTexture]);
    state
        .library_looks
        .iter()
        .map(|look| {
            analysis
                .index(&ResourceRef {
                    kind: ResourceKind::LibraryTexture,
                    id: look.id.clone(),
                })
                .is_some_and(|i| analysis.stored(i))
        })
        .collect()
}
