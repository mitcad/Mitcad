// SPDX-License-Identifier: MIT
//! Distances between a line of a sketch and a planar face of the model
//! (`SketchDistanceBetweenLineAndPlanarSurfaceDimension`, mitcad#3697), and
//! between a point of a sketch and a planar face or a construction plane
//! (`SketchDistanceBetweenPointAndSurfaceDimension`, mitcad#3699).
//!
//! A MitCad dimension measures between entities of its sketch. The file's
//! dimension to a face becomes a `line_distance` (from a line) or a
//! `point_line_distance` (from a point) to the face's section with the
//! sketch's plane: a linked projection of the face (`section`, the line
//! where the plane cuts it, as Intersect makes it; construction, so that it
//! bounds no profile) whose line follows the face when the model changes.
//! A dimension to a construction plane (an origin plane or a construction
//! feature of the sketch's component) measures to the plane's guide line on
//! the sketch's plane instead: a linked Intersect of the plane
//! (`{"datum": "yz"}`, the guide line where the planes cross; see
//! `core/sketch/src/datum_project.rs`). The distance holds in space where
//! the face or plane is square to the sketch's plane (its normal in the
//! plane), which every one taken here is.
//!
//! The stream decoder does not read which face or plane the dimension names
//! (`core/import/docs/f3d.md`): it is found in the replay by where it is.
//! The candidates are the planar faces of the sketch's component's bodies,
//! and of the other components' seen through their occurrences, and the
//! construction planes of the sketch's component (its origin planes and the
//! construction plane features before the sketch); those square to the
//! sketch's plane that lie at the file's distance from the line's ends or
//! the point (within the import's geometric tolerance) are taken when they
//! all lie in one plane. Where they lie in several planes (on both sides of
//! a point), the dimension's text decides: the plane on the side the text
//! is, seen from the line or point. The API's dump names the face or plane
//! with its geometry: then only those in that plane are candidates, and of
//! a face and a construction plane in one plane the kind it names is taken.
//! Of several faces in the plane, the one whose section passes nearest the
//! line's middle or the point. No such face or plane, several that the text
//! does not tell apart, or a face that does not reach the sketch's plane
//! (no section line to measure from) leave the dimension out, named with
//! the reason.

use mitcad_model::assembly::inverse;
use mitcad_model::datum::{Datum, DatumPlane, OriginDatum};
use mitcad_model::sketch::datum_project::{DatumSource, datum_curves};
use mitcad_model::sketch::project::{entities, project, transform_curve};
use mitcad_model::{BodyUid, Curve3, EntityUid, FaceName, OccurrenceUid, SketchFrame, Transform};
use serde_json::{Value, json};

use crate::sketch::{FaceDimension, SketchParts};
use crate::{Importer, geom, linked, refs};

/// How far (as a cosine) a face's normal may lean out of the sketch's plane
/// for the face to be square to it.
const SQUARE: f64 = 1e-6;

/// By how much (as a cosine) the dimension's text must point more toward
/// one plane than toward any other for that plane to be taken.
const TEXT_MARGIN: f64 = 0.1;

/// What a candidate plane is.
#[derive(Debug, Clone)]
pub(crate) enum PlaneSource {
    /// A planar face of a body.
    Face {
        body: BodyUid,
        face: FaceName,
        /// From the root to the body's component; None for the sketch's
        /// own component (no link).
        path: Option<Vec<OccurrenceUid>>,
    },
    /// A construction plane of the sketch's component: an origin plane or
    /// a construction feature, with its plane in the component's
    /// coordinates.
    Datum(DatumSource, DatumPlane),
}

/// A planar face or a construction plane a line or point may be
/// dimensioned to.
#[derive(Debug, Clone)]
pub(crate) struct FacePlane {
    pub source: PlaneSource,
    /// The plane in the sketch's component's coordinates: a point of it and
    /// its unit normal.
    pub origin: [f64; 3],
    pub normal: [f64; 3],
}

impl FacePlane {
    fn is_datum(&self) -> bool {
        matches!(self.source, PlaneSource::Datum(..))
    }

    /// Whether `origin` and `normal` give this candidate's plane.
    fn on(&self, origin: [f64; 3], normal: [f64; 3], tolerance: f64) -> bool {
        geom::dot(self.normal, normal).abs() >= 1.0 - SQUARE
            && geom::dot(geom::sub(origin, self.origin), self.normal).abs() <= tolerance
    }
}

/// The candidates (indices into `faces`) square to the plane with the unit
/// normal `n` that lie `distance` (mm) from every point of `at` (a line's
/// two ends, or one point) within `tolerance`, all of them in one plane;
/// where they lie in several, those of the plane on the side of `text` (the
/// dimension's text in space), seen from the middle of `at`. Else why none
/// is taken (plain words, no names).
pub(crate) fn faces_at(
    faces: &[FacePlane],
    at: &[[f64; 3]],
    n: [f64; 3],
    distance: f64,
    tolerance: f64,
    text: Option<[f64; 3]>,
) -> Result<Vec<usize>, String> {
    let off = |f: &FacePlane, p: [f64; 3]| geom::dot(geom::sub(p, f.origin), f.normal);
    let found: Vec<usize> = faces
        .iter()
        .enumerate()
        .filter(|(_, f)| geom::dot(f.normal, n).abs() <= SQUARE)
        .filter(|(_, f)| {
            !at.is_empty()
                && at
                    .iter()
                    .all(|&p| (off(f, p).abs() - distance).abs() <= tolerance)
        })
        .map(|(i, _)| i)
        .collect();
    if found.is_empty() {
        return Err(
            "no planar face or construction plane square to the sketch's plane lies at the \
             dimension's distance"
                .to_owned(),
        );
    }
    // The candidates by plane.
    let mut planes: Vec<Vec<usize>> = Vec::new();
    for i in found {
        let f = &faces[i];
        match planes
            .iter_mut()
            .find(|g| faces[g[0]].on(f.origin, f.normal, tolerance))
        {
            Some(g) => g.push(i),
            None => planes.push(vec![i]),
        }
    }
    if planes.len() == 1 {
        return Ok(planes.remove(0));
    }
    let several = if at.len() == 1 {
        "faces or planes on several sides of the point lie at the dimension's distance from it"
    } else {
        "faces on both sides of the line lie at the dimension's distance from it"
    };
    // The text decides: of the planes, the one the text lies toward, seen
    // from the middle of what is measured.
    let middle = geom::scale(
        at.iter().fold([0.0; 3], |s, &p| geom::add(s, p)),
        1.0 / at.len() as f64,
    );
    let Some(toward_text) = text.and_then(|t| geom::unit(geom::sub(t, middle))) else {
        return Err(several.to_owned());
    };
    if distance <= tolerance {
        return Err(several.to_owned());
    }
    let mut scored: Vec<(f64, usize)> = planes
        .iter()
        .enumerate()
        .map(|(k, g)| {
            let f = &faces[g[0]];
            // Toward the plane from the middle.
            let toward = geom::scale(f.normal, -off(f, middle).signum());
            (geom::dot(toward, toward_text), k)
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    match scored[..] {
        [(best, k), (next, _), ..] if best > 0.0 && best - next >= TEXT_MARGIN => {
            Ok(planes.swap_remove(k))
        }
        _ => Err(several.to_owned()),
    }
}

/// The position of point `id` among a sketch's entities (JSON).
fn point_at(entities: &[Value], id: &str) -> Option<[f64; 2]> {
    let e = entities.iter().find(|e| e["id"] == id)?;
    let at = e["at"].as_array()?;
    Some([at.first()?.as_f64()?, at.get(1)?.as_f64()?])
}

/// The ends of line `id` among a sketch's entities (JSON), sketch mm.
fn line_ends(entities: &[Value], id: &str) -> Option<([f64; 2], [f64; 2])> {
    let e = entities
        .iter()
        .find(|e| e["id"] == id && e["type"] == "line")?;
    Some((
        point_at(entities, e["start"].as_str()?)?,
        point_at(entities, e["end"].as_str()?)?,
    ))
}

/// Where point `id` (`p7`) of the sketch is, sketch mm: its entity's
/// position, else where the solve should put it.
fn point_position(parts: &SketchParts, id: &str) -> Option<[f64; 2]> {
    point_at(&parts.entities, id).or_else(|| {
        let n: u32 = id.strip_prefix('p')?.parse().ok()?;
        parts
            .positions
            .iter()
            .find(|(k, _)| *k == n)
            .map(|(_, at)| *at)
    })
}

/// The number after which new entities of a sketch are numbered: points,
/// curves and texts share one numbering (as [`linked::resolve_chains`]).
fn last_number(parts: &SketchParts) -> u32 {
    parts
        .entities
        .iter()
        .chain(&parts.texts)
        .filter_map(|e| e["id"].as_str()?.get(1..)?.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
}

/// The number after which new constraint and dimension ids (`k12`) are
/// numbered: constraints, dimensions, patterns and offsets share them.
fn last_item(parts: &SketchParts) -> u32 {
    parts
        .constraints
        .iter()
        .chain(&parts.dimensions)
        .chain(&parts.patterns)
        .chain(&parts.offsets)
        .filter_map(|e| e["id"].as_str()?.strip_prefix('k')?.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
}

/// The middle of the nearest of `curves` (lines) to `p`.
fn nearest(curves: &[Curve3], p: [f64; 3]) -> f64 {
    curves
        .iter()
        .filter_map(|c| match c {
            Curve3::Line { start, end } => {
                Some(geom::distance(geom::scale(geom::add(*start, *end), 0.5), p))
            }
            _ => None,
        })
        .fold(f64::INFINITY, f64::min)
}

/// A construction plane as a candidate, its plane's normal from its axes.
fn datum_plane(source: DatumSource, plane: DatumPlane) -> Option<FacePlane> {
    let normal = geom::unit(geom::cross(plane.x_axis, plane.y_axis))?;
    Some(FacePlane {
        origin: plane.origin,
        normal,
        source: PlaneSource::Datum(source, plane),
    })
}

/// The sections made for the face dimensions of a sketch: the definition's
/// projection records and how many dimensions they hold.
#[derive(Debug, Default)]
pub(crate) struct FaceSections {
    pub projections: Vec<Value>,
    pub made: usize,
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// The planar faces and construction planes a line or point of a
    /// sketch of the item's component may be dimensioned to: its own
    /// component's origin planes, construction planes and bodies' faces
    /// and, seen at `target` through their occurrences, the other
    /// components' faces (not through derives' hidden sources), in the
    /// sketch's component's coordinates.
    fn face_planes(&self, target: Option<&[OccurrenceUid]>) -> Vec<FacePlane> {
        let mut out = Vec::new();
        for body in self.doc.component_bodies(self.component) {
            for (face, plane) in
                mitcad_import_base::planes::body_planar_faces(self.doc, body).iter()
            {
                let Some(normal) = geom::unit(plane.normal) else {
                    continue;
                };
                out.push(FacePlane {
                    source: PlaneSource::Face {
                        body,
                        face: face.clone(),
                        path: None,
                    },
                    origin: plane.origin,
                    normal,
                });
            }
        }
        // The construction planes (mitcad#3699): the origin planes and the
        // construction plane features of the sketch's component before it.
        for origin in [OriginDatum::Xy, OriginDatum::Xz, OriginDatum::Yz] {
            if let Datum::Plane(plane) = origin.datum()
                && let Some(f) = datum_plane(DatumSource::Origin(origin), plane)
            {
                out.push(f);
            }
        }
        let mut features: Vec<_> = self.features.values().copied().collect();
        features.sort();
        features.dedup();
        for uid in features {
            if self.doc.feature(uid).map(|f| f.component) != Some(self.component) {
                continue;
            }
            if let Some(Datum::Plane(plane)) = self.doc.datum(uid)
                && let Some(f) = datum_plane(DatumSource::Feature(uid), plane)
            {
                out.push(f);
            }
        }
        let Some(target) = target else {
            return out;
        };
        let into = inverse(&self.doc.path_transform(target));
        let sources = self.derive_sources();
        for instance in self.doc.instances() {
            if instance.component == self.component
                || instance.path.iter().any(|o| sources.contains(o))
            {
                continue;
            }
            let t = into.after(&instance.transform);
            for (face, plane) in
                mitcad_import_base::planes::body_planar_faces(self.doc, instance.body).iter()
            {
                let Some(normal) = geom::unit(t.apply_vector(plane.normal)) else {
                    continue;
                };
                out.push(FacePlane {
                    source: PlaneSource::Face {
                        body: instance.body,
                        face: face.clone(),
                        path: Some(instance.path.clone()),
                    },
                    origin: t.apply_point(plane.origin),
                    normal,
                });
            }
        }
        out
    }

    /// Where the plane of `frame` cuts the face or plane, in the sketch's
    /// component's coordinates: a face's lines, none where the plane misses
    /// the face; a construction plane's guide line.
    fn face_section(
        &self,
        face: &FacePlane,
        frame: &SketchFrame,
        target: Option<&[OccurrenceUid]>,
    ) -> Result<Vec<Curve3>, String> {
        let (body, name, path) = match &face.source {
            PlaneSource::Face { body, face, path } => (*body, face, path),
            PlaneSource::Datum(_, plane) => {
                return datum_curves(&Datum::Plane(*plane), frame, true)
                    .map_err(|refusal| refusal.message().to_owned());
            }
        };
        let shape = crate::body_scope::shape(self.doc, body)
            .ok_or("the face's body is not in the model")?;
        // From the body's component into the sketch's.
        let to_sketch = match (path, target) {
            (Some(path), Some(target)) => {
                inverse(&self.doc.path_transform(target)).after(&self.doc.path_transform(path))
            }
            _ => Transform::IDENTITY,
        };
        let back = inverse(&to_sketch);
        let plane = DatumPlane {
            origin: back.apply_point(frame.origin),
            x_axis: back.apply_vector(frame.x_axis),
            y_axis: back.apply_vector(frame.y_axis),
        };
        crate::tick();
        let curves = self
            .doc
            .kernel()
            .section_curves(shape, Some(name), &plane)
            .map_err(|e| format!("the sketch's plane does not cut the face: {e}"))?;
        Ok(curves
            .iter()
            .map(|c| transform_curve(&to_sketch, &c.curve))
            .collect())
    }

    /// The sketch's distances between a line or point and a planar face or
    /// construction plane (see the module documentation): each found
    /// face's section or plane's guide line added to the sketch's entities
    /// and the dimension to its line to its dimensions; those whose face or
    /// plane is not found left out, with the reason. `copy`: the sketch is
    /// imported again into another component, where the faces it was drawn
    /// against are not.
    pub(crate) fn face_dimensions(
        &self,
        parts: &mut SketchParts,
        frame: &SketchFrame,
        copy: bool,
    ) -> FaceSections {
        let todo = std::mem::take(&mut parts.face_dimensions);
        let mut out = FaceSections::default();
        if todo.is_empty() {
            return out;
        }
        let target = self.sketch_target();
        let faces = if copy {
            Vec::new()
        } else {
            self.face_planes(target.as_deref())
        };
        for fd in &todo {
            let made = if copy {
                Err("a copy of the sketch keeps no distance to a face or plane".to_owned())
            } else {
                self.face_dimension(parts, frame, &faces, target.as_deref(), fd)
            };
            match made {
                Ok(projection) => {
                    out.projections.push(projection);
                    out.made += 1;
                }
                Err(reason) => parts
                    .dropped
                    .push(format!("{}: {}: {reason}", fd.id, fd.kind())),
            }
        }
        if crate::tracing() {
            eprintln!(
                "import:   {} of {} distances to faces or planes as distances to their sections",
                out.made,
                todo.len()
            );
        }
        out
    }

    /// One distance between a line or point and a face or plane: the
    /// face's section or the plane's guide line as new construction
    /// entities of the sketch, the dimension from its line, and the
    /// projection's record.
    fn face_dimension(
        &self,
        parts: &mut SketchParts,
        frame: &SketchFrame,
        faces: &[FacePlane],
        target: Option<&[OccurrenceUid]>,
        fd: &FaceDimension,
    ) -> Result<Value, String> {
        let at: Vec<[f64; 3]> = if fd.point {
            let p = point_position(parts, &fd.entity).ok_or("the point was left out")?;
            vec![frame.point(p)]
        } else {
            let (a, b) = line_ends(&parts.entities, &fd.entity).ok_or("the line was left out")?;
            vec![frame.point(a), frame.point(b)]
        };
        let text = fd.value["text"]
            .as_array()
            .and_then(|t| Some(frame.point([t.first()?.as_f64()?, t.get(1)?.as_f64()?])));
        let tolerance = refs::geometric_tolerance();
        // The plane the API's dump names, in the sketch's component's
        // coordinates (the dump's geometry is the model's).
        let named = fd.surface.as_ref();
        let candidates: Vec<FacePlane> = match named.and_then(|s| s.plane) {
            Some((origin, normal)) => {
                let into = target.map_or(Transform::IDENTITY, |t| {
                    inverse(&self.doc.path_transform(t))
                });
                let (origin, normal) = (into.apply_point(origin), into.apply_vector(normal));
                faces
                    .iter()
                    .filter(|f| f.on(origin, normal, tolerance))
                    .cloned()
                    .collect()
            }
            None => faces.to_vec(),
        };
        let found = faces_at(
            &candidates,
            &at,
            geom::normal(frame),
            fd.distance,
            tolerance,
            text,
        )?;
        // Of the faces and planes in that plane, the kind the dump names
        // first, else the faces; of those, the one whose section passes
        // nearest the line's middle or the point.
        let want_datum = named.is_some_and(|s| s.datum);
        let (first, then): (Vec<usize>, Vec<usize>) = found
            .into_iter()
            .partition(|&i| candidates[i].is_datum() == want_datum);
        let middle = geom::scale(
            at.iter().fold([0.0; 3], |s, &p| geom::add(s, p)),
            1.0 / at.len() as f64,
        );
        let mut best: Option<(f64, usize, Vec<Curve3>)> = None;
        for group in [first, then] {
            for i in group {
                let curves = self.face_section(&candidates[i], frame, target)?;
                if curves.is_empty() || !curves.iter().all(|c| matches!(c, Curve3::Line { .. })) {
                    continue;
                }
                let d = nearest(&curves, middle);
                if best.as_ref().is_none_or(|(e, _, _)| d < *e) {
                    best = Some((d, i, curves));
                }
            }
            if best.is_some() {
                break;
            }
        }
        let (_, i, curves) = best.ok_or(
            "the face does not reach the sketch's plane: there is no line where the plane cuts \
             it to measure from",
        )?;
        let face = &candidates[i];
        let mut next = last_number(parts);
        let made = entities(&project(&curves, frame), &mut || {
            next += 1;
            EntityUid(next)
        });
        let line = made
            .iter()
            .find(|e| !e.is_point())
            .ok_or("the face's section has no line in the sketch's plane")?
            .as_ref()
            .to_string();
        let refs: Vec<String> = made.iter().map(|e| e.as_ref().to_string()).collect();
        for e in &made {
            let mut e = e.clone();
            // A curve to measure from, not a profile's edge: the file
            // keeps the face out of the sketch's curves.
            if !e.is_point() {
                e.construction = true;
            }
            parts
                .entities
                .push(serde_json::to_value(&e).expect("serializes"));
        }
        let mut dimension = fd.value.clone();
        if fd.point {
            dimension["line"] = json!(line);
        } else {
            dimension["a"] = json!(line);
        }
        dimension["id"] = json!(format!("k{}", last_item(parts) + 1));
        parts.dimensions.push(dimension);
        let record = match &face.source {
            PlaneSource::Face {
                body,
                face: name,
                path,
            } => {
                let mut record = json!({
                    "source": name.to_string(),
                    "body": body.to_string(),
                    "section": true,
                    "entities": refs,
                });
                if let (Some(path), Some(target)) = (path, target) {
                    record["link"] = linked::link(path, target);
                }
                record
            }
            // The guide line where the plane crosses the sketch's, made
            // again from the plane as it then is (as Intersect of a
            // construction plane makes it, mitcad#3238).
            PlaneSource::Datum(source, _) => json!({
                "source": {"datum": source.to_string()},
                "section": true,
                "by_geometry": true,
                "entities": refs,
            }),
        };
        Ok(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(name: &str, origin: [f64; 3], normal: [f64; 3]) -> FacePlane {
        FacePlane {
            source: PlaneSource::Face {
                body: "F2.b0".parse().unwrap(),
                face: name.parse().unwrap(),
                path: None,
            },
            origin,
            normal,
        }
    }

    fn origin(datum: OriginDatum) -> FacePlane {
        let Datum::Plane(plane) = datum.datum() else {
            panic!("an origin plane");
        };
        datum_plane(DatumSource::Origin(datum), plane).unwrap()
    }

    /// The faces of a 60 x 40 x 20 mm block from (-10, -10, 0) and a
    /// vertical line from (0, 40) to (0, 50) on the XY plane.
    fn block() -> Vec<FacePlane> {
        vec![
            face("F2:start", [0.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
            face("F2:end", [0.0, 0.0, 20.0], [0.0, 0.0, 1.0]),
            face("F2:side(c1)", [-10.0, 30.0, 0.0], [-1.0, 0.0, 0.0]),
            face("F2:side(c2)", [50.0, -10.0, 0.0], [1.0, 0.0, 0.0]),
            face("F2:side(c3)", [-10.0, -10.0, 0.0], [0.0, -1.0, 0.0]),
            face("F2:side(c4)", [50.0, 30.0, 0.0], [0.0, 1.0, 0.0]),
        ]
    }

    /// The block's faces and the origin planes XY, XZ and YZ.
    fn block_and_origin() -> Vec<FacePlane> {
        let mut all = block();
        all.extend([
            origin(OriginDatum::Xy),
            origin(OriginDatum::Xz),
            origin(OriginDatum::Yz),
        ]);
        all
    }

    const A: [f64; 3] = [0.0, 40.0, 0.0];
    const B: [f64; 3] = [0.0, 50.0, 0.0];
    const Z: [f64; 3] = [0.0, 0.0, 1.0];
    /// The centre of a circle at (20, 15) on XY.
    const C: [f64; 3] = [20.0, 15.0, 0.0];

    /// mitcad#3697: the block's side 10 mm from the line, square to the
    /// sketch's plane, is the face; the far side (50 mm) and the faces the
    /// line is not parallel to are not.
    #[test]
    fn the_face_at_the_distance_square_to_the_plane_is_found() {
        assert_eq!(
            faces_at(&block(), &[A, B], Z, 10.0, 0.01, None),
            Ok(vec![2])
        );
        assert_eq!(
            faces_at(&block(), &[A, B], Z, 50.0, 0.01, None),
            Ok(vec![3])
        );
        // Within the import's tolerance (rounded stored numbers).
        assert_eq!(
            faces_at(&block(), &[A, B], Z, 10.004, 0.01, None),
            Ok(vec![2])
        );
    }

    /// The faces the sketch's plane is parallel to are not square to it,
    /// even at the distance (the bottom 0, the top 20 mm off).
    #[test]
    fn faces_parallel_to_the_sketch_s_plane_are_not_taken() {
        let flat = vec![face("F2:end", [0.0, 0.0, 20.0], [0.0, 0.0, 1.0])];
        assert!(faces_at(&flat, &[A, B], Z, 20.0, 0.01, None).is_err());
    }

    /// A line not parallel to the face has no single distance from it.
    #[test]
    fn a_line_not_parallel_to_the_face_finds_none() {
        let slanted = [5.0, 50.0, 0.0];
        assert!(faces_at(&block(), &[A, slanted], Z, 10.0, 0.01, None).is_err());
    }

    /// Faces in one plane are one choice; faces on both sides of the line
    /// at the distance are none, unless the text is on one side.
    #[test]
    fn faces_in_one_plane_are_one_choice_and_both_sides_none() {
        let mut faces = block();
        faces.push(face("F3:side(c1)", [-10.0, 80.0, 5.0], [1.0, 0.0, 0.0]));
        assert_eq!(
            faces_at(&faces, &[A, B], Z, 10.0, 0.01, None),
            Ok(vec![2, 6])
        );
        faces.push(face("F4:side(c1)", [10.0, 0.0, 0.0], [-1.0, 0.0, 0.0]));
        assert_eq!(
            faces_at(&faces, &[A, B], Z, 10.0, 0.01, None),
            Err(
                "faces on both sides of the line lie at the dimension's distance from it"
                    .to_owned()
            )
        );
        // The text at x = 5 is toward the face at x = 10.
        assert_eq!(
            faces_at(&faces, &[A, B], Z, 10.0, 0.01, Some([5.0, 45.0, 0.0])),
            Ok(vec![7])
        );
    }

    #[test]
    fn no_face_at_the_distance_says_so() {
        assert_eq!(
            faces_at(&block(), &[A, B], Z, 25.0, 0.01, None),
            Err(
                "no planar face or construction plane square to the sketch's plane lies at the \
                 dimension's distance"
                    .to_owned()
            )
        );
    }

    /// mitcad#3699: the circle's centre 20 mm from the YZ plane; no face of
    /// the block and no other origin plane is 20 mm from it.
    #[test]
    fn a_point_s_distance_finds_the_origin_plane() {
        let all = block_and_origin();
        assert_eq!(
            faces_at(&all, &[C], Z, 20.0, 0.01, Some([10.0, 15.0, 0.0])),
            Ok(vec![8])
        );
        assert_eq!(faces_at(&all, &[C], Z, 20.0, 0.01, None), Ok(vec![8]));
        // 15 mm: the XZ plane below the point and the block's side y = 30
        // above it; the text below takes XZ. XY, the sketch's own plane, is
        // never square to it.
        assert_eq!(
            faces_at(&all, &[C], Z, 15.0, 0.01, Some([20.0, 5.0, 0.0])),
            Ok(vec![7])
        );
        assert_eq!(
            faces_at(&all, &[C], Z, 15.0, 0.01, Some([21.0, 25.0, 0.0])),
            Ok(vec![5])
        );
    }

    /// The point 30 mm from both sides of the block: the text decides,
    /// and without it none is taken.
    #[test]
    fn a_point_between_two_faces_takes_the_text_s_side() {
        let all = block_and_origin();
        assert_eq!(
            faces_at(&all, &[C], Z, 30.0, 0.01, Some([5.0, 15.0, 0.0])),
            Ok(vec![2])
        );
        assert_eq!(
            faces_at(&all, &[C], Z, 30.0, 0.01, Some([40.0, 16.0, 0.0])),
            Ok(vec![3])
        );
        assert_eq!(
            faces_at(&all, &[C], Z, 30.0, 0.01, None),
            Err(
                "faces or planes on several sides of the point lie at the dimension's distance \
                 from it"
                    .to_owned()
            )
        );
    }

    /// The YZ plane's guide line on the XY plane: along Y through the
    /// origin, so the point's distance to it is its x.
    #[test]
    fn the_origin_plane_s_section_is_its_guide_line() {
        let yz = origin(OriginDatum::Yz);
        assert_eq!(yz.normal, [1.0, 0.0, 0.0]);
        let PlaneSource::Datum(source, plane) = yz.source else {
            panic!("a construction plane");
        };
        assert_eq!(source.to_string(), "yz");
        let xy = SketchFrame {
            origin: [0.0; 3],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 1.0, 0.0],
        };
        let curves = datum_curves(&Datum::Plane(plane), &xy, true).unwrap();
        let [Curve3::Line { start, end }] = curves[..] else {
            panic!("one guide line: {curves:?}");
        };
        assert!(start[0].abs() < 1e-9 && end[0].abs() < 1e-9);
        assert!((start[1] - end[1]).abs() > 1.0);
    }
}
