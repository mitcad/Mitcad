// SPDX-License-Identifier: MIT
//! Linked parts of a design (mitcad#2130).
//!
//! A linked insert takes the whole design, or only chosen parts of it: the
//! occurrences of the design (each by its path from the design's root, with
//! the components in it) and the bodies of its root that were ticked
//! (`insert_component`'s `parts`). The link records them
//! (`ExternalLink::parts`), and reading the file again (`update_links`,
//! `update_link`, Show as Envelope) takes only their visible bodies, placed
//! as the design places them. A body lies in the most particular chosen
//! part it is in: an occurrence chosen inside a chosen one is a part of
//! its own.
//!
//! A chosen part the design no longer has keeps the bodies saved with the
//! link, with the message "Bracket:1 is no longer in board.mitcad; its
//! saved shape is kept". Each part's bodies keep their numbers in the base
//! feature (`<feature>.b<number>`) and their face names where they can, so
//! that what uses one part keeps working when another one is taken out or
//! added. So does each body of a part when another of its bodies goes or
//! comes back (mitcad#7203, `linked_numbers.rs`). A chosen body of the root
//! that the design still has and shows, but whose feature failed, keeps its
//! saved shape too, and is named with the reason instead (mitcad#7200,
//! `unbuilt_bodies.rs`).
//!
//! `set_link_parts` (Choose Linked Parts...) changes the choice in one undo
//! step. The joint origins on a part no longer chosen keep the frames they
//! had (`ExternalLink::unlinked`), with a warning in words on their joint;
//! choosing the part again lets them follow it again.
//!
//! Chosen parts in a preset or options (mitcad#3958): `insert_component`
//! with `parts` and `config` or `parameters` links the design with its
//! components and options (`link_tree_options.rs`), configured first, the
//! chosen parts taken from it. `set_link_parts` of such a link reads the
//! file in its options. [`Document::link_part_rows`] gives the rows to
//! offer for chosen parts: the default row and those that change one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;

use super::components::file_label;
use super::copy::CopySource;
use super::design_digest::digest_now;
use super::linked_looks::SourceLook;
use super::linked_numbers::{PartBody, keep_part_numbers, part_sources};
use super::mounts::SourceMount;
use super::{DocState, Document, ModelError, invalid};
use crate::assembly::{
    Assembly, EnvelopeFrame, Instance, LinkPart, LinkPartSource, same_parts, source_key,
};
use crate::exchange::ImportBody;
use crate::features::wing_structure::record::WingMark;
use crate::features::{BaseBody, FeatureDef, GeomRef};
use crate::file::Sha256;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;

/// The parts of a design to link (`insert_component`'s and
/// `set_link_parts`' `parts`): occurrence paths from the design's root
/// (`O1/O4`, or names: `Arm:1/Pin:2`) and body uids of its root (`F3.b0`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkPartsInput {
    #[serde(default)]
    pub occurrences: Vec<String>,
    #[serde(default)]
    pub bodies: Vec<String>,
}

/// The bodies a design gives (all of them, or those of the chosen parts),
/// from one evaluation (`Document::design_shapes_chosen`).
pub(super) struct ChosenShapes<S> {
    pub bodies: Vec<ImportBody<S>>,
    pub mounts: Vec<SourceMount>,
    /// What the design gives each body, when asked for.
    pub looks: Vec<SourceLook>,
    /// Per body, the chosen part it lies in (0 for the whole design).
    pub part_of: Vec<usize>,
    /// Per body, its place among the bodies the whole design gives.
    pub whole_index: Vec<u32>,
    /// Per chosen part, whether the design still has it.
    pub found: Vec<bool>,
    /// Per chosen part not found, whether it is a body of the root that
    /// the design still shows and whose feature failed (mitcad#7200).
    pub failed: Vec<bool>,
    /// Per chosen part, its name in the design (the saved one when gone).
    pub names: Vec<String>,
    /// Per body, where it comes from in the design with its faces' names
    /// there (mitcad#3643), when what the design gives each body was asked
    /// for; else none.
    pub sources: Vec<Option<crate::features::LinkedSource>>,
    /// Per body, what it is to a wing's structure in the design
    /// (mitcad#7196): None for most.
    pub wings: Vec<Option<WingMark>>,
    /// Per body, the occurrence path it is placed through from the
    /// design's root and the body there (mitcad#4336).
    pub at: Vec<(Vec<OccurrenceUid>, BodyUid)>,
    /// The bodies of the design's root, shown or not, with their names.
    pub root_bodies: Vec<(BodyUid, String)>,
}

/// The chosen parts of a design read for a link: the base feature's
/// bodies (each numbered, with its first face), its mount frames, what the
/// design gives the bodies it gave now (one per body that is not kept, in
/// order), the parts with their names and body numbers now, and a line per
/// part gone. A part whose feature failed is `gone` while it is read, for
/// its saved bodies, but has no line here: `DocState::failure_lines` names
/// it (mitcad#7200).
pub(super) struct ChosenRead {
    pub bodies: Vec<BaseBody>,
    pub mounts: Vec<SourceMount>,
    pub looks: Vec<SourceLook>,
    pub parts: Vec<LinkPart>,
    pub messages: Vec<String>,
}

/// A body on its way into the base feature of chosen parts: the first face
/// it had (None: it had none), its face count and what the design gives it
/// (None: a saved body of a part gone).
struct PlacedBody {
    body: BaseBody,
    first_face: Option<u32>,
    faces: u32,
    look: Option<SourceLook>,
}

/// What the `link_parts` query answers: the design's occurrences and its
/// root's bodies, to choose from, and the parts a linked component holds.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkPartsTree {
    /// The design file's name.
    pub file: String,
    pub occurrences: Vec<LinkPartNode>,
    /// The bodies of the design's root at its marker: uid, name, shown.
    /// None when only its rows were asked for and the design was not
    /// evaluated (mitcad#6373).
    pub bodies: Option<Vec<(BodyUid, String, bool)>>,
    /// The linked component's parts (None: the whole design, or no
    /// component asked about).
    pub chosen: Option<Vec<LinkPart>>,
    /// The design's configuration rows, in its table's order (none
    /// without a table), and its default row (mitcad#2695: the row an
    /// insert offers).
    pub rows: Vec<String>,
    pub default_row: Option<String>,
    /// Only these rows (mitcad#2691): the rows are the only combinations;
    /// else they are presets.
    pub closed: bool,
    /// The row or preset the linked component's chosen parts are read in
    /// (mitcad#3958); None without one, or with `path`.
    pub config: Option<String>,
}

/// A configuration row of a design offered for chosen parts of it
/// (mitcad#3958, [`Document::link_part_rows`]).
#[derive(Debug, Clone, PartialEq)]
pub struct LinkPartRow {
    pub name: String,
    /// The design's default row: offered whatever it changes.
    pub default: bool,
    /// The chosen parts it gives other geometry, appearance, visibility or
    /// placement than the default row does, by their names.
    pub affected: Vec<String>,
    /// The chosen parts it takes out of the design, by their names: they
    /// cannot be linked in it.
    pub removed: Vec<String>,
    /// The chosen parts it hides, by their names: they bring nothing in it.
    pub hidden: Vec<String>,
}

/// What a row of a design gives each chosen part: per part, None when the
/// design does not have it there, else its bodies (their shapes' data, as
/// placed, by its digest) with what the design gives each.
type PartLooks = Vec<Option<Vec<(Sha256, SourceLook)>>>;

/// What a design file gives in each of its rows, read once for any parts
/// chosen of it (mitcad#4336, [`Document::link_part_reads`]): the rows to
/// offer for some ticked parts ([`LinkPartReads::rows_for`]) are then a
/// comparison of what was read, without reading the design again.
pub struct LinkPartReads {
    /// The design file's name.
    name: String,
    /// The design's assembly as the file has it: the parts named in it.
    assembly: Assembly,
    /// Its default row.
    default: Option<String>,
    /// Its rows in the table's order, each with what it gives (None: the
    /// design cannot be read in it).
    rows: Vec<(String, Arc<Option<RowRead>>)>,
}

/// What a design gives in one of its rows, for any parts chosen of it.
struct RowRead {
    /// The design's assembly configured in the row: the occurrences it has.
    assembly: Assembly,
    /// The bodies of its root, with their names there.
    root_bodies: Vec<(BodyUid, String)>,
    /// Every body it gives (those shown), in its order.
    bodies: Vec<RowBody>,
}

/// A body a design gives in a row: where it is placed from, its shape's
/// data as placed (a digest of it, or the reason the kernel gave none) and
/// what the design gives it.
struct RowBody {
    path: Vec<OccurrenceUid>,
    body: BodyUid,
    data: Result<Sha256, String>,
    look: SourceLook,
}

impl RowRead {
    /// The name of a chosen part the row has, as the design names it there.
    fn part_name(&self, part: &LinkPart) -> String {
        match (part.body, part.occurrence.last()) {
            (Some(body), _) => self
                .root_bodies
                .iter()
                .find(|(b, _)| *b == body)
                .map(|(_, name)| name.clone())
                .unwrap_or_default(),
            (None, Some(o)) => self.assembly.occurrence_name(*o),
            (None, None) => part.name.clone(),
        }
    }
}

impl LinkPartReads {
    /// The design file's name.
    pub fn file(&self) -> &str {
        &self.name
    }

    /// The rows read, in the table's order.
    pub fn row_names(&self) -> Vec<String> {
        self.rows.iter().map(|(name, _)| name.clone()).collect()
    }

    /// The rows to offer for the chosen parts `input`, as
    /// [`Document::link_part_rows`] answers them, from what was read: no
    /// design is read or evaluated.
    pub fn rows_for(&self, input: &LinkPartsInput) -> Result<Vec<LinkPartRow>, ModelError> {
        if self.rows.is_empty() {
            return Ok(Vec::new());
        }
        let parts = resolve_parts_in(&self.assembly, input)?;
        let default = self.default.as_ref();
        // Each row read: None for one the design cannot be read in.
        let mut reads: Vec<Option<PartLooks>> = Vec::with_capacity(self.rows.len());
        let mut names: Vec<String> = vec![String::new(); parts.len()];
        for (_, read) in &self.rows {
            let Some(read) = read.as_ref() else {
                reads.push(None);
                continue;
            };
            let root: Vec<BodyUid> = read.root_bodies.iter().map(|(b, _)| *b).collect();
            let found: Vec<bool> = parts
                .iter()
                .map(|p| part_in(&read.assembly, &root, p))
                .collect();
            for (k, part) in parts.iter().enumerate() {
                if found[k] && names[k].is_empty() {
                    names[k] = read.part_name(part);
                }
            }
            let mut looks: PartLooks = found.iter().map(|f| f.then(Vec::new)).collect();
            for body in &read.bodies {
                let Some(k) = part_at(&parts, &found, &body.path, body.body) else {
                    continue;
                };
                let data = body.data.clone().map_err(invalid)?;
                if let Some(Some(list)) = looks.get_mut(k) {
                    list.push((data, body.look.clone()));
                }
            }
            reads.push(Some(looks));
        }
        // A part no row has: named in words.
        for (k, part) in parts.iter().enumerate() {
            if names[k].is_empty() {
                names[k] = match part.body {
                    Some(_) => "A chosen body".to_owned(),
                    None => self.assembly.path_name(&part.occurrence),
                };
            }
        }
        let baseline = self
            .rows
            .iter()
            .zip(&reads)
            .find(|((row, _), _)| Some(row) == default)
            .and_then(|(_, read)| read.clone());
        let mut offered = Vec::new();
        for ((row, _), read) in self.rows.iter().zip(reads) {
            let Some(read) = read else {
                continue;
            };
            let is_default = Some(row) == default && baseline.is_some();
            let mut found = LinkPartRow {
                name: row.clone(),
                default: is_default,
                affected: Vec::new(),
                removed: Vec::new(),
                hidden: Vec::new(),
            };
            for (k, part) in read.iter().enumerate() {
                let then = baseline.as_ref().and_then(|b| b.get(k));
                match part {
                    None => found.removed.push(names[k].clone()),
                    Some(bodies) if bodies.is_empty() => found.hidden.push(names[k].clone()),
                    Some(_) => {}
                }
                if then != Some(part) {
                    found.affected.push(names[k].clone());
                }
            }
            if found.default || !found.affected.is_empty() || baseline.is_none() {
                offered.push(found);
            }
        }
        Ok(offered)
    }
}

/// What identifies a design's reads (mitcad#4336): the file, its text and
/// the revision of the document that read it (whose parameters a row's
/// values are worked out with).
#[derive(Clone, PartialEq, Eq)]
struct ReadsKey {
    file: std::path::PathBuf,
    text: Sha256,
    revision: u64,
}

/// The rows of one design file read last (a side cache of the document,
/// mitcad#4336): each row as it was read, also when a cancel stopped the
/// reads before the last row, and all of them once every row was read.
#[derive(Default)]
struct KeptPartReads {
    kept: std::sync::Mutex<Option<KeptReads>>,
}

struct KeptReads {
    key: ReadsKey,
    rows: std::collections::BTreeMap<String, Arc<Option<RowRead>>>,
    whole: Option<Arc<LinkPartReads>>,
}

impl KeptPartReads {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<KeptReads>> {
        match self.kept.lock() {
            Ok(kept) => kept,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn whole(&self, key: &ReadsKey) -> Option<Arc<LinkPartReads>> {
        self.lock()
            .as_ref()
            .filter(|kept| kept.key == *key)
            .and_then(|kept| kept.whole.clone())
    }

    fn row(&self, key: &ReadsKey, row: &str) -> Option<Arc<Option<RowRead>>> {
        self.lock()
            .as_ref()
            .filter(|kept| kept.key == *key)
            .and_then(|kept| kept.rows.get(row).cloned())
    }

    /// The reads of `key`, those of another file or text dropped.
    fn entry<'a>(kept: &'a mut Option<KeptReads>, key: &ReadsKey) -> &'a mut KeptReads {
        if kept.as_ref().is_some_and(|k| k.key != *key) {
            *kept = None;
        }
        kept.get_or_insert_with(|| KeptReads {
            key: key.clone(),
            rows: std::collections::BTreeMap::new(),
            whole: None,
        })
    }

    fn keep_row(&self, key: &ReadsKey, row: &str, read: Arc<Option<RowRead>>) {
        let mut kept = self.lock();
        Self::entry(&mut kept, key)
            .rows
            .insert(row.to_owned(), read);
    }

    fn keep_whole(&self, key: &ReadsKey, reads: Arc<LinkPartReads>) {
        let mut kept = self.lock();
        Self::entry(&mut kept, key).whole = Some(reads);
    }
}

/// An occurrence of a design to choose from, with those in it.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkPartNode {
    pub uid: OccurrenceUid,
    pub name: String,
    pub path: Vec<OccurrenceUid>,
    pub visible: bool,
    pub children: Vec<LinkPartNode>,
}

/// What [`Document::set_link_parts`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkPartsSet {
    /// False when the component already linked those parts (no undo step).
    pub changed: bool,
    /// The parts it links now (None: the whole design).
    pub parts: Option<Vec<LinkPart>>,
    /// A line per chosen part the design no longer has.
    pub messages: Vec<String>,
}

/// Whether the design whose assembly is `assembly` still has the part:
/// its occurrence path from the root, or a body of its root (`root_bodies`).
pub(super) fn part_in(assembly: &Assembly, root_bodies: &[BodyUid], part: &LinkPart) -> bool {
    if let Some(body) = part.body {
        return part.occurrence.is_empty() && root_bodies.contains(&body);
    }
    if part.occurrence.is_empty() {
        return false;
    }
    let mut parent = ComponentUid::ROOT;
    for o in &part.occurrence {
        match assembly.occurrence(*o) {
            Some(found) if found.parent == parent => parent = found.component,
            _ => return false,
        }
    }
    true
}

/// The chosen part a placed body lies in: the most particular occurrence
/// on its path, or the root body it is; None when it lies in none.
pub(super) fn part_of(parts: &[LinkPart], found: &[bool], instance: &Instance) -> Option<usize> {
    part_at(parts, found, &instance.path, instance.body)
}

/// [`part_of`] of the body `body` placed through the occurrence path `path`.
fn part_at(
    parts: &[LinkPart],
    found: &[bool],
    path: &[OccurrenceUid],
    body_uid: BodyUid,
) -> Option<usize> {
    let mut best: Option<(usize, usize)> = None;
    for (k, part) in parts.iter().enumerate() {
        if !found.get(k).copied().unwrap_or(false) {
            continue;
        }
        let depth = match part.body {
            Some(body) if path.is_empty() && body_uid == body => usize::MAX,
            Some(_) => continue,
            None if !part.occurrence.is_empty() && path.starts_with(&part.occurrence) => {
                part.occurrence.len()
            }
            None => continue,
        };
        if best.is_none_or(|(_, d)| depth > d) {
            best = Some((k, depth));
        }
    }
    best.map(|(k, _)| k)
}

/// The parts `input` names in the design `source`, in their order, each
/// once. An occurrence path's steps are uids or names (an occurrence's,
/// or a component's placed once there); bodies are uids of the root's
/// bodies (checked when the design is evaluated). Refused: no parts, and
/// an occurrence the design does not have.
pub(super) fn resolve_parts(
    source: &DocState,
    input: &LinkPartsInput,
) -> Result<Vec<LinkPart>, ModelError> {
    resolve_parts_in(&source.assembly, input)
}

/// [`resolve_parts`] in the design's assembly `assembly`.
fn resolve_parts_in(
    assembly: &Assembly,
    input: &LinkPartsInput,
) -> Result<Vec<LinkPart>, ModelError> {
    if input.occurrences.is_empty() && input.bodies.is_empty() {
        return Err(invalid(
            "choose at least one occurrence or body of the design to link",
        ));
    }
    let mut parts: Vec<LinkPart> = Vec::new();
    for text in &input.occurrences {
        let mut parent = ComponentUid::ROOT;
        let mut path = Vec::new();
        for step in text.split('/').map(str::trim) {
            let children: Vec<(OccurrenceUid, ComponentUid)> = assembly
                .children(parent)
                .map(|o| (o.uid, o.component))
                .collect();
            let by_uid = step.parse::<OccurrenceUid>().ok();
            let mut found: Vec<(OccurrenceUid, ComponentUid)> = children
                .iter()
                .copied()
                .filter(|(uid, _)| Some(*uid) == by_uid || assembly.occurrence_name(*uid) == step)
                .collect();
            if found.is_empty() {
                found = children
                    .iter()
                    .copied()
                    .filter(|(_, c)| assembly.name(*c) == step)
                    .collect();
            }
            match found.as_slice() {
                [(uid, component)] => {
                    path.push(*uid);
                    parent = *component;
                }
                [] => {
                    return Err(invalid(format!(
                        "the design to link has no occurrence {text}"
                    )));
                }
                _ => {
                    return Err(invalid(format!(
                        "{step} names more than one occurrence of the design to link; name \
                         one by its number"
                    )));
                }
            }
        }
        let part = LinkPart {
            occurrence: path,
            body: None,
            name: String::new(),
            bodies: Vec::new(),
            sources: Vec::new(),
            gone: false,
        };
        if !parts.iter().any(|p| p.same_part(&part)) {
            parts.push(part);
        }
    }
    for text in &input.bodies {
        let body: BodyUid = text
            .trim()
            .parse()
            .map_err(|_| invalid(format!("{text} is not a body id like F3.b0")))?;
        let part = LinkPart {
            occurrence: Vec::new(),
            body: Some(body),
            name: String::new(),
            bodies: Vec::new(),
            sources: Vec::new(),
            gone: false,
        };
        if !parts.iter().any(|p| p.same_part(&part)) {
            parts.push(part);
        }
    }
    Ok(parts)
}

/// `parts` chosen again over `old`: a part chosen before keeps its place,
/// name and body numbers; new ones come after, in their order.
fn merged_parts(old: Option<&[LinkPart]>, parts: Vec<LinkPart>) -> Vec<LinkPart> {
    let old = old.unwrap_or_default();
    let mut merged: Vec<LinkPart> = old
        .iter()
        .filter(|o| parts.iter().any(|p| p.same_part(o)))
        .cloned()
        .collect();
    for part in parts {
        if !merged.iter().any(|m| m.same_part(&part)) {
            merged.push(part);
        }
    }
    merged
}

/// The message for a chosen part the design no longer has: in words, no
/// ids or paths.
fn gone_message(name: &str, path: &str, kept: bool) -> String {
    let name = if name.trim().is_empty() {
        "A chosen item"
    } else {
        name
    };
    let file = file_label(path);
    if kept {
        format!("{name} is no longer in {file}; its saved shape is kept")
    } else {
        format!("{name} is no longer in {file}; it has no saved shape to keep")
    }
}

/// The body of `bodies` whose id is `<feature>.b<number>`.
fn numbered(bodies: &[BaseBody], number: u32) -> Option<&BaseBody> {
    bodies
        .iter()
        .zip(0u32..)
        .find(|(b, i)| b.number.unwrap_or(*i) == number)
        .map(|(b, _)| b)
}

impl<K: Kernel> Document<K> {
    /// The chosen `parts` of the design `source` (read from `path`, the
    /// images of its appearances through `origin`) as the bodies of a
    /// link's base feature (see the module docs). `previous`: the base
    /// feature's bodies now, each with its number and first face (None
    /// for a new link, or one shown by its envelope); a part gone keeps
    /// its bodies from there. `whole`: `previous` holds the whole design as
    /// this text gives it, so that a part's bodies take the numbers and
    /// face names they had there.
    pub(super) fn chosen_parts(
        &self,
        source: &DocState,
        path: &str,
        origin: &CopySource<'_>,
        parts: &[LinkPart],
        previous: Option<(&[BaseBody], bool)>,
    ) -> Result<ChosenRead, ModelError> {
        let mut shapes = self.design_shapes_chosen(source, path, Some(origin), Some(parts))?;
        let mut fresh = self.base_bodies(&shapes.bodies)?;
        // Each records where its faces come from (mitcad#3643).
        super::linked_faces::give_sources(&mut fresh, std::mem::take(&mut shapes.sources));
        super::wing_structures::mark_wings(&mut fresh, shapes.wings);
        let mut faces = Vec::with_capacity(shapes.bodies.len());
        for body in &shapes.bodies {
            let count = self
                .kernel
                .face_count(&body.shape)
                .map_err(|e| invalid(format!("{path}: {e}")))?;
            faces.push(u32::try_from(count).map_err(|_| invalid("too many faces"))?);
        }
        let (before, whole) = previous.unwrap_or((&[], false));
        let mut read = ChosenRead {
            bodies: Vec::new(),
            mounts: shapes.mounts,
            looks: Vec::new(),
            parts: Vec::new(),
            messages: Vec::new(),
        };
        // The base feature's bodies by their numbers: first the saved ones
        // of the parts gone.
        let mut placed: BTreeMap<u32, PlacedBody> = BTreeMap::new();
        for (k, part) in parts.iter().enumerate() {
            let gone = !shapes.found.get(k).copied().unwrap_or(false);
            let mut numbers = Vec::new();
            if gone {
                for n in &part.bodies {
                    if let Some(body) = numbered(before, *n) {
                        let saved = PlacedBody {
                            first_face: body.first_face,
                            faces: self.saved_faces(body)?,
                            look: None,
                            body: body.clone(),
                        };
                        placed.insert(*n, saved);
                        numbers.push(*n);
                    }
                }
                if !shapes.failed.get(k).copied().unwrap_or(false) {
                    read.messages
                        .push(gone_message(&part.name, path, !numbers.is_empty()));
                }
            }
            read.parts.push(LinkPart {
                name: shapes.names.get(k).cloned().unwrap_or_default(),
                bodies: numbers,
                sources: Vec::new(),
                gone,
                ..part.clone()
            });
        }
        // The others keep the numbers they had, by where they come from in
        // the design (mitcad#3800, mitcad#7203).
        let given: Vec<PartBody> = shapes
            .at
            .iter()
            .enumerate()
            .map(|(i, (at, body))| PartBody {
                part: shapes.part_of[i],
                key: source_key(at, *body),
                recorded: fresh[i].source.is_some() && !fresh[i].mesh,
                place: whole.then_some(shapes.whole_index[i]),
            })
            .collect();
        let mut known = part_sources(before, parts);
        let saved: BTreeSet<u32> = placed.keys().copied().collect();
        let numbers = keep_part_numbers(&known, before, parts, &saved, &given);
        let mut looks = shapes.looks.into_iter();
        for (((body, given), number), faces) in fresh.into_iter().zip(given).zip(numbers).zip(faces)
        {
            let now = PlacedBody {
                first_face: numbered(before, number).and_then(|b| b.first_face),
                faces,
                look: looks.next(),
                body,
            };
            placed.insert(number, now);
            read.parts[given.part].bodies.push(number);
            known.insert(number, (given.part, given.key));
        }
        // Each number with its body of the design, also of those the
        // design does not give now.
        for (number, (part, body)) in known {
            read.parts[part]
                .sources
                .push(LinkPartSource { number, body });
        }
        // By their numbers; each at the first face it can keep.
        let mut next_face = 0u32;
        for (number, mut placed) in placed {
            let first = placed.first_face.unwrap_or(next_face).max(next_face);
            next_face = first.saturating_add(placed.faces);
            placed.body.number = Some(number);
            placed.body.first_face = Some(first);
            read.bodies.push(placed.body);
            read.looks.extend(placed.look);
        }
        if read.bodies.is_empty() {
            return Err(invalid(format!(
                "the chosen parts of {} have no bodies to show",
                file_label(path)
            )));
        }
        Ok(read)
    }

    /// How many faces a saved base-feature body has, read as its base
    /// feature reads it.
    pub(super) fn saved_faces(&self, body: &BaseBody) -> Result<u32, ModelError> {
        let data = body
            .brep
            .data()
            .ok_or_else(|| invalid("the saved shape of a linked part is missing"))?;
        self.kernel
            .import_brep(FeatureUid(0), data, 0)
            .map(|(_, faces)| faces)
            .map_err(|e| invalid(format!("the saved shape of a linked part: {e}")))
    }

    /// The design a linked component, or the file `path`, holds, to choose
    /// its parts from (the `link_parts` query): its occurrences and its
    /// root's bodies, and the parts the component links. `base`: the
    /// design file's folder (None: the folder it was read from).
    ///
    /// `rows_only` (mitcad#6373): asked for the rows an insert offers, not
    /// for parts to choose. The design's timeline is then evaluated only
    /// when the rows' offer depends on its bodies: a design with rows and
    /// without components. Else `bodies` is None.
    pub fn link_parts_tree(
        &self,
        component: Option<ComponentUid>,
        path: Option<&str>,
        base: Option<&Path>,
        rows_only: bool,
    ) -> Result<LinkPartsTree, ModelError> {
        let base = base
            .map(Path::to_path_buf)
            .or_else(|| self.source_directory());
        let (file, chosen) = match (component, path) {
            (Some(uid), None) => {
                let link = self.plain_design_link(uid)?;
                (linked_file(&link.path, base.as_deref())?, link.parts)
            }
            (None, Some(path)) => (linked_file(path, base.as_deref())?, None),
            _ => {
                return Err(invalid(
                    "link_parts needs a linked component or a path, not both",
                ));
            }
        };
        let label = file.to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&file)
            .map_err(|e| invalid(format!("cannot read {}: {e}", file_label(&label))))?;
        let (source, _) = crate::file::load_state_at(&text, &file)
            .map_err(|e| invalid(format!("{}: {e}", file_label(&label))))?;
        let table = &source.configurations;
        let occurrences = part_nodes(&source.assembly, ComponentUid::ROOT, &[], 0);
        let bodies = if rows_only && (table.rows.is_empty() || !occurrences.is_empty()) {
            None
        } else {
            let result = self.recompute_linked(&source, &label)?;
            let names = super::display_names(&source, &result);
            let bodies = result
                .owners
                .iter()
                .filter(|(_, owner)| owner.is_root())
                .map(|(b, _)| {
                    let shown = source.body_attributes.get(b).is_none_or(|a| a.visible);
                    (*b, names.get(b).cloned().unwrap_or_default(), shown)
                })
                .collect();
            Some(bodies)
        };
        // The row its chosen parts are read in (mitcad#3958).
        let config = component
            .and_then(|uid| self.state.assembly.component(uid))
            .and_then(|c| c.link.as_ref())
            .filter(|link| link.parts.is_some())
            .and_then(|link| link.tree.as_ref())
            .and_then(|tree| tree.options.as_ref())
            .and_then(|options| options.config.clone());
        Ok(LinkPartsTree {
            file: file_label(&label),
            occurrences,
            bodies,
            chosen,
            rows: table.rows.iter().map(|row| row.name.clone()).collect(),
            default_row: table.default_row().map(|row| row.name.clone()),
            closed: table.closed,
            config,
        })
    }

    /// The rows of the design file `path` (against `base`, the design
    /// file's folder; None: the folder it was read from) to offer for the
    /// chosen parts `input` (mitcad#3958, Insert Component's Choose
    /// Parts…): in the table's order, the default row whatever it
    /// changes, and every other row the design can be read in (one whose
    /// values break the design's rules is left out) that gives a chosen
    /// part other geometry, appearance, visibility or placement than the
    /// default row does, or takes it out. A row that changes only parts
    /// not chosen is left out. Each row is read as an insert reads it: the
    /// design configured in it, then the chosen parts taken. Empty for a
    /// design without rows. Nothing changes.
    ///
    /// The rows are read once per file ([`Document::link_part_reads`],
    /// mitcad#4336): asked again for other parts of the same file, with
    /// the same text, the answer is a comparison of what was read.
    pub fn link_part_rows(
        &self,
        path: &str,
        base: Option<&Path>,
        input: &LinkPartsInput,
    ) -> Result<Vec<LinkPartRow>, ModelError> {
        self.link_part_reads(path, base)?.rows_for(input)
    }

    /// What the design file `path` (against `base`, as
    /// [`Document::link_part_rows`] takes it) gives in each of its rows,
    /// for any parts chosen of it (mitcad#4336): each row read as an
    /// insert reads it, every body the design gives there with where it is
    /// placed from, its shape's data as placed and what the design gives
    /// it. Kept beside the document (a side cache) for the file with this
    /// text, so that the rows for other ticked parts are a comparison
    /// ([`LinkPartReads::rows_for`]); a row read before a cancel stopped
    /// the reads is kept too. The file is read each time to tell whether
    /// it changed. Nothing changes.
    pub fn link_part_reads(
        &self,
        path: &str,
        base: Option<&Path>,
    ) -> Result<Arc<LinkPartReads>, ModelError> {
        let base = base
            .map(Path::to_path_buf)
            .or_else(|| self.source_directory());
        let file = linked_file(path, base.as_deref())?;
        let label = file.to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&file)
            .map_err(|e| invalid(format!("cannot read {}: {e}", file_label(&label))))?;
        let key = ReadsKey {
            file: file.clone(),
            text: Sha256::of(text.as_bytes()),
            revision: self.revision,
        };
        let kept = self.side_cache::<KeptPartReads>();
        if let Some(reads) = kept.whole(&key) {
            return Ok(reads);
        }
        let (source, _) = crate::file::load_state_at(&text, &file)
            .map_err(|e| invalid(format!("{}: {e}", file_label(&label))))?;
        let table = &source.configurations;
        let origin = CopySource::Document(file.parent());
        let name = file_label(&label);
        let mut rows = Vec::with_capacity(table.rows.len());
        for row in &table.rows {
            let read = match kept.row(&key, &row.name) {
                Some(read) => read,
                None => {
                    let read =
                        Arc::new(self.read_part_row(&source, &name, &label, &origin, &row.name)?);
                    kept.keep_row(&key, &row.name, Arc::clone(&read));
                    read
                }
            };
            rows.push((row.name.clone(), read));
        }
        let reads = Arc::new(LinkPartReads {
            name,
            assembly: source.assembly.clone(),
            default: table.default_row().map(|row| row.name.clone()),
            rows,
        });
        kept.keep_whole(&key, Arc::clone(&reads));
        Ok(reads)
    }

    /// What the design `source` (the file `label`, named `name`) gives in
    /// its row `row`, for any parts chosen of it: read as an insert reads
    /// it, the design configured in the row, then every body it gives with
    /// where it is placed from. None when the design cannot be read in the
    /// row (its values break the design's rules). A cancel stops it, and
    /// nothing is kept of the row then.
    fn read_part_row(
        &self,
        source: &DocState,
        name: &str,
        label: &str,
        origin: &CopySource<'_>,
        row: &str,
    ) -> Result<Option<RowRead>, ModelError> {
        let made = match super::link_tree_options::configure_tree(
            &self.state.parameters,
            source,
            name,
            Some(row),
            &std::collections::BTreeMap::new(),
        ) {
            Ok(made) if made.configured.broken.is_none() => made,
            _ => return Ok(None),
        };
        let shapes =
            self.design_shapes_chosen(&made.configured.state, label, Some(origin), None)?;
        let mut bodies = Vec::with_capacity(shapes.bodies.len());
        for (i, body) in shapes.bodies.iter().enumerate() {
            if self.monitor.as_ref().is_some_and(|m| m.is_cancelled()) {
                return Err(ModelError::Cancelled);
            }
            let data = match self.kernel.brep_data(&body.shape) {
                Ok(mut data) => {
                    // Its extent too: a kernel's data need not hold every
                    // size.
                    if let Ok(Some(b)) = self.kernel.bounding_box(&body.shape) {
                        for v in b.min.iter().chain(&b.max) {
                            data.extend_from_slice(format!(" {v:.6}").as_bytes());
                        }
                    }
                    Ok(Sha256::of(&data))
                }
                // Said only when a chosen part has the body.
                Err(e) => Err(format!("{name}: {e}")),
            };
            let Some((path, uid)) = shapes.at.get(i).cloned() else {
                continue;
            };
            bodies.push(RowBody {
                path,
                body: uid,
                data,
                look: shapes.looks.get(i).cloned().unwrap_or_default(),
            });
        }
        if self.monitor.as_ref().is_some_and(|m| m.is_cancelled()) {
            return Err(ModelError::Cancelled);
        }
        Ok(Some(RowRead {
            assembly: made.configured.state.assembly.clone(),
            root_bodies: shapes.root_bodies,
            bodies,
        }))
    }

    /// The link of a component linked from a design file as it is (not a
    /// library part, not a design linked with options).
    fn plain_design_link(
        &self,
        component: ComponentUid,
    ) -> Result<crate::assembly::ExternalLink, ModelError> {
        let def = self
            .state
            .assembly
            .component(component)
            .ok_or_else(|| invalid(format!("component {component} does not exist")))?;
        let name = &def.name;
        if def.library.is_some() || self.state.options_part(component).is_some() {
            return Err(invalid(format!(
                "{name} is a library part or a design linked with options; only a design linked \
                 as it is links chosen parts"
            )));
        }
        let link = def.link.clone().ok_or_else(|| {
            invalid(format!(
                "{name} is not a linked component; only a linked design links chosen parts"
            ))
        })?;
        // A board is linked whole (mitcad#2648).
        if link.board.is_some() {
            return Err(invalid(format!(
                "{name} is a linked circuit board, which is linked whole; choose which holes, \
                 copper and silkscreen it shows with its board options"
            )));
        }
        Ok(link)
    }

    /// Changes the parts of its design a linked component holds (Choose
    /// Linked Parts..., mitcad#2130): `parts` (None: the whole design), in
    /// one undo step `Choose Linked Parts of <name>`; nothing changes, and
    /// there is no undo step, when it holds them already. The file is read
    /// again from the link's path against `base` (the design file's folder;
    /// None: the folder it was read from), as Show as Envelope reads it:
    /// an action of its own, also where opening the design would not
    /// follow the link. A part chosen before keeps its bodies' numbers; a part
    /// chosen before that the design no longer has keeps its saved bodies,
    /// with a message; a new one must be in the design. The joint origins
    /// on the bodies of a part no longer chosen keep the frames they have
    /// now (see the module docs). The whole design again of a design that
    /// comes in flat and shows sketches or construction geometry links
    /// them at once, as a fresh insert does (mitcad#3920).
    pub fn set_link_parts(
        &mut self,
        component: ComponentUid,
        parts: Option<&LinkPartsInput>,
        base: Option<&Path>,
    ) -> Result<LinkPartsSet, ModelError> {
        let link = self.plain_design_link(component)?;
        let name = self.state.assembly.name(component);
        let folder = base
            .map(Path::to_path_buf)
            .or_else(|| self.source_directory());
        let file = linked_file(&link.path, folder.as_deref())?;
        let text = std::fs::read_to_string(&file)
            .map_err(|e| invalid(format!("cannot read {} ({e})", link.path)))?;
        let (source, _) = crate::file::load_state_at(&text, &file)
            .map_err(|e| invalid(format!("{}: {e}", link.path)))?;
        // Linked in a preset or options (mitcad#2695, mitcad#3958): the
        // file read now becomes the source it keeps, configured in them as
        // Update Link reads it, and its parts are taken from that.
        let (source, refresh) = match link.tree.as_ref().and_then(|t| t.options.as_ref()) {
            Some(options) => match self.tree_file_options(&link.path, &source, options)? {
                super::link_tree_options::FileOptions::Read(configured, read) => {
                    (*configured, Some(read))
                }
                super::link_tree_options::FileOptions::Kept(_, why) => {
                    return Err(invalid(format!(
                        "{name} cannot be read in its options now ({why}); change its options \
                         first"
                    )));
                }
            },
            None => (source, None),
        };
        // Linked with its sketches and construction geometry (mitcad#3537,
        // mitcad#3800): the whole design.
        if parts.is_some() && link.references.is_some() {
            return Err(invalid(
                "a design linked with its sketches and construction geometry is linked whole; \
                 insert it again with chosen parts to link only some of its bodies",
            ));
        }
        let wanted = match parts {
            Some(input) => Some(merged_parts(
                link.parts.as_deref(),
                resolve_parts(&source, input)?,
            )),
            None => None,
        };
        if same_parts(link.parts.as_deref(), wanted.as_deref()) {
            return Ok(LinkPartsSet {
                changed: false,
                parts: link.parts,
                messages: Vec::new(),
            });
        }
        // Back to the whole design of a design that shows sketches or
        // construction geometry (mitcad#3920): linked with them at once, as
        // a fresh insert links it, not plainly until its file changes.
        if wanted.is_none() && link.envelope.is_none() {
            let whole = crate::assembly::ExternalLink {
                parts: None,
                ..link.clone()
            };
            let origin = CopySource::Document(file.parent());
            if let Some(mixed) = self.plain_link_mixed_read(&whole, &source, &origin)? {
                return self.whole_with_references(component, whole, mixed, &source, &text);
            }
        }
        // The design policy of a file that changed (mitcad#6600), as the
        // parts wanted now have it.
        let policy = self.policy_to_take(
            &source,
            component,
            &crate::assembly::ExternalLink {
                parts: wanted.clone(),
                ..link.clone()
            },
            digest_now(&link.digest, &text) != link.digest,
        )?;
        if let Some(tree) = &link.tree {
            let origin = CopySource::Document(file.parent());
            // Standing for the design's one component while it keeps that
            // shape (mitcad#2429); the parts' paths are from its root.
            let top = super::link_tree::top_now(tree, &source);
            let read = self.design_tree(
                &source,
                &link.path,
                &origin,
                wanted.as_deref(),
                Some((component, tree)),
                top.as_ref(),
            )?;
            for part in read.parts.iter().flatten().filter(|part| part.gone) {
                if link
                    .parts
                    .as_deref()
                    .is_none_or(|old| !old.iter().any(|p| p.same_part(part)))
                {
                    check_found(std::slice::from_ref(part), &link.path)?;
                }
            }
            let parts = read.parts.clone();
            let numbers: BTreeSet<u32> = read
                .root
                .iter()
                .zip(0u32..)
                .map(|(body, index)| body.number.unwrap_or(index))
                .collect();
            let feature = link.feature;
            let frames =
                crate::joints::envelope_frames(&self.kernel, &self.state, &self.result, component);
            let going = frames
                .into_iter()
                .filter(|frame| {
                    frame_body(&frame.geometry).is_some_and(|body| {
                        body.feature == feature && !numbers.contains(&body.index)
                    })
                })
                .collect();
            let protected: Vec<_> = self
                .state
                .features
                .iter()
                .filter(|entry| entry.component != component && !tree.holds(entry.component))
                .filter(|entry| {
                    self.result
                        .result(entry.uid)
                        .is_some_and(|result| result.status.is_ok())
                })
                .map(|entry| (entry.uid, entry.name.clone()))
                .collect();
            let update = super::link_tree::TreeUpdate {
                component,
                digest: digest_now(&link.digest, &text),
                file: file_label(&link.path),
                envelopes: self.read_tree_envelopes(
                    &source,
                    &link.path,
                    read.parts.as_deref(),
                    tree,
                    read.top.as_ref(),
                )?,
                read: Some(read),
                options: refresh,
                // (Taken once all of it is read.)
                failures: self
                    .take_link_failures(wanted.as_deref())
                    .unwrap_or_default(),
            };
            let failed = self.state.failure_lines(component, &update.failures);
            let mut messages = self.apply_checked(
                |state| {
                    let mut messages = Vec::new();
                    state.update_link_tree(update, &mut messages)?;
                    state.take_linked_policies(policy);
                    if let Some(link) = state
                        .assembly
                        .component_mut(component)
                        .and_then(|c| c.link.as_mut())
                    {
                        retain_unlinked_frames(link, &numbers, going);
                    }
                    Ok((format!("Choose Linked Parts of {name}"), messages))
                },
                |_, result| {
                    for (uid, name) in protected {
                        if !result
                            .result(uid)
                            .is_some_and(|result| result.status.is_ok())
                        {
                            return Err(invalid(format!(
                                "{name} would no longer work with these linked parts"
                            )));
                        }
                    }
                    Ok(())
                },
            )?;
            messages.extend(failed);
            return Ok(LinkPartsSet {
                changed: true,
                parts,
                messages,
            });
        }
        let position = self.state.require(link.feature)?;
        let FeatureDef::Base(base_def) = &self.state.features[position].def else {
            return Err(invalid(format!("{name}'s linked bodies are missing")));
        };
        // The bodies now, each with its number and first face, unless
        // they are an envelope.
        let before = match link.envelope {
            Some(_) => Vec::new(),
            None => self.numbered_bodies(link.feature, &base_def.bodies),
        };
        let origin = CopySource::Document(file.parent());
        let digest = digest_now(&link.digest, &text);
        let unchanged = digest == link.digest;
        let mut messages = Vec::new();
        let (bodies, mounts, looks, chosen) = match (&wanted, link.envelope) {
            (Some(wanted), None) => {
                let whole = link.parts.is_none() && unchanged;
                let read = self.chosen_parts(
                    &source,
                    &link.path,
                    &origin,
                    wanted,
                    Some((before.as_slice(), whole)),
                )?;
                // A part chosen now must be in the design.
                for (part, read_part) in wanted.iter().zip(&read.parts) {
                    let new = link
                        .parts
                        .as_deref()
                        .is_none_or(|old| !old.iter().any(|o| o.same_part(part)));
                    if new && read_part.gone {
                        return Err(invalid(format!(
                            "{} is not in {}",
                            part_label(part),
                            file_label(&link.path)
                        )));
                    }
                }
                messages = read.messages;
                (read.bodies, read.mounts, read.looks, Some(read.parts))
            }
            (Some(wanted), Some(detail)) => {
                let shapes = self.design_shapes_chosen(&source, &link.path, None, Some(wanted))?;
                let parts: Vec<LinkPart> = wanted
                    .iter()
                    .zip(&shapes.names)
                    .map(|(p, n)| LinkPart {
                        name: n.clone(),
                        ..p.clone()
                    })
                    .collect();
                let (bodies, mounts, _) =
                    self.envelope_of(shapes.bodies, shapes.mounts, &link.path, Some(detail))?;
                (bodies, mounts, Vec::new(), Some(parts))
            }
            (None, None) => {
                let (mut bodies, mounts, mut looks) =
                    self.design_parts_looked(&source, &link.path, &origin)?;
                // The bodies of the parts chosen before keep their
                // numbers (mitcad#3800).
                super::linked_numbers::keep_source_numbers(&before, &mut bodies, &mut looks);
                (bodies, mounts, looks, None)
            }
            (None, Some(detail)) => {
                let (bodies, mounts, _) =
                    self.design_envelope(&source, &link.path, Some(detail))?;
                (bodies, mounts, Vec::new(), None)
            }
        };
        // What failed of them (mitcad#7200, mitcad#7658).
        let failures = self
            .take_link_failures(wanted.as_deref())
            .unwrap_or_default();
        messages.extend(self.state.failure_lines(component, &failures));
        // The joint origins on bodies that go keep their frames now.
        let numbers: BTreeSet<u32> = bodies
            .iter()
            .zip(0u32..)
            .map(|(b, i)| b.number.unwrap_or(i))
            .collect();
        let frames = match link.envelope {
            Some(_) => Vec::new(),
            None => {
                crate::joints::envelope_frames(&self.kernel, &self.state, &self.result, component)
            }
        };
        let feature = link.feature;
        let going: Vec<EnvelopeFrame> = frames
            .into_iter()
            .filter(|f| frame_body(&f.geometry).is_some_and(|b| b.feature == feature))
            .filter(|f| frame_body(&f.geometry).is_some_and(|b| !numbers.contains(&b.index)))
            .collect();
        let label = format!("Choose Linked Parts of {name}");
        let digest = digest_now(&link.digest, &text);
        let kept: BTreeSet<u32> = chosen
            .iter()
            .flatten()
            .filter(|p| p.gone)
            .flat_map(|p| p.bodies.iter().copied())
            .collect();
        let saved_parts = chosen.map(|parts| {
            parts
                .into_iter()
                .map(|p| LinkPart { gone: false, ..p })
                .collect::<Vec<_>>()
        });
        let reply_parts = saved_parts.clone();
        // The whole design lists its purchased items, chosen parts none
        // (mitcad#2941).
        let given = match &saved_parts {
            Some(_) => super::given_facts::GivenFacts::default(),
            None => source.whole_facts(),
        };
        self.apply(|state| {
            if let Some(c) = state.assembly.component_mut(component) {
                c.take_given(given);
            }
            super::mounts::update_linked_mounts(state, component, &mounts)?;
            let position = state.require(feature)?;
            let mut entry = (*state.features[position]).clone();
            if let FeatureDef::Base(base) = &mut entry.def {
                let mut bodies = bodies;
                if link.envelope.is_none() {
                    give_chosen_looks(state, feature, &base.bodies, &mut bodies, &looks, &kept);
                }
                base.bodies = bodies;
            }
            state.features[position] = Arc::new(entry);
            // As the file is saved (mitcad#8165).
            state.linked_through.remove(&component);
            if let Some(l) = state
                .assembly
                .component_mut(component)
                .and_then(|c| c.link.as_mut())
            {
                l.digest = digest;
                l.parts = saved_parts;
                l.failures = failures;
                // They took their grain directions (mitcad#7659).
                l.grain |= link.envelope.is_none();
                // Frames of origins whose bodies are back are dropped;
                // those of bodies that went are kept.
                retain_unlinked_frames(l, &numbers, going);
            }
            state.take_linked_policies(policy);
            Ok((label, ()))
        })?;
        Ok(LinkPartsSet {
            changed: true,
            parts: reply_parts,
            messages,
        })
    }

    /// The linked component `component` of chosen parts linked whole again
    /// as `whole` (its link without the parts) with the sketches and
    /// construction geometry `mixed` of the design `source` read from
    /// `text` (part of [`Self::set_link_parts`], mitcad#3920): as a fresh
    /// insert links such a design, and as Update Link switches a plain link
    /// of it (mitcad#3874). The bodies of the parts chosen before keep
    /// their numbers by where they come from; the sketches and construction
    /// geometry come in after the base feature; the joint origins on bodies
    /// that go keep their frames now.
    fn whole_with_references(
        &mut self,
        component: ComponentUid,
        whole: crate::assembly::ExternalLink,
        mixed: super::link_references::MixedRead,
        source: &DocState,
        text: &str,
    ) -> Result<LinkPartsSet, ModelError> {
        let name = self.state.assembly.name(component);
        let feature = whole.feature;
        let position = self.state.require(feature)?;
        let FeatureDef::Base(base_def) = &self.state.features[position].def else {
            return Err(invalid(format!("{name}'s linked bodies are missing")));
        };
        let mut before = self.numbered_bodies(feature, &base_def.bodies);
        // Linked as the design's one component (mitcad#2429): the new
        // bodies record their sources through its occurrence.
        if let Some(top) = whole.tree.as_ref().and_then(|t| t.top) {
            before = super::linked_numbers::through_occurrence(&before, top.occurrence);
        }
        let super::link_references::MixedRead {
            mut read,
            mut bodies,
            mut looks,
        } = mixed;
        super::linked_numbers::keep_source_numbers(&before, &mut bodies, &mut looks);
        let mounts = std::mem::take(&mut read.mounts);
        let failures = self.take_link_failures(None).unwrap_or_default();
        let failed = self.state.failure_lines(component, &failures);
        let numbers: BTreeSet<u32> = bodies
            .iter()
            .zip(0u32..)
            .map(|(b, i)| b.number.unwrap_or(i))
            .collect();
        let going: Vec<EnvelopeFrame> =
            crate::joints::envelope_frames(&self.kernel, &self.state, &self.result, component)
                .into_iter()
                .filter(|f| frame_body(&f.geometry).is_some_and(|b| b.feature == feature))
                .filter(|f| frame_body(&f.geometry).is_some_and(|b| !numbers.contains(&b.index)))
                .collect();
        let digest = digest_now(&whole.digest, text);
        let facts = source.whole_facts();
        // The design policy of a file that changed (mitcad#6600).
        let policy = self.policy_to_take(source, component, &whole, digest != whole.digest)?;
        let path = whole.path.clone();
        let given = vec![(
            component,
            super::linked_parameters::design_parameters(source, text),
        )];
        let mut messages = self.apply(|state| {
            if let Some(c) = state.assembly.component_mut(component) {
                c.take_given(facts);
            }
            super::mounts::update_linked_mounts(state, component, &mounts)?;
            // None of them linked yet: every one comes in after the base
            // feature.
            let none = crate::assembly::LinkReferences {
                top: read.top,
                items: Vec::new(),
                parameters: false,
            };
            let (update, mut messages) = state.plan_reference_update(component, &none, read, &path);
            let position = state.require(feature)?;
            let mut entry = (*state.features[position]).clone();
            if let FeatureDef::Base(base) = &mut entry.def {
                let mut bodies = bodies;
                give_chosen_looks(
                    state,
                    feature,
                    &base.bodies,
                    &mut bodies,
                    &looks,
                    &BTreeSet::new(),
                );
                base.bodies = bodies;
                // It may come to hold no bodies, as a fresh insert's
                // (mitcad#3537).
                base.linked_tree = true;
            }
            state.features[position] = Arc::new(entry);
            // As the file is saved (mitcad#8165).
            state.linked_through.remove(&component);
            if let Some(l) = state
                .assembly
                .component_mut(component)
                .and_then(|c| c.link.as_mut())
            {
                l.digest = digest;
                l.parts = None;
                l.failures = failures;
                l.looks = true;
                l.grain = true;
                // It stands for the design's one component through its
                // references, as a fresh insert's, not through a tree.
                l.tree = None;
                retain_unlinked_frames(l, &numbers, going);
            }
            state.take_linked_policies(policy);
            state.apply_reference_update(component, update)?;
            // And its user parameters (mitcad#6566).
            messages.extend(state.take_linked_parameters(given)?);
            Ok((format!("Choose Linked Parts of {name}"), messages))
        })?;
        messages.extend(failed);
        Ok(LinkPartsSet {
            changed: true,
            parts: None,
            messages,
        })
    }

    /// A base feature's bodies, each with its number and first face: the
    /// numbers and first faces they keep, else their places, the faces of
    /// the bodies before them counted where the last recompute has them.
    pub(super) fn numbered_bodies(
        &self,
        feature: FeatureUid,
        bodies: &[BaseBody],
    ) -> Vec<BaseBody> {
        let mut next_face = Some(0u32);
        bodies
            .iter()
            .zip(0u32..)
            .map(|(body, i)| {
                let mut body = body.clone();
                let number = body.number.unwrap_or(i);
                body.number = Some(number);
                if let Some(first) = body.first_face {
                    next_face = Some(first);
                }
                body.first_face = next_face;
                let faces = self
                    .body_shape(BodyUid::new(feature, number))
                    .and_then(|shape| self.kernel.face_count(shape).ok())
                    .and_then(|count| u32::try_from(count).ok());
                next_face = match (next_face, faces) {
                    (Some(first), Some(count)) => first.checked_add(count),
                    _ => None,
                };
                body
            })
            .collect()
    }
}

/// The occurrences placed in `parent` of a design, each with those in it.
fn part_nodes(
    assembly: &Assembly,
    parent: ComponentUid,
    above: &[OccurrenceUid],
    depth: usize,
) -> Vec<LinkPartNode> {
    if depth > 64 {
        return Vec::new();
    }
    assembly
        .children(parent)
        .map(|o| {
            let mut path = above.to_vec();
            path.push(o.uid);
            LinkPartNode {
                uid: o.uid,
                name: assembly.occurrence_name(o.uid),
                children: part_nodes(assembly, o.component, &path, depth + 1),
                path,
                visible: o.visible,
            }
        })
        .collect()
}

/// The file a link's `path` names, against `base` (a directory) when it is
/// relative.
fn linked_file(path: &str, base: Option<&Path>) -> Result<std::path::PathBuf, ModelError> {
    std::path::absolute(super::components::resolve_path(path, base))
        .map_err(|e| invalid(format!("cannot resolve {path}: {e}")))
}

/// Refuses parts a design to link does not have (a new link's).
pub(super) fn check_found(parts: &[LinkPart], path: &str) -> Result<(), ModelError> {
    match parts.iter().find(|p| p.gone) {
        Some(part) => Err(invalid(format!(
            "{} is not in {}",
            part_label(part),
            file_label(path)
        ))),
        None => Ok(()),
    }
}

/// A part as a command names it: its occurrence path or body uid.
fn part_label(part: &LinkPart) -> String {
    match part.body {
        Some(body) => body.to_string(),
        None => part
            .occurrence
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("/"),
    }
}

/// The body whose face, edge or vertex a joint origin's geometry is.
fn frame_body(geometry: &GeomRef) -> Option<BodyUid> {
    match geometry {
        GeomRef::Face { body, .. } | GeomRef::Edge { body, .. } | GeomRef::Vertex { body, .. } => {
            Some(*body)
        }
        _ => None,
    }
}

fn retain_unlinked_frames(
    link: &mut crate::assembly::ExternalLink,
    numbers: &BTreeSet<u32>,
    going: Vec<EnvelopeFrame>,
) {
    link.unlinked.retain(|frame| {
        frame_body(&frame.geometry).is_none_or(|body| !numbers.contains(&body.index))
    });
    for frame in going {
        if !link
            .unlinked
            .iter()
            .any(|saved| saved.geometry == frame.geometry)
        {
            link.unlinked.push(frame);
        }
    }
}

/// The bodies `after` of a linked base feature `feature` take what their
/// design gives them (`looks`, one per body that is not kept), as
/// `DocState::give_linked_looks` gives them; the kept bodies (their
/// numbers in `kept`: saved bodies of parts gone) keep theirs. The bodies
/// take the names their design gives them too (mitcad#3623,
/// `DocState::give_linked_names`), unless nothing was read for them (a
/// link shown by its envelope).
pub(super) fn give_chosen_looks(
    state: &mut DocState,
    feature: FeatureUid,
    before: &[BaseBody],
    after: &mut [BaseBody],
    looks: &[SourceLook],
    kept: &BTreeSet<u32>,
) {
    if !looks.is_empty() {
        state.give_linked_names(feature, before, after);
    }
    if kept.is_empty() {
        state.give_linked_looks(feature, before, after, looks);
        return;
    }
    let is_fresh = |b: &BaseBody| b.number.is_none_or(|n| !kept.contains(&n));
    let places: Vec<usize> = (0..after.len()).filter(|i| is_fresh(&after[*i])).collect();
    let mut bodies: Vec<BaseBody> = places.iter().map(|i| after[*i].clone()).collect();
    state.give_linked_looks(feature, before, &mut bodies, looks);
    for (i, body) in places.into_iter().zip(bodies) {
        after[i] = body;
    }
}
