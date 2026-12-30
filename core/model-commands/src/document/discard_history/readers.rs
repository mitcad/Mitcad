// SPDX-License-Identifier: MIT
//! Discard History where a feature outside only reads a body (mitcad#7776):
//! a Combine of the design with Keep Tools, a Derive, a sketch or a joint on
//! its face. Such a feature stays, after the new base feature, and reads the
//! new body, which is as the body is at the timeline marker. So does an assembly
//! feature that the component itself keeps, a joint on its own body's face for
//! one (mitcad#7786), and a feature that its sheet metal bodies and BUILD parts
//! are built from: a Combine with Keep Tools that cuts one with a part placed
//! inside (mitcad#7792).
//!
//! Refused where that is another one than the feature read
//! ([`Outside::read_otherwise`]): a later feature changed the body, one of the
//! component itself or one that Flatten takes, or moved the part that Flatten
//! takes it from.
//!
//! - A sketch, construction geometry and a joint read only the faces, edges
//!   and vertices they name: a change elsewhere on the body (a rounding on
//!   the other side) does not matter to them. The named ones are compared on
//!   the body as the feature found it and as it is taken.
//! - A joint's result does not keep where it found the parts. A part placed
//!   again after it is no matter where the joint holds: it places the parts
//!   where they are.
//! - A part inside that Flatten leaves placed (a linked one, for one) keeps its
//!   bodies and their features, but is where it is now from the start: the moves
//!   of it go. A feature of the component or outside it that names a body of the
//!   part, or used it up, is asked whether it found the part there (mitcad#7795,
//!   `places.rs`), and so is a feature of such a part that names what did not go
//!   along.
//! - A body joined with a sheet metal body has faces of the same names. A face
//!   named beside a body that is no new one, or without a body and made by a
//!   feature that the component keeps, is none of the new body's; nor is one
//!   without a body that the feature found on a body that stays (mitcad#7873,
//!   `bodiless.rs`).
//! - A feature that the component keeps and that itself changed a body inside
//!   (a joint of wood) would find its own change there and make it again: it
//!   does not read the same either.
//! - The scope of a cut names bodies too, but is planned by itself
//!   (`cut_scopes.rs`). Of the parts that stay placed it is asked here: those
//!   that it cuts or names have to be where it found them.

use std::collections::BTreeSet;

use serde_json::Value;

use super::outside::{
    NEW, Numbered, Outside, Placed, Seen, faces_of, followed, known_as, new_faces, without_scope,
};
use super::{is_assembly_item, is_sketch};
use crate::datum::SurfaceGeometry;
use crate::def_json::{PARAM, Place, body_beside};
use crate::document::ModelError;
use crate::document::assembly_projections::same_curves;
use crate::features::FeatureEntry;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::topo::{FaceName, TopoName};
use crate::transform::Transform;

/// A body as the new base feature takes it, or one that stays with its part.
pub(super) struct Taken<'a, S> {
    pub body: BodyUid,
    /// Where Flatten finds it; None: a body of the component itself.
    pub placed: Option<&'a Placed>,
    pub shape: &'a S,
    /// The feature outside before which it is taken, which changes the new one
    /// again ([`Outside::first_change`]); None: as it is now.
    pub until: Option<FeatureUid>,
    /// Flatten leaves its part placed, where that is now, and the body stays
    /// with its features: the part's place in [`Outside::staying`].
    pub stays: Option<usize>,
}

impl<S> Taken<'_, S> {
    /// The occurrences below the component; none for its own bodies.
    pub fn below(&self) -> &[OccurrenceUid] {
        match self.placed {
            Some((below, _)) => below,
            None => &[],
        }
    }
}

/// A feature that may read a body otherwise than it did.
struct Reader<'a> {
    entry: &'a FeatureEntry,
    /// How far the part that it is in was moved since ([`Outside::seat`]).
    carried: Transform,
}

/// What a feature reads of the new bodies.
#[derive(Default)]
struct Reads {
    /// The bodies it names, by their places in [`Numbered`], but for one that
    /// only stands beside a pick on it.
    whole: BTreeSet<usize>,
    /// The faces, edges and vertices it names that may be on a new body.
    picks: Vec<Pick>,
}

/// A face, an edge or a vertex that a feature names.
struct Pick {
    /// The number of its first new face.
    face: u32,
    /// As it is named now.
    name: TopoName,
    /// The body that it stands beside, where that is no new one.
    beside: Option<BodyUid>,
}

impl Reads {
    /// Reads a definition's JSON form as it is (`was`) and with its picks
    /// followed (`now`), which has the same fields. `beside`: the body that it
    /// stands beside, where that is no new one.
    fn value(&mut self, was: &Value, now: &Value, beside: Option<BodyUid>, at: Place) {
        match (was, now) {
            (Value::String(was), Value::String(now)) if !now.starts_with(PARAM) => {
                if let Ok(body) = now.parse::<BodyUid>() {
                    if body.feature == NEW {
                        self.whole.insert(body.index as usize);
                    }
                } else if let Some(face) = new_faces(now).first()
                    && let Ok(name) = was.parse::<TopoName>()
                {
                    self.picks.push(Pick {
                        face: *face,
                        name,
                        beside,
                    });
                }
            }
            (Value::Array(was), Value::Array(now)) => {
                for (was, now) in was.iter().zip(now) {
                    self.value(was, now, beside, at);
                }
            }
            (Value::Object(was), Value::Object(now)) => {
                let at = at.within(now);
                let beside = match body_beside(now).and_then(|body| body.parse::<BodyUid>().ok()) {
                    Some(body) => Some(body).filter(|body| body.feature != NEW),
                    None => beside,
                };
                // The body beside a pick only says what that is on.
                let picked = now
                    .iter()
                    .any(|(key, item)| at.field(key, item).is_some() && picks_new(item));
                for (key, item) in now {
                    if picked && key == "body" {
                        continue;
                    }
                    if let Some(at) = at.field(key, item)
                        && let Some(was) = was.get(key)
                    {
                        self.value(was, item, beside, at);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Whether the value is a pick on a new body, or a list with one.
fn picks_new(value: &Value) -> bool {
    match value {
        Value::String(text) => !new_faces(text).is_empty(),
        Value::Array(items) => items.iter().any(picks_new),
        _ => false,
    }
}

/// Whether a face, an edge or a vertex is the same on both shapes; with
/// `outline` a face's boundary too, else its surface alone.
fn alike<K: Kernel>(
    kernel: &K,
    name: &TopoName,
    [was, now]: [&K::Shape; 2],
    outline: bool,
) -> bool {
    if let TopoName::Face(face) = name {
        let surfaces = [was, now].map(|shape| kernel.face_geometry(shape, face));
        let same = matches!(&surfaces, [Ok(was), Ok(now)] if same_surface(was, now));
        if !same || !outline {
            return same;
        }
    }
    let curves = [was, now].map(|shape| kernel.curves_of(shape, name));
    matches!(&curves, [Ok(was), Ok(now)] if !was.is_empty() && same_curves(was, now))
}

/// Whether two surfaces lie the same; not known of a free-form one.
fn same_surface(a: &SurfaceGeometry, b: &SurfaceGeometry) -> bool {
    use SurfaceGeometry as S;
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-6 + 1e-9 * a.abs().max(b.abs());
    let same = |a: &[f64; 3], b: &[f64; 3]| a.iter().zip(b).all(|(a, b)| near(*a, *b));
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
            // (Any point of the plane.)
            let off = mitcad_vec3::dot(mitcad_vec3::sub(*o2, *o1), *n1);
            same(n1, n2) && near(off, 0.0)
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
        ) => same(o1, o2) && same(a1, a2) && near(*r1, *r2),
        (
            S::Cone {
                origin: o1,
                axis: a1,
                radius: r1,
                half_angle: h1,
            },
            S::Cone {
                origin: o2,
                axis: a2,
                radius: r2,
                half_angle: h2,
            },
        ) => same(o1, o2) && same(a1, a2) && near(*r1, *r2) && near(*h1, *h2),
        (
            S::Sphere {
                center: c1,
                radius: r1,
            },
            S::Sphere {
                center: c2,
                radius: r2,
            },
        ) => same(c1, c2) && near(*r1, *r2),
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
        ) => same(c1, c2) && same(a1, a2) && near(*m1, *m2) && near(*n1, *n2),
        _ => false,
    }
}

impl<K: Kernel> Outside<'_, K> {
    /// A feature that stays, outside or of the component itself, and that would
    /// read a body otherwise than it did, with the occurrences below the
    /// component of the part this is about (none: the component itself); None:
    /// there is none.
    pub fn read_otherwise<'s>(
        &'s self,
        taken: &'s [Taken<'_, K::Shape>],
    ) -> Result<Option<(&'s [OccurrenceUid], &'s FeatureEntry)>, ModelError> {
        let state = &self.doc.state;
        let mut parts: BTreeSet<ComponentUid> = BTreeSet::new();
        let mut makers: BTreeSet<FeatureUid> = BTreeSet::new();
        for one in taken {
            parts.insert(one.placed.map_or(self.component, |p| p.1.component));
            makers.extend(self.set_by(one.body));
            makers.extend(known_as(self.doc, one.body).map(|body| body.feature));
        }
        let about = |f: &FeatureUid| {
            let holder = state.entry(*f).map(|entry| entry.component);
            makers.contains(f) || holder.is_some_and(|c| parts.contains(&c))
        };
        // Those that stand before a change or a move, few as a rule: the faces
        // of the bodies are read only for them. (A feature without a result
        // read nothing, and one before the feature that made the component no
        // body of it.)
        let mut early: Vec<Reader<'_>> = Vec::new();
        // The parts that stay and that one of these found elsewhere.
        let mut moved: BTreeSet<usize> = BTreeSet::new();
        for entry in &state.features {
            let entry: &FeatureEntry = entry;
            let ran = self.doc.feature_result(entry.uid);
            if self.removed.contains(&entry.uid)
                || self.cut_off.contains(&entry.uid)
                || ran.is_none_or(|result| result.output.is_none())
            {
                continue;
            }
            let mut carried = Transform::IDENTITY;
            if let Some((part, since)) = self.seat(entry) {
                if !since.is_identity() && self.names_beyond(entry) {
                    return Ok(Some((part.below.as_slice(), entry)));
                }
                carried = since;
            }
            if let Some(part) = self.cut_elsewhere(entry) {
                return Ok(Some((part, entry)));
            }
            if !entry.def.info().references().features.iter().any(about) {
                continue;
            }
            let reader = Reader { entry, carried };
            let mut elsewhere = false;
            for (at, part) in self.staying.iter().enumerate() {
                if !self.finds(entry, &reader.carried, &part.below, &part.transform) {
                    moved.insert(at);
                    elsewhere = true;
                }
            }
            let same = |one: &Taken<'_, K::Shape>| {
                one.stays.is_some() || (self.unmoved(&reader, one) && self.unchanged(entry, one))
            };
            if elsewhere || !taken.iter().all(same) {
                early.push(reader);
            }
        }
        if early.is_empty() {
            return Ok(None);
        }
        // (The faces of those that stay, only where one was moved.)
        let matters =
            |one: &Taken<'_, K::Shape>| one.stays.is_none_or(|part| moved.contains(&part));
        let bodies = taken
            .iter()
            .map(|one| (one.below(), one.body, matters(one).then_some(one.shape)));
        let stays = |f: FeatureUid| {
            let own = state
                .entry(f)
                .is_some_and(|entry| entry.component == self.component);
            own && !self.removed.contains(&f)
        };
        let numbered = Numbered::of(self.doc, bodies, &stays)?;
        for reader in early {
            let entry = reader.entry;
            let def = without_scope(&entry.def);
            let mut reads = Reads::default();
            followed(
                self.doc,
                self.component,
                self.flatten,
                &numbered.renames,
                &def,
                &mut |seen| {
                    if let Seen::Def(was, now) = seen {
                        reads.value(was, now, None, Place::default());
                    }
                },
            )?;
            // (A new body may have a face of the same name as a body that is
            // no new one, which was joined with it or cut it.)
            reads.picks.retain(|pick| match pick.beside {
                Some(body) => !self.was_on(entry.uid, body, &pick.name),
                None => {
                    let own = taken[numbered.body_of(pick.face)].below().is_empty();
                    !(own && self.keeps_bodiless(entry.uid, &pick.name))
                }
            });
            // Any other may read more of a body than the face it names.
            let datum = crate::policy::is_datum(&def);
            let by_picks = datum || is_sketch(&def) || is_assembly_item(&def);
            for (at, one) in taken.iter().enumerate() {
                if !matters(one) {
                    continue;
                }
                let picks: Vec<&TopoName> = reads
                    .picks
                    .iter()
                    .filter(|pick| numbered.body_of(pick.face) == at)
                    .map(|pick| &pick.name)
                    .collect();
                let whole = reads.whole.contains(&at);
                if !whole && picks.is_empty() {
                    continue;
                }
                // (The outline of its face bounds a sketch's profiles and
                // gives a joint its middle; construction geometry stands on
                // the surface.)
                let same = self.unchanged(entry, one)
                    || (by_picks && !whole && self.finds_alike(entry.uid, one, &picks, !datum));
                if !same || !self.unmoved(&reader, one) {
                    return Ok(Some((one.below(), entry)));
                }
            }
        }
        Ok(None)
    }

    /// The features that set the body, or the part's body it is a piece of.
    fn set_by(&self, body: BodyUid) -> impl Iterator<Item = FeatureUid> {
        let setters = self.setters;
        known_as(self.doc, body)
            .filter_map(move |body| setters.get(&body))
            .flatten()
            .copied()
    }

    /// Whether the feature `f` found every face of the name on the body.
    pub(super) fn was_on(&self, f: FeatureUid, body: BodyUid, name: &TopoName) -> bool {
        let found = self.doc.body_before(f, body);
        let Some(Ok(faces)) = found.map(|shape| self.doc.kernel().faces(shape)) else {
            return false;
        };
        let had: Vec<FaceName> = faces
            .iter()
            .flat_map(|face| &face.names)
            .filter_map(|name| name.parse().ok())
            .collect();
        let named = faces_of(name);
        named
            .iter()
            .all(|face| had.iter().any(|had| had.matches(face)))
    }

    /// Whether the new body is the one that the feature found: neither that one
    /// nor a later one changed it, but for those that change the new one again.
    fn unchanged(&self, entry: &FeatureEntry, one: &Taken<'_, K::Shape>) -> bool {
        if one.stays.is_some() || self.reads_the_old(entry, one) {
            return true;
        }
        let position = |uid: FeatureUid| self.doc.state.position(uid);
        let at = position(entry.uid);
        let until = one.until.and_then(position);
        self.set_by(one.body).all(|setter| {
            let set = position(setter);
            set < at || (until.is_some() && set >= until)
        })
    }

    /// Whether a transfer brought the body in from outside only after the
    /// feature, which goes on naming the old one (mitcad#7787).
    fn reads_the_old(&self, entry: &FeatureEntry, one: &Taken<'_, K::Shape>) -> bool {
        let (state, a) = (&self.doc.state, self.doc.assembly());
        let gone = self.set_by(one.body).find(|f| self.removed.contains(f));
        let gone = gone.and_then(|f| state.entry(f));
        let gone = gone.filter(|f| one.placed.is_none() && f.component == self.component);
        gone.is_some_and(|f| match &f.def {
            crate::features::FeatureDef::BodyTransfer(moved) => {
                let from =
                    crate::joints::path_component(a, ComponentUid::ROOT, &moved.link.source.0);
                state.position(entry.uid) < state.position(f.uid)
                    && from.is_ok_and(|from| !self.gone_components.contains(&from))
            }
            _ => false,
        })
    }

    /// Whether the faces, edges and vertices that the feature `f` names of a
    /// body that was changed after it are on the new one as `f` found them.
    fn finds_alike(
        &self,
        f: FeatureUid,
        one: &Taken<'_, K::Shape>,
        picks: &[&TopoName],
        outline: bool,
    ) -> bool {
        let found = known_as(self.doc, one.body).find_map(|body| self.doc.body_before(f, body));
        found.is_some_and(|found| {
            let shapes = [found, one.shape];
            let mut picks = picks.iter();
            picks.all(|name| alike(self.doc.kernel(), name, shapes, outline))
        })
    }

    /// Whether the feature found the part where the body is afterwards.
    fn unmoved(&self, reader: &Reader<'_>, one: &Taken<'_, K::Shape>) -> bool {
        let (below, now): (&[OccurrenceUid], Transform) = match (one.stays, one.placed) {
            (Some(part), _) => {
                let part = &self.staying[part];
                (part.below.as_slice(), part.transform)
            }
            (None, Some((below, instance))) => {
                (below.as_slice(), self.into.after(&instance.transform))
            }
            (None, None) => (&[], Transform::IDENTITY),
        };
        self.finds(reader.entry, &reader.carried, below, &now)
    }
}
