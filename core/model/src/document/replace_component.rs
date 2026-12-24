// SPDX-License-Identifier: MIT
//! Replace Component (mitcad#2640): a component, in all its places or in
//! one, gives way to another design file, a library part or another
//! component of the design, and what held it stays on the replacement.
//!
//! The occurrences stay: each keeps its uid, its placement, grounding,
//! visibility and folder, and places the replacement instead. Joints,
//! assembly constraints, motion links, rigid groups, patterns and the
//! other features that name the occurrences by their paths therefore keep
//! naming them. What they name on the old component's geometry (the
//! origins of joints, as-built joints, constraint rows, bound lengths and
//! motion links) is re-pointed to the replacement's geometry:
//!
//! - by name: the replacement's face, edge or vertex of the same name,
//!   the old component's features read as the replacement's (a linked
//!   design's base feature as the other's, other features by name and
//!   type, then by their order among those of their type), when it is the
//!   same kind of geometry and no other reference is at its place;
//! - by place: the replacement's face, edge or vertex of the same kind at
//!   the old one's place (a plane in the same plane, a hole's round face
//!   on the same axis with the same radius, then on the same axis, a
//!   vertex at the same point: mitcad#2677, [`Kernel::vertex_positions`]),
//!   in the component's coordinates, within 0.01 mm;
//! - else it stays unmatched: its geometry becomes a face of the
//!   replacement that no face is ([`FaceName::replaced`]), so the feature
//!   stays, fails, and is marked on the timeline until it is given other
//!   geometry. Never deleted.
//!
//! An origin on a component inside the old one (a board's footprint, a
//! component of a linked design: mitcad#4154) goes to the replacement's
//! component paired with it ([`inner::InnerMap`]: of the same reference,
//! else at the same place), on its geometry matched the same way; without
//! one it is marked. In all occurrences the components the insert made
//! inside the replacement take back the names of those they stand for
//! once the old ones are gone (`R1`, not `R1 (1)`). Other features' picks
//! through a path into such a component (a sketch on a footprint's face)
//! and, in all occurrences, drawings' references to its bodies follow the
//! same pairing (mitcad#4178, [`inner_refs::InnerRefs`]); what has no
//! counterpart is marked or listed as unmatched.
//!
//! The other features' picks of the old component's geometry through a
//! replaced occurrence (a sketch's plane and projections, a derive's
//! bodies, construction geometry, tools, a move's points: [`picks`],
//! mitcad#2677) are re-pointed the same way, in both modes: their faces,
//! edges and vertices by name, else by place, else marked; their bodies,
//! sketches and construction geometry by the feature map. Without one, a
//! body is marked as a body the replacement does not have
//! ([`BodyUid::missing`]; its feature's error says so in words), and a
//! sketch or construction geometry as a face of the replacement that no
//! face is ([`picks::Marker`]), so the feature stays (mitcad#2707). Each
//! feature type says where its links are ([`picks::links_of`]), so a
//! feature that sees the component both through the occurrence replaced
//! and through one that keeps it has each pick re-pointed or kept by its
//! own link. Faces of a derive's bodies named after the old component's
//! faces (`F20:inst1(F3:import(4))`) are renamed in the features further
//! down once the derive is re-pointed. They are all reported beside the
//! joints'.
//!
//! A file or library part is inserted first (as `insert_component` does)
//! and its features go before the old component's first feature, so that
//! what joins to it comes after it; in all occurrences the old component
//! goes with its features, its drawings go to the replacement, and the
//! stores beside the timeline (drawings' recorded picks, comments, print
//! plate items, decals) follow the bodies and faces. The whole is one undo
//! step, `Replace Bracket with Bracket_v2`.
//!
//! A STEP or IGES file (mitcad#4113, [`ReplaceWith::Import`]) comes in as
//! Import's New Component brings it in: a copy in a new component named
//! after the file, a STEP assembly as components or as one base feature
//! as asked. A `.kicad_pcb` file ([`ReplaceWith::Board`]) comes in as
//! Insert Board links it, with the replaced component's board options when
//! it was a board, else Insert Board's defaults; its link records the new
//! path, so a board whose file moved is linked to it again. What held the
//! old component moves to them as to a design: by name, else by place.

mod inner;
mod inner_refs;
mod picks;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use picks::{Landed, Picked, Picks, Through};

use super::board_link::BoardInsert;
use super::components::InsertOptions;
use super::follow_paths::Follow;
use super::library_parts::LibraryPart;
use super::{DocState, Document, ModelError, invalid};
use crate::assembly::{Assembly, BoardLink, Flex};
use crate::datum::{CurveGeometry, SurfaceGeometry, Vec3};
use crate::drawing::def::DrawingUid;
use crate::exchange::{ImportStructure, ReadOptions};
use crate::features::constraint_set::row_label;
use crate::features::{FeatureDef, FeatureEntry, GeomRef, JointOrigin, OccurrencePath, ValueInput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::topo::{EdgeName, FaceName, RoleKey, TopoName, VertexName};
use crate::transform::Transform;
use mitcad_vec3::{cross, distance, dot, norm, sub, unit};

/// How far apart two places may be and still be the same (mm): the
/// geometric tolerance of the design's imports (mitcad#224). Also the
/// faces of a linked design read again (mitcad#3087, `linked_faces.rs`).
pub(super) const TOLERANCE: f64 = 0.01;

/// How far from parallel two directions may be (the sine of the angle).
const PARALLEL: f64 = 1e-6;

/// What takes the replaced component's place.
#[derive(Debug, Clone)]
pub enum ReplaceWith {
    /// A design file, linked (as `insert_component` links one) or copied
    /// with its history.
    File { path: String, link: bool },
    /// A library part, linked or copied.
    Library { part: LibraryPart, link: bool },
    /// Another component of this design.
    Component(ComponentUid),
    /// A STEP or IGES file (mitcad#4113), always copied: imported as
    /// Import's New Component imports it, a STEP assembly as `structure`
    /// says.
    Import {
        path: String,
        structure: ImportStructure,
    },
    /// A circuit board's `.kicad_pcb` file (mitcad#4113), always linked, as
    /// Insert Board links it.
    Board { path: String },
}

/// Whether Replace Component takes the file at `path` as a copy of a STEP
/// or IGES file ([`ReplaceWith::Import`], mitcad#4113): `.step`, `.stp`,
/// `.iges` or `.igs`, in any case.
pub fn is_import_replacement_path(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            ["step", "stp", "iges", "igs"]
                .iter()
                .any(|known| e.eq_ignore_ascii_case(known))
        })
}

/// What [`Document::replace_component`] replaces and with what.
#[derive(Debug, Clone)]
pub struct ReplaceOptions {
    /// The occurrence picked; its component is replaced.
    pub occurrence: OccurrenceUid,
    /// Every occurrence of its component (All occurrences); false: this
    /// one alone (This one).
    pub all: bool,
    pub with: ReplaceWith,
    /// The folder relative paths are relative to (the design file's).
    pub base: Option<PathBuf>,
    /// The replacement's name when it is inserted; left out: the file's
    /// or the part's, and in all occurrences the old component's name
    /// when the replacement is of the same kind (the name it was inserted
    /// with is then [`ReplacedComponent::inserted_name`], which given here
    /// keeps it: mitcad#3130). Checked as `insert_component`'s name.
    pub name: Option<String>,
    /// A file or library part inserted with options (mitcad#2677, as
    /// `insert_component`'s `parameters`: an open table's options, values
    /// of its user parameters); None: as it is, or as its row makes it.
    /// Refused with another component of the design.
    pub parameters: Option<BTreeMap<String, ValueInput>>,
    /// A design file's configuration row it is linked in (mitcad#2691, as
    /// `insert_component`'s `config`); None: its default row. Not for a
    /// library part, whose row is its `config`.
    pub config: Option<String>,
    /// The `parameters` are the replaced component's own values
    /// (`InsertOptions::own_values`, mitcad#6281).
    pub own_values: bool,
}

/// How a reference found its geometry on the replacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplaceMatch {
    /// The replacement's geometry of the same name.
    Name,
    /// The replacement's geometry at the same place.
    Geometry,
}

impl ReplaceMatch {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Geometry => "geometry",
        }
    }
}

/// One reference to the replaced component's geometry and what became of
/// it.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplacedReference {
    /// The feature that refers to it; None for a drawing's reference.
    pub feature: Option<FeatureUid>,
    /// The drawing that refers to it (mitcad#4178: its views, annotations
    /// and dimensions on a component inside the replaced one); None for a
    /// feature's.
    pub drawing: Option<DrawingUid>,
    /// The feature's name, or the drawing's.
    pub feature_name: String,
    /// Which of the feature's origins: `a`, `b`, `origin`, `from`, `to`,
    /// `row 2 (insert): a`, `origin 1` (a motion link's); a drawing's view
    /// and annotation (`view 1, annotation 3`).
    pub slot: String,
    /// None: unmatched, the feature stays and is marked broken.
    pub matched: Option<ReplaceMatch>,
    /// In words, for the user.
    pub message: String,
}

/// What [`Document::replace_component`] did.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplacedComponent {
    /// The replacement.
    pub component: ComponentUid,
    /// Its name now.
    pub name: String,
    /// The component replaced.
    pub replaced: ComponentUid,
    /// The component replaced went: no occurrence of it was left.
    pub removed: bool,
    /// The occurrences that place the replacement instead.
    pub occurrences: Vec<OccurrenceUid>,
    /// The references to the replaced component's geometry, in timeline
    /// order.
    pub references: Vec<ReplacedReference>,
    /// The replacement took the replaced component's name (All
    /// occurrences, a file or library part of the replaced one's kind, no
    /// `name` given): the name it was inserted with, which `name` gives it
    /// instead (mitcad#3130). None when it was not renamed, or when its own
    /// name is the replaced one's (it was only numbered because the
    /// replaced component still had that name).
    pub inserted_name: Option<String>,
}

impl ReplacedComponent {
    /// The references that found no match.
    pub fn unmatched(&self) -> usize {
        self.references
            .iter()
            .filter(|r| r.matched.is_none())
            .count()
    }
}

/// A component's kind, for keeping its name: a replacement of the same
/// kind takes the old one's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    LinkedFile,
    LibraryPart,
    Own,
}

fn kind_of(assembly: &Assembly, component: ComponentUid) -> Kind {
    match assembly.component(component) {
        Some(c) if c.library.is_some() => Kind::LibraryPart,
        Some(c) if c.link.is_some() => Kind::LinkedFile,
        _ => Kind::Own,
    }
}

/// The name a replacement inserted as `inserted` would choose over `kept`,
/// the replaced component's name it took (mitcad#3130): None when the
/// insert named it after `kept` and only numbered it (`Bracket (1)`)
/// because the replaced component still had that name.
fn own_name(inserted: String, kept: &str) -> Option<String> {
    let numbered = inserted
        .strip_prefix(kept)
        .and_then(|rest| rest.strip_prefix(" ("))
        .and_then(|rest| rest.strip_suffix(')'))
        .is_some_and(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()));
    (inserted != kept && !numbered).then_some(inserted)
}

impl<K: Kernel> Document<K> {
    /// Replaces the component of `options.occurrence` (in every place, or
    /// in that one) by a design file, a library part or another component
    /// (see the module documentation), as one undo step `Replace <old>
    /// with <new>`. Refused, with nothing changed, for an occurrence of a
    /// linked design, a copy a Pattern at Points makes (This One), a
    /// replacement that would hold itself, options with another component
    /// of the design, a pick of a sketch or construction geometry without
    /// a counterpart where its feature's form has no place for a marked
    /// face, and while a feature uses the old component's geometry in a
    /// way none of this re-points when it goes.
    pub fn replace_component(
        &mut self,
        options: &ReplaceOptions,
    ) -> Result<ReplacedComponent, ModelError> {
        if options.parameters.is_some() && matches!(options.with, ReplaceWith::Component(_)) {
            return Err(invalid(
                "options are for a design file or a library part, not for another component of \
                 the design",
            ));
        }
        if options.parameters.is_some()
            && matches!(
                options.with,
                ReplaceWith::Import { .. } | ReplaceWith::Board { .. }
            )
        {
            return Err(invalid(
                "options are for a design file or a library part, not for a STEP, IGES or \
                 circuit board file",
            ));
        }
        let a = &self.state.assembly;
        let picked = a
            .occurrence(options.occurrence)
            .ok_or_else(|| invalid(format!("occurrence {} does not exist", options.occurrence)))?
            .clone();
        let old = picked.component;
        if picked.pattern.is_some() && !options.all {
            return Err(invalid(format!(
                "{} is a copy a Pattern at Points makes; replace its source, or all its occurrences",
                a.occurrence_name(picked.uid)
            )));
        }
        let targets: Vec<OccurrenceUid> = if options.all {
            a.occurrences_of(old).map(|o| o.uid).collect()
        } else {
            vec![picked.uid]
        };
        for uid in &targets {
            let parent = a.occurrence(*uid).map_or(ComponentUid::ROOT, |o| o.parent);
            self.state.editable(parent)?;
        }
        if let ReplaceWith::Component(with) = &options.with {
            check_replacement(a, old, *with, &targets, options.all)?;
        }
        let old_name = a.name(old);
        let old_kind = kind_of(a, old);
        // A board replaced by a board keeps its options (mitcad#4113).
        let old_board = self.board_options(old);
        let before: BTreeSet<FeatureUid> = self.state.features.iter().map(|f| f.uid).collect();
        let components: BTreeSet<ComponentUid> = a.components.iter().map(|c| c.uid).collect();
        self.as_one_step(|doc| {
            let (new, inserted) = doc.replacement(options, old_board)?;
            check_replacement(&doc.state.assembly, old, new, &targets, options.all)?;
            let new_name = doc.state.assembly.name(new);
            let keep_name = options.all
                && options.name.is_none()
                && !matches!(options.with, ReplaceWith::Component(_))
                && kind_of(&doc.state.assembly, new) == old_kind;
            let plan = doc.replace_plan(old, new, &targets)?;
            let step = Step {
                old,
                new,
                inserted,
                before: &before,
                components: &components,
                targets: &targets,
                all: options.all,
                keep_name: keep_name.then_some(old_name.as_str()),
                label: format!("Replace {old_name} with {new_name}"),
            };
            doc.apply_replacement(step, plan)
        })
    }

    /// The replacement: a file or library part inserted (its component and
    /// the occurrence the insert made), or the component given. A board
    /// file is read with `old_board`, the replaced component's options when
    /// it was a board.
    fn replacement(
        &mut self,
        options: &ReplaceOptions,
        old_board: Option<BoardLink>,
    ) -> Result<(ComponentUid, Option<OccurrenceUid>), ModelError> {
        // Relative paths from the design file's folder when no other is
        // given.
        let base = options.base.clone().or_else(|| self.source_directory());
        let insert = |link: bool| InsertOptions {
            link,
            transform: Transform::IDENTITY,
            name: options.name.clone(),
            base: base.clone(),
            parameters: options.parameters.clone(),
            own_values: options.own_values,
            ..InsertOptions::default()
        };
        // A component of its own, never another occurrence of one the
        // design has in the same options (mitcad#2691).
        match &options.with {
            ReplaceWith::File { path, link } => {
                let with_row = InsertOptions {
                    config: options.config.clone(),
                    ..insert(*link)
                };
                let inserted = self.insert_file_reusing(path, &with_row, false)?;
                Ok((inserted.component, Some(inserted.occurrence)))
            }
            ReplaceWith::Library { part, link } => {
                let inserted = self.insert_library_reusing(part, &insert(*link), false)?;
                Ok((inserted.component, Some(inserted.occurrence)))
            }
            ReplaceWith::Component(component) => Ok((*component, None)),
            // As Import's New Component (mitcad#4113): a copy in a component
            // named after the file, placed in the active component.
            ReplaceWith::Import { path, structure } => {
                let file = super::components::resolve_path(path, base.as_deref());
                let file = file.to_string_lossy().into_owned();
                let (_, wrapper) =
                    self.import_file_wrapped(&file, &ReadOptions::default(), None, *structure)?;
                if let Some(name) = &options.name {
                    self.rename_component(wrapper.component, name)?;
                }
                Ok((wrapper.component, Some(wrapper.occurrence)))
            }
            // As Insert Board (mitcad#4113): linked by the new path.
            ReplaceWith::Board { path } => {
                let board = BoardInsert {
                    options: old_board.unwrap_or_default(),
                    name: options.name.clone(),
                    base: base.clone(),
                    ..BoardInsert::default()
                };
                let inserted = self.insert_board(path, &board)?;
                Ok((inserted.component, Some(inserted.occurrence)))
            }
        }
    }

    /// Where each reference to the old component's geometry through the
    /// replaced occurrences goes on the replacement (see the module
    /// documentation), read from the bodies at the marker.
    fn replace_plan(
        &self,
        old: ComponentUid,
        new: ComponentUid,
        targets: &[OccurrenceUid],
    ) -> Result<Plan, ModelError> {
        let replaced: BTreeSet<OccurrenceUid> = targets.iter().copied().collect();
        let features = feature_map(&self.state, old, new);
        let mut new_bodies = self.component_bodies(new);
        new_bodies.sort();
        // The origins that name geometry through a replaced occurrence.
        let mut found = Vec::new();
        for entry in &self.state.features {
            let mut def = entry.def.clone();
            for origin in origins_mut(&mut def) {
                let (path, geometries) = origin.split();
                let Some(at) = path.0.iter().position(|o| replaced.contains(o)) else {
                    continue;
                };
                let deeper = at + 1 < path.0.len();
                // A joint origin's direction is matched as its geometry is
                // (mitcad#3388), each reported on its own.
                for (slot, direction, geometry) in geometries {
                    // Origin planes and fixed geometry are the occurrence's
                    // own: they stay as they are on the replacement.
                    let own = matches!(
                        geometry,
                        GeomRef::Origin(_)
                            | GeomRef::FixedPlane { .. }
                            | GeomRef::FixedAxis { .. }
                            | GeomRef::FixedPoint(_)
                    );
                    if own && !deeper {
                        continue;
                    }
                    found.push(Found {
                        feature: entry.uid,
                        name: entry.name.clone(),
                        slot,
                        path: path.0[..=at].to_vec(),
                        tail: path.0[at + 1..].to_vec(),
                        deeper,
                        direction,
                        geometry: geometry.clone(),
                    });
                }
            }
        }
        // The other features' picks (mitcad#2677).
        let others = self.other_picks(old, &replaced)?;
        let sets = OtherScope::new(&self.state, old);
        let mut old_bodies = self.component_bodies(old);
        old_bodies.sort();
        // A face, edge or vertex picked without its body: the old body it
        // is on, else one its feature made.
        let body_of = |element: &Element| -> Option<BodyUid> {
            old_bodies
                .iter()
                .copied()
                .find(|b| {
                    self.body_shape(*b)
                        .and_then(|shape| element.place(self.kernel(), shape))
                        .is_some()
                })
                .or_else(|| {
                    let made = element.features();
                    old_bodies
                        .iter()
                        .copied()
                        .find(|b| made.contains(&b.feature))
                })
        };
        // The faces, edges and vertices they name, each once, matched.
        let mut wanted: Vec<Wanted> = Vec::new();
        let mut index: HashMap<(BodyUid, String), usize> = HashMap::new();
        let mut want = |body: BodyUid, element: Element| {
            let key = (body, element.text());
            if index.contains_key(&key) {
                return;
            }
            let place = self
                .body_shape(body)
                .and_then(|shape| element.place(self.kernel(), shape));
            let by_name = map_body(body, &features)
                .filter(|b| new_bodies.contains(b))
                .zip(element.mapped(&features));
            index.insert(key, wanted.len());
            wanted.push(Wanted {
                element,
                place,
                by_name,
            });
        };
        for f in found.iter().filter(|f| !f.deeper) {
            if let Some((body, element)) = Element::of(&f.geometry) {
                want(body, element);
            }
        }
        for other in &others {
            for pick in &other.found.picks {
                if let (Through::Replaced, Picked::Element { body, element }) =
                    (pick.through, &pick.picked)
                    && let Some(body) = body.or_else(|| body_of(element))
                {
                    want(body, element.clone());
                }
            }
        }
        // The derives whose source is now the replacement's body, and the
        // names further down of their bodies' faces named after the old
        // component's faces, whose old faces are matched as the picks are
        // (mitcad#2707).
        let derived = self.derived_bodies(&others, &features, &new_bodies);
        let names = picks::DerivedNames {
            derived: &derived,
            own: &sets.own,
        };
        let mut later: BTreeMap<FeatureUid, Vec<picks::DerivedName>> = BTreeMap::new();
        if let Some(first) = derived.keys().filter_map(|d| self.state.position(*d)).min() {
            // A joint's origins re-pointed are its edit; its other names
            // stay.
            let origins: BTreeSet<FeatureUid> = found.iter().map(|f| f.feature).collect();
            for entry in self.state.features.iter().skip(first + 1) {
                if sets.subtree.contains(&entry.component) || origins.contains(&entry.uid) {
                    continue;
                }
                let mut here = Vec::new();
                super::save_component::edit_def(&entry.def, &mut |value| {
                    here = names.find(value);
                    Ok(false)
                })?;
                if here.is_empty() {
                    continue;
                }
                for name in &here {
                    for (body, inner) in &name.inner {
                        let element = Element::Face(inner.clone());
                        if let Some(body) = body.or_else(|| body_of(&element)) {
                            want(body, element);
                        }
                    }
                }
                later.insert(entry.uid, here);
            }
        }
        let matches = self.match_elements(&wanted, &new_bodies);
        // The picks and the drawings' references read through paths inside
        // the replaced occurrences, on the replacement's components paired
        // with the old ones inside it (mitcad#4178).
        let mut inner_refs = inner_refs::InnerRefs::new(self, old, new);
        for other in &others {
            for pick in &other.found.picks {
                let Some(tail) = sets.tail(pick.through) else {
                    continue;
                };
                if let Picked::Element { body, element } = &pick.picked {
                    inner_refs.want(self, tail, *body, element);
                } else {
                    inner_refs.land(self, tail);
                }
            }
            let keyed = other.found.keyed.iter().map(|(_, through)| *through);
            let keyed_features = other.found.keyed_features.iter().map(|(_, t)| *t);
            for through in keyed.chain(keyed_features) {
                if let Some(tail) = sets.tail(through) {
                    inner_refs.land(self, tail);
                }
            }
        }
        let drawing_refs = self.drawing_refs(old, &sets);
        for r in &drawing_refs {
            match (&r.element, r.body) {
                (Some(element), body) => inner_refs.want(self, &r.tail, body, element),
                (None, _) => {
                    inner_refs.land(self, &r.tail);
                }
            }
        }
        inner_refs.solve(self);
        // Where a pick through such a path is marked: the paired
        // component's first body (None: the path has no counterpart, the
        // pick is marked on the replacement as before).
        let inner_mark = |through: Through| -> Option<(&[OccurrenceUid], BodyUid)> {
            let tail = sets.tail(through)?;
            Some((tail, inner_refs.marker_body(tail)?))
        };
        // The renames of the texts beside the timeline (all occurrences):
        // bodies by the feature map, faces, edges and vertices as matched.
        let mut renames: HashMap<String, String> = HashMap::new();
        for c in self.component_bodies(old) {
            if let Some(b) = map_body(c, &features).filter(|b| new_bodies.contains(b)) {
                renames.insert(c.to_string(), b.to_string());
            }
        }
        let marker_body = |body: Option<BodyUid>| -> Result<BodyUid, ModelError> {
            body.and_then(|b| map_body(b, &features))
                .filter(|b| new_bodies.contains(b))
                .or_else(|| new_bodies.first().copied())
                .ok_or_else(|| {
                    invalid(format!(
                        "{} has no bodies of its own for the joints on {} to stay on, marked, \
                         where it has nothing to match them",
                        self.state.assembly.name(new),
                        self.state.assembly.name(old)
                    ))
                })
        };
        // The origins on components inside the replaced one, on the
        // replacement's matching components (mitcad#4154).
        let mut inside = self.inner_edits(old, new, &found);
        let mut edits = Vec::new();
        for (i, f) in found.into_iter().enumerate() {
            let word = kind_word(&f.geometry);
            let element = Element::of(&f.geometry);
            let mut path = f.path;
            let matched: Option<(GeomRef, ReplaceMatch)> = if f.deeper {
                inside[i].take().map(|(tail, geometry, how)| {
                    path.extend(tail);
                    (geometry, how)
                })
            } else if let Some((body, el)) = &element {
                index
                    .get(&(*body, el.text()))
                    .and_then(|i| matches[*i].clone())
                    .map(|(b, e, how)| (e.geom_ref(b), how))
            } else {
                mapped_reference(&f.geometry, &features).map(|g| (g, ReplaceMatch::Name))
            };
            let (geometry, how) = match matched {
                Some((geometry, how)) => (geometry, Some(how)),
                None => {
                    let body = marker_body(element.as_ref().map(|(b, _)| *b))?;
                    (marked(&f.geometry, body), None)
                }
            };
            let message = if f.direction {
                direction_message(word, how, f.deeper)
            } else {
                reference_message(word, how, f.deeper)
            };
            if let Some((_, el)) = &element
                && let Some(new_text) = geometry_text(&geometry)
            {
                renames.insert(el.text(), new_text);
            }
            edits.push(Edit {
                feature: f.feature,
                name: f.name,
                slot: f.slot,
                path,
                geometry,
                matched: how,
                message,
            });
        }
        // Where the other features' picks go: faces, edges and vertices as
        // matched (else marked), bodies, sketches and construction geometry
        // by the feature map.
        let mut outcomes = picks::Outcomes::default();
        // A body without a counterpart: one of the replacement's bodies it
        // does not have, each its own (mitcad#2707).
        let mut missing: HashMap<(BodyUid, Through), BodyUid> = HashMap::new();
        let mut body_outcome = |body: BodyUid,
                                through: Through|
         -> Result<(BodyUid, Option<ReplaceMatch>), ModelError> {
            let inner = inner_mark(through);
            // Inside, the paired component's body (mitcad#4178).
            if let Some((tail, _)) = inner
                && let Some((b, how)) = inner_refs.body(tail, body)
            {
                return Ok((b, Some(how)));
            }
            let mapped = map_body(body, &features)
                .filter(|b| new_bodies.contains(b) && through == Through::Replaced);
            if let Some(b) = mapped {
                return Ok((b, Some(ReplaceMatch::Name)));
            }
            let n = u32::try_from(missing.len()).unwrap_or(u32::MAX);
            let feature = match inner {
                Some((_, mark)) => mark.feature,
                None => marker_body(None)?.feature,
            };
            let marked = *missing
                .entry((body, through))
                .or_insert_with(|| BodyUid::missing(feature, n));
            Ok((marked, None))
        };
        // A sketch or construction geometry without a counterpart: a face
        // of the replacement no face is (mitcad#2707); inside, of the paired
        // component's first body (`inner`, mitcad#4178).
        let feature_marker = |inner: Option<BodyUid>| -> Result<picks::Marker, ModelError> {
            let body = match inner {
                Some(body) => body,
                None => marker_body(None)?,
            };
            Ok(picks::Marker {
                body,
                face: FaceName::new(body.feature, crate::topo::REPLACED_ROLE, None),
            })
        };
        // A sketch or construction geometry by the feature map: the
        // replacement's, or inside the paired component's (mitcad#4178).
        let mapped_feature = |uid: FeatureUid, through: Through| match inner_mark(through) {
            Some((tail, _)) => {
                let how = inner_refs.path(tail).map_or(ReplaceMatch::Name, |l| l.how);
                inner_refs.feature(tail, uid).map(|to| (to, how))
            }
            None => features
                .get(&uid)
                .copied()
                .filter(|_| through == Through::Replaced)
                .map(|to| (to, ReplaceMatch::Name)),
        };
        let mut rows_of: HashMap<FeatureUid, Vec<ReplacedReference>> = HashMap::new();
        for other in &others {
            let mut rows: Vec<ReplacedReference> = Vec::new();
            let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
            let mut row = |pick: &picks::Pick, matched: Option<ReplaceMatch>, message: String| {
                if !seen.insert((pick.slot.clone(), pick.text.clone())) {
                    return;
                }
                rows.push(ReplacedReference {
                    feature: Some(other.feature),
                    drawing: None,
                    feature_name: other.name.clone(),
                    slot: pick.slot.clone(),
                    matched,
                    message,
                });
            };
            // On a component inside the replaced one that the replacement
            // has no counterpart for.
            let inside = |pick: &picks::Pick| {
                matches!(pick.through, Through::Inside(_)) && inner_mark(pick.through).is_none()
            };
            for pick in &other.found.picks {
                match &pick.picked {
                    Picked::Element { body, element } => {
                        let key = (*body, pick.text.clone(), pick.through);
                        let landed = match (outcomes.elements.get(&key), inner_mark(pick.through)) {
                            (Some(landed), _) => landed.clone(),
                            // Inside, on the paired component (mitcad#4178).
                            (None, Some((tail, mark))) => {
                                let landed = match inner_refs.element(self, tail, *body, element) {
                                    Some((b, e, how)) => Landed {
                                        body: b,
                                        text: e.text(),
                                        matched: Some(how),
                                    },
                                    None => Landed {
                                        body: mark,
                                        text: geometry_text(&marked(&element.geom_ref(mark), mark))
                                            .unwrap_or_else(|| pick.text.clone()),
                                        matched: None,
                                    },
                                };
                                if landed.matched.is_some() && inner_refs.renames(tail) {
                                    renames.entry(element.text()).or_insert(landed.text.clone());
                                }
                                outcomes.elements.insert(key, landed.clone());
                                landed
                            }
                            (None, None) => {
                                let on = body.or_else(|| body_of(element));
                                let matched = on
                                    .filter(|_| pick.through == Through::Replaced)
                                    .and_then(|b| index.get(&(b, element.text())))
                                    .and_then(|i| matches[*i].clone());
                                let landed = match matched {
                                    Some((b, e, how)) => Landed {
                                        body: b,
                                        text: e.text(),
                                        matched: Some(how),
                                    },
                                    None => {
                                        let at = marker_body(on)?;
                                        Landed {
                                            body: at,
                                            text: geometry_text(&marked(&element.geom_ref(at), at))
                                                .unwrap_or_else(|| pick.text.clone()),
                                            matched: None,
                                        }
                                    }
                                };
                                if pick.through == Through::Replaced {
                                    renames.entry(element.text()).or_insert(landed.text.clone());
                                }
                                outcomes.elements.insert(key, landed.clone());
                                landed
                            }
                        };
                        let message =
                            reference_message(element.word(), landed.matched, inside(pick));
                        row(pick, landed.matched, message);
                    }
                    Picked::Body(body) => {
                        let (landed, matched) = body_outcome(*body, pick.through)?;
                        outcomes.bodies.insert((*body, pick.through), landed);
                        row(
                            pick,
                            matched,
                            reference_message("body", matched, inside(pick)),
                        );
                    }
                    Picked::Feature(uid) => {
                        let word = feature_word(&self.state, *uid);
                        let inner = inner_mark(pick.through);
                        match mapped_feature(*uid, pick.through) {
                            Some((to, how)) => {
                                outcomes.features.insert((*uid, pick.through), to);
                                let how = Some(how);
                                row(pick, how, reference_message(word, how, false));
                            }
                            None => {
                                let marker = feature_marker(inner.map(|(_, mark)| mark))?;
                                outcomes.marked.insert((*uid, pick.through), marker);
                                row(pick, None, feature_message(word, inside(pick)));
                            }
                        }
                    }
                }
            }
            for (body, through) in &other.found.keyed {
                let (landed, _) = body_outcome(*body, *through)?;
                outcomes.bodies.insert((*body, *through), landed);
            }
            for (uid, through) in &other.found.keyed_features {
                match mapped_feature(*uid, *through) {
                    Some((to, _)) => {
                        outcomes.features.insert((*uid, *through), to);
                    }
                    None => {
                        let inner = inner_mark(*through).map(|(_, mark)| mark);
                        outcomes
                            .marked
                            .insert((*uid, *through), feature_marker(inner)?);
                    }
                }
            }
            rows_of.insert(other.feature, rows);
        }
        // Their paths go through the paired components (mitcad#4178).
        outcomes.tails = inner_refs.tails();
        // The drawings' references inside: their rows, and the renames of
        // their bodies, faces and edges matched (mitcad#4178).
        let mut drawing_rows: Vec<ReplacedReference> = Vec::new();
        let mut seen_rows: BTreeSet<(DrawingUid, String, String)> = BTreeSet::new();
        for r in &drawing_refs {
            let renamed = inner_refs.renames(&r.tail);
            let (word, matched) = match (&r.element, r.body) {
                (Some(element), body) => {
                    let found = inner_refs.element(self, &r.tail, body, element);
                    if let Some((b, e, _)) = &found
                        && renamed
                    {
                        if let Some(body) = body {
                            renames.entry(body.to_string()).or_insert(b.to_string());
                        }
                        renames.entry(element.text()).or_insert(e.text());
                    }
                    (element.word(), found.map(|(_, _, how)| how))
                }
                (None, Some(body)) => {
                    let found = inner_refs.body(&r.tail, body);
                    ("body", found.map(|(_, how)| how))
                }
                (None, None) => ("component", inner_refs.path(&r.tail).map(|land| land.how)),
            };
            // A body follows by the feature map, its faces matched or not.
            if renamed
                && let Some(body) = r.body
                && let Some((b, _)) = inner_refs.body(&r.tail, body)
            {
                renames.entry(body.to_string()).or_insert(b.to_string());
            }
            if (r.quiet && matched.is_some())
                || !seen_rows.insert((r.drawing, r.slot.clone(), r.text.clone()))
            {
                continue;
            }
            let without = inner_refs.path(&r.tail).is_none();
            drawing_rows.push(ReplacedReference {
                feature: None,
                drawing: Some(r.drawing),
                feature_name: r.name.clone(),
                slot: r.slot.clone(),
                matched,
                message: drawing_message(word, matched, without),
            });
        }
        // The old faces inside the derived names further down: the
        // replacement's face each matched, else a face no face is.
        let mut inner: HashMap<String, (FaceName, Option<ReplaceMatch>)> = HashMap::new();
        for (body, old_face) in later.values().flatten().flat_map(|n| &n.inner) {
            let text = old_face.to_string();
            if inner.contains_key(&text) {
                continue;
            }
            let element = Element::Face(old_face.clone());
            let on = body.or_else(|| body_of(&element));
            let matched = on
                .and_then(|b| index.get(&(b, text.clone())))
                .and_then(|i| matches[*i].clone());
            let renamed = match matched {
                Some((_, Element::Face(face), how)) => (face, Some(how)),
                _ => (
                    FaceName::replaced(marker_body(on)?.feature, old_face.clone()),
                    None,
                ),
            };
            inner.insert(text, renamed);
        }
        let renamed =
            |old_face: &FaceName| inner.get(&old_face.to_string()).map(|(f, _)| f.clone());
        // The definitions: the other features' picks re-pointed or marked,
        // the derived names further down renamed.
        let scope = sets.scope(&replaced);
        let mut other_edits = Vec::new();
        for entry in &self.state.features {
            let other = others.iter().find(|o| o.feature == entry.uid);
            let here = later.get(&entry.uid);
            if other.is_none() && here.is_none() {
                continue;
            }
            let places = match picks::links_of(&entry.def) {
                picks::Links::At(places) => Some(places),
                picks::Links::None | picks::Links::Origins => None,
            };
            let edited = super::save_component::edit_def(&entry.def, &mut |value| {
                let mut changed = false;
                if other.is_some()
                    && let Some(places) = places
                {
                    changed |= Picks::new(&scope, places, value).apply(value, &outcomes);
                }
                if here.is_some() {
                    changed |= names.rename(value, None, &renamed);
                }
                Ok(changed)
            });
            // A marked pick where the feature's form has no place for a
            // face.
            let marks = other.is_some_and(|o| {
                o.found.picks.iter().any(|p| match p.picked {
                    Picked::Feature(uid) => outcomes.marked.contains_key(&(uid, p.through)),
                    _ => false,
                })
            });
            let edited = edited.map_err(|error| {
                if marks {
                    invalid(format!(
                        "{} uses a sketch or construction geometry of {} that {} has no \
                         counterpart for, where it cannot stay marked; edit it to use other \
                         geometry first",
                        entry.name,
                        self.state.assembly.name(old),
                        self.state.assembly.name(new),
                    ))
                } else {
                    error
                }
            })?;
            let mut rows = rows_of.remove(&entry.uid).unwrap_or_default();
            let mut seen: BTreeSet<(&str, &str)> = BTreeSet::new();
            for name in here.into_iter().flatten() {
                if !seen.insert((name.slot.as_str(), name.text.as_str())) {
                    continue;
                }
                let results: Vec<Option<ReplaceMatch>> = name
                    .inner
                    .iter()
                    .map(|(_, f)| inner.get(&f.to_string()).and_then(|(_, how)| *how))
                    .collect();
                let matched = if results.iter().any(Option::is_none) {
                    None
                } else if results.contains(&Some(ReplaceMatch::Geometry)) {
                    Some(ReplaceMatch::Geometry)
                } else {
                    Some(ReplaceMatch::Name)
                };
                rows.push(ReplacedReference {
                    feature: Some(entry.uid),
                    drawing: None,
                    feature_name: entry.name.clone(),
                    slot: name.slot.clone(),
                    matched,
                    message: derived_message(name_word(&name.text), matched),
                });
                if let Some(new_text) = names.rename_text(&name.text, name.body, &renamed) {
                    renames.entry(name.text.clone()).or_insert(new_text);
                }
            }
            if let Some(def) = edited {
                other_edits.push(OtherEdit {
                    feature: entry.uid,
                    def,
                    rows,
                });
            }
        }
        Ok(Plan {
            edits,
            renames,
            others: other_edits,
            drawings: drawing_rows,
        })
    }

    /// The features other than joints, constraints, bound lengths and
    /// motion links outside the old component that pick its geometry,
    /// with their picks ([`picks`], mitcad#2677): each pick seen through
    /// the link or path its feature type keeps it at ([`picks::links_of`],
    /// mitcad#2707).
    fn other_picks(
        &self,
        old: ComponentUid,
        replaced: &BTreeSet<OccurrenceUid>,
    ) -> Result<Vec<OtherFound>, ModelError> {
        let sets = OtherScope::new(&self.state, old);
        let scope_ref = sets.scope(replaced);
        let mut out = Vec::new();
        for entry in &self.state.features {
            if sets.subtree.contains(&entry.component) {
                continue;
            }
            let picks::Links::At(places) = picks::links_of(&entry.def) else {
                continue;
            };
            let uses = entry
                .def
                .references()
                .features
                .iter()
                .any(|f| sets.own.contains(f) || sets.inside.contains(f));
            if !uses {
                continue;
            }
            let mut found = None;
            super::save_component::edit_def(&entry.def, &mut |value| {
                found = Some(Picks::new(&scope_ref, places, value).scan(value));
                Ok(false)
            })?;
            let Some(found) = found else {
                continue;
            };
            if found.picks.is_empty() && found.keyed.is_empty() && found.keyed_features.is_empty() {
                continue;
            }
            out.push(OtherFound {
                feature: entry.uid,
                name: entry.name.clone(),
                found,
            });
        }
        Ok(out)
    }

    /// The drawings' references to the bodies of components inside `old`
    /// through a path into it (mitcad#4178): a view's bodies or occurrence,
    /// an annotation's or a dimension's picks, a drawn line's. Drawings of
    /// a component inside it go with that component and are left out.
    fn drawing_refs(&self, old: ComponentUid, sets: &OtherScope) -> Vec<DrawingRef> {
        let a = &self.state.assembly;
        let mut out = Vec::new();
        for drawing in &self.state.drawings {
            if drawing.component != old && sets.subtree.contains(&drawing.component) {
                continue;
            }
            for view in drawing.sheets.iter().flat_map(|s| &s.views) {
                let Ok(serde_json::Value::Object(fields)) = serde_json::to_value(view) else {
                    continue;
                };
                for (key, item) in &fields {
                    // What the view records it shows (its chosen or
                    // recorded bodies, its occurrence, those taken out of
                    // it, those it alone hides, mitcad#6258) is listed only
                    // when it has no match.
                    let quiet = matches!(key.as_str(), "subject" | "scope" | "hidden_placements");
                    // An annotation's picks by its number, the rest the
                    // view's.
                    let parts: Vec<(String, &serde_json::Value)> = match item {
                        serde_json::Value::Array(list) if key == "annotations" => list
                            .iter()
                            .map(|annotation| {
                                let slot = match annotation.get("id").and_then(|i| i.as_u64()) {
                                    Some(id) => format!("view {}, annotation {id}", view.id),
                                    None => format!("view {}", view.id),
                                };
                                (slot, annotation)
                            })
                            .collect(),
                        _ => vec![(format!("view {}", view.id), item)],
                    };
                    for (slot, part) in parts {
                        let mut objects = Vec::new();
                        json_objects(part, &mut objects);
                        for object in objects {
                            let made =
                                |tail: Vec<OccurrenceUid>,
                                 body: Option<BodyUid>,
                                 element: Option<Element>| {
                                    DrawingRef {
                                        drawing: drawing.uid,
                                        name: drawing.name.clone(),
                                        slot: slot.clone(),
                                        text: element
                                            .as_ref()
                                            .map(Element::text)
                                            .or_else(|| body.map(|b| b.to_string()))
                                            .unwrap_or_default(),
                                        tail,
                                        body,
                                        element,
                                        quiet,
                                    }
                                };
                            out.extend(drawing_ref(a, old, sets, object, made));
                        }
                    }
                }
            }
        }
        out
    }

    /// The derives among `others` whose bodies now derive the
    /// replacement's (mitcad#2707): by derive, each derived body's index
    /// with the old body it derived.
    fn derived_bodies(
        &self,
        others: &[OtherFound],
        features: &BTreeMap<FeatureUid, FeatureUid>,
        new_bodies: &[BodyUid],
    ) -> picks::Derived {
        let mut derived = picks::Derived::new();
        for other in others {
            let def = self
                .state
                .features
                .iter()
                .find(|f| f.uid == other.feature)
                .map(|f| &f.def);
            let Some(FeatureDef::Derive(derive)) = def else {
                continue;
            };
            let repointed =
                |body: &BodyUid| {
                    map_body(*body, features).is_some_and(|b| new_bodies.contains(&b))
                        && other.found.picks.iter().any(|p| {
                            p.picked == Picked::Body(*body) && p.through == Through::Replaced
                        })
                };
            let sources: BTreeMap<u32, BodyUid> = derive
                .bodies
                .iter()
                .enumerate()
                .filter(|(_, body)| repointed(body))
                .filter_map(|(j, body)| Some((u32::try_from(j).ok()?, *body)))
                .collect();
            if !sources.is_empty() {
                let all = sources.len() == derive.bodies.len();
                derived.insert(other.feature, picks::DerivedBodies { sources, all });
            }
        }
        derived
    }

    /// Where each of `found` on a component inside the replaced one goes
    /// (mitcad#4154), by its index: its path inside the replacement, its
    /// geometry there and how both were matched. The occurrence on its
    /// path is the replacement's of the same reference (a board's
    /// footprint, a design's component), else the one at the same place
    /// ([`inner::InnerMap`]); its face, edge or vertex is that component's
    /// of the same name, else at the same place, as on the replacement
    /// itself. None where either has no match: it is marked as before.
    fn inner_edits(
        &self,
        old: ComponentUid,
        new: ComponentUid,
        found: &[Found],
    ) -> Vec<Option<InnerEdit>> {
        let a = &self.state.assembly;
        let mut out: Vec<Option<InnerEdit>> = vec![None; found.len()];
        if !found.iter().any(|f| f.deeper) {
            return out;
        }
        let map = inner::InnerMap::new(a, old, new);
        let component =
            |o: Option<&OccurrenceUid>| o.and_then(|o| a.occurrence(*o)).map(|o| o.component);
        // By the old component inside and the replacement's for it.
        type Group = Vec<(usize, Vec<OccurrenceUid>, ReplaceMatch)>;
        let mut groups: BTreeMap<(ComponentUid, ComponentUid), Group> = BTreeMap::new();
        for (i, f) in found.iter().enumerate().filter(|(_, f)| f.deeper) {
            let Some((tail, how)) = map.path(a, new, &f.tail) else {
                continue;
            };
            let (Some(from), Some(to)) = (component(f.tail.last()), component(tail.last())) else {
                continue;
            };
            groups.entry((from, to)).or_default().push((i, tail, how));
        }
        for ((from, to), refs) in groups {
            let features = feature_map(&self.state, from, to);
            let mut bodies = self.component_bodies(to);
            bodies.sort();
            let mut wanted: Vec<Wanted> = Vec::new();
            let mut index: HashMap<(BodyUid, String), usize> = HashMap::new();
            for (i, _, _) in &refs {
                let Some((body, element)) = Element::of(&found[*i].geometry) else {
                    continue;
                };
                let key = (body, element.text());
                if index.contains_key(&key) {
                    continue;
                }
                let place = self
                    .body_shape(body)
                    .and_then(|shape| element.place(self.kernel(), shape));
                let by_name = map_body(body, &features)
                    .filter(|b| bodies.contains(b))
                    .zip(element.mapped(&features));
                index.insert(key, wanted.len());
                wanted.push(Wanted {
                    element,
                    place,
                    by_name,
                });
            }
            let matches = self.match_elements(&wanted, &bodies);
            for (i, tail, how) in refs {
                let geometry = &found[i].geometry;
                let own = matches!(
                    geometry,
                    GeomRef::Origin(_)
                        | GeomRef::FixedPlane { .. }
                        | GeomRef::FixedAxis { .. }
                        | GeomRef::FixedPoint(_)
                );
                let landed = if from == to || own {
                    // The same component inside both, or the occurrence's
                    // own geometry: it stays as it is.
                    Some((geometry.clone(), ReplaceMatch::Name))
                } else if let Some((body, element)) = Element::of(geometry) {
                    index
                        .get(&(body, element.text()))
                        .and_then(|k| matches[*k].clone())
                        .map(|(b, e, m)| (e.geom_ref(b), m))
                } else {
                    mapped_reference(geometry, &features).map(|g| (g, ReplaceMatch::Name))
                };
                out[i] = landed.map(|(geometry, matched)| {
                    let how = if how == ReplaceMatch::Geometry || matched == ReplaceMatch::Geometry
                    {
                        ReplaceMatch::Geometry
                    } else {
                        ReplaceMatch::Name
                    };
                    (tail, geometry, how)
                });
            }
        }
        out
    }

    /// Matches each wanted face, edge and vertex to the replacement's
    /// bodies `bodies`: first by name where the geometry agrees, else by
    /// place; then by name where the place changed, else by axis. A face,
    /// edge or vertex of the replacement stands for one old one only.
    fn match_elements(
        &self,
        wanted: &[Wanted],
        bodies: &[BodyUid],
    ) -> Vec<Option<(BodyUid, Element, ReplaceMatch)>> {
        let kernel = self.kernel();
        let any = |f: fn(&Element) -> bool| wanted.iter().any(|w| f(&w.element));
        let mut candidates: Vec<Candidate> = Vec::new();
        for body in bodies {
            let Some(shape) = self.body_shape(*body) else {
                continue;
            };
            if any(|e| matches!(e, Element::Face(_))) {
                candidates.extend(face_candidates(kernel, *body, shape));
            }
            if any(|e| matches!(e, Element::Edge(_))) {
                candidates.extend(edge_candidates(kernel, *body, shape));
            }
            if any(|e| matches!(e, Element::Vertex(_))) {
                candidates.extend(vertex_candidates(kernel, *body, shape));
            }
        }
        // The candidate a name stands for (a vertex's found by its name).
        let named: Vec<Option<Candidate>> = wanted
            .iter()
            .map(|w| {
                let (body, element) = w.by_name.as_ref()?;
                if let Element::Vertex(vertex) = element {
                    let shape = self.body_shape(*body)?;
                    let point = kernel.vertex_point(shape, vertex).ok()?;
                    return Some(Candidate {
                        body: *body,
                        element: element.clone(),
                        names: vec![element.text()],
                        place: Some(Place::Point(point)),
                    });
                }
                let text = element.text();
                candidates
                    .iter()
                    .find(|c| c.body == *body && c.names.contains(&text))
                    .map(|c| Candidate {
                        element: element.clone(),
                        ..c.clone()
                    })
            })
            .collect();
        let mut claimed: BTreeSet<(BodyUid, String)> = BTreeSet::new();
        let mut out: Vec<Option<(BodyUid, Element, ReplaceMatch)>> = vec![None; wanted.len()];
        let claim =
            |c: &Candidate, how: ReplaceMatch, claimed: &mut BTreeSet<(BodyUid, String)>| {
                claimed.insert(c.key());
                Some((c.body, c.element.clone(), how))
            };
        // By name with the same geometry, else at the same place.
        for (i, w) in wanted.iter().enumerate() {
            if let Some(c) = &named[i]
                && !claimed.contains(&c.key())
                && compatible(w.place.as_ref(), c.place.as_ref())
                && same_or_unknown(w.place.as_ref(), c.place.as_ref())
            {
                out[i] = claim(c, ReplaceMatch::Name, &mut claimed);
                continue;
            }
            if let Some(place) = &w.place
                && let Some(c) = candidates.iter().find(|c| {
                    w.element.same_kind(&c.element)
                        && !claimed.contains(&c.key())
                        && c.place
                            .as_ref()
                            .is_some_and(|p| same_place(place, p, false))
                })
            {
                out[i] = claim(c, ReplaceMatch::Geometry, &mut claimed);
            }
        }
        // By name where the place changed (an edited part), else on the
        // same axis or line.
        for (i, w) in wanted.iter().enumerate() {
            if out[i].is_some() {
                continue;
            }
            if let Some(c) = &named[i]
                && !claimed.contains(&c.key())
                && compatible(w.place.as_ref(), c.place.as_ref())
            {
                out[i] = claim(c, ReplaceMatch::Name, &mut claimed);
                continue;
            }
            if let Some(place) = &w.place
                && let Some(c) = candidates.iter().find(|c| {
                    w.element.same_kind(&c.element)
                        && !claimed.contains(&c.key())
                        && c.place.as_ref().is_some_and(|p| same_place(place, p, true))
                })
            {
                out[i] = claim(c, ReplaceMatch::Geometry, &mut claimed);
            }
        }
        out
    }

    /// The replacement's step (see [`Document::replace_component`]).
    fn apply_replacement(
        &mut self,
        step: Step<'_>,
        plan: Plan,
    ) -> Result<ReplacedComponent, ModelError> {
        let Step {
            old,
            new,
            inserted,
            before,
            components,
            targets,
            all,
            keep_name,
            label,
        } = step;
        self.apply(|state| {
            let old_name = state.assembly.name(old);
            // The occurrences place the replacement.
            let mut number = state
                .assembly
                .occurrences_of(new)
                .filter(|o| Some(o.uid) != inserted)
                .map(|o| o.number)
                .max()
                .unwrap_or(0);
            for uid in targets {
                let o = state
                    .assembly
                    .occurrence_mut(*uid)
                    .ok_or_else(|| invalid(format!("occurrence {uid} does not exist")))?;
                o.component = new;
                // Its own values were of the old component's joints.
                if let Some(flex) = &mut o.flexible {
                    *flex = Flex {
                        free_parts: flex.free_parts,
                        ..Flex::default()
                    };
                }
                if !all {
                    number += 1;
                    o.number = number;
                }
            }
            if let Some(made) = inserted {
                state.assembly.occurrences.retain(|o| o.uid != made);
            }
            // The inserted features before what joins to them.
            let all_edited = plan.edited();
            if inserted.is_some() {
                move_inserted(state, before, old, &all_edited);
            }
            // The references re-pointed, or marked.
            let mut edited: BTreeMap<FeatureUid, Vec<&Edit>> = BTreeMap::new();
            for edit in &plan.edits {
                edited.entry(edit.feature).or_default().push(edit);
            }
            for (uid, edits) in &edited {
                let position = state.require(*uid)?;
                let mut entry = (*state.features[position]).clone();
                for origin in origins_mut(&mut entry.def) {
                    // With its direction (mitcad#3388): the same path.
                    let (path, geometries) = origin.split();
                    for (slot, _, geometry) in geometries {
                        if let Some(edit) = edits.iter().find(|e| e.slot == slot) {
                            path.0.clone_from(&edit.path);
                            *geometry = edit.geometry.clone();
                        }
                    }
                }
                state.features[position] = Arc::new(entry);
            }
            // The other features' picks re-pointed, or marked (mitcad#2677).
            for other in &plan.others {
                let position = state.require(other.feature)?;
                let entry = FeatureEntry {
                    def: other.def.clone(),
                    ..(*state.features[position]).clone()
                };
                state.features[position] = Arc::new(entry);
            }
            let mut removed = false;
            let mut inserted_name = None;
            if all {
                // The paths inside the old component go through the
                // replacement's components paired with theirs (mitcad#4178).
                let inner_map = inner::InnerMap::new(&state.assembly, old, new);
                let paths = inner_map.paths(&state.assembly, old, new);
                follow_renamed(state, &plan.renames, &paths)?;
                // A view of a component inside it, too.
                // A drawing, and a sheet of one, without such a path stays
                // shared (mitcad#4828).
                for drawing in &mut state.drawings {
                    crate::drawing::shared::Shared::change(drawing, |drawing| {
                        drawing.change_sheets(|sheet| {
                            let mut changed = false;
                            for path in sheet.occurrence_paths_mut() {
                                if let Some(new_path) = repath(&path.0, &paths)
                                    && new_path != path.0
                                {
                                    path.0 = new_path;
                                    changed = true;
                                }
                            }
                            changed
                        })
                    });
                }
                // Its drawings are the replacement's now.
                state.move_drawings(old, new);
                let held = inner_map.names(&state.assembly);
                remove_old(state, old, &old_name)?;
                removed = true;
                // The components the insert made inside the replacement
                // take back the names the old ones had (mitcad#4154).
                inner::take_back_names(state, &held, components);
                if let Some(name) = keep_name
                    && state.check_component_name(name, new).is_ok()
                    && let Some(c) = state.assembly.component_mut(new)
                {
                    let own = std::mem::replace(&mut c.name, name.to_owned());
                    inserted_name = own_name(own, name);
                }
            }
            // What was re-pointed still checks: a replacement already in
            // the design must be made before what joins to it.
            let new_name = state.assembly.name(new);
            for uid in &all_edited {
                let position = state.require(*uid)?;
                let entry = state.features[position].clone();
                let later = entry
                    .def
                    .references()
                    .features
                    .iter()
                    .any(|f| state.position(*f).is_some_and(|p| p > position));
                if later {
                    return Err(invalid(format!(
                        "{new_name} is made after {} on the timeline; move it before {} first",
                        entry.name, entry.name
                    )));
                }
                state.check_feature(position, &entry).map_err(|e| {
                    invalid(format!(
                        "{} would no longer work with {new_name}: {e}",
                        entry.name
                    ))
                })?;
            }
            // In timeline order, each feature's as found.
            let mut references: Vec<ReplacedReference> = plan
                .edits
                .iter()
                .map(|e| ReplacedReference {
                    feature: Some(e.feature),
                    drawing: None,
                    feature_name: e.name.clone(),
                    slot: e.slot.clone(),
                    matched: e.matched,
                    message: e.message.clone(),
                })
                .chain(plan.others.iter().flat_map(|o| o.rows.iter().cloned()))
                .collect();
            references.sort_by_key(|r| {
                r.feature
                    .and_then(|f| state.position(f))
                    .unwrap_or(usize::MAX)
            });
            // The drawings' references inside the replaced component, after
            // the features' (mitcad#4178): they follow in all occurrences.
            if all {
                references.extend(plan.drawings.iter().cloned());
            }
            let done = ReplacedComponent {
                component: new,
                name: state.assembly.name(new),
                replaced: old,
                removed,
                occurrences: targets.to_vec(),
                references,
                inserted_name,
            };
            Ok((label, done))
        })
    }
}

/// Refuses a replacement that cannot take the old component's places.
fn check_replacement(
    a: &Assembly,
    old: ComponentUid,
    new: ComponentUid,
    targets: &[OccurrenceUid],
    all: bool,
) -> Result<(), ModelError> {
    if !a.exists(new) {
        return Err(invalid(format!("component {new} does not exist")));
    }
    if new == ComponentUid::ROOT {
        return Err(invalid("the design's root cannot replace a component"));
    }
    if new == old {
        return Err(invalid(format!("{} cannot replace itself", a.name(old))));
    }
    if a.linked_in(new).is_some() {
        return Err(invalid(format!(
            "{} is part of a linked design and is placed only by it",
            a.name(new)
        )));
    }
    if all && a.contains(old, new) {
        return Err(invalid(format!(
            "{} is inside {}, which goes when it is replaced in all its places",
            a.name(new),
            a.name(old)
        )));
    }
    for uid in targets {
        let Some(parent) = a.occurrence(*uid).map(|o| o.parent) else {
            continue;
        };
        if a.contains(new, parent) {
            return Err(invalid(format!(
                "{} holds {}, so it cannot be placed in it",
                a.name(new),
                a.name(parent)
            )));
        }
    }
    Ok(())
}

/// The step's inputs (see [`Document::apply_replacement`]).
struct Step<'a> {
    old: ComponentUid,
    new: ComponentUid,
    /// The occurrence an insert made, which goes.
    inserted: Option<OccurrenceUid>,
    /// The features before the insert.
    before: &'a BTreeSet<FeatureUid>,
    /// The components before the insert.
    components: &'a BTreeSet<ComponentUid>,
    targets: &'a [OccurrenceUid],
    all: bool,
    /// The old component's name, for the replacement to take.
    keep_name: Option<&'a str>,
    label: String,
}

/// An origin that names geometry through a replaced occurrence.
struct Found {
    feature: FeatureUid,
    name: String,
    slot: String,
    /// Its path up to the replaced occurrence.
    path: Vec<OccurrenceUid>,
    /// Its path inside the replaced occurrence (empty unless `deeper`).
    tail: Vec<OccurrenceUid>,
    /// Its geometry is in a component inside the replaced one.
    deeper: bool,
    /// A joint origin's direction (mitcad#3388), not its geometry.
    direction: bool,
    geometry: GeomRef,
}

/// The plan of a replacement: each origin's new path and geometry, the
/// other features' definitions with their picks re-pointed, and the texts
/// the stores beside the timeline rename.
struct Plan {
    edits: Vec<Edit>,
    renames: HashMap<String, String>,
    others: Vec<OtherEdit>,
    /// The rows of the drawings' references on components inside the
    /// replaced one (mitcad#4178), for all occurrences.
    drawings: Vec<ReplacedReference>,
}

impl Plan {
    /// The features it edits.
    fn edited(&self) -> BTreeSet<FeatureUid> {
        self.edits
            .iter()
            .map(|e| e.feature)
            .chain(self.others.iter().map(|o| o.feature))
            .collect()
    }
}

/// A feature other than a joint, constraint, bound length or motion link
/// that picks the old component's geometry (mitcad#2677), and its picks.
struct OtherFound {
    feature: FeatureUid,
    name: String,
    found: picks::Found,
}

/// Such a feature's definition with its picks re-pointed, and the rows of
/// the command's answer for them.
struct OtherEdit {
    feature: FeatureUid,
    def: FeatureDef,
    rows: Vec<ReplacedReference>,
}

/// The old component's features, those of the components inside it, and
/// those components.
struct OtherScope {
    own: BTreeSet<FeatureUid>,
    inside: BTreeSet<FeatureUid>,
    subtree: BTreeSet<ComponentUid>,
    /// The paths inside the old component (mitcad#4178), sorted, and each
    /// one's index among them.
    paths: Vec<Vec<OccurrenceUid>>,
    tails: HashMap<Vec<OccurrenceUid>, u32>,
}

impl OtherScope {
    fn new(state: &DocState, old: ComponentUid) -> Self {
        let subtree = subtree(&state.assembly, old);
        let mut own = BTreeSet::new();
        let mut inside = BTreeSet::new();
        for f in &state.features {
            if f.component == old {
                own.insert(f.uid);
            } else if subtree.contains(&f.component) {
                inside.insert(f.uid);
            }
        }
        let paths = inner::inner_paths(&state.assembly, old);
        let tails = paths
            .iter()
            .enumerate()
            .filter_map(|(i, path)| Some((path.clone(), u32::try_from(i).ok()?)))
            .collect();
        Self {
            own,
            inside,
            subtree,
            paths,
            tails,
        }
    }

    fn scope<'a>(&'a self, replaced: &'a BTreeSet<OccurrenceUid>) -> picks::Scope<'a> {
        picks::Scope {
            replaced,
            own: &self.own,
            inside: &self.inside,
            tails: &self.tails,
        }
    }

    /// The path inside the old component a pick is seen through.
    fn tail(&self, through: Through) -> Option<&[OccurrenceUid]> {
        match through {
            Through::Inside(Some(i)) => self.paths.get(usize::try_from(i).ok()?).map(Vec::as_slice),
            Through::Replaced | Through::Inside(None) => None,
        }
    }
}

/// The word for a feature's geometry in messages.
fn feature_word(state: &DocState, uid: FeatureUid) -> &'static str {
    match state.features.iter().find(|f| f.uid == uid).map(|f| &f.def) {
        Some(FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_)) => "sketch geometry",
        Some(
            FeatureDef::ConstructionPlane(_)
            | FeatureDef::ConstructionAxis(_)
            | FeatureDef::ConstructionPoint(_),
        ) => "construction geometry",
        _ => "geometry",
    }
}

/// What became of a reference, in words: matched by name or by place,
/// else marked (`inside`: it was on a component inside the replaced one).
fn reference_message(word: &str, matched: Option<ReplaceMatch>, inside: bool) -> String {
    match matched {
        Some(ReplaceMatch::Name) => {
            format!("its {word} is the replacement's {word} of the same name")
        }
        Some(ReplaceMatch::Geometry) => {
            format!("its {word} is the replacement's {word} at the same place")
        }
        None if inside => format!(
            "its {word} was on a component inside the replaced one; it stays, marked as broken, \
             until it is given new geometry"
        ),
        None => format!(
            "the replacement has no {word} that matches it by name or by place; it stays, marked \
             as broken, until it is given new geometry"
        ),
    }
}

/// What became of a joint origin's direction (mitcad#3388), in words:
/// along the replacement's geometry matched by name or by place, else lost
/// (`inside`: it was on a component inside the replaced one), so that the
/// joint fails until it is given a new direction.
fn direction_message(word: &str, matched: Option<ReplaceMatch>, inside: bool) -> String {
    match matched {
        Some(ReplaceMatch::Name) => {
            format!("its direction is along the replacement's {word} of the same name")
        }
        Some(ReplaceMatch::Geometry) => {
            format!("its direction is along the replacement's {word} at the same place")
        }
        None if inside => "its direction was on a component inside the replaced one; the \
                           direction is lost, and the joint fails until it is given a new one"
            .to_owned(),
        None => format!(
            "the replacement has no {word} that matches its direction by name or by place; the \
             direction is lost, and the joint fails until it is given a new one"
        ),
    }
}

/// A sketch's or construction geometry's pick without a counterpart, in
/// words (mitcad#2707).
fn feature_message(word: &str, inside: bool) -> String {
    if inside {
        return reference_message(word, None, true);
    }
    format!(
        "the replacement has no {word} that matches it; it stays, marked as broken, until it is \
         given new geometry"
    )
}

/// What became of a drawing's reference on a component inside the replaced
/// one, in words (mitcad#4178); `without`: the replacement has no
/// component paired with that one.
fn drawing_message(word: &str, matched: Option<ReplaceMatch>, without: bool) -> String {
    match matched {
        Some(_) => reference_message(word, matched, false),
        None if without => format!(
            "its {word} was on a component inside the replaced one that the replacement has no \
             counterpart for; the drawing reports it as not found until it is picked again"
        ),
        None => format!(
            "the replacement has no {word} that matches it by name or by place; the drawing \
             reports it as not found until it is picked again"
        ),
    }
}

/// A face, edge or vertex of a body derived from the replaced component,
/// renamed after the replacement's, in words (mitcad#2707).
fn derived_message(word: &str, matched: Option<ReplaceMatch>) -> String {
    match matched {
        Some(ReplaceMatch::Name) => format!(
            "its {word} is on a body derived from the replaced component: it is the derived \
             replacement's {word} of the same name"
        ),
        Some(ReplaceMatch::Geometry) => format!(
            "its {word} is on a body derived from the replaced component: it is the derived \
             replacement's {word} at the same place"
        ),
        None => format!(
            "its {word} is on a body derived from the replaced component, and the replacement has \
             no {word} that matches it by name or by place; it stays, marked as broken, until it \
             is given new geometry"
        ),
    }
}

/// The word for a face's, edge's or vertex's name in messages.
fn name_word(text: &str) -> &'static str {
    match text.parse::<TopoName>() {
        Ok(TopoName::Edge(_)) => "edge",
        Ok(TopoName::Vertex(_)) => "point",
        _ => "face",
    }
}

/// Where an origin on a component inside the replaced one goes
/// (mitcad#4154): its path inside the replacement, its geometry and how
/// they were matched.
type InnerEdit = (Vec<OccurrenceUid>, GeomRef, ReplaceMatch);

struct Edit {
    feature: FeatureUid,
    name: String,
    slot: String,
    path: Vec<OccurrenceUid>,
    geometry: GeomRef,
    matched: Option<ReplaceMatch>,
    message: String,
}

/// A drawing's reference to a body of a component inside the replaced
/// one, or to an occurrence there, through a path into it (mitcad#4178).
struct DrawingRef {
    drawing: DrawingUid,
    /// The drawing's name.
    name: String,
    slot: String,
    /// Its face's, edge's or body's text, to tell its rows apart.
    text: String,
    /// Its path inside the replaced component (`O7`, `O7/O9`).
    tail: Vec<OccurrenceUid>,
    body: Option<BodyUid>,
    element: Option<Element>,
    /// What the view records it shows (its subject's bodies or
    /// occurrence, its scope's): a row only when it has no match, not one
    /// for each footprint a view of the board shows.
    quiet: bool,
}

/// Every object in `value`, itself included.
fn json_objects<'v>(
    value: &'v serde_json::Value,
    out: &mut Vec<&'v serde_json::Map<String, serde_json::Value>>,
) {
    match value {
        serde_json::Value::Object(map) => {
            out.push(map);
            for item in map.values() {
                json_objects(item, out);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                json_objects(item, out);
            }
        }
        _ => {}
    }
}

/// The references of one object of a drawing's view (a pick, a body, a
/// view's occurrence) through its `occurrence` path into a component inside
/// `old` (mitcad#4178): its body of that component, if any, with each of
/// its faces, edges and vertices, each made by `made` (its path inside
/// `old`, its body and the element). None when it is not one.
fn drawing_ref(
    a: &Assembly,
    old: ComponentUid,
    sets: &OtherScope,
    object: &serde_json::Map<String, serde_json::Value>,
    made: impl Fn(Vec<OccurrenceUid>, Option<BodyUid>, Option<Element>) -> DrawingRef,
) -> Vec<DrawingRef> {
    let path: Option<Vec<OccurrenceUid>> = object
        .get("occurrence")
        .and_then(serde_json::Value::as_str)
        .and_then(|text| {
            text.split('/')
                .map(|part| part.trim().parse::<OccurrenceUid>().ok())
                .collect()
        });
    let Some(path) = path else {
        return Vec::new();
    };
    let Some(at) = path
        .iter()
        .position(|o| a.occurrence(*o).is_some_and(|o| o.parent == old))
    else {
        return Vec::new();
    };
    let tail = &path[at..];
    if !sets.tails.contains_key(tail) {
        return Vec::new();
    }
    let body = match object.get("body").and_then(serde_json::Value::as_str) {
        Some(text) => match text.parse::<BodyUid>() {
            Ok(body) if sets.inside.contains(&body.feature) => Some(body),
            _ => return Vec::new(),
        },
        None => None,
    };
    let elements: Vec<Element> = ["face", "edge", "vertex"]
        .iter()
        .filter_map(|key| object.get(*key)?.as_str()?.parse::<TopoName>().ok())
        .map(|name| match name {
            TopoName::Face(face) => Element::Face(face),
            TopoName::Edge(edge) => Element::Edge(edge),
            TopoName::Vertex(vertex) => Element::Vertex(vertex),
        })
        .collect();
    if elements.is_empty() {
        return vec![made(tail.to_vec(), body, None)];
    }
    elements
        .into_iter()
        .map(|element| made(tail.to_vec(), body, Some(element)))
        .collect()
}

/// A face, edge or vertex of a body.
#[derive(Debug, Clone, PartialEq)]
enum Element {
    Face(FaceName),
    Edge(EdgeName),
    Vertex(VertexName),
}

impl Element {
    fn of(geometry: &GeomRef) -> Option<(BodyUid, Element)> {
        match geometry {
            GeomRef::Face { body, face } => Some((*body, Self::Face(face.clone()))),
            GeomRef::Edge { body, edge } => Some((*body, Self::Edge(edge.clone()))),
            GeomRef::Vertex { body, vertex } => Some((*body, Self::Vertex(vertex.clone()))),
            _ => None,
        }
    }

    fn text(&self) -> String {
        match self {
            Self::Face(face) => face.to_string(),
            Self::Edge(edge) => edge.to_string(),
            Self::Vertex(vertex) => vertex.to_string(),
        }
    }

    fn same_kind(&self, other: &Element) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }

    /// The word for it in messages.
    fn word(&self) -> &'static str {
        match self {
            Self::Face(_) => "face",
            Self::Edge(_) => "edge",
            Self::Vertex(_) => "point",
        }
    }

    /// The features of its faces (each face's own, not those inside its
    /// name).
    fn features(&self) -> Vec<FeatureUid> {
        let faces: Vec<&FaceName> = match self {
            Self::Face(face) => vec![face],
            Self::Edge(edge) => edge.faces().iter().collect(),
            Self::Vertex(vertex) => vertex.faces().iter().collect(),
        };
        let mut features: Vec<FeatureUid> = faces.into_iter().map(|f| f.feature).collect();
        features.sort();
        features.dedup();
        features
    }

    fn geom_ref(&self, body: BodyUid) -> GeomRef {
        match self {
            Self::Face(face) => GeomRef::Face {
                body,
                face: face.clone(),
            },
            Self::Edge(edge) => GeomRef::Edge {
                body,
                edge: edge.clone(),
            },
            Self::Vertex(vertex) => GeomRef::Vertex {
                body,
                vertex: vertex.clone(),
            },
        }
    }

    /// The same name in the replacement's features, when each feature it
    /// names has one there.
    fn mapped(&self, features: &BTreeMap<FeatureUid, FeatureUid>) -> Option<Element> {
        Some(match self {
            Self::Face(face) => Self::Face(map_face(face, features)?),
            Self::Edge(edge) => Self::Edge(map_edge(edge, features)?),
            Self::Vertex(vertex) => Self::Vertex(map_vertex(vertex, features)?),
        })
    }

    /// Where it is on `shape`, when the kernel can tell.
    fn place<K: Kernel>(&self, kernel: &K, shape: &K::Shape) -> Option<Place> {
        match self {
            Self::Face(face) => kernel.face_geometry(shape, face).ok().map(Place::Surface),
            Self::Edge(edge) => kernel.edge_geometry(shape, edge).ok().map(Place::Curve),
            Self::Vertex(vertex) => kernel.vertex_point(shape, vertex).ok().map(Place::Point),
        }
    }
}

/// A face, edge or vertex the old component referred to, to match.
struct Wanted {
    element: Element,
    place: Option<Place>,
    /// The replacement's body and element of the same name.
    by_name: Option<(BodyUid, Element)>,
}

/// A face, edge or vertex of the replacement.
#[derive(Debug, Clone)]
struct Candidate {
    body: BodyUid,
    element: Element,
    /// Its names (a face may have several).
    names: Vec<String>,
    place: Option<Place>,
}

impl Candidate {
    fn key(&self) -> (BodyUid, String) {
        (self.body, self.element.text())
    }
}

/// The geometry of a face, edge or vertex.
#[derive(Debug, Clone, PartialEq)]
enum Place {
    Surface(SurfaceGeometry),
    Curve(CurveGeometry),
    Point(Vec3),
}

/// The faces of a body of the replacement with their surfaces.
fn face_candidates<K: Kernel>(kernel: &K, body: BodyUid, shape: &K::Shape) -> Vec<Candidate> {
    let candidate = |names: Vec<String>, place: Option<Place>| {
        let face = names.first()?.parse::<FaceName>().ok()?;
        Some(Candidate {
            body,
            element: Element::Face(face),
            names,
            place,
        })
    };
    if let Ok(faces) = kernel.face_geometries(shape) {
        return faces
            .into_iter()
            .filter_map(|(names, surface)| candidate(names, Some(Place::Surface(surface))))
            .collect();
    }
    kernel
        .faces(shape)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|info| {
            let face = info.names.first()?.parse::<FaceName>().ok()?;
            let place = kernel.face_geometry(shape, &face).ok().map(Place::Surface);
            candidate(info.names, place)
        })
        .collect()
}

/// The named edges of a body of the replacement with their curves.
fn edge_candidates<K: Kernel>(kernel: &K, body: BodyUid, shape: &K::Shape) -> Vec<Candidate> {
    let candidate = |name: String, place: Option<Place>| {
        let edge = name.parse::<EdgeName>().ok()?;
        Some(Candidate {
            body,
            element: Element::Edge(edge),
            names: vec![name],
            place,
        })
    };
    if let Ok(edges) = kernel.edge_geometries(shape) {
        return edges
            .into_iter()
            .filter_map(|(name, curve)| candidate(name?, Some(Place::Curve(curve))))
            .collect();
    }
    kernel
        .edges(shape)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|info| {
            let name = info.name?;
            let edge = name.parse::<EdgeName>().ok()?;
            let place = kernel.edge_geometry(shape, &edge).ok().map(Place::Curve);
            candidate(name, place)
        })
        .collect()
}

/// The named vertices of a body of the replacement with their points
/// (mitcad#2677); none where the kernel cannot list them.
fn vertex_candidates<K: Kernel>(kernel: &K, body: BodyUid, shape: &K::Shape) -> Vec<Candidate> {
    kernel
        .vertex_positions(shape)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(name, point)| {
            let name = name?;
            let vertex = name.parse::<VertexName>().ok()?;
            Some(Candidate {
                body,
                element: Element::Vertex(vertex),
                names: vec![name],
                place: Some(Place::Point(point)),
            })
        })
        .collect()
}

/// The same kind of geometry, or one of them unknown.
fn compatible(a: Option<&Place>, b: Option<&Place>) -> bool {
    match (a, b) {
        (Some(Place::Surface(a)), Some(Place::Surface(b))) => a.kind() == b.kind(),
        (Some(Place::Curve(a)), Some(Place::Curve(b))) => a.kind() == b.kind(),
        (Some(Place::Point(_)), Some(Place::Point(_))) => true,
        (Some(_), Some(_)) => false,
        _ => true,
    }
}

/// At the same place, or one of them unknown.
fn same_or_unknown(a: Option<&Place>, b: Option<&Place>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => same_place(a, b, false),
        _ => true,
    }
}

fn parallel(a: Vec3, b: Vec3) -> bool {
    match (unit(a), unit(b)) {
        (Some(a), Some(b)) => norm(cross(a, b)) <= PARALLEL,
        _ => false,
    }
}

/// The distance of `point` from the line through `origin` along `axis`.
fn off_line(point: Vec3, origin: Vec3, axis: Vec3) -> f64 {
    unit(axis).map_or(f64::INFINITY, |a| norm(cross(sub(point, origin), a)))
}

fn same_axis(o1: Vec3, a1: Vec3, o2: Vec3, a2: Vec3) -> bool {
    parallel(a1, a2) && off_line(o2, o1, a1) <= TOLERANCE
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOLERANCE
}

/// Two faces, edges or vertices at the same place (see the module
/// documentation); `loose`: a round face or circle on the same axis, a
/// line on the same line, whatever its size.
fn same_place(a: &Place, b: &Place, loose: bool) -> bool {
    match (a, b) {
        (Place::Surface(a), Place::Surface(b)) => same_surface(a, b, loose),
        (Place::Curve(a), Place::Curve(b)) => same_curve(a, b, loose),
        (Place::Point(a), Place::Point(b)) => distance(*a, *b) <= TOLERANCE,
        _ => false,
    }
}

/// Two faces on the same surface (see [`same_place`]); also how the faces
/// of a linked design read again are found (mitcad#3087,
/// `linked_faces.rs`).
pub(super) fn same_surface(a: &SurfaceGeometry, b: &SurfaceGeometry, loose: bool) -> bool {
    use SurfaceGeometry as S;
    match (a, b) {
        (
            S::Plane {
                origin: o1,
                normal: n1,
            },
            S::Plane {
                origin: o2,
                normal: n2,
            },
        ) => {
            parallel(*n1, *n2)
                && dot(*n1, *n2) > 0.0
                && unit(*n1).is_some_and(|n| dot(sub(*o2, *o1), n).abs() <= TOLERANCE)
        }
        (
            S::Cylinder {
                origin: o1,
                axis: a1,
                radius: r1,
            },
            S::Cylinder {
                origin: o2,
                axis: a2,
                radius: r2,
            },
        ) => same_axis(*o1, *a1, *o2, *a2) && (loose || near(*r1, *r2)),
        (
            S::Cone {
                origin: o1,
                axis: a1,
                half_angle: h1,
                ..
            },
            S::Cone {
                origin: o2,
                axis: a2,
                half_angle: h2,
                ..
            },
        ) => same_axis(*o1, *a1, *o2, *a2) && (loose || (h1 - h2).abs() <= PARALLEL),
        (
            S::Sphere {
                center: c1,
                radius: r1,
            },
            S::Sphere {
                center: c2,
                radius: r2,
            },
        ) => distance(*c1, *c2) <= TOLERANCE && (loose || near(*r1, *r2)),
        (
            S::Torus {
                center: c1,
                axis: a1,
                major_radius: m1,
                minor_radius: n1,
            },
            S::Torus {
                center: c2,
                axis: a2,
                major_radius: m2,
                minor_radius: n2,
            },
        ) => {
            distance(*c1, *c2) <= TOLERANCE
                && parallel(*a1, *a2)
                && (loose || (near(*m1, *m2) && near(*n1, *n2)))
        }
        _ => false,
    }
}

fn same_curve(a: &CurveGeometry, b: &CurveGeometry, loose: bool) -> bool {
    use CurveGeometry as C;
    let ends = |s1: Vec3, e1: Vec3, s2: Vec3, e2: Vec3| {
        (distance(s1, s2) <= TOLERANCE && distance(e1, e2) <= TOLERANCE)
            || (distance(s1, e2) <= TOLERANCE && distance(e1, s2) <= TOLERANCE)
    };
    match (a, b) {
        (C::Line { start: s1, end: e1 }, C::Line { start: s2, end: e2 }) => {
            if loose {
                let axis = sub(*e1, *s1);
                off_line(*s2, *s1, axis) <= TOLERANCE && off_line(*e2, *s1, axis) <= TOLERANCE
            } else {
                ends(*s1, *e1, *s2, *e2)
            }
        }
        (
            C::Circle {
                center: c1,
                normal: n1,
                radius: r1,
                ..
            },
            C::Circle {
                center: c2,
                normal: n2,
                radius: r2,
                ..
            },
        ) => {
            if loose {
                same_axis(*c1, *n1, *c2, *n2)
            } else {
                distance(*c1, *c2) <= TOLERANCE && parallel(*n1, *n2) && near(*r1, *r2)
            }
        }
        (
            C::Other {
                kind: k1,
                start: s1,
                end: e1,
            },
            C::Other {
                kind: k2,
                start: s2,
                end: e2,
            },
        ) => !loose && k1 == k2 && ends(*s1, *e1, *s2, *e2),
        _ => false,
    }
}

/// The old component's features as the replacement's (see the module
/// documentation): a linked base feature as the other's, then by name and
/// type, then by order among the features of a type.
fn feature_map(
    state: &DocState,
    old: ComponentUid,
    new: ComponentUid,
) -> BTreeMap<FeatureUid, FeatureUid> {
    let a = &state.assembly;
    let link = |c: ComponentUid| {
        a.component(c)
            .and_then(|c| c.link.as_ref())
            .map(|l| l.feature)
    };
    let mut map = BTreeMap::new();
    if let (Some(from), Some(to)) = (link(old), link(new)) {
        map.insert(from, to);
    }
    let of = |c: ComponentUid| -> Vec<(FeatureUid, String, &'static str)> {
        state
            .features
            .iter()
            .filter(|f| f.component == c)
            .map(|f| (f.uid, f.name.clone(), f.def.type_name()))
            .collect()
    };
    let olds = of(old);
    let news = of(new);
    let mut taken: BTreeSet<FeatureUid> = map.values().copied().collect();
    for (uid, name, kind) in &olds {
        if map.contains_key(uid) {
            continue;
        }
        if let Some((to, _, _)) = news
            .iter()
            .find(|(to, n, k)| n == name && k == kind && !taken.contains(to))
        {
            map.insert(*uid, *to);
            taken.insert(*to);
        }
    }
    let mut left_new: BTreeMap<&str, Vec<FeatureUid>> = BTreeMap::new();
    for (uid, _, kind) in news.iter().filter(|(u, _, _)| !taken.contains(u)) {
        left_new.entry(*kind).or_default().push(*uid);
    }
    let left_old: Vec<(FeatureUid, &str)> = olds
        .iter()
        .filter(|(u, _, _)| !map.contains_key(u))
        .map(|(u, _, kind)| (*u, *kind))
        .collect();
    let mut used: BTreeMap<&str, usize> = BTreeMap::new();
    for (uid, kind) in left_old {
        let next = used.entry(kind).or_default();
        if let Some(to) = left_new.get(kind).and_then(|list| list.get(*next)) {
            map.insert(uid, *to);
        }
        *next += 1;
    }
    map
}

fn map_body(body: BodyUid, features: &BTreeMap<FeatureUid, FeatureUid>) -> Option<BodyUid> {
    features
        .get(&body.feature)
        .map(|f| BodyUid::new(*f, body.index))
}

fn map_face(face: &FaceName, features: &BTreeMap<FeatureUid, FeatureUid>) -> Option<FaceName> {
    let feature = *features.get(&face.feature)?;
    let key = match &face.key {
        // A derived part's face names its source's ids (mitcad#375).
        Some(RoleKey::Face(_)) if face.role == "part" => face.key.clone(),
        Some(RoleKey::Face(inner)) => Some(RoleKey::Face(Box::new(map_face(inner, features)?))),
        Some(RoleKey::Edge(edge)) => Some(RoleKey::Edge(Box::new(map_edge(edge, features)?))),
        Some(RoleKey::Vertex(vertex)) => {
            Some(RoleKey::Vertex(Box::new(map_vertex(vertex, features)?)))
        }
        other => other.clone(),
    };
    Some(FaceName {
        feature,
        role: face.role.clone(),
        key,
        split: face.split.clone(),
    })
}

fn map_edge(edge: &EdgeName, features: &BTreeMap<FeatureUid, FeatureUid>) -> Option<EdgeName> {
    let [a, b] = edge.faces();
    let mapped = EdgeName::new(map_face(a, features)?, map_face(b, features)?);
    Some(match edge.index {
        Some(k) => mapped.with_index(k),
        None => mapped,
    })
}

fn map_vertex(
    vertex: &VertexName,
    features: &BTreeMap<FeatureUid, FeatureUid>,
) -> Option<VertexName> {
    let faces: Option<Vec<FaceName>> = vertex
        .faces()
        .iter()
        .map(|f| map_face(f, features))
        .collect();
    let mapped = VertexName::new(faces?)?;
    Some(match vertex.index {
        Some(k) => mapped.with_index(k),
        None => mapped,
    })
}

/// A reference that is no face, edge or vertex (construction geometry,
/// sketch geometry, a mount frame, a body) on the replacement's feature of
/// the same name; None when it has none. Origin planes and fixed geometry
/// are the occurrence's own and stay.
fn mapped_reference(
    geometry: &GeomRef,
    features: &BTreeMap<FeatureUid, FeatureUid>,
) -> Option<GeomRef> {
    let feature = |uid: &FeatureUid| features.get(uid).copied();
    Some(match geometry {
        GeomRef::Datum(uid) => GeomRef::Datum(feature(uid)?),
        GeomRef::FeatureCurve(uid) => GeomRef::FeatureCurve(feature(uid)?),
        GeomRef::SketchCurves { sketch, curves } => GeomRef::SketchCurves {
            sketch: feature(sketch)?,
            curves: curves.clone(),
        },
        GeomRef::SketchPoint { sketch, point } => GeomRef::SketchPoint {
            sketch: feature(sketch)?,
            point: *point,
        },
        GeomRef::Mount { feature: uid, name } => GeomRef::Mount {
            feature: feature(uid)?,
            name: name.clone(),
        },
        GeomRef::Body(body) => GeomRef::Body(map_body(*body, features)?),
        other => other.clone(),
    })
}

/// The geometry an unmatched reference takes: on `body` of the
/// replacement, faces no face is ([`FaceName::replaced`]).
fn marked(geometry: &GeomRef, body: BodyUid) -> GeomRef {
    let face = |old: &FaceName| FaceName::replaced(body.feature, old.clone());
    match geometry {
        GeomRef::Face { face: old, .. } => GeomRef::Face {
            body,
            face: face(old),
        },
        GeomRef::Edge { edge, .. } => {
            let [a, b] = edge.faces();
            let mut marked = EdgeName::new(face(a), face(b));
            if let Some(k) = edge.index {
                marked = marked.with_index(k);
            }
            GeomRef::Edge { body, edge: marked }
        }
        GeomRef::Vertex { vertex, .. } => match VertexName::new(vertex.faces().iter().map(face)) {
            Some(marked) => GeomRef::Vertex {
                body,
                vertex: marked,
            },
            None => GeomRef::Face {
                body,
                face: FaceName::new(body.feature, crate::topo::REPLACED_ROLE, None),
            },
        },
        _ => GeomRef::Face {
            body,
            face: FaceName::new(body.feature, crate::topo::REPLACED_ROLE, None),
        },
    }
}

/// The text of a face, edge or vertex reference.
fn geometry_text(geometry: &GeomRef) -> Option<String> {
    Element::of(geometry).map(|(_, element)| element.text())
}

/// The word for a reference in messages.
fn kind_word(geometry: &GeomRef) -> &'static str {
    match geometry {
        GeomRef::Face { .. } => "face",
        GeomRef::Edge { .. } => "edge",
        GeomRef::Vertex { .. } => "point",
        GeomRef::Datum(_) => "construction geometry",
        GeomRef::SketchCurves { .. } => "sketch curve",
        GeomRef::SketchPoint { .. } => "sketch point",
        GeomRef::Mount { .. } => "mount frame",
        GeomRef::Body(_) => "body",
        _ => "geometry",
    }
}

/// An origin of a definition that names geometry of an occurrence: its
/// slot, its path, its geometry and a joint origin's direction
/// (mitcad#3388), geometry of the same component on the same path.
struct OriginRefs<'a> {
    slot: String,
    path: &'a mut OccurrencePath,
    geometry: &'a mut GeomRef,
    direction: Option<&'a mut GeomRef>,
}

impl<'a> OriginRefs<'a> {
    fn plain(slot: String, path: &'a mut OccurrencePath, geometry: &'a mut GeomRef) -> Self {
        Self {
            slot,
            path,
            geometry,
            direction: None,
        }
    }

    fn joint(slot: String, origin: &'a mut JointOrigin) -> Self {
        let JointOrigin {
            occurrence,
            geometry,
            direction,
            ..
        } = origin;
        Self {
            slot,
            path: occurrence,
            geometry,
            direction: direction.as_mut().map(|d| &mut d.geometry),
        }
    }

    /// Its path, and its geometry and its direction's, each with its slot
    /// (the direction's `a: direction`) and whether it is the direction.
    fn split(self) -> (&'a mut OccurrencePath, Vec<(String, bool, &'a mut GeomRef)>) {
        let direction = self
            .direction
            .map(|d| (format!("{}: direction", self.slot), true, d));
        let mut geometries = vec![(self.slot, false, self.geometry)];
        geometries.extend(direction);
        (self.path, geometries)
    }
}

/// The origins of a definition that name geometry of an occurrence: each
/// with its slot, its path, its geometry and its direction. Joints,
/// as-built joints, constraint rows, bound lengths and motion links.
fn origins_mut(def: &mut FeatureDef) -> Vec<OriginRefs<'_>> {
    match def {
        // With its offsets' references (mitcad#5789).
        FeatureDef::Joint(joint) => {
            let crate::features::OffsetFrom {
                x_offset,
                y_offset,
                offset,
            } = &mut joint.offset_from;
            let mut refs = vec![
                OriginRefs::joint("a".to_owned(), &mut joint.a),
                OriginRefs::joint("b".to_owned(), &mut joint.b),
            ];
            for (field, reference) in [
                ("x_offset", x_offset),
                ("y_offset", y_offset),
                ("offset", offset),
            ] {
                if let Some(r) = reference {
                    refs.push(OriginRefs::joint(format!("{field}_from: a"), &mut r.a));
                    refs.push(OriginRefs::joint(format!("{field}_from: b"), &mut r.b));
                }
            }
            refs
        }
        // With the slide's line (mitcad#3856).
        FeatureDef::AsBuiltJoint(joint) => joint
            .origin
            .iter_mut()
            .map(|o| OriginRefs::joint("origin".to_owned(), o))
            .chain(
                joint
                    .slide_direction
                    .iter_mut()
                    .map(|o| OriginRefs::joint("slide direction".to_owned(), o)),
            )
            .collect(),
        FeatureDef::ConstraintSet(set) => {
            let mut out = Vec::new();
            for (i, row) in set.rows.iter_mut().enumerate() {
                let label = row_label(i, row.kind);
                let slots = [("a", Some(&mut row.a)), ("b", Some(&mut row.b))]
                    .into_iter()
                    .chain([("a2", row.a2.as_mut()), ("b2", row.b2.as_mut())]);
                for (key, origin) in slots {
                    if let Some(origin) = origin {
                        out.push(OriginRefs::joint(format!("{label}: {key}"), origin));
                    }
                }
            }
            out
        }
        FeatureDef::BoundLength(bound) => vec![
            OriginRefs::plain(
                "from".to_owned(),
                &mut bound.from.occurrence,
                &mut bound.from.geometry,
            ),
            OriginRefs::plain(
                "to".to_owned(),
                &mut bound.to.occurrence,
                &mut bound.to.geometry,
            ),
        ],
        FeatureDef::MotionLink(link) => link
            .coupling
            .origins_mut()
            .into_iter()
            .enumerate()
            .map(|(i, o)| OriginRefs::joint(format!("origin {}", i + 1), o))
            .collect(),
        // A Measured Parameter's picks (mitcad#4708).
        FeatureDef::MeasuredParameter(measured) => measured
            .all_picks_mut()
            .enumerate()
            .map(|(i, p)| {
                OriginRefs::plain(
                    format!("pick {}", i + 1),
                    &mut p.occurrence,
                    &mut p.geometry,
                )
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Moves the features an insert made (those not in `before`) to before
/// the first feature of the old component, its maker, or the first feature
/// re-pointed to them, whichever comes first, so that everything that
/// refers to the replacement comes after it. The marker stays after the
/// same features.
fn move_inserted(
    state: &mut DocState,
    before: &BTreeSet<FeatureUid>,
    old: ComponentUid,
    edited: &BTreeSet<FeatureUid>,
) {
    let start = state.features.iter().position(|f| !before.contains(&f.uid));
    let Some(start) = start else {
        return;
    };
    let inside = subtree(&state.assembly, old);
    let maker = state.assembly.component(old).and_then(|c| c.created_by);
    let at = state.features.iter().position(|f| {
        inside.contains(&f.component) || Some(f.uid) == maker || edited.contains(&f.uid)
    });
    let Some(at) = at.filter(|at| *at < start) else {
        return;
    };
    // The features before `at` are not the insert's (`at` < `start`): they
    // keep their places, and the block, inserted at the marker, stays
    // before it.
    let (moved, mut features): (Vec<_>, Vec<_>) = std::mem::take(&mut state.features)
        .into_iter()
        .partition(|f| !before.contains(&f.uid));
    let rest = features.split_off(at);
    features.extend(moved);
    features.extend(rest);
    state.features = features;
}

/// The component and every component placed in it, through any depth.
fn subtree(a: &Assembly, component: ComponentUid) -> BTreeSet<ComponentUid> {
    let mut inside = BTreeSet::from([component]);
    let mut todo = vec![component];
    while let Some(c) = todo.pop() {
        for o in a.children(c) {
            if inside.insert(o.component) {
                todo.push(o.component);
            }
        }
    }
    inside
}

/// `path` through a component inside the replaced one (`O3/O7`) through
/// the replacement's paired with it (`O3/O15`, mitcad#4178): `paths` are
/// those inside the old component with their new ones
/// ([`inner::InnerMap::paths`]). None when it goes through none.
fn repath(
    path: &[OccurrenceUid],
    paths: &HashMap<Vec<OccurrenceUid>, Vec<OccurrenceUid>>,
) -> Option<Vec<OccurrenceUid>> {
    if paths.is_empty() {
        return None;
    }
    (0..path.len()).find_map(|at| {
        let new = paths.get(&path[at..])?;
        Some(path[..at].iter().chain(new).copied().collect())
    })
}

/// [`repath`] of a path written as text (`O3/O7`).
fn repath_text(
    text: &str,
    paths: &HashMap<Vec<OccurrenceUid>, Vec<OccurrenceUid>>,
) -> Option<String> {
    if paths.is_empty() || !text.starts_with('O') {
        return None;
    }
    let path: Vec<OccurrenceUid> = text
        .split('/')
        .map(|part| part.trim().parse().ok())
        .collect::<Option<_>>()?;
    let new = repath(&path, paths)?;
    Some(
        new.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("/"),
    )
}

/// The stores beside the timeline (drawings' recorded bodies and picks,
/// comments, print plate items, decals) and the annotations' picks follow
/// the old component's bodies and faces to the replacement's, and their
/// paths into components inside it the paired ones (`paths`, mitcad#4178).
fn follow_renamed(
    state: &mut DocState,
    renames: &HashMap<String, String>,
    paths: &HashMap<Vec<OccurrenceUid>, Vec<OccurrenceUid>>,
) -> Result<(), ModelError> {
    if renames.is_empty() && paths.is_empty() {
        return Ok(());
    }
    let rename = |text: &str| -> Option<String> {
        if let Some(new) = renames.get(text) {
            return Some(new.clone());
        }
        if let Some(new) = repath_text(text, paths) {
            return Some(new);
        }
        // A body named with a face: `F3.b0` beside `F3:import(2)` are
        // separate texts; a name parsed renames what it names.
        let name = text.parse::<TopoName>().ok()?;
        renames.get(&name.to_string()).cloned()
    };
    for annotation in &mut state.annotations {
        super::save_component::rename_picks(annotation, &rename)?;
    }
    state.follow(&Follow::Renamed(&|value: &mut serde_json::Value| {
        super::save_component::rename_value(value, &rename)
    }));
    Ok(())
}

/// Removes the old component, which no occurrence places any more, with
/// its features, the components only it held and the feature that made
/// it. Refused while a feature that stays uses its geometry: it would go
/// with it.
fn remove_old(state: &mut DocState, old: ComponentUid, name: &str) -> Result<(), ModelError> {
    let owners: HashMap<FeatureUid, ComponentUid> = state
        .features
        .iter()
        .map(|f| (f.uid, f.component))
        .collect();
    let names: HashMap<FeatureUid, String> = state
        .features
        .iter()
        .map(|f| (f.uid, f.name.clone()))
        .collect();
    let makers: BTreeSet<FeatureUid> = subtree(&state.assembly, old)
        .into_iter()
        .filter_map(|c| state.assembly.component(c).and_then(|c| c.created_by))
        .collect();
    let removed = state.delete_components(BTreeSet::from([old]));
    let users: Vec<String> = removed
        .iter()
        .filter(|f| !makers.contains(f))
        .filter(|f| owners.get(f).is_some_and(|c| state.assembly.exists(*c)))
        .filter_map(|f| names.get(f).cloned())
        .collect();
    if !users.is_empty() {
        return Err(invalid(format!(
            "{name} cannot be replaced in all its places while {} use its geometry; edit them \
             to use other geometry first",
            users.join(", ")
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(origin: Vec3, normal: Vec3) -> Place {
        Place::Surface(SurfaceGeometry::Plane { origin, normal })
    }

    fn cylinder(origin: Vec3, radius: f64) -> Place {
        Place::Surface(SurfaceGeometry::Cylinder {
            origin,
            axis: [0.0, 0.0, 1.0],
            radius,
        })
    }

    #[test]
    fn a_replacement_only_numbered_after_the_kept_name_has_no_name_of_its_own() {
        // mitcad#3130: Bracket_v2 is a name of its own to offer; Bracket
        // (1) was only numbered because the replaced Bracket was there.
        assert_eq!(
            own_name("Bracket_v2".into(), "Bracket"),
            Some("Bracket_v2".into())
        );
        assert_eq!(own_name("Bracket (1)".into(), "Bracket"), None);
        assert_eq!(own_name("Bracket (12)".into(), "Bracket"), None);
        assert_eq!(own_name("Bracket".into(), "Bracket"), None);
        assert_eq!(
            own_name("Bracket (v2)".into(), "Bracket"),
            Some("Bracket (v2)".into())
        );
        assert_eq!(
            own_name("Bracket ()".into(), "Bracket"),
            Some("Bracket ()".into())
        );
    }

    #[test]
    fn planes_are_at_the_same_place_in_the_same_plane_facing_the_same_way() {
        let a = plane([0.0, 0.0, 5.0], [0.0, 0.0, 1.0]);
        assert!(same_place(
            &a,
            &plane([3.0, 4.0, 5.005], [0.0, 0.0, 2.0]),
            false
        ));
        assert!(!same_place(
            &a,
            &plane([0.0, 0.0, 5.0], [0.0, 0.0, -1.0]),
            false
        ));
        assert!(!same_place(
            &a,
            &plane([0.0, 0.0, 5.1], [0.0, 0.0, 1.0]),
            false
        ));
        assert!(!same_place(&a, &cylinder([0.0; 3], 2.0), true));
    }

    #[test]
    fn a_hole_is_at_the_same_place_on_its_axis_then_whatever_its_radius() {
        let hole = cylinder([5.0, 5.0, 0.0], 2.0);
        assert!(same_place(&hole, &cylinder([5.0, 5.0, 7.0], 2.0), false));
        assert!(!same_place(&hole, &cylinder([5.0, 5.0, 7.0], 3.0), false));
        assert!(same_place(&hole, &cylinder([5.0, 5.0, 7.0], 3.0), true));
        assert!(!same_place(&hole, &cylinder([5.5, 5.0, 0.0], 2.0), true));
    }

    #[test]
    fn circles_and_lines_match_by_their_place() {
        let circle = |center: Vec3, radius: f64| {
            Place::Curve(CurveGeometry::Circle {
                center,
                normal: [0.0, 0.0, 1.0],
                radius,
                start: center,
                end: center,
            })
        };
        let line = |start: Vec3, end: Vec3| Place::Curve(CurveGeometry::Line { start, end });
        assert!(same_place(
            &circle([1.0, 2.0, 3.0], 4.0),
            &circle([1.0, 2.0, 3.0], 4.0),
            false
        ));
        assert!(!same_place(
            &circle([1.0, 2.0, 3.0], 4.0),
            &circle([1.0, 2.0, 3.0], 5.0),
            false
        ));
        assert!(same_place(
            &circle([1.0, 2.0, 3.0], 4.0),
            &circle([1.0, 2.0, 9.0], 5.0),
            true
        ));
        let edge = line([0.0; 3], [10.0, 0.0, 0.0]);
        assert!(same_place(&edge, &line([10.0, 0.0, 0.0], [0.0; 3]), false));
        assert!(!same_place(&edge, &line([0.0; 3], [12.0, 0.0, 0.0]), false));
        assert!(same_place(
            &edge,
            &line([2.0, 0.0, 0.0], [12.0, 0.0, 0.0]),
            true
        ));
    }

    #[test]
    fn names_follow_the_features_and_unmatched_ones_are_marked() {
        let features = BTreeMap::from([(FeatureUid(3), FeatureUid(9))]);
        let face: FaceName = "F3:import(4)".parse().unwrap();
        assert_eq!(
            map_face(&face, &features).unwrap().to_string(),
            "F9:import(4)"
        );
        let edge: EdgeName = "E{F3:import(1)|F3:import(2)}".parse().unwrap();
        assert_eq!(
            map_edge(&edge, &features).unwrap().to_string(),
            "E{F9:import(1)|F9:import(2)}"
        );
        // A feature the replacement has nothing for: no name to match.
        let other: FaceName = "F4:end(r{c1})".parse().unwrap();
        assert!(map_face(&other, &features).is_none());
        let body = BodyUid::new(FeatureUid(9), 0);
        let geometry = GeomRef::Face {
            body: BodyUid::new(FeatureUid(3), 1),
            face,
        };
        assert_eq!(
            geometry_text(&marked(&geometry, body)).as_deref(),
            Some("F9:replaced(F3:import(4))")
        );
        assert_eq!(
            mapped_reference(&GeomRef::Datum(FeatureUid(3)), &features),
            Some(GeomRef::Datum(FeatureUid(9)))
        );
        assert_eq!(
            mapped_reference(&GeomRef::Datum(FeatureUid(5)), &features),
            None
        );
    }
}
