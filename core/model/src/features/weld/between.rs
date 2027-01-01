// SPDX-License-Identifier: MIT
//! What weld two parts of a frame take where they meet (mitcad#7286;
//! `reference/build.md`, "All welds of a frame"): read from the parts as
//! they are, before any Weld feature is made. The joint edges are the Weld
//! feature's own ([`super::all_joints`]) and so is the check of where along
//! one a weld fits ([`super::stretches::laid_of`]), so what is found here is
//! what the features then weld.
//!
//! - An edge in a corner between the parts takes a **fillet**.
//! - An edge where both parts end (flush ends, a miter) takes a **groove**.
//!
//! The size is given, or worked out from the thinner wall at the joint:
//! 0.7 times it, 2 mm at least, to the nearest half.

use mitcad_vec3::{dot, norm};

use super::{
    BodyUid, DEFAULT_ANGLE, EdgeName, FACE_PROBE, Joint, Kernel, Miss, Part, STEP, Transform, V3,
    Values, WeldType, add, all_joints, inverse, scale, stretches,
};

/// The least size worked out from a wall, mm.
pub const LEAST_SIZE: f64 = 2.0;

/// A weld for some edges of a joint.
#[derive(Debug, Clone, PartialEq)]
pub struct WeldFound {
    pub kind: WeldType,
    /// The part whose edges are welded, and the other.
    pub body: BodyUid,
    pub other: BodyUid,
    /// The edges, by their names on `body`.
    pub edges: Vec<EdgeName>,
    pub size: f64,
    /// The edges' whole length, mm.
    pub length: f64,
    /// The edges as polylines, in the coordinates the parts were placed in.
    pub lines: Vec<Vec<V3>>,
}

/// Why two parts take no weld.
#[derive(Debug, Clone, PartialEq)]
pub enum NoWeld {
    /// They do not meet.
    Apart,
    /// They meet, but no weld fits: why, in words.
    Unsuited(String),
}

/// The size from the thinner wall: 0.7 times it, at least [`LEAST_SIZE`],
/// rounded to the nearest half (one midway, up, also when the wall is
/// measured a hair thinner).
pub fn size_from_wall(wall: f64) -> f64 {
    ((1.4 * wall + 1e-4).round() / 2.0).max(LEAST_SIZE)
}

/// The values of a found weld: its size, the rest as a Weld feature has
/// them when they are left out.
fn values_of(kind: WeldType, size: f64) -> Result<Values, String> {
    let values = Values {
        kind,
        size,
        leg2: size,
        penetration: 0.0,
        angle: None,
        bevels: [DEFAULT_ANGLE / 2.0; 2],
        gaps: [0.0; 2],
        intermittent: None,
        spot_pitch: 0.0,
        bevel: size,
        gap: 0.0,
        deep: if kind == WeldType::Fillet { 0.0 } else { size },
        fill: true,
        rise: 0.0,
        cap: 0.0,
    };
    values.check()?;
    Ok(values)
}

/// Where the line through `at` along the unit vector `into` enters the part,
/// mm from `at` (of its entries the nearest, looked for from `back` mm before
/// it on), and how far it then runs in the material; None when it does not.
fn chord<K: Kernel>(
    k: &K,
    part: &Part<K::Shape>,
    at: V3,
    into: V3,
    back: f64,
) -> Option<(f64, f64)> {
    let start = add(at, scale(into, -back));
    let reach = part.reach(k, start);
    let hits = part
        .crossings(k, start, add(start, scale(into, reach)))
        .ok()?;
    let from = |i: usize| hits[i].0 * reach - back;
    let entry = (0..hits.len())
        .filter(|i| hits[*i].1)
        .min_by(|a, b| from(*a).abs().total_cmp(&from(*b).abs()))?;
    let left = (entry..hits.len()).find(|i| !hits[*i].1)?;
    Some((from(entry), from(left) - from(entry)))
}

/// The other part's wall behind its own side face where both parts end at
/// the joint edge: `into` runs back along the joint's plane and `nf` out of
/// the first part. The side face may lean from the joint (a miter's), so it
/// is found where two lines beside the joint enter it, and the wall is
/// measured square to it.
fn wall_beside<K: Kernel>(
    k: &K,
    other: &Part<K::Shape>,
    (m, into, nf): (V3, V3, V3),
) -> Option<f64> {
    let line = |depth: f64| chord(k, other, add(m, scale(nf, depth)), into, 10.0 * depth);
    let (near, through) = line(FACE_PROBE)?;
    let (far, _) = line(2.0 * FACE_PROBE)?;
    let along = add(scale(nf, FACE_PROBE), scale(into, far - near));
    Some(through * FACE_PROBE / norm(along))
}

/// The thinner of the two parts' walls at a joint edge.
fn thinner_wall<K: Kernel>(
    k: &K,
    joint: &Joint,
    (part, other): (&Part<K::Shape>, &Part<K::Shape>),
    ends: bool,
) -> f64 {
    let half = joint.path.length() / 2.0;
    let (m, d1, d2, nf, _) = joint.at(half);
    let ng = joint.path.motion(half).apply_vector(joint.ng);
    let into = scale(d1, -1.0);
    // Through the part along the joint's plane, and from that the wall
    // square to its side face: a line square to the face would leave a part
    // that leans over the joint (a gusset's tip, a miter) through the joint.
    let own = chord(k, part, add(m, d2), into, STEP).map(|(_, w)| w * dot(d1, ng));
    // Where both end at the edge, the other's wall beside it; else the wall
    // under the joint.
    let theirs = if ends {
        wall_beside(k, other, (m, into, nf))
    } else {
        chord(k, other, add(m, scale(d1, -10.0 * STEP)), nf, STEP).map(|(_, w)| w)
    };
    own.unwrap_or(f64::INFINITY)
        .min(theirs.unwrap_or(f64::INFINITY))
}

/// Whether the other part ends at the joint edge: its face does not go on
/// past it.
fn ends_there<K: Kernel>(k: &K, joint: &Joint, other: &Part<K::Shape>) -> Result<bool, String> {
    let (m, d1, _, _, _) = joint.at(joint.path.length() / 2.0);
    Ok(!other.on(k, &[add(m, scale(d1, FACE_PROBE))])?)
}

/// Whether an edge faces into a hollow the part closes round (a tube's
/// bore): looked for along the joint's plane, as a line square to a face
/// that leans over the joint leaves the hollow through its open end.
fn enclosed<K: Kernel>(k: &K, joint: &Joint, part: &Part<K::Shape>) -> Result<bool, String> {
    let half = joint.path.length() / 2.0;
    let (m, d1, d2, _, _) = joint.at(half);
    let ng = joint.path.motion(half).apply_vector(joint.ng);
    let from = add(add(m, d2), scale(ng, STEP));
    let reach = part.reach(k, from);
    Ok(!part
        .crossings(k, from, add(from, scale(d1, reach)))?
        .is_empty())
}

/// The welds of `part`'s edges on `other`: the corners' fillet and the
/// ends' groove; and the first reason an edge takes none.
fn welds_on<K: Kernel>(
    k: &K,
    part: &Part<K::Shape>,
    other: &Part<K::Shape>,
    given: Option<f64>,
) -> Result<(Vec<WeldFound>, Option<Miss>), String> {
    let mut why = None;
    let mut corners = Vec::new();
    let mut ends = Vec::new();
    let mut wall = f64::INFINITY;
    // (A weld across a gap is given its gap in Weld itself.)
    for joint in all_joints(k, part, other, 0.0)? {
        let joint = match joint {
            Ok(joint) => joint,
            Err(Miss::NotOnOther) => continue,
            Err(miss) => {
                why.get_or_insert(miss);
                continue;
            }
        };
        if enclosed(k, &joint, part)? {
            continue;
        }
        let at_end = ends_there(k, &joint, other)?;
        wall = wall.min(thinner_wall(k, &joint, (part, other), at_end));
        if at_end {
            ends.push(joint);
        } else {
            corners.push(joint);
        }
    }
    let size = match given {
        Some(size) => size,
        None if wall.is_finite() => size_from_wall(wall),
        None => LEAST_SIZE,
    };
    let mut found = Vec::new();
    for (kind, joints) in [(WeldType::Fillet, corners), (WeldType::Groove, ends)] {
        let values = values_of(kind, size)?;
        let mut weld = WeldFound {
            kind,
            body: part.uid,
            other: other.uid,
            edges: Vec::new(),
            size,
            length: 0.0,
            lines: Vec::new(),
        };
        for joint in joints {
            match stretches::laid_of(k, &values, joint, (part, other), true)? {
                // (Without the flat places a fillet leaves out, mitcad#7373.)
                Ok(laid) => {
                    for run in &laid.stretches {
                        weld.length += run.to - run.from;
                        weld.lines.push(laid.joint.path.points(run.from, run.to));
                    }
                    weld.edges.push(laid.joint.edge);
                }
                Err(Miss::Enclosed) => {}
                Err(miss) => {
                    why.get_or_insert(miss);
                }
            }
        }
        if !weld.edges.is_empty() {
            found.push(weld);
        }
    }
    Ok((found, why))
}

/// Whether the parts run into each other: a point of an edge of one deep in
/// the other.
fn overlap<K: Kernel>(
    k: &K,
    part: &Part<K::Shape>,
    other: &Part<K::Shape>,
) -> Result<bool, String> {
    let mut points = Vec::new();
    for info in k.edges(&part.shape).map_err(super::kernel_error)? {
        let Some(edge) = info.name.and_then(|n| n.parse::<EdgeName>().ok()) else {
            continue;
        };
        if let Some(path) = super::Path::of(&part.curve(k, &edge)?) {
            points.push(path.point(path.length() / 2.0));
        }
    }
    if points.is_empty() {
        return Ok(false);
    }
    let inside = other.inside(k, &points)?;
    let deep = other.distances(k, &points)?;
    Ok(inside
        .iter()
        .zip(&deep)
        .any(|(inside, d)| *inside && *d > 10.0 * STEP))
}

/// The welds two parts take where they meet, both placed in the same
/// coordinates, at the size `given` or the wall's.
pub(crate) fn between<K: Kernel>(
    k: &K,
    first: (BodyUid, K::Shape, Transform),
    second: (BodyUid, K::Shape, Transform),
    given: Option<f64>,
) -> Result<Vec<WeldFound>, NoWeld> {
    let part = |(uid, shape, out): (BodyUid, K::Shape, Transform)| Part {
        uid,
        shape,
        into: inverse(&out),
        out,
        // (Two components' bodies are never one; only the Weld feature asks
        // where they are seen.)
        link: None,
    };
    let (a, b) = (part(first), part(second));
    let failed = NoWeld::Unsuited;
    let (one, why_one) = welds_on(k, &a, &b, given).map_err(failed)?;
    let (two, why_two) = welds_on(k, &b, &a, given).map_err(failed)?;
    // The part whose edges take the most fillet, then the most weld.
    let score = |welds: &[WeldFound]| {
        let of = |kind: WeldType| {
            welds
                .iter()
                .filter(|w| w.kind == kind)
                .map(|w| w.length)
                .sum::<f64>()
        };
        (of(WeldType::Fillet), of(WeldType::Groove))
    };
    let (s1, s2) = (score(&one), score(&two));
    let second_wins = s2.0 > s1.0 + 1e-6 || ((s2.0 - s1.0).abs() <= 1e-6 && s2.1 > s1.1 + 1e-6);
    let found = if second_wins { two } else { one };
    if !found.is_empty() {
        return Ok(found);
    }
    if let Some(miss) = why_one.or(why_two) {
        return Err(NoWeld::Unsuited(miss.words().to_owned()));
    }
    if overlap(k, &a, &b).map_err(failed)? || overlap(k, &b, &a).map_err(failed)? {
        return Err(NoWeld::Unsuited("they run into each other".to_owned()));
    }
    Err(NoWeld::Apart)
}

impl<K: Kernel> crate::document::Document<K> {
    /// The welds two bodies take where they meet, each placed by its
    /// transform into the same coordinates, at the size `given` or worked
    /// out from the thinner wall.
    pub fn welds_between(
        &self,
        first: (BodyUid, Transform),
        second: (BodyUid, Transform),
        given: Option<f64>,
    ) -> Result<Vec<WeldFound>, NoWeld> {
        let shape = |body: BodyUid| self.body_shape(body).cloned().ok_or(NoWeld::Apart);
        between(
            self.kernel(),
            (first.0, shape(first.0)?, first.1),
            (second.0, shape(second.0)?, second.1),
            given,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::size_from_wall;

    #[test]
    fn a_size_from_the_wall_is_rounded_to_a_half_and_two_at_least() {
        for (wall, size) in [
            (1.5, 2.0),
            (3.0, 2.0),
            (4.0, 3.0),
            (5.0, 3.5),
            (7.5, 5.5),
            (7.5 - 1e-6, 5.5),
            (10.0, 7.0),
        ] {
            assert!((size_from_wall(wall) - size).abs() < 1e-12, "{wall}");
        }
    }
}
