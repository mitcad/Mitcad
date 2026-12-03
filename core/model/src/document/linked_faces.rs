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

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use serde_json::Value;

use super::follow_paths::Follow;
use super::replace_component::{TOLERANCE, same_surface};
use super::save_component::{edit_def, rename_picks, rename_value};
use super::{DocState, Document, ModelError};
use crate::datum::{SurfaceGeometry, Vec3};
use crate::features::{BaseDef, FeatureDef, FeatureEntry};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::topo::{EdgeName, FaceName, REPLACED_ROLE, RoleKey, TopoName, VertexName};
use mitcad_vec3::distance;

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

/// A face of a linked body: its number, surface and points inside it.
struct LinkedFace {
    number: u32,
    surface: SurfaceGeometry,
    points: Vec<Vec3>,
}

/// A body of a linked base feature, read from its data.
struct LinkedBody<S> {
    uid: BodyUid,
    shape: S,
    faces: Vec<LinkedFace>,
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
    /// The references of `after` (the state with the linked designs read
    /// again) to the faces of the linked base features whose bodies
    /// changed since `before`, renamed to the faces they are now (see the
    /// module documentation); a line for each feature that uses a face the
    /// new bodies no longer have.
    pub(super) fn follow_linked_faces(
        &self,
        before: &DocState,
        after: &mut DocState,
    ) -> Result<Vec<String>, ModelError> {
        let changed = self.changed_linked_bodies(before, after);
        if changed.is_empty() {
            return Ok(Vec::new());
        }
        let following = Following {
            kernel: self.kernel(),
            changed,
            fates: RefCell::default(),
            gone: RefCell::default(),
        };
        let rename = |text: &str| following.rename_text(text);
        let mut messages = Vec::new();
        for position in 0..after.features.len() {
            let entry = Arc::clone(&after.features[position]);
            // Base features name no faces (a join's or cut's participants
            // are bodies), and their B-rep data is not read through.
            if matches!(entry.def, FeatureDef::Base(_)) {
                continue;
            }
            following.gone.borrow_mut().clear();
            let Some(def) = edit_def(&entry.def, &mut |value| Ok(rename_value(value, &rename)))?
            else {
                continue;
            };
            let gone = std::mem::take(&mut *following.gone.borrow_mut());
            for feature in gone {
                let component = following.changed[&feature].component;
                messages.push(format!(
                    "{}: a face it uses on {} is no longer in the linked design; it stays, marked \
                     as broken, until it is given another face",
                    entry.name,
                    after.assembly.name(component)
                ));
            }
            after.features[position] = Arc::new(FeatureEntry {
                def,
                ..(*entry).clone()
            });
        }
        // The stores beside the timeline and the annotations' picks.
        for annotation in &mut after.annotations {
            rename_picks(annotation, &rename)?;
        }
        after.follow(&Follow::Renamed(&|value: &mut Value| {
            rename_value(value, &rename)
        }));
        Ok(messages)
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
            let (Some(old_bodies), Some(new_bodies)) = (
                self.read_linked_bodies(entry.uid, old),
                self.read_linked_bodies(entry.uid, new),
            ) else {
                continue;
            };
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
            first_face += count;
            let faces = linked_faces(kernel, feature, &shape);
            bodies.push(LinkedBody {
                uid: base.body_uid(feature, i),
                shape,
                faces,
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

/// The faces of a linked body with their surfaces (`Other` where the
/// kernel cannot describe one) and points inside them (none where it
/// cannot give them).
fn linked_faces<K: Kernel>(kernel: &K, feature: FeatureUid, shape: &K::Shape) -> Vec<LinkedFace> {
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
        .filter_map(|(names, surface)| {
            let number = names.iter().find_map(|n| import_number(n, feature))?;
            let points = names
                .first()
                .and_then(|n| points.remove(n))
                .unwrap_or_default();
            Some(LinkedFace {
                number,
                surface,
                points,
            })
        })
        .collect()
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
    /// The features whose gone faces the reference being renamed named.
    gone: RefCell<BTreeSet<FeatureUid>>,
}

impl<K: Kernel> Following<'_, K> {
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
    /// body of the same id.
    fn find(&self, feature: FeatureUid, changed: &Changed<K::Shape>, number: u32) -> Fate {
        let Some((old_body, old)) = changed.old.iter().find_map(|body| {
            body.faces
                .iter()
                .find(|f| f.number == number)
                .map(|face| (body, face))
        }) else {
            // Not a face of the old bodies: it named nothing before either.
            return Fate::Same;
        };
        let Some(new_body) = changed.new.iter().find(|b| b.uid == old_body.uid) else {
            return Fate::Gone;
        };
        let old_name = import_face(feature, number);
        let found: Vec<Agreement> = new_body
            .faces
            .iter()
            .filter(|face| comparable(&old.surface, &face.surface))
            .map(|face| Agreement {
                number: face.number,
                overlap: self.overlap(
                    (&old_body.shape, &old_name, &old.points),
                    (
                        &new_body.shape,
                        &import_face(feature, face.number),
                        &face.points,
                    ),
                ),
            })
            .collect();
        choose(number, analytic(&old.surface), &found)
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
        if !text.contains(":import(") {
            return None;
        }
        let renamed = match text.parse::<TopoName>().ok()? {
            TopoName::Face(face) => TopoName::Face(self.face(&face)?),
            TopoName::Edge(edge) => TopoName::Edge(self.edge(&edge)?),
            TopoName::Vertex(vertex) => TopoName::Vertex(self.vertex(&vertex)?),
        };
        Some(renamed.to_string())
    }

    /// A face's name renamed, or the faces inside it (a face named after
    /// an edge or a face); None when it stays. A derived part's face and a
    /// face marked earlier name ids of elsewhere and stay.
    fn face(&self, face: &FaceName) -> Option<FaceName> {
        if face.role == IMPORT_ROLE
            && let Some(RoleKey::Index(number)) = &face.key
            && self.changed.contains_key(&face.feature)
        {
            return match self.fate(face.feature, *number) {
                Fate::Same => None,
                Fate::Moved(k) => Some(FaceName {
                    key: Some(RoleKey::Index(k)),
                    ..face.clone()
                }),
                Fate::Gone => {
                    self.gone.borrow_mut().insert(face.feature);
                    let mut whole = face.clone();
                    whole.split.clear();
                    let mut marker = FaceName::replaced(face.feature, whole);
                    marker.split = face.split.clone();
                    Some(marker)
                }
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
    fn a_face_none_agrees_with_is_gone() {
        // Points measured, none on a face of its surface.
        assert_eq!(
            choose(4, true, &[agree(4, Some(0)), agree(9, Some(0))]),
            Fate::Gone
        );
        // No face on its surface any more.
        assert_eq!(choose(4, true, &[]), Fate::Gone);
        // A surface the kernel does not describe, measured: gone too.
        assert_eq!(choose(4, false, &[agree(4, Some(0))]), Fate::Gone);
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
        let following = Following::<crate::testing::MockKernel> {
            kernel: &kernel,
            changed: BTreeMap::from([(
                feature,
                Changed {
                    component: ComponentUid(1),
                    old: Vec::new(),
                    new: Vec::new(),
                },
            )]),
            fates: RefCell::new(fates.iter().map(|(n, f)| ((feature, *n), *f)).collect()),
            gone: RefCell::default(),
        };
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
        // A face named after a face of the linked body (a derived copy's).
        assert_eq!(
            renamed("F20:inst1(F3:import(4))", &fates),
            (Some("F20:inst1(F3:import(12))".to_owned()), false)
        );
        // Another feature's faces and body ids stay.
        assert_eq!(renamed("F8:import(4)", &fates), (None, false));
        assert_eq!(renamed("F3.b0", &fates), (None, false));
    }

    #[test]
    fn a_gone_face_becomes_a_face_no_face_is() {
        let fates = [(5, Fate::Gone)];
        let (text, gone) = renamed("F3:import(5)", &fates);
        let marker = FaceName::replaced(FeatureUid(3), "F3:import(5)".parse().unwrap());
        assert_eq!(text, Some(marker.to_string()));
        assert!(gone);
        // Marked once, it stays as it is.
        assert_eq!(renamed(&marker.to_string(), &fates), (None, false));
    }
}
