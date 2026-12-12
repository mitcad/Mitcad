// SPDX-License-Identifier: MIT
//! The faces an offset of faces moved, proven by the file's history where
//! the replay has no face for its face inputs (mitcad#4376).
//!
//! An offset of faces moves each selected face along its normal by the
//! signed distance. Between the history's state before the item and the
//! state after it, a planar face that moved keeps its normal and its plane
//! lies the distance's length away; a cylindrical one keeps its axis and
//! its radius changes by the distance's length; a cone follows no offset.
//! The replay's faces the state after no longer has (each point off every
//! face of the changed bodies after it, [`refs::lost_faces`]) are the faces
//! the item changed; when each of them lies on a plane, cylinder or cone,
//! and those of them that follow the offset number exactly the item's
//! distinct face inputs, they are the selection. Any other count leaves
//! the selection unproven.

use mitcad_dump::Vec3;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::{BodyUid, FaceName};
use serde_json::{Value, json};

use crate::geom;
use crate::history::Sig;
use crate::{Candidate, Importer, InputProvenance, refs};

/// Parallel unit directions differ by at most this much (as the sine of
/// their angle).
const PARALLEL: f64 = 1e-6;

/// Whether `before`, a face's surface in the state before the offset, has
/// a counterpart in `after` moved by `distance` (mm, its length only)
/// along its normal, within `tolerance` (mm): a plane of the same normal
/// that far away, a cylinder on the same axis with its radius that much
/// larger or smaller. A cone or any other surface follows no offset.
pub(crate) fn follows_offset(
    before: &SurfaceGeometry,
    after: &[SurfaceGeometry],
    distance: f64,
    tolerance: f64,
) -> bool {
    let d = distance.abs();
    if d.is_nan() || d <= tolerance {
        return false;
    }
    let parallel = |a: Vec3, b: Vec3| match (geom::unit(a), geom::unit(b)) {
        (Some(a), Some(b)) => geom::norm(geom::cross(a, b)) <= PARALLEL,
        _ => false,
    };
    match *before {
        SurfaceGeometry::Plane { origin, normal } => {
            let Some(n) = geom::unit(normal) else {
                return false;
            };
            after.iter().any(|s| match *s {
                SurfaceGeometry::Plane {
                    origin: o,
                    normal: m,
                } => {
                    parallel(n, m)
                        && (geom::dot(geom::sub(o, origin), n).abs() - d).abs() <= tolerance
                }
                _ => false,
            })
        }
        SurfaceGeometry::Cylinder {
            origin,
            axis,
            radius,
        } => {
            let Some(a) = geom::unit(axis) else {
                return false;
            };
            after.iter().any(|s| match *s {
                SurfaceGeometry::Cylinder {
                    origin: o,
                    axis: b,
                    radius: r,
                } => {
                    let off = geom::sub(o, origin);
                    let across = geom::norm(geom::sub(off, geom::scale(a, geom::dot(off, a))));
                    parallel(a, b)
                        && across <= tolerance
                        && ((r - radius).abs() - d).abs() <= tolerance
                }
                _ => false,
            })
        }
        _ => false,
    }
}

/// The selection of an offset of faces among `changed`, the faces (with
/// their surfaces in the state before) the state after no longer has:
/// those that follow the offset ([`follows_offset`]) when each changed face
/// lies on a plane, cylinder or cone and they number exactly `members`, the
/// item's distinct face inputs. `None` otherwise.
pub(crate) fn offset_selection<T: Clone>(
    changed: &[(T, SurfaceGeometry)],
    after: &[SurfaceGeometry],
    distance: f64,
    members: usize,
    tolerance: f64,
) -> Option<Vec<T>> {
    let analytic = |s: &SurfaceGeometry| {
        matches!(
            s,
            SurfaceGeometry::Plane { .. }
                | SurfaceGeometry::Cylinder { .. }
                | SurfaceGeometry::Cone { .. }
        )
    };
    if members == 0 || changed.is_empty() || !changed.iter().all(|(_, s)| analytic(s)) {
        return None;
    }
    let moved: Vec<T> = changed
        .iter()
        .filter(|(_, s)| follows_offset(s, after, distance, tolerance))
        .map(|(t, _)| t.clone())
        .collect();
    (moved.len() == members).then_some(moved)
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// An offset of faces whose faces the replay does not have
    /// (mitcad#4376): the faces the history shows moved by `distance_mm`
    /// along their normals ([`offset_selection`]), in the states the item
    /// may have made, each as a candidate the history checks, offset by
    /// `distance` (the item's parameter). None without a history, or where
    /// no state proves the selection.
    pub(crate) fn offset_faces_by_history(
        &mut self,
        members: usize,
        distance_mm: f64,
        distance: &Value,
    ) -> Option<Vec<Candidate>> {
        if !self.oracle.enabled {
            return None;
        }
        let tolerance = refs::geometric_tolerance();
        let stored = self.stored_counterparts();
        let kernel = self.doc.kernel();
        let bodies: Vec<(BodyUid, K::Shape, Option<Sig>)> = crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| {
                let sig = stored.get(&b.uid).copied();
                (
                    b.uid,
                    b.shape.clone(),
                    sig.or_else(|| Sig::of(kernel, b.shape)),
                )
            })
            .collect();
        let mut candidates: Vec<Candidate> = Vec::new();
        for q in self.lookahead(3) {
            let kernel = self.doc.kernel();
            let Ok(state) = self.oracle.state(kernel, q).map(<[_]>::to_vec) else {
                continue;
            };
            // The replay's bodies without an equal in the state, against
            // the state's without one in the replay.
            let mut used = vec![false; state.len()];
            let mut changed = Vec::new();
            for (uid, shape, sig) in &bodies {
                let same =
                    sig.and_then(|s| (0..state.len()).find(|&j| !used[j] && state[j].1.same(&s)));
                match same {
                    Some(j) => used[j] = true,
                    None if sig.is_some() => changed.push((*uid, shape)),
                    None => {}
                }
            }
            let after: Vec<&K::Shape> = state
                .iter()
                .zip(&used)
                .filter(|(_, u)| !**u)
                .map(|((b, _), _)| &b.shape)
                .collect();
            if changed.is_empty() || after.is_empty() {
                continue;
            }
            let surfaces: Vec<SurfaceGeometry> = after
                .iter()
                .flat_map(|s| kernel.face_geometries(s).unwrap_or_default())
                .map(|(_, s)| s)
                .collect();
            let mut lost_faces: Vec<((BodyUid, FaceName), SurfaceGeometry)> = Vec::new();
            for (uid, shape) in changed {
                crate::tick();
                let Ok(lost) = refs::lost_faces(kernel, shape, &after) else {
                    continue;
                };
                for (names, surface) in kernel.face_geometries(shape).unwrap_or_default() {
                    let Some(name) = names.first().and_then(|n| n.parse::<FaceName>().ok()) else {
                        continue;
                    };
                    if lost.contains(&name) {
                        lost_faces.push(((uid, name), surface));
                    }
                }
            }
            let Some(selection) =
                offset_selection(&lost_faces, &surfaces, distance_mm, members, tolerance)
            else {
                continue;
            };
            let mut by_body: Vec<(BodyUid, Vec<String>)> = Vec::new();
            for (b, f) in selection {
                match by_body.iter_mut().find(|(x, _)| *x == b) {
                    Some((_, faces)) => faces.push(f.to_string()),
                    None => by_body.push((b, vec![f.to_string()])),
                }
            }
            let mut c = Candidate::new(Value::Null);
            c.defs = by_body
                .into_iter()
                .map(|(b, faces)| {
                    json!({"type": "offset_face", "body": b.to_string(),
                           "faces": faces, "distance": distance})
                })
                .collect();
            if candidates.iter().any(|x| x.defs == c.defs) {
                continue;
            }
            c.guess = true;
            c.input_provenance = InputProvenance::Inferred;
            c.note = Some("the offset faces found by the file's history".to_owned());
            candidates.push(c);
        }
        (!candidates.is_empty()).then_some(candidates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(z: f64) -> SurfaceGeometry {
        SurfaceGeometry::Plane {
            origin: [0.0, 0.0, z],
            normal: [0.0, 0.0, 1.0],
        }
    }

    fn cylinder(radius: f64) -> SurfaceGeometry {
        SurfaceGeometry::Cylinder {
            origin: [1.0, 2.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius,
        }
    }

    #[test]
    fn planes_and_cylinders_follow_an_offset_by_its_length() {
        let after = [plane(12.0), cylinder(3.0)];
        // A plane 2 mm away along its normal, either way.
        assert!(follows_offset(&plane(10.0), &after, 2.0, 0.01));
        assert!(follows_offset(&plane(14.0), &after, -2.0, 0.01));
        // Within the tolerance, not beyond it.
        assert!(follows_offset(&plane(10.005), &after, 2.0, 0.01));
        assert!(!follows_offset(&plane(10.5), &after, 2.0, 0.01));
        // A tilted plane does not.
        let tilted = SurfaceGeometry::Plane {
            origin: [0.0, 0.0, 10.0],
            normal: [0.0, 1.0, 1.0],
        };
        assert!(!follows_offset(&tilted, &after, 2.0, 0.01));
        // A cylinder on the same axis, its radius 2 mm larger or smaller.
        assert!(follows_offset(&cylinder(5.0), &after, 2.0, 0.01));
        assert!(follows_offset(&cylinder(1.0), &after, 2.0, 0.01));
        // Off its axis it does not.
        let moved = SurfaceGeometry::Cylinder {
            origin: [1.5, 2.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: 5.0,
        };
        assert!(!follows_offset(&moved, &after, 2.0, 0.01));
        // A cone follows no offset, and no distance proves nothing.
        let cone = SurfaceGeometry::Cone {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: 3.0,
            half_angle: 0.3,
        };
        assert!(!follows_offset(&cone, &after, 2.0, 0.01));
        assert!(!follows_offset(&plane(12.0), &after, 0.0, 0.01));
    }

    #[test]
    fn the_selection_is_the_moved_faces_when_they_number_the_inputs() {
        let after = [plane(12.0), cylinder(3.0), plane(-1.0)];
        let changed = [
            ("top", plane(10.0)),
            ("bore", cylinder(5.0)),
            // A chamfer's cone the offset rebuilt.
            (
                "chamfer",
                SurfaceGeometry::Cone {
                    origin: [0.0; 3],
                    axis: [0.0, 0.0, 1.0],
                    radius: 3.0,
                    half_angle: 0.3,
                },
            ),
        ];
        assert_eq!(
            offset_selection(&changed, &after, 2.0, 2, 0.01),
            Some(vec!["top", "bore"])
        );
        // Another count of inputs: unproven.
        assert_eq!(offset_selection(&changed, &after, 2.0, 1, 0.01), None);
        assert_eq!(offset_selection(&changed, &after, 2.0, 3, 0.01), None);
        // A changed face on another surface leaves the reading out.
        let mut other = changed.to_vec();
        other.push((
            "blend",
            SurfaceGeometry::Torus {
                center: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
                major_radius: 5.0,
                minor_radius: 1.0,
            },
        ));
        assert_eq!(offset_selection(&other, &after, 2.0, 2, 0.01), None);
    }
}
