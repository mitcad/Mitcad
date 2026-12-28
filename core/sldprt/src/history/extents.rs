// SPDX-License-Identifier: MIT
//! An extrusion's sides, drafts, start offset and direction (mitcad#6526).
//!
//! - **The second side.** An end condition's byte 2 is 1 where the
//!   extrusion goes one way and 0 where it goes both; the u32 at 20 is then
//!   the second side's type, as the u16 at 16 is the first's *(1,614 parts:
//!   through all with through all on a family of bars' slot cuts, blind
//!   with blind on 12 parts, each with a `D1` and a `D2`; NIST's CTC 2:
//!   a boss 40 mm one way and up to the next face the other)*. Byte 2 is 0
//!   on some blind extrusions with a `D1` alone too: a blind second side
//!   needs its `D2`.
//! - **The dimensions.** `D1` and `D2` are the two sides' depths, `D3` and
//!   `D4` their drafts, `D19` how far from its sketch it starts *(parts of
//!   older versions keep all of `D1` to `D4`, the unused ones 0)*. A thin
//!   wall's `D5` and `D6` are its thicknesses and `D7` the radius of
//!   roundings it does not have *(5 mm on every one, walls of 0.01 mm
//!   among them)*.
//! - **Which way a draft leans** is read from the extrusion's own walls on
//!   the stored bodies ([`leans_out`]); where none is left, from the
//!   draft's angle dimension ([`leans_by_its_dimension`]), whose three
//!   points are measured from: a point of the profile's outline at the
//!   start and one a millimetre along the extrusion and one along the
//!   leaning wall from it *(NIST's FTC 7: on its four extrusions whose walls
//!   are stored, both agree)*.
//! - **The start.** An extrusion that starts off its sketch keeps the
//!   offset's dimension (`D19`) in its start condition, whose last 32 bytes
//!   begin with a u32 1 where the offset goes against the sketch's normal
//!   and 0 along it *(CTC 2: on all seven whose dimension runs along the
//!   normal, that direction agrees)*.
//! - **A direction of its own.** Where the end condition holds a direction
//!   (`moDirectionSpec_c`) in place of its first u16 0, that object names a
//!   line or a plane and keeps the line's length, start and unit direction,
//!   or the plane's extents, origin and normal; it ends with a u32 3, after
//!   which the end condition goes on as usual ([`along_direction`]).
//!
//! Lengths are in metres.

use serde_json::{Value, json};

use super::archive::{f64_at, u16_at, u32_at};
use super::faces::{StoredFace, V};
use super::sketch::{Frame, Sketch};

const CM: f64 = 100.0;

/// End condition types.
const BLIND: u32 = 0;
const THROUGH_ALL: u32 = 1;
const UP_TO_NEXT: u32 = 2;
const UP_TO_SURFACE: u32 = 4;

const DIRECTION_CLASS: &[u8] = b"moDirectionSpec_c";

/// How far past a direction object's marker the end condition goes on.
const DIRECTION_REACH: usize = 1200;

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The type of an extrusion's second side: the end condition at `at`
/// (`design::end_condition`'s place) goes both ways.
pub fn second_type(d: &[u8], at: usize) -> Option<u32> {
    (d.get(at + 2) == Some(&0))
        .then(|| u32_at(d, at + 20))
        .flatten()
        .filter(|&kind| kind <= 10)
}

/// One side of an extrusion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Side {
    pub kind: u32,
    pub depth: Option<f64>,
    /// Its draft (radians; positive widens it away from its start).
    pub draft: Option<f64>,
}

/// A side as an extent definition; `positive` where it goes along the
/// sketch's normal, `surface` the face it goes up to.
fn definition(side: Side, positive: bool, surface: Option<&Value>) -> Result<Value, String> {
    let what = |why: &str| Err(why.to_owned());
    match (side.kind, side.depth) {
        (BLIND, Some(depth)) => Ok(json!({"_type": "DistanceExtentDefinition",
            "distance": {"kind": "parameter", "value": depth * CM, "unit": "cm"}})),
        (BLIND, None) => what("the depth of one of its sides was not read"),
        (THROUGH_ALL, _) => {
            Ok(json!({"_type": "ThroughAllExtentDefinition", "isPositiveDirection": positive}))
        }
        (UP_TO_NEXT, _) => {
            Ok(json!({"_type": "ToNextExtentDefinition", "isPositiveDirection": positive}))
        }
        (UP_TO_SURFACE, _) => match surface {
            Some(face) => Ok(json!({"_type": "ToEntityExtentDefinition", "entity": face})),
            None => {
                what("the face its end condition goes up to was not found on the stored bodies")
            }
        },
        _ => what("the end condition of one of its sides is not translated yet"),
    }
}

/// Whether an extrusion of these two types comes in with both its sides.
pub fn both_read(first: u32, second: u32, second_depth: Option<f64>) -> bool {
    matches!(first, BLIND | THROUGH_ALL | UP_TO_NEXT | UP_TO_SURFACE)
        && match second {
            BLIND => second_depth.is_some(),
            THROUGH_ALL | UP_TO_NEXT => true,
            _ => false,
        }
}

/// An extrusion both ways: MitCad's first side goes along the sketch's
/// normal; `along` where the file's first one does. `surface` is the face
/// the file's first side goes up to.
pub fn two_sides(
    first: Side,
    second: Side,
    along: bool,
    surface: Option<&Value>,
) -> Result<Value, String> {
    let a = definition(first, along, surface)?;
    let b = definition(second, !along, None)?;
    let ((one, d1), (two, d2)) = if along {
        ((a, first.draft), (b, second.draft))
    } else {
        ((b, second.draft), (a, first.draft))
    };
    let mut out = json!({"extentType": "TwoSidesFeatureExtentType", "hasTwoExtents": true,
                         "extentOne": one, "extentTwo": two});
    if let Some(v) = d1 {
        out["taperAngleOne"] = angle(v);
    }
    if let Some(v) = d2 {
        out["taperAngleTwo"] = angle(v);
    }
    Ok(out)
}

/// An angle (radians) as a dump's parameter.
pub fn angle(v: f64) -> Value {
    json!({"kind": "parameter", "value": v, "unit": "rad"})
}

/// Whether feature `feature`'s walls lean outwards by `draft` (radians)
/// along `direction` (a unit vector) from its start (a point `start` of
/// the start's plane): its profile grows. From the stored faces its own
/// feature names on that side of the start: a planar wall's outward normal
/// leans back from the direction by the draft where an addition grows, a
/// conical one's radius grows; a cut's walls are the space's it emptied,
/// the other way round. None where no such wall is stored or they
/// disagree.
pub fn leans_out(
    faces: &[StoredFace],
    feature: u32,
    direction: V,
    start: V,
    draft: f64,
    cut: bool,
) -> Option<bool> {
    let own = |f: &&StoredFace| {
        f.ids
            .iter()
            .any(|n| n.get(1).is_some_and(|&id| id == i64::from(feature)))
    };
    // (Beyond the start: a second side's walls lean the other way.)
    let ahead = |f: &StoredFace| {
        let (mut sum, mut n) = (0.0, 0.0);
        for p in f.loops.iter().flatten() {
            sum += dot([0, 1, 2].map(|i| p[i] - start[i]), direction);
            n += 1.0;
        }
        n > 0.0 && sum / n > 0.0
    };
    let mut found: Option<bool> = None;
    for face in faces.iter().filter(own).filter(|f| ahead(f)) {
        let grows = if let Some((_, normal)) = face.plane {
            let lean = dot(normal, direction);
            if (lean.abs() - draft.sin()).abs() > 1e-6 {
                continue;
            }
            (lean < 0.0) != cut
        } else if let Some(cone) = face.cone {
            let along = dot(cone.axis, direction);
            if (along.abs() - 1.0).abs() > 1e-9 || (cone.half_angle.abs() - draft).abs() > 1e-6 {
                continue;
            }
            // Its radius grows along the direction; a hole's cone in an
            // addition, or a post's in a cut, closes where the profile
            // grows.
            let wider = (cone.half_angle > 0.0) == (along > 0.0);
            wider == (cone.material_inside != cut)
        } else {
            continue;
        };
        match found {
            Some(f) if f != grows => return None,
            _ => found = Some(grows),
        }
    }
    found
}

/// Whether a draft's profile grows along `way` (a unit vector, the sketch's
/// normal or against it), by the points of its angle dimension: one along
/// the direction from the angle's apex, one along the leaning wall, and the
/// apex, a point of the profile's outline ([`super::thin::leads_out`]).
pub fn leans_by_its_dimension(
    points: &[V; 3],
    sketch: &Sketch,
    frame: &Frame,
    way: V,
) -> Option<bool> {
    let from = |p: V, q: V| -> V { std::array::from_fn(|i| p[i] - q[i]) };
    let [ahead, wall, apex] = *points;
    // The angle is measured from the direction itself.
    let ahead = from(ahead, apex);
    let size = dot(ahead, ahead).sqrt();
    if size < 1e-6 || dot(ahead, way).abs() < size * (1.0 - 1e-9) {
        return None;
    }
    let up = from(wall, apex);
    let rise = dot(up, way);
    if rise.abs() < 1e-6 {
        return None;
    }
    // Where the wall goes from the outline as it rises along `way`.
    let lean = [0, 1, 2].map(|i| (up[i] - rise * way[i]) / rise);
    let (x, y) = (frame.axis(0), frame.axis(1));
    let at = from(apex, frame.origin);
    super::thin::leads_out(
        sketch,
        (dot(at, x), dot(at, y)),
        (dot(lean, x), dot(lean, y)),
    )
}

/// Which way an extrusion that starts off its sketch lies from it: true
/// along the sketch's normal, false against it; `to` is the end of its
/// span (the next node's start).
pub fn starts_along_normal(d: &[u8], to: usize) -> Option<bool> {
    let at = to.checked_sub(32)?;
    let zero = |a: usize, b: usize| d.get(a..b).is_some_and(|s| s.iter().all(|&x| x == 0));
    let against = u32_at(d, at).filter(|&v| v <= 1)?;
    (zero(at + 4, at + 20)
        && f64_at(d, at + 20).is_some_and(|v| v == 0.0 || (1e-9..1e-3).contains(&v))
        && matches!(u32_at(d, at + 28), Some(0 | 1 | u32::MAX)))
    .then_some(against == 0)
}

/// The unit direction a direction object keeps, its doubles from `at` on:
/// a line's (two zeros, its length, its start, its direction) or a plane's
/// normal (its extents about its middle, its origin, its normal; a zero
/// first in newer versions).
fn direction_at(d: &[u8], at: usize) -> Option<V> {
    let v: Vec<f64> = (0..11)
        .map(|i| f64_at(d, at + 8 * i))
        .collect::<Option<_>>()?;
    let unit = |k: usize| -> Option<V> {
        let u = [v[k], v[k + 1], v[k + 2]];
        (u.iter().all(|x| x.is_finite()) && (dot(u, u) - 1.0).abs() < 1e-9).then_some(u)
    };
    let opposite = |a: f64, b: f64| a != 0.0 && a.is_finite() && (a + b).abs() <= 1e-9 * a.abs();
    if v[0] == 0.0 && v[1] == 0.0 && v[2] > 1e-9 {
        return unit(6);
    }
    if v[0] == 0.0 && opposite(v[1], v[2]) && opposite(v[3], v[4]) {
        return unit(8);
    }
    if opposite(v[0], v[1]) && opposite(v[2], v[3]) {
        return unit(7);
    }
    None
}

/// An end condition along a direction of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Along {
    pub kind: u16,
    pub reversed: bool,
    /// Where its fields lie as an end condition's without a direction do
    /// (its byte 2 at `at + 2`).
    pub at: usize,
    /// The direction (None where its object is laid out otherwise).
    pub direction: Option<V>,
}

/// The end condition in `d[start..end]` that holds a direction: the class
/// tag of the stream's end conditions (`tag`), the direction object
/// (declared, or a reference to its class, then the u32 1 and u16 1 and the
/// line's or plane's reference), two i32s -12345, and after its last u32 3
/// the end condition's own fields.
pub fn along_direction(d: &[u8], start: usize, end: usize, tag: Option<u16>) -> Option<Along> {
    let tag = tag?;
    let end = end.min(d.len());
    let class = |q: usize| u16_at(d, q).is_some_and(|t| t & 0x8000 != 0 && t != 0x8000);
    let declared = |q: usize| {
        d.get(q..q + 2) == Some(&[0xff, 0xff][..])
            && d.get(q + 6..q + 6 + DIRECTION_CLASS.len()) == Some(DIRECTION_CLASS)
    };
    let referenced = |q: usize| {
        class(q)
            && u16_at(d, q) != Some(u16::MAX)
            && u32_at(d, q + 2) == Some(1)
            && u16_at(d, q + 6) == Some(1)
            && class(q + 8)
    };
    let object = (start..end.saturating_sub(12))
        .filter(|&q| u16_at(d, q) == Some(tag))
        .map(|q| q + 2)
        .find(|&q| declared(q) || referenced(q))?;
    const MARK: [u8; 8] = [0xc7, 0xcf, 0xff, 0xff, 0xc7, 0xcf, 0xff, 0xff];
    let mark = super::archive::find(&d[..end], &MARK, object)?;
    let zero = |a: usize, b: usize| d.get(a..b).is_some_and(|s| s.iter().all(|&x| x == 0));
    let last = end.min(mark + DIRECTION_REACH).saturating_sub(28);
    (mark + 16..last).find_map(|r| {
        // (Its last u32 3, then byte 2 of the end condition.)
        let at = r + 2;
        (u32_at(d, r) == Some(3)
            && u32_at(d, at + 2).is_some_and(|v| v <= 1)
            && u32_at(d, at + 6).is_some_and(|v| v <= 1)
            && zero(at + 12, at + 16)
            && zero(at + 18, at + 20))
        .then(|| {
            let reversed = u16_at(d, at + 10).filter(|&v| v <= 1)? == 1;
            let kind = u16_at(d, at + 16).filter(|&v| v <= 10)?;
            Some(Along {
                kind,
                reversed,
                at,
                direction: direction_at(d, mark + 16),
            })
        })
        .flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::faces::Cone;

    const UP: V = [0.0, 0.0, 1.0];

    fn blind(depth: f64, draft: Option<f64>) -> Side {
        Side {
            kind: BLIND,
            depth: Some(depth),
            draft,
        }
    }

    #[test]
    fn the_second_side_s_type_where_it_goes_both_ways() {
        let mut d = vec![0u8; 40];
        d[16] = 1;
        d[20] = 1;
        assert_eq!(second_type(&d, 0), Some(THROUGH_ALL));
        // One way: what lies at its second type's place is no type.
        d[2] = 1;
        assert_eq!(second_type(&d, 0), None);
        d[2] = 0;
        d[21] = 0x85;
        assert_eq!(second_type(&d, 0), None);
        // A blind second side needs its depth.
        assert!(both_read(THROUGH_ALL, THROUGH_ALL, None));
        assert!(both_read(BLIND, UP_TO_NEXT, None));
        assert!(!both_read(BLIND, BLIND, None));
        assert!(both_read(BLIND, BLIND, Some(0.01)));
        assert!(!both_read(BLIND, UP_TO_SURFACE, None));
    }

    #[test]
    fn the_first_side_goes_along_the_normal() {
        let next = Side {
            kind: UP_TO_NEXT,
            depth: None,
            draft: None,
        };
        // A boss 40 mm against the normal, up to the next face along it.
        let e = two_sides(blind(0.04, Some(0.1)), next, false, None).expect("both");
        assert_eq!(e["extentOne"]["_type"], "ToNextExtentDefinition");
        assert_eq!(e["extentOne"]["isPositiveDirection"], true);
        assert_eq!(e["extentTwo"]["distance"]["value"], 4.0);
        assert_eq!(e["taperAngleTwo"]["value"], 0.1);
        assert!(e.get("taperAngleOne").is_none());
        let through = Side {
            kind: THROUGH_ALL,
            ..next
        };
        let e = two_sides(through, through, true, None).expect("both");
        assert_eq!(e["extentOne"]["_type"], "ThroughAllExtentDefinition");
        assert_eq!(e["extentTwo"]["_type"], "ThroughAllExtentDefinition");
        let face = Side {
            kind: UP_TO_SURFACE,
            ..next
        };
        assert!(two_sides(face, through, true, None).is_err());
    }

    /// A wall of feature 7 above z = 0 with this outward normal.
    fn wall(normal: V, z: f64) -> StoredFace {
        StoredFace {
            ids: vec![vec![1, 7, 3, 0, 2]],
            plane: Some(([1.0, 0.0, z], normal)),
            loops: vec![vec![[1.0, 0.0, z], [1.0, 1.0, z], [1.0, 1.0, z + 0.1]]],
            ..StoredFace::default()
        }
    }

    #[test]
    fn a_draft_s_way_from_the_walls() {
        let a = 0.02f64;
        let out = wall([a.cos(), 0.0, -a.sin()], 0.0);
        let lean = |f: &[StoredFace], cut| leans_out(f, 7, UP, [0.0; 3], a, cut);
        // A boss whose walls face down grows upwards; a cut's walls facing
        // down close over it.
        assert_eq!(lean(std::slice::from_ref(&out), false), Some(true));
        assert_eq!(lean(std::slice::from_ref(&out), true), Some(false));
        let inward = wall([a.cos(), 0.0, a.sin()], 0.0);
        assert_eq!(lean(std::slice::from_ref(&inward), false), Some(false));
        // Walls that disagree, another lean, another feature: not told.
        assert_eq!(lean(&[out.clone(), inward.clone()], false), None);
        assert_eq!(
            leans_out(std::slice::from_ref(&out), 7, UP, [0.0; 3], 0.03, false),
            None
        );
        assert_eq!(
            leans_out(std::slice::from_ref(&out), 8, UP, [0.0; 3], a, false),
            None
        );
        // A second side's wall lies behind the start.
        assert_eq!(
            lean(&[out, wall([a.cos(), 0.0, a.sin()], -0.5)], false),
            Some(true)
        );
    }

    #[test]
    fn a_draft_s_way_from_a_rounded_corner_s_cone() {
        let a = 0.02f64;
        let cone = |axis: V, half_angle: f64, material_inside: bool| StoredFace {
            ids: vec![vec![1, 7, 3, 0, 2]],
            cone: Some(Cone {
                origin: [0.0; 3],
                axis,
                radius: 0.01,
                half_angle,
                material_inside,
            }),
            loops: vec![vec![[0.01, 0.0, 0.1]]],
            ..StoredFace::default()
        };
        let lean = |f: StoredFace, cut| leans_out(&[f], 7, UP, [0.0; 3], a, cut);
        assert_eq!(lean(cone(UP, a, true), false), Some(true));
        assert_eq!(lean(cone(UP, a, false), false), Some(false));
        assert_eq!(lean(cone(UP, a, false), true), Some(true));
        // The same cone with its axis the other way.
        assert_eq!(lean(cone([0.0, 0.0, -1.0], -a, true), false), Some(true));
    }

    /// An end condition of tag 0x8620 with a declared direction whose
    /// doubles are `v`, one way, blind.
    fn directed(v: &[f64]) -> Vec<u8> {
        let mut d = vec![0u8; 6];
        d.extend([0x20, 0x86, 0xff, 0xff, 1, 0]);
        d.extend((DIRECTION_CLASS.len() as u16).to_le_bytes());
        d.extend(DIRECTION_CLASS);
        d.extend([0u8; 30]);
        d.extend([0xc7, 0xcf, 0xff, 0xff, 0xc7, 0xcf, 0xff, 0xff]);
        d.extend([0, 0, 0, 0, 0x10, 0x27, 0, 0]);
        for x in v {
            d.extend(x.to_le_bytes());
        }
        d.extend([0u8; 40]);
        d.extend([3, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0]);
        d.extend([0u8; 40]);
        d
    }

    #[test]
    fn an_end_condition_along_a_line_or_a_plane_s_normal() {
        let line = directed(&[0.0, 0.0, 0.3, -0.1, 0.2, 0.1, 1.0, 0.0, 0.0, 0.0, 0.0]);
        let found = along_direction(&line, 0, line.len(), Some(0x8620)).expect("along");
        assert_eq!((found.kind, found.reversed), (0, true));
        assert_eq!(found.direction, Some([1.0, 0.0, 0.0]));
        assert_eq!(line[found.at + 2], 1);
        let plane = directed(&[0.0, -1.0, 1.0, 1.0, -1.0, 0.0, 0.02, 0.0, 0.0, 1.0, 0.0]);
        let found = along_direction(&plane, 0, plane.len(), Some(0x8620)).expect("along");
        assert_eq!(found.direction, Some([0.0, 1.0, 0.0]));
        let older = directed(&[1.2, -1.2, 0.1, -0.1, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        let found = along_direction(&older, 0, older.len(), Some(0x8620)).expect("along");
        assert_eq!(found.direction, Some([0.0, 1.0, 0.0]));
        // Another stream's tag, or none.
        assert_eq!(along_direction(&line, 0, line.len(), Some(0x8621)), None);
        assert_eq!(along_direction(&line, 0, line.len(), None), None);
    }
}
