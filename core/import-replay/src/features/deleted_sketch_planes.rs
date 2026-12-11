// SPDX-License-Identifier: MIT
//! Mid planes one of whose planes was a sketch's that the file no longer
//! has (mitcad#4227).
//!
//! A mid plane made between a face and the plane of a sketch's profile
//! keeps its place when the sketch is deleted afterwards: the file keeps
//! the plane where it was, its face input, and a profile source naming the
//! sketch's object, which is gone. Nothing in the file says where that
//! sketch lay, but the mid plane does: the missing plane is the other
//! input's plane mirrored about the plane the file stores. The planes of
//! the replay that lie there (an origin plane, a planar face, a
//! construction plane made before) are the input's candidates, each paired
//! with the other input and checked against the file's plane like any
//! other definition; the missing one is inferred, so the item's inputs are
//! too. Where no plane of the replay lies there, there is no candidate and
//! the plane stays fixed where the file has it.

use mitcad_dump::Reference;
use mitcad_model::datum::Datum;
use mitcad_vec3::Vec3;
use serde_json::{Value, json};

use crate::geom;
use crate::{Importer, refs};

/// Normals closer than this (|n × m|) are parallel.
const PARALLEL: f64 = 1e-6;

/// Whether a datum's entity is a profile of a sketch the file no longer
/// has: the decoder keeps it without a sketch (mitcad#4227).
pub(crate) fn of_deleted_sketch(r: Option<&Reference>) -> bool {
    matches!(r, Some(Reference::Profile(p))
        if p.sketch.clone().flatten().is_none() && p.sketch_timeline_index.flatten().is_none())
}

/// A plane (point, normal) mirrored about the plane through `about` with
/// unit normal `n`.
pub(crate) fn mirrored(point: Vec3, normal: Vec3, about: Vec3, n: Vec3) -> (Vec3, Vec3) {
    let d = geom::dot(geom::sub(point, about), n);
    (
        geom::sub(point, geom::scale(n, 2.0 * d)),
        geom::sub(normal, geom::scale(n, 2.0 * geom::dot(normal, n))),
    )
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// The pairs of a mid plane's planes whose `known` input is one of
    /// `options` and whose other input, a plane of a sketch the file no
    /// longer has, is a plane of the replay lying where the first mirrored
    /// about the file's plane (`origin`, unit `normal`, mm) is. `known_first`
    /// keeps the file's order of the two.
    pub(crate) fn deleted_sketch_mid_planes(
        &self,
        options: &[Value],
        origin: Vec3,
        normal: Vec3,
        known_first: bool,
    ) -> Vec<(Value, Value)> {
        let mut out = Vec::new();
        for a in options {
            let Some((p, n)) = self.option_plane(a) else {
                continue;
            };
            let (q, m) = mirrored(p, n, origin, normal);
            let found = self.planes_lying_in(q, m);
            if crate::tracing() {
                eprintln!(
                    "import: a mid plane's input of a deleted sketch: mirrored at {q:?} normal {m:?}, \
                     {} planes of the replay there",
                    found.len()
                );
            }
            for b in found.into_iter().filter(|b| b != a) {
                out.push(if known_first {
                    (a.clone(), b)
                } else {
                    (b, a.clone())
                });
            }
        }
        out
    }

    /// A plane option's point and unit normal (mm): an origin plane, an
    /// imported construction plane, a planar face of the replay, or a
    /// plane fixed by its origin and normal.
    fn option_plane(&self, v: &Value) -> Option<(Vec3, Vec3)> {
        match v {
            Value::String(s) => match s.as_str() {
                "xy" => Some(([0.0; 3], [0.0, 0.0, 1.0])),
                "xz" => Some(([0.0; 3], [0.0, 1.0, 0.0])),
                "yz" => Some(([0.0; 3], [1.0, 0.0, 0.0])),
                uid => match self.doc.datum(uid.parse().ok()?) {
                    Some(Datum::Plane(p)) => {
                        let f = p.frame();
                        Some((f.origin, geom::normal(&f)))
                    }
                    _ => None,
                },
            },
            Value::Object(o) => {
                if let (Some(body), Some(face)) = (
                    o.get("body").and_then(Value::as_str),
                    o.get("face").and_then(Value::as_str),
                ) {
                    return refs::planar_faces(self.doc)
                        .into_iter()
                        .find(|(b, f, _)| b.to_string() == body && f.to_string() == face)
                        .map(|(_, _, p)| (p.origin, p.normal));
                }
                let vec = |k: &str| serde_json::from_value::<Vec3>(o.get(k)?.clone()).ok();
                Some((vec("origin")?, geom::unit(vec("normal")?)?))
            }
            _ => None,
        }
    }

    /// The origin planes, planar faces and imported construction planes
    /// of the replay lying in the plane through `point` with `normal`
    /// (mm), either way round.
    fn planes_lying_in(&self, point: Vec3, normal: Vec3) -> Vec<Value> {
        let Some(normal) = geom::unit(normal) else {
            return Vec::new();
        };
        // Within the import's geometric tolerance (mitcad#224).
        let tolerance = refs::geometric_tolerance();
        let on = |p: Vec3, m: Vec3| {
            geom::norm(geom::cross(normal, m)) < PARALLEL
                && geom::dot(geom::sub(p, point), normal).abs() < tolerance
        };
        let mut out = Vec::new();
        for (text, axis) in [("xy", 2), ("xz", 1), ("yz", 0)] {
            let mut m = [0.0; 3];
            m[axis] = 1.0;
            if on([0.0; 3], m) {
                out.push(json!(text));
            }
        }
        for (body, face, p) in refs::planar_faces(self.doc) {
            if on(p.origin, p.normal) {
                out.push(json!({"body": body.to_string(), "face": face.to_string()}));
            }
        }
        let mut planes: Vec<_> = self.features.values().copied().collect();
        planes.sort();
        planes.dedup();
        for uid in planes {
            if let Some(Datum::Plane(p)) = self.doc.datum(uid) {
                let f = p.frame();
                if on(f.origin, geom::normal(&f)) {
                    out.push(json!(uid.to_string()));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plane 30 mm along y, mirrored about the plane at y = 15 mm, is
    /// the XZ plane, its normal turned round; a plane at right angles to
    /// the mirror keeps its place and normal.
    #[test]
    fn a_plane_mirrored_about_a_mid_plane() {
        let (q, m) = mirrored(
            [5.0, 30.0, 7.0],
            [0.0, 1.0, 0.0],
            [0.0, 15.0, 0.0],
            [0.0, 1.0, 0.0],
        );
        assert!(geom::distance(q, [5.0, 0.0, 7.0]) < 1e-12, "{q:?}");
        assert!(geom::distance(m, [0.0, -1.0, 0.0]) < 1e-12, "{m:?}");
        let (q, m) = mirrored(
            [2.0, 3.0, 4.0],
            [1.0, 0.0, 0.0],
            [0.0, 15.0, 0.0],
            [0.0, 1.0, 0.0],
        );
        assert!(geom::distance(q, [2.0, 27.0, 4.0]) < 1e-12, "{q:?}");
        assert!(geom::distance(m, [1.0, 0.0, 0.0]) < 1e-12, "{m:?}");
    }
}
