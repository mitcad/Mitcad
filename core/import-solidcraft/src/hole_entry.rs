// SPDX-License-Identifier: MIT
//! Where a hole placed at a position off every face starts, by the rule
//! SolidCraft evaluates it with (`hole_surface_start` in its
//! `crates/doc/src/eval.rs`; mitcad#7141), on the bodies the hole cuts:
//!
//! - over an opening in a flat face, in the face's plane: on that face;
//! - in the air: on the first face the drill enters ahead of it;
//! - inside a body: back against the drill on the face it came in by, but a
//!   free position (`position_in_component`) stays where it was put.

use mitcad_import_base::geom::{add, cross, distance, dot, scale, sub, unit};
use mitcad_model::kernel::KernelError;
use mitcad_model::{BodyUid, ComponentUid, FaceName, Kernel};
use mitcad_solidcraft::Feature;
use serde_json::Value;

use super::Importer;
use super::profile_picks::winds_round;

type V3 = [f64; 3];

/// Within this of a flat face's plane a position lies in it (mm).
const IN_PLANE: f64 = 1e-6;

/// Two edge ends this close are one corner of a face (mm).
const CORNER: f64 = 1e-3;

/// Where a hole starts whose position no face lies at.
pub(super) enum Entry {
    /// On a face, at a point of its surface (or in its plane, over an
    /// opening).
    Face { body: BodyUid, face: String, at: V3 },
    /// At its position, inside a body.
    Here,
}

/// Where the hole `f` at `p`, drilling along the unit vector `into`, starts.
/// None when it meets no body it cuts, or when the kernel cannot tell.
pub(super) fn entry<K: Kernel>(
    im: &Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
    p: V3,
    into: V3,
) -> Option<Entry> {
    let kernel = im.doc.kernel();
    let all = f.participants.is_empty() || f.participants.iter().any(|n| n == "*");
    let cut: Vec<BodyUid> = f
        .participants
        .iter()
        .filter_map(|n| im.body(n).ok())
        .collect();
    let mut bodies = im.component_bodies(component);
    bodies.retain(|b| all || cut.contains(b));
    for body in &bodies {
        if let Some(face) = over_an_opening(im, *body, p).ok()? {
            return Some(Entry::Face {
                body: *body,
                face,
                at: p,
            });
        }
    }
    let free = f
        .def
        .get("position_in_component")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut nearest: Option<(f64, BodyUid, V3)> = None;
    for body in bodies {
        let Some(shape) = im.doc.body_shape(body) else {
            continue;
        };
        let Some(bounds) = kernel.bounding_box(shape).ok()? else {
            continue;
        };
        // Past the body, whichever way it lies.
        let reach = 1.0 + bounds.corners().map(|c| distance(c, p)).fold(0.0, f64::max);
        let first = |way: V3| -> Result<Option<(f64, bool)>, KernelError> {
            let found = kernel.segment_crossings(shape, p, add(p, scale(way, reach)))?;
            Ok(found.first().map(|(t, enters)| (t * reach, *enters)))
        };
        let (away, at) = match first(into).ok()? {
            None => continue,
            Some((d, true)) => (d, add(p, scale(into, d))),
            // The drill leaves the body first: the position lies inside it.
            Some((_, false)) => {
                let back = scale(into, -1.0);
                let Some((d, _)) = first(back).ok()? else {
                    continue;
                };
                if free {
                    return Some(Entry::Here);
                }
                (d, add(p, scale(back, d)))
            }
        };
        if nearest.as_ref().is_none_or(|(d, ..)| away < *d) {
            nearest = Some((away, body, at));
        }
    }
    let (_, body, at) = nearest?;
    let face = im.face_of_body_at(body, at)?;
    Some(Entry::Face { body, face, at })
}

/// The flat face of `body` whose plane holds `p` over an opening in it: off
/// the face, but inside its outer boundary (not beside it, as in the notch of
/// an L-shaped face).
fn over_an_opening<K: Kernel>(
    im: &Importer<'_, '_, K>,
    body: BodyUid,
    p: V3,
) -> Result<Option<String>, KernelError> {
    let kernel = im.doc.kernel();
    let Some(shape) = im.doc.body_shape(body) else {
        return Ok(None);
    };
    for info in kernel.faces(shape)? {
        if info.surface != "plane" {
            continue;
        }
        let Some(text) = info.names.first() else {
            continue;
        };
        let Ok(name) = text.parse::<FaceName>() else {
            continue;
        };
        let plane = kernel.face_plane(shape, &name)?;
        if dot(sub(p, plane.origin), plane.normal).abs() > IN_PLANE {
            continue;
        }
        // The boundary is no nearer to `p` than the face is, so a polygon
        // closer to it than that has `p` on the same side as it has.
        let away = distance(kernel.face_point_normal(shape, &name, p)?.point, p);
        let edges = kernel.edge_polylines(shape, &[], &[name], away / 4.0, 0.2)?;
        let within = in_a_loop(edges, p, plane.normal, CORNER.min(away / 4.0))
            .ok_or_else(|| KernelError::failed("the boundary of a flat face does not close"))?;
        if within {
            return Ok(Some(text.clone()));
        }
    }
    Ok(None)
}

/// Whether `p` lies inside one of the closed loops the lines `pieces` make in
/// the plane square to `normal`, two ends within `join` being one corner. None
/// when they do not make closed loops, or loops that touch.
fn in_a_loop(mut pieces: Vec<Vec<V3>>, p: V3, normal: V3, join: f64) -> Option<bool> {
    let aside = if normal[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let x = unit(cross(aside, normal))?;
    let y = cross(normal, x);
    while let Some(mut run) = pieces.pop() {
        loop {
            let (start, end) = (*run.first()?, *run.last()?);
            if run.len() > 2 && distance(start, end) <= join {
                break;
            }
            let meets = |e: Option<&V3>| e.is_some_and(|e| distance(*e, end) <= join);
            let mut next =
                (0..pieces.len()).filter(|&i| meets(pieces[i].first()) || meets(pieces[i].last()));
            let (i, more) = (next.next()?, next.next());
            if more.is_some() {
                return None;
            }
            let mut piece = pieces.swap_remove(i);
            if !meets(piece.first()) {
                piece.reverse();
            }
            run.extend(piece.into_iter().skip(1));
        }
        let flat: Vec<[f64; 2]> = run
            .iter()
            .map(|q| {
                let d = sub(*q, p);
                [dot(d, x), dot(d, y)]
            })
            .collect();
        if winds_round(&flat, [0.0, 0.0]) {
            return Some(true);
        }
    }
    Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sides of a rectangle in the plane z = 5, each a line of its own,
    /// some running the other way.
    fn rectangle(min: [f64; 2], max: [f64; 2]) -> Vec<Vec<V3>> {
        let [a, b, c, d] = [
            [min[0], min[1], 5.0],
            [max[0], min[1], 5.0],
            [max[0], max[1], 5.0],
            [min[0], max[1], 5.0],
        ];
        vec![vec![a, b], vec![c, b], vec![c, d], vec![a, d]]
    }

    /// An opening lies inside the outer loop, the air beside the face in
    /// none; lines that do not close, or loops that touch, tell nothing.
    #[test]
    fn an_opening_is_told_from_the_air_beside_a_face() {
        let up = [0.0, 0.0, 1.0];
        let inside =
            |pieces: Vec<Vec<V3>>, p: [f64; 2]| in_a_loop(pieces, [p[0], p[1], 5.0], up, 1e-3);
        let mut face = rectangle([0.0, 0.0], [20.0, 10.0]);
        face.extend(rectangle([5.0, 2.0], [9.0, 6.0]));
        assert_eq!(inside(face.clone(), [7.0, 4.0]), Some(true));
        assert_eq!(inside(face.clone(), [30.0, 4.0]), Some(false));
        face.pop();
        assert_eq!(inside(face, [30.0, 4.0]), None);
        let mut touching = rectangle([0.0, 0.0], [20.0, 10.0]);
        touching.extend(rectangle([16.0, 6.0], [20.0, 10.0]));
        assert_eq!(inside(touching, [18.0, 8.0]), None);
        // A notch: the corner an L-shaped face leaves free.
        let l = [
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 4.0],
            [4.0, 4.0],
            [4.0, 10.0],
            [0.0, 10.0],
            [0.0, 0.0],
        ];
        let whole = vec![l.iter().map(|q| [q[0], q[1], 5.0]).collect::<Vec<V3>>()];
        assert_eq!(inside(whole.clone(), [12.0, 8.0]), Some(false));
        assert_eq!(inside(whole, [2.0, 8.0]), Some(true));
    }
}
