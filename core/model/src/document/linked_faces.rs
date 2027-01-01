// SPDX-License-Identifier: MIT
//! The faces of a linked design followed when its file is read again
//! (mitcad#3087, GitHub #1055).
//!
//! A linked design's bodies come in as a base feature whose faces are
//! named by their places in the kernel's face order, `<feature>:import(<j>)`
//! (`features/base.rs`). When the file is read again (Update Link, Update
//! All Links, opening the design, Edit in Place taken back) and its bodies
//! changed, a body that gained faces (a flange added to a sheet metal
//! bracket) may list them in another order, so a name would name another
//! face: a joint on it, with the linked part grounded, would move every
//! part joined to it.
//!
//! So before the new bodies are taken, each face of the old bodies that
//! the design refers to (joints, as-built joints, constraints, motion
//! links, sketches, any feature's pick, and the stores beside the
//! timeline: comments, decals, drawings' picks, annotations) is found
//! among the faces of the new body of the same id by its geometry, as
//! Replace Component finds a face by its place (mitcad#2640):
//!
//! - on the same surface: a plane in the same plane facing the same way, a
//!   round face on the same axis with the same radius, a sphere with the
//!   same centre and radius (`replace_component::same_surface`), within
//!   0.01 mm; a face of another surface type only beside one of its type;
//! - at the same place: points spread inside the old face lie on the new
//!   one, or points inside the new face on the old one, within 0.01 mm.
//!   Of several, the one on which most points agree; of those equally,
//!   the one of the same number. So a face the change made larger or
//!   smaller, or cut, is still found, and a face of the same plane
//!   elsewhere is not taken for it.
//!
//! A face found under its own number keeps its name; one found under
//! another number is renamed there, in every reference (also inside the
//! names of edges and vertices, and of faces named after it). A face of
//! another body, or one the kernel cannot describe at all, is left as it
//! is. A face of the old bodies that no face of the new body matches is
//! gone: the references to it name a face that no face is
//! ([`FaceName::replaced`]), so what uses it stays, fails with its error
//! and is marked on the timeline until it is given another face, and the
//! update says so for each feature in words. Nothing moves silently.
//! A face of the new bodies may stand for several old ones (two faces that
//! became one).
//!
//! By their names first (mitcad#3643, GitHub #1242): a linked body records
//! where it comes from in the source design (`BaseBody::source`: the body
//! there and the names of its faces there, `F2:side(c1[c4,c2])`), so a face
//! that a change of a dimension moved (a side of a board made wider, a
//! hole moved) is still the face its feature and its sketch curve make. A
//! face is found by a name that only it has among the old body's faces and
//! only one face has among the new body's, when both bodies record names of
//! the same body of the source design (the same placement of it, when the
//! design's bodies come in as one) and the face found is on a surface of
//! the same type; then by its geometry as above, where the names do not
//! tell (a body read from a file there, whose faces are named by their
//! places, a link saved before the names, a face whose names changed), but
//! never as a face that another old face is by its names, so a face that
//! is gone is not taken for its neighbour. A face found by neither is gone
//! as before; a name of a sheet's wall that is only a number the next
//! wall may have now tells it by its place first (mitcad#7443,
//! `counted.rs`). When the bodies have as many faces and the face at its place
//! in the new body's face order is on a surface of the same type, that face
//! is proposed (`LinkedSource::proposed`), which Re-attach offers and the
//! person confirms: nothing is moved onto it silently.
//! A round face no face of its surface matches, a hole the change moved
//! (dimensioned from a side of a board that was widened, mitcad#3600), is
//! followed to the one round face of its size that took its place in the
//! new body (`moved.rs`); with none or several, it is gone as above.
//!
//! A body whose id is gone, as the feature of the design that made it was
//! replaced by another (mitcad#7366, GitHub #2034), is followed by its
//! faces' names, each pick as a whole, its body with it (`owner.rs`).
//!
//! A library part's version or row is followed the same way, and so are the
//! faces of a component inserted with options, which are named after those
//! of its design instead of by numbers (mitcad#7934, `parts.rs`), also over
//! versions that do not build (mitcad#7978, `built.rs`).
//!
//! A joint left broken places nothing. The components it placed, and those
//! joined to them, stay where they were (mitcad#7945, `held.rs`).

use std::cell::{Cell, RefCell};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use serde_json::Value;

use super::follow_paths::Follow;
use super::replace_component::{TOLERANCE, same_surface};
use super::save_component::{change_picks, edit_def, rename_value};
use super::{DocState, Document, ModelError};
use crate::assembly::ExternalLink;
use crate::datum::{SurfaceGeometry, Vec3};
use crate::features::{BaseDef, FeatureDef, FeatureEntry, LinkedSource};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::topo::{EdgeName, FaceName, REPLACED_ROLE, RoleKey, TopoName, VertexName};
use mitcad_vec3::distance;

// A round face that moved, a hole followed where it is (mitcad#3600).
mod moved;
// Picks on a body whose id is gone, followed to the body that took its
// place (mitcad#7366).
mod owner;

use owner::{Edges, Loss, Scope};

// Walls of a sheet named by a number that only counts (mitcad#7443).
mod counted;

pub(super) use counted::Numbering;

// The faces of components inserted with options (mitcad#7934).
mod parts;

use parts::{PartFaces, Places};

// A component with options kept as it last built, while it does not
// (mitcad#7978).
mod built;

pub use built::BuiltPart;

// What the joints left broken placed kept where it is (mitcad#7945).
mod held;

/// The role of a base feature's faces, `<feature>:import(<j>)`.
const IMPORT_ROLE: &str = "import";

/// What became of a face of a linked body read again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fate {
    /// Found under its own number, or nothing tells: the name stays.
    Same,
    /// Found under this number.
    Moved(u32),
    /// No face of the new body matches it.
    Gone,
}

/// A face of a linked body: its number, surface and points inside it, and
/// its names in the source design that tell it wherever it moves
/// (mitcad#3643, [`telling`]).
struct LinkedFace {
    number: u32,
    surface: SurfaceGeometry,
    points: Vec<Vec3>,
    names: Vec<String>,
}

/// A body of a linked base feature, read from its data.
struct LinkedBody<S> {
    uid: BodyUid,
    shape: S,
    faces: Vec<LinkedFace>,
    /// The number of its first face.
    first: u32,
    /// The body of the source design its faces' names are of (mitcad#3643);
    /// None when it records none, or not one name list per face.
    source: Option<String>,
    /// Its faces' numbers by each of their names.
    by_name: HashMap<String, Vec<u32>>,
    /// Those of the names that are only numbers (mitcad#7443, `counted.rs`).
    numbering: Numbering,
}

/// An item that a link read again leaves broken (mitcad#3643): one that
/// used a face of the linked bodies that is gone, as Update Link's preview
/// lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenByLink {
    /// `joint`, `as_built_joint`, `constraint`, `motion_link`, `feature`
    /// (any other feature), `annotation` (the model's) or
    /// `drawing_annotation`.
    pub kind: &'static str,
    /// The feature's or annotation's name; the drawing's for a drawing's
    /// annotation.
    pub name: String,
    /// The feature's uid (`F12`); none for a model annotation, the
    /// drawing's uid for a drawing's annotation.
    pub id: Option<String>,
    /// A drawing's annotation: its sheet's name, its number in the drawing
    /// and its type (`linear`, `diameter`, …).
    pub sheet: Option<String>,
    pub annotation: Option<u32>,
    pub annotation_type: Option<String>,
    /// What it uses may still be in the linked design, on another body than
    /// before that nothing tells for certain (mitcad#7366); false: it is
    /// gone from the design.
    pub owner_changed: bool,
}

/// What following the faces of the linked bodies did: a line for each
/// feature that uses a face that is gone, and the items left broken.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Followed {
    pub messages: Vec<String>,
    pub broken: Vec<BrokenByLink>,
    /// The features among them.
    pub left: Vec<FeatureUid>,
    /// Any reference has another name now, or what a joint left broken
    /// placed another placement of its own: the state is to be evaluated.
    pub renamed: bool,
}

impl Followed {
    /// What it left broken, in words: the lines of the features, and one for
    /// the annotations of the model and of each drawing's sheet, for the
    /// updates that answer with lines alone (mitcad#7934).
    pub(super) fn lines(self) -> Vec<String> {
        let mut lines = self.messages;
        for item in &self.broken {
            let line = match (item.kind, &item.sheet) {
                ("annotation", _) => format!(
                    "{}: geometry it uses is no longer on the updated component; it stays, marked \
                     as broken, until it is given other geometry",
                    item.name
                ),
                (_, Some(sheet)) => format!(
                    "{}: geometry that an annotation on {sheet} uses is no longer on the updated \
                     component; it stays, marked as broken, until it is given other geometry",
                    item.name
                ),
                _ => continue,
            };
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
        lines
    }
}

/// A linked base feature whose bodies changed: the component it is in,
/// its bodies before and after.
struct Changed<S> {
    component: ComponentUid,
    old: Vec<LinkedBody<S>>,
    new: Vec<LinkedBody<S>>,
}

/// How a face of the new body agrees with an old face on the same
/// surface: the points that lie on the other face, None when none could
/// be measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Agreement {
    number: u32,
    overlap: Option<usize>,
}

impl<K: Kernel> Document<K> {
    /// [`Document::follow_linked_faces_reported`] for an update that answers
    /// with lines alone (a library part's version, row or options,
    /// mitcad#7934): also those of the annotations it leaves broken
    /// ([`Followed::lines`]).
    pub(super) fn follow_updated_faces(
        &self,
        before: &DocState,
        after: &mut DocState,
    ) -> Result<Vec<String>, ModelError> {
        let followed = self.follow_linked_faces_reported(before, after)?;
        self.hold_left(after, &followed.left);
        Ok(followed.lines())
    }

    /// The references of `after` (the state with the linked designs read
    /// again) to the faces of the linked base features whose bodies
    /// changed since `before`, renamed to the faces they are now (see the
    /// module documentation); a line for each feature that uses a face the
    /// new bodies no longer have, and the items it leaves broken
    /// (mitcad#3643): the features, the model's annotations and the
    /// drawings' annotations whose references it marked as gone. The faces
    /// proposed for them are recorded on the new bodies. What the joints
    /// among them placed is the caller's to keep in place
    /// ([`Document::hold_left`]).
    pub(super) fn follow_linked_faces_reported(
        &self,
        before: &DocState,
        after: &mut DocState,
    ) -> Result<Followed, ModelError> {
        let changed = self.changed_linked_bodies(before, after);
        if changed.is_empty() {
            return Ok(Followed::default());
        }
        Self::follow_changed(&Following::new(self.kernel(), changed), after)
    }

    /// The references of `after` renamed as `following` tells.
    fn follow_changed(
        following: &Following<'_, K>,
        after: &mut DocState,
    ) -> Result<Followed, ModelError> {
        let drawn = drawing_markers(after, following);
        let mut messages = Vec::new();
        let mut broken = Vec::new();
        let mut left = Vec::new();
        for position in 0..after.features.len() {
            let entry = Arc::clone(&after.features[position]);
            // Base features name no faces (a join's or cut's participants
            // are bodies), and their B-rep data is not read through.
            if matches!(entry.def, FeatureDef::Base(_)) {
                continue;
            }
            following.gone.borrow_mut().clear();
            let def = edit_def(&entry.def, &mut |value| following.rename(value))?;
            let gone = std::mem::take(&mut *following.gone.borrow_mut());
            if !gone.is_empty() {
                left.push(entry.uid);
                broken.push(BrokenByLink {
                    kind: feature_kind(&entry.def),
                    name: entry.name.clone(),
                    id: Some(entry.uid.to_string()),
                    sheet: None,
                    annotation: None,
                    annotation_type: None,
                    owner_changed: gone.iter().any(|(_, why)| *why == Loss::Owner),
                });
            }
            for (feature, why) in gone {
                let component = following.changed[&feature].component;
                messages.push(why.message(&entry.name, &after.assembly.name(component)));
            }
            // (A name of a face that a part's options leave out stays.)
            let Some(def) = def else {
                continue;
            };
            after.features[position] = Arc::new(FeatureEntry {
                def,
                ..(*entry).clone()
            });
        }
        // The stores beside the timeline and the annotations' picks.
        for annotation in &mut after.annotations {
            let was = markers(&*annotation);
            change_picks(annotation, &|value| following.rename(value))?;
            if markers(&*annotation) + following.left_in(&*annotation) > was {
                broken.push(BrokenByLink {
                    kind: "annotation",
                    name: annotation.name.clone(),
                    id: None,
                    sheet: None,
                    annotation: None,
                    annotation_type: None,
                    owner_changed: following.unclear_in(&*annotation),
                });
            }
        }
        after.follow(&Follow::Renamed(&|value: &mut Value| {
            following.rename(value)
        }));
        for (item, count) in drawing_markers(after, following) {
            let was = drawn
                .iter()
                .find(|(other, _)| other.same_annotation(&item))
                .map_or(0, |(_, n)| *n);
            if count > was {
                broken.push(item);
            }
        }
        following.record_proposals(after);
        Ok(Followed {
            messages,
            broken,
            left,
            renamed: following.renamed.get(),
        })
    }

    /// Whether a linked design's bodies record no names of their faces in
    /// the design yet (mitcad#3643: a link saved before them): its next
    /// read of the unchanged file records them. A link shown by its
    /// envelope and a board's have none to record; nor has a design without
    /// bodies, while it has none (one linked with its sketches and
    /// construction geometry records them since mitcad#3800). Likewise
    /// where they do not record their threads yet (mitcad#6575), or not
    /// all that is read of them now (mitcad#6703).
    pub(super) fn link_lacks_face_names(&self, link: &ExternalLink) -> bool {
        if link.envelope.is_some() || link.board.is_some() {
            return false;
        }
        let features = std::iter::once(link.feature).chain(
            link.tree
                .iter()
                .flat_map(|tree| &tree.components)
                .filter(|c| !c.gone)
                .map(|c| c.feature),
        );
        features
            .filter_map(|uid| match self.state.entry(uid).map(|e| &e.def) {
                Some(FeatureDef::Base(base)) => Some(base),
                _ => None,
            })
            .any(|base| {
                base.bodies.iter().any(|b| {
                    !b.mesh
                        && b.source.as_ref().is_none_or(|source| {
                            source.threads.as_ref().is_none_or(|t| !t.is_current())
                        })
                })
            })
    }

    /// The reference(s) in `pick` (any JSON form: a drawing's pick, a
    /// joint's origin, a face's name) with each face that a link read
    /// again could not find (`<feature>:replaced(<feature>:import(<j>))`)
    /// replaced by the face proposed for it (mitcad#3643, Re-attach): the
    /// face at its place in the face order of the new body; None when no
    /// face of it is proposed.
    pub fn reattach_proposal(&self, pick: &Value) -> Option<Value> {
        let mut value = pick.clone();
        let state = &self.state;
        let propose = |text: &str| proposed_text(state, text);
        rename_value(&mut value, &propose).then_some(value)
    }

    /// Re-attach's Use Proposed on a feature (mitcad#3643): each face it
    /// uses that a link read again could not find, and for which a face was
    /// proposed, replaced by that face, everything else of it (its
    /// parameters, offsets, limits) as it was; one undo step, `Re-attach
    /// <name>`. Refused, with nothing changed, when no face of it is
    /// proposed.
    pub fn reattach_feature(&mut self, uid: FeatureUid) -> Result<(), ModelError> {
        let position = self.state.require(uid)?;
        let entry = Arc::clone(&self.state.features[position]);
        let state = &self.state;
        let propose = |text: &str| proposed_text(state, text);
        let Some(def) = edit_def(&entry.def, &mut |value| rename_value(value, &propose))? else {
            return Err(super::invalid(format!(
                "{} uses no geometry of a linked design that another was proposed for; pick it \
                 again in its panel",
                entry.name
            )));
        };
        let label = format!("Re-attach {}", entry.name);
        self.apply(|state| {
            state.features[position] = Arc::new(FeatureEntry {
                def,
                ..(*entry).clone()
            });
            Ok((label, ()))
        })
    }

    /// The linked base features (of a linked component, or of a component
    /// of a design linked with its components) whose bodies' data changed
    /// between `before` and `after`, each with its bodies before and after
    /// read; a feature with a mesh body, or whose data cannot be read, is
    /// left out (its names stay as they are).
    fn changed_linked_bodies(
        &self,
        before: &DocState,
        after: &DocState,
    ) -> BTreeMap<FeatureUid, Changed<K::Shape>> {
        let linked: BTreeSet<FeatureUid> = after
            .assembly
            .components
            .iter()
            .filter_map(|c| c.link.as_ref().map(|l| l.feature))
            .collect();
        let mut changed = BTreeMap::new();
        for entry in &after.features {
            let FeatureDef::Base(new) = &entry.def else {
                continue;
            };
            if !new.linked_tree && !linked.contains(&entry.uid) {
                continue;
            }
            let Some(FeatureDef::Base(old)) = before.entry(entry.uid).map(|e| &e.def) else {
                continue;
            };
            if same_data(old, new) || old.bodies.iter().chain(&new.bodies).any(|b| b.mesh) {
                continue;
            }
            let (Some(mut old_bodies), Some(mut new_bodies)) = (
                self.read_linked_bodies(entry.uid, old),
                self.read_linked_bodies(entry.uid, new),
            ) else {
                continue;
            };
            recognise_sheets(self.kernel(), &mut old_bodies, &mut new_bodies, None);
            changed.insert(
                entry.uid,
                Changed {
                    component: entry.component,
                    old: old_bodies,
                    new: new_bodies,
                },
            );
        }
        changed
    }

    /// A base feature's bodies read from their data, their faces numbered
    /// as its evaluation numbers them, each face with its surface and
    /// points inside it; None when a body cannot be read.
    fn read_linked_bodies(
        &self,
        feature: FeatureUid,
        base: &BaseDef,
    ) -> Option<Vec<LinkedBody<K::Shape>>> {
        let kernel = self.kernel();
        let mut bodies = Vec::with_capacity(base.bodies.len());
        let mut first_face = 0u32;
        for (i, body) in (0u32..).zip(&base.bodies) {
            if let Some(kept) = body.first_face {
                if kept < first_face {
                    return None;
                }
                first_face = kept;
            }
            let (shape, count) = kernel
                .import_brep(feature, body.brep.data()?, first_face)
                .ok()?;
            let first = first_face;
            first_face += count;
            let mut faces = linked_faces(kernel, feature, &shape);
            // Its faces' names in the source design (mitcad#3643), when it
            // records one list per face.
            let source = body
                .source
                .as_ref()
                .filter(|s| u32::try_from(s.faces.len()).ok() == Some(count));
            let mut by_name: HashMap<String, Vec<u32>> = HashMap::new();
            if let Some(source) = source {
                for face in &mut faces {
                    let Some(names) = face
                        .number
                        .checked_sub(first)
                        .and_then(|i| source.faces.get(i as usize))
                    else {
                        continue;
                    };
                    face.names = names.iter().filter(|n| telling(n)).cloned().collect();
                    for name in &face.names {
                        by_name.entry(name.clone()).or_default().push(face.number);
                    }
                }
            }
            bodies.push(LinkedBody {
                uid: base.body_uid(feature, i),
                shape,
                numbering: Numbering::of(&faces),
                faces,
                first,
                source: source.map(|s| s.body.clone()),
                by_name,
            });
        }
        Some(bodies)
    }
}

/// The same bodies' data with the same numbers.
fn same_data(old: &BaseDef, new: &BaseDef) -> bool {
    old.bodies.len() == new.bodies.len()
        && old
            .bodies
            .iter()
            .zip(&new.bodies)
            .all(|(a, b)| a.brep == b.brep && a.first_face == b.first_face && a.number == b.number)
}

/// The faces of a linked body with their surfaces and points inside them
/// ([`listed_faces`]).
fn linked_faces<K: Kernel>(kernel: &K, feature: FeatureUid, shape: &K::Shape) -> Vec<LinkedFace> {
    listed_faces(kernel, shape)
        .into_iter()
        .filter_map(|(names, surface, points)| {
            Some(LinkedFace {
                number: names.iter().find_map(|n| import_number(n, feature))?,
                surface,
                points,
                names: Vec::new(),
            })
        })
        .collect()
}

/// The faces of a shape in its face order, each with its names, its surface
/// (`Other` where the kernel cannot describe it) and points inside it (none
/// where it cannot give them).
fn listed_faces<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
) -> Vec<(Vec<String>, SurfaceGeometry, Vec<Vec3>)> {
    let surfaces: Vec<(Vec<String>, SurfaceGeometry)> = match kernel.face_geometries(shape) {
        Ok(faces) => faces,
        Err(_) => kernel
            .faces(shape)
            .unwrap_or_default()
            .into_iter()
            .map(|info| {
                let surface = info
                    .names
                    .first()
                    .and_then(|n| n.parse::<FaceName>().ok())
                    .and_then(|face| kernel.face_geometry(shape, &face).ok())
                    .unwrap_or(SurfaceGeometry::Other {
                        kind: info.surface.clone(),
                    });
                (info.names, surface)
            })
            .collect(),
    };
    let mut points: HashMap<String, Vec<Vec3>> = kernel
        .face_points(shape)
        .unwrap_or_default()
        .into_iter()
        .map(|f| (f.name, f.points))
        .collect();
    surfaces
        .into_iter()
        .map(|(names, surface)| {
            let points = names
                .first()
                .and_then(|n| points.remove(n))
                .unwrap_or_default();
            (names, surface, points)
        })
        .collect()
}

/// The faces of sheet metal bodies on the surfaces they are on
/// (mitcad#7366): a sheet feature rebuilds the sheet with the walls of its
/// holes and its sides stored as splines, which are the cylinders and
/// planes the cuts made. Both states of a body are read so when one of them
/// is a sheet, by its faces' names in the source design; the faces of other
/// bodies, and those on no such surface, stay as they are stored. `places`:
/// where the faces of the old and the new state are in their shapes' face
/// orders, for faces that are not numbered by them (`parts.rs`).
fn recognise_sheets<K: Kernel>(
    kernel: &K,
    old: &mut [LinkedBody<K::Shape>],
    new: &mut [LinkedBody<K::Shape>],
    places: Option<[&Places; 2]>,
) {
    let sheets: BTreeSet<BodyUid> = old
        .iter()
        .chain(new.iter())
        .filter(|body| {
            body.by_name
                .keys()
                .any(|name| crate::sheet::pick::parse_face(name).is_some())
        })
        .map(|body| body.uid)
        .collect();
    let before = old.len();
    for (at, body) in old.iter_mut().chain(new.iter_mut()).enumerate() {
        if !sheets.contains(&body.uid) {
            continue;
        }
        let place = |number: u32| match places {
            Some(both) => both[usize::from(at >= before)]
                .get(&(body.uid, number))
                .copied(),
            None => number.checked_sub(body.first).map(|i| i as usize),
        };
        // Each by its place in the list and in the shape's face order.
        let stored: Vec<(usize, usize)> = body
            .faces
            .iter()
            .enumerate()
            .filter(|(_, face)| !analytic(&face.surface))
            .filter_map(|(i, face)| Some((i, place(face.number)?)))
            .collect();
        if stored.is_empty() {
            continue;
        }
        let places: Vec<usize> = stored.iter().map(|(_, place)| *place).collect();
        let Ok(found) = kernel.recognised_face_geometries(&body.shape, &places) else {
            continue;
        };
        if found.len() != stored.len() {
            continue;
        }
        for ((i, _), surface) in stored.into_iter().zip(found) {
            if analytic(&surface) {
                body.faces[i].surface = surface;
            }
        }
    }
}

/// What a linked body records of where it comes from (mitcad#3643): `body`
/// in the source design and the names of the faces of `shape`, its shape
/// there, in its face order (none where the kernel cannot list them: the
/// record then names no face, and is not asked for again), with what it
/// records of its threads (mitcad#6575) by those names. A mesh body has no
/// face with a name: it records which body it is, for its design's mass
/// overrides (mitcad#8185).
pub(super) fn linked_source<K: Kernel>(
    kernel: &K,
    body: String,
    shape: &K::Shape,
    threads: &dyn Fn(&[Vec<String>]) -> super::LinkedThreads,
) -> Option<LinkedSource> {
    if kernel.body_kind(shape).ok() == Some(crate::exchange::BodyKind::Mesh) {
        return Some(LinkedSource {
            body,
            threads: Some(threads(&[])),
            ..LinkedSource::default()
        });
    }
    // The names alone: measuring every face's area too took most of the
    // time of reading a link of spline faces (mitcad#7297).
    let faces = crate::features::combine::face_names(kernel, shape);
    Some(LinkedSource {
        body,
        threads: Some(threads(&faces)),
        faces,
        proposed: BTreeSet::new(),
        // Filled where the shapes are read (mitcad#7242).
        made_at: None,
    })
}

/// The bodies of a linked design take what they record of where they come
/// from (mitcad#3643), one per body (nothing when there is not one per
/// body); a mesh body's names no face (mitcad#8185).
pub(super) fn give_sources(
    bodies: &mut [crate::features::BaseBody],
    sources: Vec<Option<LinkedSource>>,
) {
    if bodies.len() != sources.len() {
        return;
    }
    for (body, source) in bodies.iter_mut().zip(sources) {
        body.source = source;
    }
}

/// A name of a face in the source design that tells the face wherever it
/// moves (mitcad#3643): not one by its place in a base feature's face order
/// (a body read from a file there, or a design linked there), which another
/// face may take when the file changes, nor that of a face marked gone.
fn telling(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(&format!(":{IMPORT_ROLE}("))
        && !name.contains(&format!(":{REPLACED_ROLE}("))
}

/// Two surfaces of the same type (both planes, both cylinders, …; of a
/// type the kernel does not describe, the same one).
fn same_type(a: &SurfaceGeometry, b: &SurfaceGeometry) -> bool {
    match (a, b) {
        (SurfaceGeometry::Other { kind: x }, SurfaceGeometry::Other { kind: y }) => x == y,
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

/// The face of `new` that face `face` of `old` is by its names
/// (mitcad#3643): the one face that has a name only `face` has among the
/// faces of `old` and only it among those of `new`, on a surface of the
/// same type; None when the bodies record no names of the same body of the
/// source design, or the names do not tell (none of them left, or they
/// lead to several faces, or to a face of another type). A number that may
/// be another wall's now is no such name ([`found_by_number`]).
fn found_by_name<S>(old: &LinkedBody<S>, face: &LinkedFace, new: &LinkedBody<S>) -> Option<u32> {
    if old.source.is_none() || old.source != new.source {
        return None;
    }
    face_by(old, face, new, |name| !old.numbering.has(name))
}

/// The face of `new` that has the number that `face` of `old`, a sheet's
/// wall, is named by (mitcad#7443): `face` only where its place or the other
/// walls say so too.
fn found_by_number<S>(old: &LinkedBody<S>, face: &LinkedFace, new: &LinkedBody<S>) -> Option<u32> {
    old.numbering.kind(face)?;
    if old.source.is_none() || old.source != new.source {
        return None;
    }
    named_face(old, face, new)
}

/// [`found_by_name`] whichever bodies of the source design the two are.
fn named_face<S>(old: &LinkedBody<S>, face: &LinkedFace, new: &LinkedBody<S>) -> Option<u32> {
    face_by(old, face, new, |_| true)
}

/// [`named_face`] by those of its names that `tells` takes.
fn face_by<S>(
    old: &LinkedBody<S>,
    face: &LinkedFace,
    new: &LinkedBody<S>,
    tells: impl Fn(&str) -> bool,
) -> Option<u32> {
    let found: BTreeSet<u32> = face
        .names
        .iter()
        .filter(|name| tells(name))
        .filter(|name| old.by_name.get(*name).is_some_and(|n| n.len() == 1))
        .filter_map(|name| match new.by_name.get(name).map(Vec::as_slice) {
            Some([one]) => Some(*one),
            _ => None,
        })
        .collect();
    let mut found = found.into_iter();
    let (Some(k), None) = (found.next(), found.next()) else {
        return None;
    };
    let now = new.faces.iter().find(|f| f.number == k)?;
    same_type(&face.surface, &now.surface).then_some(k)
}

/// The faces of `new` that faces of `old` other than `face` are by their
/// names (mitcad#3643): never taken for `face` by their place. None where
/// the bodies record no names of the same body of the source design, and
/// none by a number that may be another wall's now (mitcad#7443).
fn claimed<S>(old: &LinkedBody<S>, face: &LinkedFace, new: &LinkedBody<S>) -> BTreeSet<u32> {
    if old.source.is_none() || old.source != new.source {
        return BTreeSet::new();
    }
    new.faces
        .iter()
        .filter(|now| {
            now.names.iter().any(|name| {
                let others = old
                    .by_name
                    .get(name)
                    .is_some_and(|numbers| numbers.iter().any(|n| *n != face.number));
                others && !old.numbering.has(name) && !new.numbering.has(name)
            })
        })
        .map(|now| now.number)
        .collect()
}

/// The face of `new` proposed for face `face` of `old` that was found
/// neither by its names nor by its geometry (mitcad#3643): the face at its
/// place in the face order when both bodies have as many faces, on a
/// surface of the same type, and not a face another old face is by its
/// names. Only a proposal: the reference stays broken until it is
/// confirmed.
fn proposal<S>(
    old: &LinkedBody<S>,
    face: &LinkedFace,
    new: &LinkedBody<S>,
    claimed: &BTreeSet<u32>,
) -> Option<u32> {
    if old.faces.len() != new.faces.len() {
        return None;
    }
    let k = new.first.checked_add(face.number.checked_sub(old.first)?)?;
    if claimed.contains(&k) {
        return None;
    }
    let now = new.faces.iter().find(|f| f.number == k)?;
    same_type(&face.surface, &now.surface).then_some(k)
}

/// What a feature that a link read again leaves broken is, as the preview
/// lists it (mitcad#3643).
fn feature_kind(def: &FeatureDef) -> &'static str {
    match def {
        FeatureDef::Joint(_) => "joint",
        FeatureDef::AsBuiltJoint(_) => "as_built_joint",
        FeatureDef::ConstraintSet(_) => "constraint",
        FeatureDef::MotionLink(_) => "motion_link",
        _ => "feature",
    }
}

/// How many faces marked gone a value names (its serde form).
fn markers<T: serde::Serialize>(value: &T) -> usize {
    let marker = format!(":{REPLACED_ROLE}(");
    serde_json::to_string(value).map_or(0, |text| text.matches(marker.as_str()).count())
}

/// The drawings' annotations on views, each with how many faces marked
/// gone its picks name.
fn drawing_markers<K: Kernel>(
    state: &DocState,
    following: &Following<'_, K>,
) -> Vec<(BrokenByLink, usize)> {
    let mut found = Vec::new();
    for drawing in &state.drawings {
        for sheet in &drawing.sheets {
            for annotation in sheet.views.iter().flat_map(|v| &v.annotations) {
                let annotation_type = serde_json::to_value(annotation.kind)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned));
                found.push((
                    BrokenByLink {
                        kind: "drawing_annotation",
                        name: drawing.name.clone(),
                        id: Some(drawing.uid.to_string()),
                        sheet: Some(sheet.name.clone()),
                        annotation: Some(annotation.id),
                        annotation_type,
                        owner_changed: following.unclear_in(&annotation.picks)
                            || following.unclear_in(&annotation.reference),
                    },
                    // Its reference edge too (mitcad#5429).
                    markers(&annotation.picks)
                        + markers(&annotation.reference)
                        + following.left_in(&annotation.picks)
                        + following.left_in(&annotation.reference),
                ));
            }
        }
    }
    found
}

impl BrokenByLink {
    /// The same drawing's annotation.
    fn same_annotation(&self, other: &Self) -> bool {
        self.id == other.id && self.annotation == other.annotation
    }
}

/// A reference's text with each face marked gone whose face is proposed
/// replaced by that face (see [`Document::reattach_proposal`]); None when
/// none is.
fn proposed_text(state: &DocState, text: &str) -> Option<String> {
    if !text.contains(&format!(":{REPLACED_ROLE}(")) {
        return None;
    }
    let renamed = match text.parse::<TopoName>().ok()? {
        TopoName::Face(face) => TopoName::Face(proposed_face(state, &face)?),
        TopoName::Edge(edge) => {
            let [a, b] = edge.faces();
            let (new_a, new_b) = (proposed_face(state, a), proposed_face(state, b));
            if new_a.is_none() && new_b.is_none() {
                return None;
            }
            let renamed = EdgeName::new(
                new_a.unwrap_or_else(|| a.clone()),
                new_b.unwrap_or_else(|| b.clone()),
            );
            TopoName::Edge(match edge.index {
                Some(k) => renamed.with_index(k),
                None => renamed,
            })
        }
        TopoName::Vertex(vertex) => {
            let faces: Vec<Option<FaceName>> = vertex
                .faces()
                .iter()
                .map(|f| proposed_face(state, f))
                .collect();
            if faces.iter().all(Option::is_none) {
                return None;
            }
            let renamed = VertexName::new(
                faces
                    .into_iter()
                    .zip(vertex.faces())
                    .map(|(new, old)| new.unwrap_or_else(|| old.clone())),
            )?;
            TopoName::Vertex(match vertex.index {
                Some(k) => renamed.with_index(k),
                None => renamed,
            })
        }
    };
    Some(renamed.to_string())
}

/// The face proposed for a face marked gone,
/// `<feature>:replaced(<feature>:import(<j>))` (its piece number kept),
/// when a body of the linked base feature proposes face `j`.
fn proposed_face(state: &DocState, face: &FaceName) -> Option<FaceName> {
    let Some(RoleKey::Face(inner)) = &face.key else {
        return None;
    };
    if face.role != REPLACED_ROLE || inner.role != IMPORT_ROLE || inner.feature != face.feature {
        return None;
    }
    let Some(RoleKey::Index(number)) = &inner.key else {
        return None;
    };
    let FeatureDef::Base(base) = &state.entry(face.feature)?.def else {
        return None;
    };
    let proposed = base
        .bodies
        .iter()
        .filter_map(|b| b.source.as_ref())
        .any(|s| s.proposed.contains(number));
    proposed.then(|| {
        let mut now = import_face(face.feature, *number);
        now.split = face.split.clone();
        now
    })
}

/// The number of `<feature>:import(<j>)`, a whole face of the feature.
fn import_number(text: &str, feature: FeatureUid) -> Option<u32> {
    let face = text.parse::<FaceName>().ok()?;
    match face.key {
        Some(RoleKey::Index(j))
            if face.feature == feature && face.role == IMPORT_ROLE && face.split.is_empty() =>
        {
            Some(j)
        }
        _ => None,
    }
}

/// Face `number` of a linked base feature.
fn import_face(feature: FeatureUid, number: u32) -> FaceName {
    FaceName::new(feature, IMPORT_ROLE, Some(RoleKey::Index(number)))
}

/// A surface the kernel describes (not `Other`).
fn analytic(surface: &SurfaceGeometry) -> bool {
    !matches!(surface, SurfaceGeometry::Other { .. })
}

/// Two faces that may be the same: on the same surface, or both on
/// surfaces of the same type the kernel does not describe.
fn comparable(a: &SurfaceGeometry, b: &SurfaceGeometry) -> bool {
    match (a, b) {
        (SurfaceGeometry::Other { kind: x }, SurfaceGeometry::Other { kind: y }) => x == y,
        (SurfaceGeometry::Other { .. }, _) | (_, SurfaceGeometry::Other { .. }) => false,
        _ => same_surface(a, b, false),
    }
}

/// What became of face `number` (on an `analytic` surface or not), from
/// how the faces of the new body on its surface agree with it:
///
/// - the face most of whose points agree (of those equally, the one of the
///   same number, else the lowest);
/// - where no points could be measured, on a surface the kernel
///   describes: the one face on it, or the face of the same number among
///   several; else gone (no face on that surface, or several and none of
///   the same number: nothing tells which);
/// - where points were measured and none agree: gone;
/// - nothing measured on a surface the kernel does not describe: the name
///   stays, as nothing tells.
fn choose(number: u32, analytic: bool, found: &[Agreement]) -> Fate {
    let to = |k: u32| {
        if k == number {
            Fate::Same
        } else {
            Fate::Moved(k)
        }
    };
    let best = found
        .iter()
        .filter_map(|a| {
            let overlap = a.overlap.filter(|n| *n > 0)?;
            Some((overlap, a.number == number, Reverse(a.number)))
        })
        .max();
    if let Some((_, _, Reverse(k))) = best {
        return to(k);
    }
    let unmeasured: Vec<u32> = found
        .iter()
        .filter(|a| a.overlap.is_none())
        .map(|a| a.number)
        .collect();
    let measured = found.iter().any(|a| a.overlap.is_some());
    match unmeasured.as_slice() {
        [one] if analytic => to(*one),
        several if several.contains(&number) && (analytic || measured) => Fate::Same,
        _ if analytic || measured => Fate::Gone,
        _ => Fate::Same,
    }
}

/// The references renamed: the linked base features that changed, and
/// what became of their faces, found once each when first named.
struct Following<'a, K: Kernel> {
    kernel: &'a K,
    changed: BTreeMap<FeatureUid, Changed<K::Shape>>,
    fates: RefCell<HashMap<(FeatureUid, u32), Fate>>,
    /// The features whose gone faces the reference being renamed named,
    /// each with what became of them.
    gone: RefCell<BTreeSet<(FeatureUid, Loss)>>,
    /// The faces proposed for gone ones (mitcad#3643): by feature, the
    /// place of the new body in its list and the face's number.
    proposed: RefCell<BTreeSet<(FeatureUid, usize, u32)>>,
    /// The old bodies whose ids no new body has (mitcad#7366, `owner.rs`),
    /// each with its feature and its place in `Changed::old`.
    replaced: BTreeMap<BodyUid, (FeatureUid, usize)>,
    /// Where the pick being renamed leads, for those bodies.
    scope: RefCell<Scope>,
    /// The bodies that the value being renamed names now for each of them.
    went: RefCell<BTreeMap<BodyUid, BTreeSet<BodyUid>>>,
    /// The one new body each of them became, when one did, found once.
    successors: RefCell<HashMap<BodyUid, Option<usize>>>,
    /// The edges of the bodies (true: of the new ones), listed once.
    edges: RefCell<HashMap<(bool, BodyUid), Rc<Edges>>>,
    /// The markers of the faces that may be on another body now.
    unclear: RefCell<BTreeSet<String>>,
    /// The faces of the components inserted with options, by the features
    /// that make them (mitcad#7934, `parts.rs`).
    parts: BTreeMap<FeatureUid, PartFaces>,
    /// The names of faces that a part's options leave out, which stay.
    left: RefCell<BTreeSet<String>>,
    /// Whether any reference was renamed.
    renamed: Cell<bool>,
}

impl<'a, K: Kernel> Following<'a, K> {
    fn new(kernel: &'a K, changed: BTreeMap<FeatureUid, Changed<K::Shape>>) -> Self {
        let mut replaced = BTreeMap::new();
        for (feature, bodies) in &changed {
            for (i, old) in bodies.old.iter().enumerate() {
                if !bodies.new.iter().any(|new| new.uid == old.uid) {
                    replaced.insert(old.uid, (*feature, i));
                }
            }
        }
        Self {
            kernel,
            changed,
            fates: RefCell::default(),
            gone: RefCell::default(),
            proposed: RefCell::default(),
            replaced,
            scope: RefCell::default(),
            went: RefCell::default(),
            successors: RefCell::default(),
            edges: RefCell::default(),
            unclear: RefCell::default(),
            parts: BTreeMap::new(),
            left: RefCell::default(),
            renamed: Cell::new(false),
        }
    }
}

impl<K: Kernel> Following<'_, K> {
    /// The new bodies record the faces proposed for gone ones
    /// (mitcad#3643, `LinkedSource::proposed`).
    fn record_proposals(&self, after: &mut DocState) {
        let proposed = self.proposed.borrow();
        for feature in proposed.iter().map(|(f, _, _)| *f).collect::<BTreeSet<_>>() {
            let Some(position) = after.features.iter().position(|e| e.uid == feature) else {
                continue;
            };
            let mut entry = (*after.features[position]).clone();
            let FeatureDef::Base(base) = &mut entry.def else {
                continue;
            };
            for (_, body, number) in proposed.iter().filter(|(f, _, _)| *f == feature) {
                if let Some(source) = base.bodies.get_mut(*body).and_then(|b| b.source.as_mut()) {
                    source.proposed.insert(*number);
                }
            }
            after.features[position] = Arc::new(entry);
        }
    }

    /// What became of face `number` of `feature`.
    fn fate(&self, feature: FeatureUid, number: u32) -> Fate {
        if let Some(fate) = self.fates.borrow().get(&(feature, number)) {
            return *fate;
        }
        let fate = self
            .changed
            .get(&feature)
            .map_or(Fate::Same, |changed| self.find(feature, changed, number));
        self.fates.borrow_mut().insert((feature, number), fate);
        fate
    }

    /// Face `number` of the old bodies found among the faces of the new
    /// body of the same id: on its surface, else a hole followed where it
    /// moved (`moved.rs`, mitcad#3600).
    fn find(&self, feature: FeatureUid, changed: &Changed<K::Shape>, number: u32) -> Fate {
        match self.on_surface(feature, changed, number) {
            Fate::Gone => self.find_moved(feature, changed, number),
            fate => fate,
        }
    }

    /// Face `number` of the old bodies found among the faces of the new
    /// body of the same id on its surface.
    fn on_surface(&self, feature: FeatureUid, changed: &Changed<K::Shape>, number: u32) -> Fate {
        let Some((old_body, old)) = changed.old.iter().find_map(|body| {
            body.faces
                .iter()
                .find(|f| f.number == number)
                .map(|face| (body, face))
        }) else {
            // Not a face of the old bodies: it named nothing before either.
            return Fate::Same;
        };
        let Some((new_index, new_body)) = changed
            .new
            .iter()
            .enumerate()
            .find(|(_, b)| b.uid == old_body.uid)
        else {
            return Fate::Gone;
        };
        let to = |k: u32| {
            if k == number {
                Fate::Same
            } else {
                Fate::Moved(k)
            }
        };
        // One design in other options has the face by its own name
        // (mitcad#7934).
        if self.keeps_name(feature, old_body, old, new_body) {
            return Fate::Same;
        }
        // By its names in the source design first (mitcad#3643).
        if let Some(k) = found_by_name(old_body, old, new_body) {
            return to(k);
        }
        // A number only where its place, or the walls beside it, agree
        // (mitcad#7443).
        let by_number = found_by_number(old_body, old, new_body);
        // By its geometry, never as a face another old face is by its
        // names.
        let claimed = claimed(old_body, old, new_body);
        let old_name = self.face_name(feature, number);
        let found: Vec<Agreement> = new_body
            .faces
            .iter()
            .filter(|face| !claimed.contains(&face.number))
            .filter(|face| comparable(&old.surface, &face.surface))
            .map(|face| Agreement {
                number: face.number,
                overlap: self.overlap(
                    (&old_body.shape, &old_name, &old.points),
                    (
                        &new_body.shape,
                        &self.face_name(feature, face.number),
                        &face.points,
                    ),
                ),
            })
            .collect();
        let there = |k: &u32| {
            found
                .iter()
                .any(|a| a.number == *k && a.overlap.is_some_and(|on| on > 0))
        };
        if let Some(k) = by_number.filter(there) {
            return to(k);
        }
        let fate = choose(number, analytic(&old.surface), &found);
        if fate == Fate::Gone
            && let Some(k) = by_number
            && let Some(now) = new_body.faces.iter().find(|f| f.number == k)
            && self.number_tells(old_body, old, new_body, now)
        {
            return to(k);
        }
        if fate == Fate::Gone
            && !self.parts.contains_key(&feature)
            && let Some(k) = proposal(old_body, old, new_body, &claimed)
            && !self.is_neighbour(old_body, number, new_body, k)
        {
            self.proposed.borrow_mut().insert((feature, new_index, k));
        }
        fate
    }

    /// The points of each face that lie on the other one, within the
    /// tolerance; None when no distance could be measured.
    fn overlap(
        &self,
        (a_shape, a_face, a_points): (&K::Shape, &FaceName, &[Vec3]),
        (b_shape, b_face, b_points): (&K::Shape, &FaceName, &[Vec3]),
    ) -> Option<usize> {
        let mut measured = false;
        let mut on = 0;
        let pairs = [(a_points, b_shape, b_face), (b_points, a_shape, a_face)];
        for (points, shape, face) in pairs {
            for point in points {
                if let Ok(nearest) = self.kernel.face_point_normal(shape, face, *point) {
                    measured = true;
                    if distance(nearest.point, *point) <= TOLERANCE {
                        on += 1;
                    }
                }
            }
        }
        measured.then_some(on)
    }

    /// A reference's text renamed; None when it stays.
    fn rename_text(&self, text: &str) -> Option<String> {
        if !text.contains(":import(") && (self.parts.is_empty() || !text.contains(":part(")) {
            return None;
        }
        let renamed = match text.parse::<TopoName>().ok()? {
            TopoName::Face(face) => TopoName::Face(self.face(&face)?),
            TopoName::Edge(edge) => TopoName::Edge(self.edge(&edge)?),
            TopoName::Vertex(vertex) => TopoName::Vertex(self.vertex(&vertex)?),
        };
        self.renamed.set(true);
        Some(renamed.to_string())
    }

    /// A face's name renamed, or the faces inside it (a face named after
    /// an edge or a face); None when it stays. A derived part's face that is
    /// not followed (`parts.rs`) and a face marked earlier name ids of
    /// elsewhere and stay.
    fn face(&self, face: &FaceName) -> Option<FaceName> {
        if let Some(part) = self.parts.get(&face.feature)
            && let Some(named) = part.named(face)
        {
            return self.part_face(part, face, named);
        }
        if self
            .parts
            .get(&face.feature)
            .is_some_and(|part| part.untold(face))
        {
            return Some(self.mark(face, Loss::Untold));
        }
        if face.role == IMPORT_ROLE
            && let Some(RoleKey::Index(number)) = &face.key
            && self.changed.contains_key(&face.feature)
        {
            let (fate, why) = self.fate_in_pick(face.feature, *number);
            return match fate {
                Fate::Same => None,
                Fate::Moved(k) => Some(FaceName {
                    key: Some(RoleKey::Index(k)),
                    ..face.clone()
                }),
                Fate::Gone => Some(self.mark(face, why)),
            };
        }
        let key = match &face.key {
            Some(RoleKey::Face(_)) if face.role == "part" || face.role == REPLACED_ROLE => {
                return None;
            }
            Some(RoleKey::Face(inner)) => RoleKey::Face(Box::new(self.face(inner)?)),
            Some(RoleKey::Edge(edge)) => RoleKey::Edge(Box::new(self.edge(edge)?)),
            Some(RoleKey::Vertex(vertex)) => RoleKey::Vertex(Box::new(self.vertex(vertex)?)),
            _ => return None,
        };
        Some(FaceName {
            key: Some(key),
            ..face.clone()
        })
    }

    /// The name of a face that is gone: one that no face has.
    fn mark(&self, face: &FaceName, why: Loss) -> FaceName {
        self.gone.borrow_mut().insert((face.feature, why));
        let mut whole = face.clone();
        whole.split.clear();
        let mut marker = FaceName::replaced(face.feature, whole);
        if why == Loss::Owner {
            self.unclear.borrow_mut().insert(marker.to_string());
        }
        marker.split = face.split.clone();
        marker
    }

    fn edge(&self, edge: &EdgeName) -> Option<EdgeName> {
        let [a, b] = edge.faces();
        let (new_a, new_b) = (self.face(a), self.face(b));
        if new_a.is_none() && new_b.is_none() {
            return None;
        }
        let renamed = EdgeName::new(
            new_a.unwrap_or_else(|| a.clone()),
            new_b.unwrap_or_else(|| b.clone()),
        );
        Some(match edge.index {
            Some(k) => renamed.with_index(k),
            None => renamed,
        })
    }

    fn vertex(&self, vertex: &VertexName) -> Option<VertexName> {
        let faces: Vec<Option<FaceName>> = vertex.faces().iter().map(|f| self.face(f)).collect();
        if faces.iter().all(Option::is_none) {
            return None;
        }
        let renamed = VertexName::new(
            faces
                .into_iter()
                .zip(vertex.faces())
                .map(|(new, old)| new.unwrap_or_else(|| old.clone())),
        )?;
        Some(match vertex.index {
            Some(k) => renamed.with_index(k),
            None => renamed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agree(number: u32, overlap: Option<usize>) -> Agreement {
        Agreement { number, overlap }
    }

    #[test]
    fn a_face_goes_where_most_of_its_points_agree() {
        // Its own number agrees, and another face of the same plane does
        // not: it stays.
        assert_eq!(
            choose(4, true, &[agree(4, Some(18)), agree(9, Some(0))]),
            Fate::Same
        );
        // Renumbered: the face where its points lie now.
        assert_eq!(
            choose(4, true, &[agree(4, Some(0)), agree(11, Some(18))]),
            Fate::Moved(11)
        );
        // Changed but kept (grown): fewer points agree, still the one.
        assert_eq!(
            choose(4, true, &[agree(2, Some(0)), agree(12, Some(7))]),
            Fate::Moved(12)
        );
        // Most points win over the same number.
        assert_eq!(
            choose(4, true, &[agree(4, Some(3)), agree(12, Some(9))]),
            Fate::Moved(12)
        );
        // Equally many: the same number, else the lowest.
        assert_eq!(
            choose(4, true, &[agree(12, Some(9)), agree(4, Some(9))]),
            Fate::Same
        );
        assert_eq!(
            choose(4, true, &[agree(12, Some(9)), agree(7, Some(9))]),
            Fate::Moved(7)
        );
    }

    #[test]
    fn without_points_the_surface_tells_when_it_can() {
        // The one face on its surface.
        assert_eq!(choose(4, true, &[agree(13, None)]), Fate::Moved(13));
        // Several, one of the same number.
        assert_eq!(
            choose(4, true, &[agree(13, None), agree(4, None)]),
            Fate::Same
        );
        // Several, none of the same number: nothing tells which.
        assert_eq!(
            choose(4, true, &[agree(13, None), agree(14, None)]),
            Fate::Gone
        );
        // Nothing described, nothing measured: the name stays.
        assert_eq!(
            choose(4, false, &[agree(13, None), agree(4, None)]),
            Fate::Same
        );
        assert_eq!(choose(4, false, &[]), Fate::Same);
    }

    /// Renames by fixed fates, without a kernel's bodies.
    fn renamed(text: &str, fates: &[(u32, Fate)]) -> (Option<String>, bool) {
        let kernel = crate::testing::MockKernel::default();
        let feature = FeatureUid(3);
        let following = Following::new(
            &kernel,
            BTreeMap::from([(
                feature,
                Changed {
                    component: ComponentUid(1),
                    old: Vec::new(),
                    new: Vec::new(),
                },
            )]),
        );
        following
            .fates
            .borrow_mut()
            .extend(fates.iter().map(|(n, f)| ((feature, *n), *f)));
        let text = following.rename_text(text);
        let gone = !following.gone.borrow().is_empty();
        (text, gone)
    }

    #[test]
    fn references_follow_their_faces_also_inside_edges_vertices_and_other_names() {
        let fates = [
            (1, Fate::Same),
            (2, Fate::Moved(7)),
            (4, Fate::Moved(12)),
            (5, Fate::Gone),
        ];
        assert_eq!(renamed("F3:import(1)", &fates), (None, false));
        assert_eq!(
            renamed("F3:import(4)", &fates),
            (Some("F3:import(12)".to_owned()), false)
        );
        // A piece of a split face keeps its piece number.
        assert_eq!(
            renamed("F3:import(4)#1", &fates),
            (Some("F3:import(12)#1".to_owned()), false)
        );
        let edge: EdgeName = "E{F3:import(1)|F3:import(2)}".parse().unwrap();
        let expected = EdgeName::new(
            "F3:import(1)".parse().unwrap(),
            "F3:import(7)".parse().unwrap(),
        );
        assert_eq!(
            renamed(&edge.to_string(), &fates),
            (Some(expected.to_string()), false)
        );
        let vertex = "V{F3:import(1)|F3:import(2)|F3:import(4)}";
        let expected = VertexName::new(
            ["F3:import(1)", "F3:import(7)", "F3:import(12)"].map(|f| f.parse().unwrap()),
        )
        .unwrap();
        assert_eq!(renamed(vertex, &fates), (Some(expected.to_string()), false));
        // A face named after a face of the linked body (a derived copy's).
        assert_eq!(
            renamed("F20:inst1(F3:import(4))", &fates),
            (Some("F20:inst1(F3:import(12))".to_owned()), false)
        );
        // Another feature's faces and body ids stay.
        assert_eq!(renamed("F8:import(4)", &fates), (None, false));
        assert_eq!(renamed("F3.b0", &fates), (None, false));
    }

    // By the faces' names in the source design (mitcad#3643).

    type Shape = crate::testing::MockShape;

    fn plane(x: f64) -> SurfaceGeometry {
        SurfaceGeometry::Plane {
            origin: [x, 0.0, 0.0],
            normal: [1.0, 0.0, 0.0],
        }
    }

    fn hole(x: f64, radius: f64) -> SurfaceGeometry {
        SurfaceGeometry::Cylinder {
            origin: [x, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius,
        }
    }

    fn face(number: u32, surface: SurfaceGeometry, names: &[&str]) -> LinkedFace {
        LinkedFace {
            number,
            surface,
            // No points: nothing is measured, so only the names and the
            // surfaces tell.
            points: Vec::new(),
            names: names.iter().map(|n| (*n).to_owned()).collect(),
        }
    }

    /// A body of feature F3 (body 0), its faces' names of `source`.
    fn body(source: Option<&str>, first: u32, faces: Vec<LinkedFace>) -> LinkedBody<Shape> {
        let mut by_name: HashMap<String, Vec<u32>> = HashMap::new();
        for face in &faces {
            for name in &face.names {
                by_name.entry(name.clone()).or_default().push(face.number);
            }
        }
        LinkedBody {
            uid: BodyUid::new(FeatureUid(3), 0),
            shape: crate::testing::MockShape {
                history: String::new(),
                faces: Vec::new(),
                edges: Vec::new(),
                bounds: None,
                parts: Vec::new(),
                prisms: Vec::new(),
            },
            numbering: Numbering::of(&faces),
            faces,
            first,
            source: source.map(str::to_owned),
            by_name,
        }
    }

    /// What became of face `number` of the old body, and the faces
    /// proposed.
    fn fate_of(
        old: LinkedBody<Shape>,
        new: LinkedBody<Shape>,
        number: u32,
    ) -> (Fate, Vec<(usize, u32)>) {
        let kernel = crate::testing::MockKernel::default();
        let feature = FeatureUid(3);
        let changed = Changed {
            component: ComponentUid(1),
            old: vec![old],
            new: vec![new],
        };
        let following = Following::new(&kernel, BTreeMap::new());
        let fate = following.find(feature, &changed, number);
        let proposed = following
            .proposed
            .borrow()
            .iter()
            .map(|(_, body, k)| (*body, *k))
            .collect();
        (fate, proposed)
    }

    /// The board of the report: two sides, two holes, the top.
    fn board(
        width: f64,
        holes: [f64; 2],
        order: [u32; 5],
        source: Option<&str>,
    ) -> LinkedBody<Shape> {
        body(
            source,
            0,
            vec![
                face(order[0], plane(0.0), &["F2:side(c1[c4,c2])"]),
                face(order[1], plane(width), &["F2:side(c3[c2,c4])"]),
                face(order[2], hole(holes[0], 6.35), &["F5:side(c1)"]),
                face(order[3], hole(holes[1], 6.35), &["F5:side(c2)"]),
                face(order[4], plane(-50.0), &["F2:end(r{c1})"]),
            ],
        )
    }

    #[test]
    fn a_face_a_dimension_moved_is_found_by_its_names() {
        let source = Some("F2.b0");
        let old = || board(139.7, [50.0, 330.0], [0, 1, 2, 3, 4], source);
        // The side moved by a width change, the holes moved: no face is on
        // its old surface, each is still found under its own number.
        let new = board(152.4, [60.0, 320.0], [0, 1, 2, 3, 4], source);
        for number in 0..5 {
            assert_eq!(fate_of(old(), new_like(&new), number).0, Fate::Same);
        }
        // Listed in another order too: each goes where its names are.
        let reordered = board(152.4, [60.0, 320.0], [4, 3, 1, 0, 2], source);
        assert_eq!(fate_of(old(), new_like(&reordered), 1).0, Fate::Moved(3));
        assert_eq!(fate_of(old(), new_like(&reordered), 2).0, Fate::Moved(1));
        assert_eq!(fate_of(old(), new_like(&reordered), 3).0, Fate::Moved(0));
    }

    /// A copy of a test body (a mock shape and plain data).
    fn new_like(b: &LinkedBody<Shape>) -> LinkedBody<Shape> {
        body(
            b.source.as_deref(),
            b.first,
            b.faces
                .iter()
                .map(|f| LinkedFace {
                    number: f.number,
                    surface: f.surface.clone(),
                    points: Vec::new(),
                    names: f.names.clone(),
                })
                .collect(),
        )
    }

    #[test]
    fn names_tell_only_of_the_same_source_body_and_surface_type() {
        let old = || board(139.7, [50.0, 330.0], [0, 1, 2, 3, 4], Some("O2/F2.b0"));
        // Another placement of the body in the source: its names are not
        // this body's; by geometry the moved side is gone.
        let other = board(152.4, [60.0, 320.0], [0, 1, 2, 3, 4], Some("O3/F2.b0"));
        assert_eq!(fate_of(old(), other, 1).0, Fate::Gone);
        // A body that records no names (a link saved before them): by
        // geometry as before.
        let unnamed = board(152.4, [60.0, 320.0], [0, 1, 2, 3, 4], None);
        assert_eq!(fate_of(old(), unnamed, 1).0, Fate::Gone);
        // The name now on a face of another type: not taken by its name.
        let mut turned = board(152.4, [60.0, 320.0], [0, 1, 2, 3, 4], Some("O2/F2.b0"));
        turned.faces[1].surface = hole(152.4, 3.0);
        assert_eq!(fate_of(old(), turned, 1).0, Fate::Gone);
        // A name two faces have tells neither.
        let mut twice = board(152.4, [60.0, 320.0], [0, 1, 2, 3, 4], Some("O2/F2.b0"));
        twice.faces[0].names = vec!["F2:side(c3[c2,c4])".to_owned()];
        let twice = new_like(&twice);
        assert_eq!(fate_of(old(), twice, 1).0, Fate::Gone);
    }

    #[test]
    fn a_face_that_is_gone_is_not_taken_for_its_neighbour() {
        let source = Some("F2.b0");
        // Face 5 goes; face 6, by its names, is now listed as face 5, on
        // the plane where face 5 was.
        let old = || {
            body(
                source,
                0,
                vec![
                    face(5, plane(5.0), &["F3:side(c3)"]),
                    face(6, plane(6.0), &["F3:side(c4)"]),
                ],
            )
        };
        let new = || body(source, 0, vec![face(5, plane(5.0), &["F3:side(c4)"])]);
        assert_eq!(fate_of(old(), new(), 5), (Fate::Gone, Vec::new()));
        assert_eq!(fate_of(old(), new(), 6).0, Fate::Moved(5));
        // Without names the face on its plane is taken, as before.
        let bare = |b: LinkedBody<Shape>| {
            let faces = b
                .faces
                .into_iter()
                .map(|f| face(f.number, f.surface, &[]))
                .collect();
            body(None, 0, faces)
        };
        assert_eq!(fate_of(bare(old()), bare(new()), 5).0, Fate::Same);
    }

    #[test]
    fn a_face_found_by_neither_is_proposed_at_its_place_only() {
        // A body without names (as from a file read there): the moved
        // hole is gone, the face at its place is a round face of a body
        // with as many faces: proposed, not taken.
        let old = body(
            None,
            10,
            vec![face(10, plane(0.0), &[]), face(11, hole(5.0, 2.0), &[])],
        );
        let new = body(
            None,
            12,
            vec![face(12, plane(0.0), &[]), face(13, hole(9.0, 2.0), &[])],
        );
        assert_eq!(fate_of(old, new, 11), (Fate::Gone, vec![(0, 13)]));
        // Another number of faces, or another surface type there: none.
        let old = || {
            body(
                None,
                0,
                vec![face(0, plane(0.0), &[]), face(1, hole(5.0, 2.0), &[])],
            )
        };
        let more = body(
            None,
            0,
            vec![
                face(0, plane(0.0), &[]),
                face(1, hole(9.0, 2.0), &[]),
                face(2, plane(3.0), &[]),
            ],
        );
        assert_eq!(fate_of(old(), more, 1), (Fate::Gone, Vec::new()));
        let flat = body(
            None,
            0,
            vec![face(0, plane(0.0), &[]), face(1, plane(9.0), &[])],
        );
        assert_eq!(fate_of(old(), flat, 1), (Fate::Gone, Vec::new()));
    }

    #[test]
    fn names_by_place_in_a_face_order_do_not_tell() {
        assert!(telling("F2:side(c1[c4,c2])"));
        assert!(telling("F20:inst1(F2:side(c1))"));
        // A body read from a file in the source design, or linked there.
        assert!(!telling("F1:import(3)"));
        assert!(!telling("F20:inst1(F1:import(3))"));
        assert!(!telling("F1:replaced(F1:import(3))"));
        assert!(!telling(""));
    }

    // The names of a linked body's faces read alone (mitcad#7297).

    use crate::testing::{MockKernel, MockShape};

    /// A mock kernel that lists the second face of an imported body with
    /// another name too and the third without a name.
    fn listing() -> MockKernel {
        let kernel = MockKernel::default();
        kernel
            .face_aliases
            .lock()
            .unwrap()
            .insert("F0:import(1)".to_owned(), vec!["F2:side0".to_owned()]);
        kernel
            .unnamed_faces
            .borrow_mut()
            .insert("F0:import(2)".to_owned());
        kernel
    }

    /// The names [`listing`] gives a body of four faces, one list per face.
    fn four_faces() -> Vec<Vec<String>> {
        [
            &["F0:import(0)"][..],
            &["F0:import(1)", "F2:side0"],
            &[],
            &["F0:import(3)"],
        ]
        .iter()
        .map(|names| names.iter().map(|n| (*n).to_owned()).collect())
        .collect()
    }

    /// What [`linked_source`] records of a body, the names its threads were
    /// recorded by, and which calls read its faces, how often.
    type Recorded = (
        Option<LinkedSource>,
        Vec<Vec<Vec<String>>>,
        Vec<(&'static str, usize)>,
    );

    fn recorded(kernel: &MockKernel, history: &str) -> Recorded {
        let shape = MockShape::imported(history, 4);
        let asked = RefCell::new(Vec::new());
        let source = linked_source(kernel, "O1/F2.b0".to_owned(), &shape, &|names| {
            asked.borrow_mut().push(names.to_vec());
            crate::LinkedThreads::default()
        });
        let reads = kernel.face_reads.lock().unwrap();
        let reads = reads.iter().map(|(read, n)| (*read, *n)).collect();
        (source, asked.into_inner(), reads)
    }

    #[test]
    fn a_linked_bodys_face_names_are_read_without_measuring_a_face() {
        let kernel = listing();
        kernel.names_faces.set(true);
        // Surfaces are there to be read, and are not.
        kernel.lists_geometry.set(true);
        let (source, threads, reads) = recorded(&kernel, "box");
        let source = source.unwrap();
        assert_eq!(source.body, "O1/F2.b0");
        assert_eq!(source.faces, four_faces());
        assert_eq!(threads, [four_faces()]);
        assert_eq!(reads, [("face_name_lists", 1)]);
    }

    #[test]
    fn a_kernel_that_does_not_read_names_alone_gives_the_same_record() {
        // Without the call.
        let kernel = listing();
        kernel.lists_geometry.set(true);
        let (source, threads, reads) = recorded(&kernel, "box");
        assert_eq!(source.unwrap().faces, four_faces());
        assert_eq!(threads, [four_faces()]);
        assert_eq!(reads, [("faces", 1)]);
        // The call fails.
        let kernel = listing();
        kernel.names_faces.set(true);
        kernel.fail.borrow_mut().insert("face_name_lists");
        let (source, threads, reads) = recorded(&kernel, "box");
        assert_eq!(source.unwrap().faces, four_faces());
        assert_eq!(threads, [four_faces()]);
        assert_eq!(reads, [("face_name_lists", 1), ("faces", 1)]);
    }

    #[test]
    fn a_body_whose_faces_no_read_lists_is_recorded_without_them() {
        let kernel = listing();
        kernel.names_faces.set(true);
        kernel
            .fail
            .borrow_mut()
            .extend(["face_name_lists", "faces"]);
        let (source, threads, reads) = recorded(&kernel, "box");
        let source = source.unwrap();
        assert_eq!(source.body, "O1/F2.b0");
        assert!(source.faces.is_empty(), "{source:?}");
        assert!(source.threads.is_some());
        assert_eq!(threads, [Vec::<Vec<String>>::new()]);
        assert_eq!(reads, [("face_name_lists", 1), ("faces", 1)]);
    }

    #[test]
    fn a_mesh_body_records_which_it_is_and_no_face_of_it_is_read() {
        let kernel = listing();
        kernel.names_faces.set(true);
        let (source, threads, reads) = recorded(&kernel, "mesh");
        let source = source.unwrap();
        assert_eq!(source.body, "O1/F2.b0");
        assert!(source.faces.is_empty(), "{source:?}");
        assert_eq!(threads, [Vec::<Vec<String>>::new()]);
        assert!(reads.is_empty(), "{reads:?}");
    }
}
