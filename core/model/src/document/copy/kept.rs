// SPDX-License-Identifier: MIT
//! What a copied component keeps besides its features (mitcad#6935): the
//! names of its bodies and the formulas of names, the ids of split bodies'
//! pieces, the sketch blocks its sketches use, and what is drawn or written
//! on it: image references, decals, annotations, mass overrides, accepted
//! overlaps, construction sets and timeline groups. Every copy with its history
//! brings them ([`DocState::copy_component_sharing`]): Insert Component and
//! Insert from Library as a copy, Paste New, Make Unique, Convert to
//! Features, Save Component as Design and the importers' component copies.
//! What Make Unique does with the items drawn on its occurrence is in
//! `beside.rs`: they follow it instead of being copied
//! ([`DrawnOn::Followed`]).
//!
//! - **Names.** A name given to a body is the copy's too, a generated
//!   `Body<n>` is not a name: that body gets one of this design's own, as
//!   every unnamed body does. Names are unique within a component, so a
//!   copy in a component of its own keeps them all; one that a body of the
//!   component `into` had before gets the next numbered name. A formula of
//!   a name comes along, reading the parameters under their names here,
//!   where the name it gives is the copy's: a component's when its name was
//!   free.
//! - **Pieces.** What a feature remembers of the pieces it split bodies
//!   into (mitcad#408), so that the names, looks, materials and later
//!   features of a piece stay on it.
//! - **Sketch blocks** ([`DocState::bring_blocks`]), with the parameters
//!   their dimensions use. An instance of a block its own design does not
//!   have names none here either.
//! - **Drawn items** are copied when all they refer to is in the copy, seen
//!   where the copied placement shows it ([`Part::seen`]). One that leads
//!   out of it is left out, and counted ([`LeftOut`]) for the insert to
//!   say.
//!
//! `fates_tests.rs` lists every field of [`DocState`] as copied, left
//! behind on purpose or not of a component.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use super::{CopiedParameters, CopyNames};
use crate::assembly::{Assembly, inverse};
use crate::document::linked_names::own_name;
use crate::document::{
    AcceptedOverlap, ConstructionMember, ConstructionSet, DocState, InterferenceBody, MassTarget,
    MeasurePick, TimelineGroup, settle_frames,
};
use crate::exchange::unique_name;
use crate::features::construction::plane::fixed_in;
use crate::features::geom_ref::GeomRef;
use crate::features::{FeatureDef, OccurrencePath, PieceGroup, PieceMark};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::placed_references::About;
use crate::sketch::block::SketchBlock;
use crate::transform::Transform;

/// What becomes of the items drawn or written on a copied component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrawnOn {
    /// The copy gets copies of them.
    Copied,
    /// Make Unique: they stay the items they are and follow the occurrence
    /// (`beside.rs`).
    Followed,
}

/// What a copy brought along besides its features, by the names and
/// numbers it has here.
#[derive(Debug, Clone, Default)]
pub struct CopiedItems {
    pub images: Vec<String>,
    pub decals: Vec<String>,
    pub annotations: Vec<String>,
    /// The construction sets with members.
    pub construction_sets: Vec<String>,
    /// The sketch blocks this design did not have.
    pub sketch_blocks: Vec<u32>,
    /// The accepted overlaps of two copied bodies (mitcad#7242).
    pub accepted_overlaps: Vec<u32>,
    /// The copied components, when pages, folders or Named Places came along
    /// (mitcad#8137).
    pub notebooks: Vec<ComponentUid>,
    /// The Notebook's files this design did not have.
    pub notebook_files: Vec<u32>,
    pub left_out: LeftOut,
}

/// How many drawn items of the source are not in a copy because they refer
/// to something outside it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LeftOut {
    pub images: usize,
    pub decals: usize,
    pub annotations: usize,
    pub mass_overrides: usize,
    /// Those of linked parts that nothing in the copy, which has no link,
    /// stands for alone (mitcad#8185, `linked_masses.rs`).
    pub linked_masses: usize,
}

impl LeftOut {
    pub(in crate::document) fn and(self, other: Self) -> Self {
        Self {
            images: self.images + other.images,
            decals: self.decals + other.decals,
            annotations: self.annotations + other.annotations,
            mass_overrides: self.mass_overrides + other.mass_overrides,
            linked_masses: self.linked_masses + other.linked_masses,
        }
    }

    /// What an insert says of them, a line for each kind.
    pub(in crate::document) fn lines(self) -> Vec<String> {
        let mut lines = Vec::new();
        let plural_count = self.images;
        match plural_count {
            0 => {}
            1 => lines.push(
                "an image of the inserted design is left out: it lies on geometry that is not in \
                 the copy"
                    .to_owned(),
            ),
            _ => lines.push(format!(
                "{plural_count} images of the inserted design are left out: they lie on geometry \
                 that is not in the copy"
            )),
        }
        let plural_count = self.decals;
        match plural_count {
            0 => {}
            1 => lines.push(
                "a decal of the inserted design is left out: it lies on a face that is not in the \
                 copy"
                    .to_owned(),
            ),
            _ => lines.push(format!(
                "{plural_count} decals of the inserted design are left out: they lie on faces \
                 that are not in the copy"
            )),
        }
        let plural_count = self.annotations;
        match plural_count {
            0 => {}
            1 => lines.push(
                "an annotation of the inserted design is left out: it refers to geometry that is \
                 not in the copy"
                    .to_owned(),
            ),
            _ => lines.push(format!(
                "{plural_count} annotations of the inserted design are left out: they refer to \
                 geometry that is not in the copy"
            )),
        }
        let plural_count = self.mass_overrides;
        match plural_count {
            0 => {}
            1 => lines.push(
                "a measured mass of the inserted design is left out: what it was set on is not in \
                 the copy"
                    .to_owned(),
            ),
            _ => lines.push(format!(
                "{plural_count} measured masses of the inserted design are left out: what they \
                 were set on is not in the copy"
            )),
        }
        let plural_count = self.linked_masses;
        match plural_count {
            0 => {}
            1 => lines.push(
                "a measured mass of a linked part is left out: the copy has no component or body \
                 of its own for it"
                    .to_owned(),
            ),
            _ => lines.push(format!(
                "{plural_count} measured masses of linked parts are left out: the copy has no \
                 components or bodies of their own for them"
            )),
        }
        lines
    }
}

/// The copied part of `source` and what its parts are here.
pub(super) struct Part<'a> {
    pub(super) source: &'a DocState,
    /// The placement copied, from the source's root, and the copy's here.
    pub(super) source_path: &'a [OccurrenceUid],
    pub(super) prefix: &'a [OccurrenceUid],
    /// The copied components, occurrences and features, each with its copy.
    pub(super) components: &'a BTreeMap<ComponentUid, ComponentUid>,
    pub(super) occurrences: &'a HashMap<OccurrenceUid, OccurrenceUid>,
    pub(super) features: &'a HashMap<FeatureUid, FeatureUid>,
    /// The components the copy places as they are (mitcad#4905).
    pub(super) shared: &'a BTreeSet<ComponentUid>,
    pub(super) same_document: bool,
    /// The source is another design and the part its only component, placed
    /// in an empty root (mitcad#2429): the root's origin is the design's.
    pub(super) whole_design: bool,
    pub(super) names: CopyNames,
}

/// Where the copy shows what a reference of the source names.
enum Seen {
    /// Through this path; none in the root, or where the reference's own
    /// component has only one placement.
    At(Option<OccurrencePath>),
    /// The root's origin of a design inserted as its one component, in the
    /// component's coordinates by this transform.
    Root(Transform),
}

/// Where the placements of a path put its last component.
fn placed(assembly: &Assembly, path: &[OccurrenceUid]) -> Transform {
    path.iter()
        .filter_map(|o| assembly.occurrence(*o))
        .fold(Transform::IDENTITY, |above, o| above.after(&o.transform))
}

/// The features a reference names.
fn named_features(geometry: &GeomRef) -> BTreeSet<FeatureUid> {
    let mut features = match geometry {
        GeomRef::Face { face, .. } => face.features(),
        GeomRef::Edge { edge, .. } => edge.features(),
        GeomRef::Vertex { vertex, .. } => {
            vertex.faces().iter().flat_map(|f| f.features()).collect()
        }
        _ => BTreeSet::new(),
    };
    features.extend(About::geometry(geometry).map(feature_of));
    features
}

fn feature_of(about: About) -> FeatureUid {
    match about {
        About::Body(body) => body.feature,
        About::Feature(feature) => feature,
    }
}

impl Part<'_> {
    /// Whether what `feature` made is in the copy: copied, or in a component
    /// the copy shares.
    fn came(&self, feature: FeatureUid) -> bool {
        self.features.contains_key(&feature)
            || self
                .source
                .entry(feature)
                .is_some_and(|f| self.shared.contains(&f.component))
    }

    fn body(&self, body: BodyUid) -> Option<BodyUid> {
        match self.features.get(&body.feature) {
            Some(feature) => Some(BodyUid::new(*feature, body.index)),
            None => self.came(body.feature).then_some(body),
        }
    }

    /// A path from the source's root as the copy has it; None when it does
    /// not lead through the copied placement.
    fn led(&self, path: &[OccurrenceUid]) -> Option<Vec<OccurrenceUid>> {
        let below = path.strip_prefix(self.source_path)?;
        let mut led = self.prefix.to_vec();
        for occurrence in below {
            led.push(match self.occurrences.get(occurrence) {
                Some(copied) => *copied,
                None => {
                    let parent = self.source.assembly.occurrence(*occurrence)?.parent;
                    self.shared.contains(&parent).then_some(*occurrence)?
                }
            });
        }
        Some(led)
    }

    /// Where the copy shows what a reference names that gives `path` (none
    /// or an empty one: not given); None when that is not in the copy.
    fn seen(&self, path: Option<&OccurrencePath>, about: Option<About>) -> Option<Seen> {
        let assembly = &self.source.assembly;
        let at = |path: &[OccurrenceUid]| {
            let led = self.led(path)?;
            Some(Seen::At((!led.is_empty()).then_some(OccurrencePath(led))))
        };
        if about.is_some_and(|about| !self.came(feature_of(about))) {
            return None;
        }
        if let Some(path) = path.filter(|path| !path.is_empty()) {
            return at(&path.0);
        }
        let Some(about) = about else {
            // The root's origin or fixed geometry in it.
            if self.whole_design && !self.source_path.is_empty() {
                return Some(Seen::Root(inverse(&placed(assembly, self.source_path))));
            }
            return at(&[]);
        };
        // A body a feature put into another component than its maker's: its
        // component's only placement, there as here.
        if let About::Body(body) = about
            && self.moved(body)
        {
            return Some(Seen::At(None));
        }
        let owner = self.source.entry(feature_of(about))?.component;
        match assembly.paths_to(owner).as_slice() {
            [only] => at(only),
            _ => None,
        }
    }

    fn moved(&self, body: BodyUid) -> bool {
        self.source.features.iter().any(|f| match &f.def {
            FeatureDef::ComponentFromBodies(def) => def.bodies.contains(&body),
            FeatureDef::BodyTransfer(def) => def.bodies.contains(&body),
            _ => false,
        })
    }

    /// Whether the copy has all `features`. Within a design a name may hold
    /// features outside the copied part, whose names stay.
    fn all_came(&self, features: &BTreeSet<FeatureUid>) -> bool {
        self.same_document || features.iter().all(|f| self.features.contains_key(f))
    }

    fn here(&self) -> Option<OccurrencePath> {
        (!self.prefix.is_empty()).then(|| OccurrencePath(self.prefix.to_vec()))
    }

    /// Geometry with its path beside it as the copy has it; false (and
    /// nothing to use) when it leads out of the copied part.
    fn geometry(&self, path: &mut Option<OccurrencePath>, geometry: &mut GeomRef) -> bool {
        let Some(seen) = self.seen(path.as_ref(), About::geometry(geometry)) else {
            return false;
        };
        if !self.all_came(&named_features(geometry)) {
            return false;
        }
        let Ok(mut copied) = self.names.json(geometry) else {
            return false;
        };
        *path = match seen {
            Seen::At(path) => path,
            Seen::Root(place) => {
                if place != Transform::IDENTITY {
                    let Some(fixed) = fixed_in(&copied, &place) else {
                        return false;
                    };
                    copied = fixed;
                }
                self.here()
            }
        };
        *geometry = copied;
        true
    }

    /// [`Part::geometry`] of an annotation's pick.
    fn pick(&self, pick: &mut MeasurePick) -> bool {
        let Some(seen) = self.seen(pick.occurrence.as_ref(), About::pick(pick)) else {
            return false;
        };
        if !self.all_came(&pick.features()) {
            return false;
        }
        let Ok(mut copied) = self.names.json(pick) else {
            return false;
        };
        copied.occurrence = match seen {
            Seen::At(path) => path,
            // (A pick names an origin datum, not a fixed plane.)
            Seen::Root(place) if place == Transform::IDENTITY => self.here(),
            Seen::Root(_) => return false,
        };
        *pick = copied;
        true
    }

    fn mass_target(&self, target: &MassTarget) -> Option<MassTarget> {
        Some(match target {
            MassTarget::Component(component) => {
                MassTarget::Component(*self.components.get(component)?)
            }
            MassTarget::Body(body) => MassTarget::Body(self.body(*body)?),
            MassTarget::BodyAt(body, path) => {
                MassTarget::body_at(self.body(*body)?, self.led(path)?)
            }
            MassTarget::Occurrence(path) => MassTarget::Occurrence(self.led(path)?),
        })
    }

    /// The pieces a feature left of a body, by the copy's ids; None when
    /// they are of a body of another design that did not come.
    fn pieces(&self, group: &PieceGroup) -> Option<PieceGroup> {
        let body = |body: BodyUid| match self.features.get(&body.feature) {
            Some(feature) => Some(BodyUid::new(*feature, body.index)),
            None => self.same_document.then_some(body),
        };
        Some(PieceGroup {
            body: body(group.body)?,
            pass: group.pass,
            size: group.size,
            pieces: group
                .pieces
                .iter()
                .map(|piece| {
                    Some(PieceMark {
                        body: body(piece.body)?,
                        ..piece.clone()
                    })
                })
                .collect::<Option<_>>()?,
        })
    }
}

/// The datums the copied feature control frames refer to, by the frames'
/// places among the annotations: given back once every datum label has its
/// letter ([`DocState::copy_frame_datums`]).
pub(super) type FrameDatums = Vec<(usize, Vec<String>)>;

impl DocState {
    /// The sketch blocks the features `copied` use in another design, with
    /// those they hold, and the numbers their sketches name.
    pub(super) fn used_blocks(
        &self,
        copied: &HashMap<FeatureUid, FeatureUid>,
    ) -> (Vec<SketchBlock>, BTreeSet<u32>) {
        let named: BTreeSet<u32> = copied
            .keys()
            .filter_map(|uid| match &self.entry(*uid)?.def {
                FeatureDef::Sketch(def) => Some(def.blocks.iter().map(|b| b.block)),
                _ => None,
            })
            .flatten()
            .collect();
        let mut wanted = BTreeSet::new();
        let mut todo: Vec<u32> = named.iter().copied().collect();
        while let Some(number) = todo.pop() {
            if let Some(block) = self.sketch_blocks.iter().find(|b| b.id == number)
                && wanted.insert(number)
            {
                todo.extend(block.holds());
            }
        }
        let blocks = self
            .sketch_blocks
            .iter()
            .filter(|b| wanted.contains(&b.id))
            .cloned()
            .collect();
        (blocks, named)
    }

    /// The expressions that come with a copy besides its features': the
    /// formulas of the names of the copied `features`' bodies, those of the
    /// components `inside` whose names are free here (`from`'s copy is
    /// `into`, named already), and the values of the dimensions of
    /// `blocks`.
    pub(super) fn kept_expressions(
        &self,
        source: &DocState,
        features: &HashMap<FeatureUid, FeatureUid>,
        inside: &BTreeSet<ComponentUid>,
        (from, into): (ComponentUid, ComponentUid),
        blocks: &[SketchBlock],
    ) -> Vec<String> {
        let named = |component: ComponentUid| {
            let name = source.assembly.name(component);
            let here = if component == from {
                self.assembly.name(into)
            } else {
                self.free_component_name(&name)
            };
            here == name
        };
        let formulas = &source.name_formulas;
        let bodies = formulas
            .bodies
            .iter()
            .filter(|(body, _)| features.contains_key(&body.feature))
            .map(|(_, formula)| formula);
        let components = formulas
            .components
            .iter()
            .filter(|(c, _)| inside.contains(*c) && named(**c))
            .map(|(_, formula)| formula);
        let values = blocks.iter().flat_map(|b| {
            let dimensions = b.content.dimensions.iter();
            dimensions
                .filter_map(|d| d.value.as_ref()?.expression.as_ref())
                .chain(b.content.text_values.iter().map(|t| &t.expression))
        });
        bodies.chain(components).chain(values).cloned().collect()
    }

    /// Adds the sketch blocks `blocks` of another design that this one does
    /// not have. Returns the number here of each block the copied sketches
    /// name (`named`): a free one for a block their design does not have
    /// either, so that the instance keeps its shape and follows no block.
    pub(super) fn copy_sketch_blocks(
        &mut self,
        mut blocks: Vec<SketchBlock>,
        named: &BTreeSet<u32>,
        params: &CopiedParameters,
        items: &mut CopiedItems,
    ) -> BTreeMap<u32, u32> {
        let rename = |expression: &mut String, parameters: &mut Vec<String>| {
            *expression = params.expression(expression);
            for name in parameters {
                if let Some(new) = params.names.get(name) {
                    name.clone_from(new);
                }
            }
        };
        for content in blocks.iter_mut().map(|b| &mut b.content) {
            for value in content
                .dimensions
                .iter_mut()
                .filter_map(|d| d.value.as_mut())
            {
                if let Some(expression) = &mut value.expression {
                    rename(expression, &mut value.parameters);
                }
            }
            for text in &mut content.text_values {
                rename(&mut text.expression, &mut text.parameters);
            }
        }
        let (mut numbers, added) = self.bring_blocks(&blocks);
        items.sketch_blocks.extend(added.iter().map(|b| b.id));
        self.sketch_blocks.extend(added);
        let missing = named.iter().filter(|n| !numbers.contains_key(*n));
        let missing: Vec<u32> = missing.copied().collect();
        numbers.extend(missing.into_iter().zip(self.next_block_number()..));
        numbers
    }

    /// What the copied features remember of the pieces they split bodies
    /// into (mitcad#408), without which a copy could give a split's pieces
    /// other ids than the source's later features, names and looks name.
    pub(super) fn copy_pieces(&mut self, part: &Part<'_>) {
        for (feature, groups) in &part.source.split_pieces {
            let Some(copied) = part.features.get(feature) else {
                continue;
            };
            let mut groups: Vec<PieceGroup> =
                groups.iter().filter_map(|g| part.pieces(g)).collect();
            if groups.is_empty() {
                continue;
            }
            groups.sort_by_key(|g| (g.body, g.pass));
            self.split_pieces.insert(*copied, Arc::new(groups));
        }
    }

    /// The names of the copied bodies, and the formulas of names (the
    /// module documentation). `into`: the component copied into.
    pub(super) fn copy_names(
        &mut self,
        part: &Part<'_>,
        params: &CopiedParameters,
        into: ComponentUid,
    ) {
        let source = part.source;
        let made: BTreeSet<FeatureUid> = part.features.values().copied().collect();
        let in_into =
            |state: &Self, uid: FeatureUid| state.entry(uid).is_some_and(|f| f.component == into);
        // The names `into` had: a component made for the copy has none.
        let had: BTreeSet<String> = self
            .body_names
            .iter()
            .filter(|(body, _)| !made.contains(&body.feature) && in_into(self, body.feature))
            .map(|(_, name)| name.clone())
            .collect();
        // A numbered name is not one that comes along either.
        let mut taken: BTreeSet<String> = had
            .iter()
            .chain(source.body_names.values())
            .cloned()
            .collect();
        for (body, name) in &source.body_names {
            let Some(feature) = part.features.get(&body.feature) else {
                continue;
            };
            let copied = BodyUid::new(*feature, body.index);
            let formula = source.name_formulas.bodies.get(body);
            let Some(name) = own_name(name).or_else(|| formula.map(|_| name.trim())) else {
                continue;
            };
            if had.contains(name) && in_into(self, *feature) {
                let name = unique_name(name, &mut taken);
                self.body_names.insert(copied, name);
                continue;
            }
            self.body_names.insert(copied, name.to_owned());
            if let Some(formula) = formula {
                self.name_formulas
                    .bodies
                    .insert(copied, params.expression(formula));
            }
        }
        for (component, formula) in &source.name_formulas.components {
            if let Some(copied) = part.components.get(component)
                && self.assembly.name(*copied) == source.assembly.name(*component)
            {
                self.name_formulas
                    .components
                    .insert(*copied, params.expression(formula));
            }
        }
    }

    /// The annotations on the copied part, under free names. A datum label
    /// whose letter is in use here gets the next free one, noted in
    /// `letters` (old letter to new); the frames' datums are returned, to
    /// follow once the copied drawings have their letters too.
    pub(super) fn copy_annotations(
        &mut self,
        part: &Part<'_>,
        letters: &mut BTreeMap<String, String>,
        items: &mut CopiedItems,
    ) -> FrameDatums {
        let source = part.source;
        let mut frames = FrameDatums::new();
        if source.annotations.is_empty() {
            return frames;
        }
        let first = self.annotations.len();
        let mut names: BTreeSet<String> = self.annotations.iter().map(|a| a.name.clone()).collect();
        // The letters that come along are not given to another datum.
        let coming: Vec<String> = source
            .annotations
            .iter()
            .filter_map(|a| a.letter.clone())
            .chain(source.drawings.iter().flat_map(|d| d.datum_letters()))
            .collect();
        let mut renamed: HashMap<&str, String> = HashMap::new();
        for annotation in &source.annotations {
            let mut copy = annotation.clone();
            if !copy.picks_mut().all(|pick| part.pick(pick)) {
                items.left_out.annotations += 1;
                continue;
            }
            let mut name = annotation.name.clone();
            if let Some(letter) = &annotation.letter
                && self.datum_letter_used(letter)
            {
                let Ok(new) = self.next_datum_letter(&coming) else {
                    items.left_out.annotations += 1;
                    continue;
                };
                // A datum named by its letter stays so.
                if name == format!("Datum{letter}") {
                    name = format!("Datum{new}");
                }
                letters.insert(letter.clone(), new.clone());
                copy.letter = Some(new);
            }
            copy.name = unique_name(&name, &mut names);
            renamed.insert(&annotation.name, copy.name.clone());
            if let Some(frame) = &mut copy.frame {
                let datums = std::mem::take(&mut frame.datums);
                frames.push((self.annotations.len(), datums));
            }
            items.annotations.push(copy.name.clone());
            self.annotations.push(copy);
        }
        // A frame stands under the copied dimension, else on its leader.
        for copy in &mut self.annotations[first..] {
            copy.on = copy.on.as_deref().and_then(|on| renamed.get(on)).cloned();
        }
        frames
    }

    /// Gives the copied frames their datums, by the `letters` these have
    /// here.
    pub(super) fn copy_frame_datums(
        &mut self,
        frames: FrameDatums,
        letters: &BTreeMap<String, String>,
    ) {
        for (index, mut datums) in frames {
            for datum in &mut datums {
                if let Some(new) = letters.get(datum) {
                    datum.clone_from(new);
                }
            }
            if let Some(frame) = self
                .annotations
                .get_mut(index)
                .and_then(|a| a.frame.as_mut())
            {
                frame.datums = datums;
            }
        }
    }

    /// The image references, decals and mass overrides of the copied part.
    pub(super) fn copy_drawn_items(&mut self, part: &Part<'_>, items: &mut CopiedItems) {
        let source = part.source;
        let mut names: BTreeSet<String> = self
            .image_references
            .iter()
            .map(|i| i.name.clone())
            .collect();
        for image in &source.image_references {
            let mut copy = image.clone();
            if !part.geometry(&mut copy.occurrence, &mut copy.plane) {
                items.left_out.images += 1;
                continue;
            }
            copy.name = unique_name(&image.name, &mut names);
            items.images.push(copy.name.clone());
            self.image_references.push(copy);
        }
        let mut names: BTreeSet<String> = self.decals.iter().map(|d| d.name.clone()).collect();
        for decal in &source.decals {
            let mut copy = decal.clone();
            if !part.geometry(&mut copy.occurrence, &mut copy.face) {
                items.left_out.decals += 1;
                continue;
            }
            copy.name = unique_name(&decal.name, &mut names);
            items.decals.push(copy.name.clone());
            self.decals.push(copy);
        }
        for (target, value) in &source.mass_overrides {
            match part.mass_target(target) {
                Some(target) if self.mass_target_exists(&target) => {
                    // (A body's own placement, listed after the body, is
                    // what counts where the copy is a design's root.)
                    self.mass_overrides.insert(target, *value);
                }
                _ => items.left_out.mass_overrides += 1,
            }
        }
        self.copy_accepted_overlaps(source, items, |body| {
            let occurrence = match &body.occurrence {
                Some(path) => Some(OccurrencePath(part.led(&path.0)?)),
                None => None,
            };
            Some(InterferenceBody {
                body: part.body(body.body)?,
                occurrence,
            })
        });
    }

    /// The overlaps the source accepts between two copied bodies, each body
    /// as `copied` has it here (mitcad#7242). One with a body outside the
    /// copy stays with the source.
    fn copy_accepted_overlaps(
        &mut self,
        source: &DocState,
        items: &mut CopiedItems,
        copied: impl Fn(&InterferenceBody) -> Option<InterferenceBody>,
    ) {
        let mut next = self.accepted_overlaps.iter().map(|o| o.id).max();
        for overlap in &source.accepted_overlaps {
            let [a, b] = &overlap.bodies;
            let (Some(a), Some(b)) = (copied(a), copied(b)) else {
                continue;
            };
            let id = next.unwrap_or(0) + 1;
            next = Some(id);
            items.accepted_overlaps.push(id);
            self.accepted_overlaps.push(AcceptedOverlap {
                id,
                bodies: [a, b],
                ..overlap.clone()
            });
        }
    }

    /// The construction sets of the copied components and the timeline
    /// groups of the copied features, under free names. No copied set is
    /// active. The members of a group that are apart here (Make Unique puts
    /// what earlier features name before them) are a group each run.
    pub(super) fn copy_sets_and_groups(&mut self, part: &Part<'_>, items: &mut CopiedItems) {
        let source = part.source;
        let mut names: BTreeSet<String> = self
            .construction_sets
            .iter()
            .map(|s| s.name.clone())
            .collect();
        for set in &source.construction_sets {
            let Some(component) = part.components.get(&set.component) else {
                continue;
            };
            let members: Vec<ConstructionMember> = set
                .members
                .iter()
                .filter_map(|member| match member {
                    ConstructionMember::Feature(feature) => part
                        .features
                        .get(feature)
                        .map(|f| ConstructionMember::Feature(*f)),
                    ConstructionMember::Body(body) => {
                        part.body(*body).map(ConstructionMember::Body)
                    }
                })
                .collect();
            if members.is_empty() && !set.members.is_empty() {
                continue;
            }
            let name = unique_name(&set.name, &mut names);
            if !members.is_empty() {
                items.construction_sets.push(name.clone());
            }
            self.construction_sets.push(ConstructionSet {
                name,
                component: *component,
                active: false,
                members,
            });
        }
        let mut names: BTreeSet<String> = self.groups.iter().map(|g| g.name.clone()).collect();
        for group in &source.groups {
            let mut places: Vec<usize> = group
                .features
                .iter()
                .filter_map(|f| self.position(*part.features.get(f)?))
                .collect();
            places.sort_unstable();
            for run in places.chunk_by(|a, b| a + 1 == *b) {
                let made = TimelineGroup {
                    name: unique_name(&group.name, &mut names),
                    features: run.iter().map(|i| self.features[*i].uid).collect(),
                    folded: group.folded,
                };
                self.groups.push(made);
            }
        }
    }

    /// What a copy of `source`'s `component` made of its bodies alone
    /// (Paste New of a linked component or one made from bodies) keeps of
    /// them: the bodies' names with their formulas, and the mass overrides
    /// of the component and its bodies, everywhere and at the copied
    /// placement, there also those inside it. `bodies`: each body with its
    /// copy; `from` and `to`: the placement copied and the copy's, from the
    /// root; `shared`: the occurrences placed in the component, each with
    /// the one of the same component in the copy.
    pub(in crate::document) fn keep_body_choices(
        &mut self,
        source: &DocState,
        bodies: &[(BodyUid, BodyUid)],
        (component, copy): (ComponentUid, ComponentUid),
        from: &[OccurrenceUid],
        to: &[OccurrenceUid],
        shared: &BTreeMap<OccurrenceUid, OccurrenceUid>,
    ) {
        let copies: BTreeMap<BodyUid, BodyUid> = bodies.iter().copied().collect();
        for (body, copied) in &copies {
            let formula = source.name_formulas.bodies.get(body);
            let name = source.body_names.get(body);
            let own = name.and_then(|name| own_name(name));
            if let Some(name) = own.or_else(|| formula.and(name).map(|name| name.trim())) {
                self.body_names.insert(*copied, name.to_owned());
            }
            if let Some(formula) = formula {
                self.name_formulas.bodies.insert(*copied, formula.clone());
            }
        }
        // A path through the copied placement, into the components both
        // place too.
        let led = |path: &[OccurrenceUid]| -> Option<Vec<OccurrenceUid>> {
            let mut led = to.to_vec();
            if let Some((first, rest)) = path.strip_prefix(from)?.split_first() {
                led.push(*shared.get(first)?);
                led.extend_from_slice(rest);
            }
            Some(led)
        };
        for (target, value) in &source.mass_overrides {
            let copied = match target {
                MassTarget::Component(c) if *c == component => Some(MassTarget::Component(copy)),
                MassTarget::Component(_) => None,
                MassTarget::Body(body) => copies.get(body).map(|b| MassTarget::Body(*b)),
                MassTarget::BodyAt(body, path) => led(path).and_then(|led| {
                    let body = if path.as_slice() == from {
                        copies.get(body)?
                    } else {
                        body
                    };
                    Some(MassTarget::body_at(*body, led))
                }),
                MassTarget::Occurrence(path) => led(path).map(MassTarget::Occurrence),
            };
            if let Some(copied) = copied {
                self.mass_overrides.insert(copied, *value);
            }
        }
        self.copy_accepted_overlaps(source, &mut CopiedItems::default(), |body| {
            let occurrence = match &body.occurrence {
                Some(path) if path.0.as_slice() == from => Some(OccurrencePath(to.to_vec())),
                Some(_) => return None,
                None => None,
            };
            Some(InterferenceBody {
                body: *copies.get(&body.body)?,
                occurrence,
            })
        });
    }

    /// After parts of a copy were taken out again (a copy of chosen parts,
    /// mitcad#4094): what the copy brought along (`items`) for them goes
    /// too, `removed` the bodies taken out by a feature. Returns what of it
    /// also referred to a part kept.
    pub(in crate::document) fn drop_items_of_parts_gone(
        &mut self,
        items: &CopiedItems,
        removed: &BTreeSet<BodyUid>,
    ) -> LeftOut {
        let mut left_out = LeftOut::default();
        let there = |path: Option<&OccurrencePath>, about: Option<About>| {
            path.is_none_or(|path| {
                path.0
                    .iter()
                    .all(|o| self.assembly.occurrence(*o).is_some())
            }) && about.is_none_or(|about| {
                self.entry(feature_of(about)).is_some()
                    && !matches!(about, About::Body(body) if removed.contains(&body))
            })
        };
        let images: BTreeSet<String> = self
            .image_references
            .iter()
            .filter(|i| items.images.contains(&i.name))
            .filter(|i| !there(i.occurrence.as_ref(), About::geometry(&i.plane)))
            .map(|i| i.name.clone())
            .collect();
        let decals: BTreeSet<String> = self
            .decals
            .iter()
            .filter(|d| items.decals.contains(&d.name))
            .filter(|d| !there(d.occurrence.as_ref(), About::geometry(&d.face)))
            .map(|d| d.name.clone())
            .collect();
        let mut annotations: BTreeSet<String> = BTreeSet::new();
        for annotation in &self.annotations {
            if !items.annotations.contains(&annotation.name) {
                continue;
            }
            let (kept, gone): (Vec<&MeasurePick>, Vec<&MeasurePick>) = annotation
                .picks()
                .partition(|pick| there(pick.occurrence.as_ref(), About::pick(pick)));
            if !gone.is_empty() {
                annotations.insert(annotation.name.clone());
                left_out.annotations += usize::from(!kept.is_empty());
            }
        }
        let overlaps_gone: BTreeSet<u32> = self
            .accepted_overlaps
            .iter()
            .filter(|o| items.accepted_overlaps.contains(&o.id))
            .filter(|o| {
                !o.bodies
                    .iter()
                    .all(|b| there(b.occurrence.as_ref(), Some(About::Body(b.body))))
            })
            .map(|o| o.id)
            .collect();
        self.image_references.retain(|i| !images.contains(&i.name));
        self.decals.retain(|d| !decals.contains(&d.name));
        if !annotations.is_empty() {
            self.annotations.retain(|a| !annotations.contains(&a.name));
            settle_frames(&mut self.annotations);
        }
        self.mass_overrides.retain(|target, _| match target {
            MassTarget::Body(body) | MassTarget::BodyAt(body, _) => !removed.contains(body),
            MassTarget::Component(_) | MassTarget::Occurrence(_) => true,
        });
        self.accepted_overlaps
            .retain(|o| !overlaps_gone.contains(&o.id));
        self.drop_notebooks_of_parts_gone(items, removed);
        self.construction_sets
            .retain(|s| !(s.members.is_empty() && items.construction_sets.contains(&s.name)));
        // The blocks only their sketches used, the outer ones first.
        loop {
            let unused: Vec<u32> = items
                .sketch_blocks
                .iter()
                .copied()
                .filter(|id| self.sketch_blocks.iter().any(|b| b.id == *id))
                .filter(|id| self.block_instance_count(*id) == 0)
                .collect();
            if unused.is_empty() {
                return left_out;
            }
            self.sketch_blocks.retain(|b| !unused.contains(&b.id));
        }
    }
}

#[cfg(test)]
#[path = "fates_tests.rs"]
mod fates_tests;
