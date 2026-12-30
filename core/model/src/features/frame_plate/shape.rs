// SPDX-License-Identifier: MIT
//! The geometry of a frame plate (mitcad#7286) from its values, without a
//! kernel: where it lies on its member, its outline, its holes and what is
//! wrong with them. Everything is worked out in the member's end frame (x
//! and y across the member, z out of its end) and given in the plate's own
//! coordinates: its outline in x and y, its thickness from z = 0 up.

use std::f64::consts::{PI, TAU};

use super::{GussetShape, PlateCorner, PlateKind, PlatePosition, PlateSide, SlotDirection};
use crate::build::round as mm;
use crate::features::end_cap::Section;
use crate::ids::EntityUid;
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry};
use crate::topo::{RegionKey, SegmentKey};
use crate::transform::Transform;
use mitcad_vec3::{add, cross, dot, scale, sub, unit};

type V3 = [f64; 3];
type P2 = [f64; 2];

/// The most a member may lean from a level plate's normal: 80 degrees.
const MAX_LEAN: f64 = 80.0 * PI / 180.0;
/// Two members whose corner lies farther than this (mm) past an end do not
/// meet.
pub const MEET: f64 = 1.0;
/// A hole nearer to an edge than this many of its diameters is warned of.
pub const EDGE_RATIO: f64 = 1.2;

/// A plate's values, mm.
#[derive(Debug, Clone, PartialEq)]
pub struct PlateValues {
    pub kind: PlateKind,
    pub thickness: f64,
    pub width: Option<f64>,
    pub depth: Option<f64>,
    /// Past the section to −x, +x, −y and +y.
    pub overhang: [f64; 4],
    pub corner: PlateCorner,
    pub corner_size: f64,
    pub holes: u32,
    pub hole_diameter: f64,
    pub edge_distance: f64,
    pub slot_length: Option<f64>,
    pub slot_direction: SlotDirection,
    /// In place of the member's last thickness instead of past its end.
    pub inward: bool,
    /// The second of two end plates bolted together.
    pub mated: bool,
    pub side: PlateSide,
    pub leg1: f64,
    pub leg2: f64,
    pub shape: GussetShape,
    pub nose: Option<f64>,
    pub corner_cut: f64,
    pub position: PlatePosition,
    pub offset: f64,
}

/// A hole of a plate, in the plate's x and y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlateHole {
    pub center: P2,
    pub diameter: f64,
    /// A slot's length over all and the way it runs; None for a round hole.
    pub slot: Option<(f64, SlotDirection)>,
}

impl PlateHole {
    /// Half its size along x and along y.
    pub fn reach(&self) -> P2 {
        let r = self.diameter / 2.0;
        match self.slot {
            None => [r, r],
            Some((length, SlotDirection::X)) => [length / 2.0, r],
            Some((length, SlotDirection::Y)) => [r, length / 2.0],
        }
    }

    pub fn area(&self) -> f64 {
        let r = self.diameter / 2.0;
        PI * r * r
            + self
                .slot
                .map_or(0.0, |(length, _)| (length - self.diameter) * self.diameter)
    }
}

/// What is wrong with a hole, for the panel (`said`), and which it is.
#[derive(Debug, Clone, PartialEq)]
pub struct HoleProblem {
    pub hole: usize,
    pub said: String,
}

/// A plate worked out: its place, outline and holes.
#[derive(Debug, Clone, PartialEq)]
pub struct PlateShape {
    /// The plate's coordinates in its member's end frame.
    pub frame: Transform,
    /// Its outline, counter-clockwise.
    pub outline: Vec<SegmentGeometry>,
    pub holes: Vec<PlateHole>,
    pub thickness: f64,
    /// The size of the box round its outline.
    pub size: P2,
    /// The outline's area less its holes', mm².
    pub area: f64,
    /// The member's section on the plate's face at z = 0 (its corners, or
    /// points round a closed section), for the checks of the holes.
    pub section: Vec<P2>,
}

fn line(start: P2, end: P2) -> SegmentGeometry {
    SegmentGeometry::Line { start, end }
}

/// A polygon's lines, those of no length left out.
fn polygon(points: &[P2]) -> Vec<SegmentGeometry> {
    (0..points.len())
        .map(|i| (points[i], points[(i + 1) % points.len()]))
        .filter(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-9)
        .map(|(a, b)| line(a, b))
        .collect()
}

/// A polygon's area, positive when it runs counter-clockwise.
fn polygon_area(points: &[P2]) -> f64 {
    0.5 * (0..points.len())
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            a[0] * b[1] - a[1] * b[0]
        })
        .sum::<f64>()
}

/// The distance of a point from a segment.
fn from_segment(p: P2, a: P2, b: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - d[0] * t).hypot(p[1] - a[1] - d[1] * t)
}

/// Whether a point lies inside a polygon.
fn inside(p: P2, points: &[P2]) -> bool {
    let mut within = false;
    for i in 0..points.len() {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            within = !within;
        }
    }
    within
}

/// How far a point lies from a polygon: 0 inside it.
fn from_polygon(p: P2, points: &[P2]) -> f64 {
    if points.len() < 3 {
        return f64::INFINITY;
    }
    if inside(p, points) {
        return 0.0;
    }
    (0..points.len())
        .map(|i| from_segment(p, points[i], points[(i + 1) % points.len()]))
        .fold(f64::INFINITY, f64::min)
}

/// A rectangle's outline with its corners sharp, chamfered or rounded.
fn rectangle(
    min: P2,
    max: P2,
    corner: PlateCorner,
    size: f64,
) -> Result<(Vec<SegmentGeometry>, f64), String> {
    let (w, h) = (max[0] - min[0], max[1] - min[1]);
    if w.is_nan() || h.is_nan() || w <= 1e-6 || h <= 1e-6 {
        return Err("the plate has no size: give it a width and a depth".to_owned());
    }
    let corners = [
        [max[0], min[1]],
        [max[0], max[1]],
        [min[0], max[1]],
        [min[0], min[1]],
    ];
    if corner == PlateCorner::Sharp || size <= 1e-9 {
        return Ok((polygon(&corners), w * h));
    }
    if 2.0 * size > w.min(h) + 1e-9 {
        return Err(format!(
            "corners of {} mm do not fit on a plate of {} x {} mm",
            mm(size),
            mm(w),
            mm(h)
        ));
    }
    // The way into each corner and out of it, counter-clockwise.
    let ways = [
        ([1.0, 0.0], [0.0, 1.0]),
        ([0.0, 1.0], [-1.0, 0.0]),
        ([-1.0, 0.0], [0.0, -1.0]),
        ([0.0, -1.0], [1.0, 0.0]),
    ];
    let mut out = Vec::new();
    for k in 0..4 {
        let (into, out_of): (P2, P2) = ways[k];
        let entry = [
            corners[k][0] - into[0] * size,
            corners[k][1] - into[1] * size,
        ];
        let exit = [
            corners[k][0] + out_of[0] * size,
            corners[k][1] + out_of[1] * size,
        ];
        out.push(if corner == PlateCorner::Chamfer {
            line(entry, exit)
        } else {
            let center = [entry[0] + out_of[0] * size, entry[1] + out_of[1] * size];
            let start = (entry[1] - center[1]).atan2(entry[0] - center[0]);
            SegmentGeometry::Arc {
                center,
                radius: size,
                start_angle: start,
                end_angle: start + PI / 2.0,
            }
        });
        let next = (k + 1) % 4;
        let next_entry = [
            corners[next][0] - ways[next].0[0] * size,
            corners[next][1] - ways[next].0[1] * size,
        ];
        if (next_entry[0] - exit[0]).hypot(next_entry[1] - exit[1]) > 1e-9 {
            out.push(line(exit, next_entry));
        }
    }
    let lost = if corner == PlateCorner::Chamfer {
        2.0 * size * size
    } else {
        (4.0 - PI) * size * size
    };
    Ok((out, w * h - lost))
}

/// The holes of a rectangular plate: even rows along its two sides at −x
/// and +x. A splice plate's lie clear of the joint in its middle.
fn hole_places(values: &PlateValues, min: P2, max: P2) -> Result<Vec<PlateHole>, String> {
    if values.holes == 0 {
        return Ok(Vec::new());
    }
    if !matches!(values.holes, 2 | 4 | 6 | 8) {
        return Err("a plate has no holes, or 2, 4, 6 or 8 of them".to_owned());
    }
    if values.hole_diameter.is_nan() || values.hole_diameter <= 0.0 {
        return Err("the holes' diameter must be greater than zero".to_owned());
    }
    if let Some(length) = values.slot_length
        && length <= values.hole_diameter
    {
        return Err("a slot is longer than it is wide".to_owned());
    }
    let middle = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
    let half = [
        (max[0] - min[0]) / 2.0 - values.edge_distance,
        (max[1] - min[1]) / 2.0 - values.edge_distance,
    ];
    let splice = values.kind == PlateKind::Splice;
    let (columns, rows) = match (values.holes, splice) {
        (2, false) => (2, 1),
        (2, true) => (1, 2),
        (4, _) => (2, 2),
        (6, false) => (2, 3),
        (6, true) => (3, 2),
        _ => (2, 4),
    };
    // `count` places from −reach to +reach; one in the middle.
    let spread = |count: u32, reach: f64| -> Vec<f64> {
        if count == 1 {
            return vec![0.0];
        }
        (0..count)
            .map(|i| -reach + 2.0 * reach * f64::from(i) / f64::from(count - 1))
            .collect()
    };
    if (columns > 1 && half[0] <= 1e-9) || (rows > 1 && half[1] <= 1e-9) {
        return Err(format!(
            "holes {} mm from the edges do not fit on the plate",
            mm(values.edge_distance)
        ));
    }
    let mut out = Vec::new();
    for y in spread(rows, half[1]) {
        for x in spread(columns, half[0]) {
            out.push(PlateHole {
                center: [middle[0] + x, middle[1] + y],
                diameter: values.hole_diameter,
                slot: values.slot_length.map(|l| (l, values.slot_direction)),
            });
        }
    }
    let clash = out
        .iter()
        .enumerate()
        .flat_map(|(i, a)| out[i + 1..].iter().map(move |b| (a, b)))
        .any(|(a, b)| {
            let (ra, rb) = (a.reach(), b.reach());
            (a.center[0] - b.center[0]).abs() < ra[0] + rb[0]
                && (a.center[1] - b.center[1]).abs() < ra[1] + rb[1]
        });
    if clash {
        return Err("the holes run into each other: use fewer or smaller ones".to_owned());
    }
    Ok(out)
}

/// The points of a section round its outside: a closed one's outline, an
/// open one's box.
pub fn section_points(section: &Section) -> Vec<P2> {
    match &section.outer {
        Some(outer) => outer.points(),
        None => vec![
            section.min,
            [section.max[0], section.min[1]],
            section.max,
            [section.min[0], section.max[1]],
        ],
    }
}

/// The middle of a section's box.
fn middle(section: &Section) -> P2 {
    [
        (section.min[0] + section.max[0]) / 2.0,
        (section.min[1] + section.max[1]) / 2.0,
    ]
}

/// A plate's coordinates: origin, x along `x` made square to `z`.
fn frame(origin: V3, x: V3, z: V3) -> Transform {
    crate::build::frame(origin, x, z)
}

/// The end plane of a level plate: how far along its unit normal `n` (in
/// the end frame) the member's own end reaches, so that the longest side
/// of the member keeps its length.
pub fn level_reach(section: &[P2], n: V3) -> f64 {
    section
        .iter()
        .map(|p| n[0] * p[0] + n[1] * p[1])
        .fold(f64::INFINITY, f64::min)
}

/// Whether the member leans too far for a level plate, in words.
pub fn check_lean(n: V3) -> Result<(), String> {
    if n[2] < MAX_LEAN.cos() {
        return Err("the member leans too far from the plate's level".to_owned());
    }
    Ok(())
}

/// A base plate or an end plate: across the member's end, square to it or
/// to the unit normal `n` (in the end frame, out of the end).
pub fn across_end(values: &PlateValues, section: &Section, n: V3) -> Result<PlateShape, String> {
    check_lean(n)?;
    let points = section_points(section);
    let t = values.thickness;
    let reach = if n[2] > 1.0 - 1e-12 {
        0.0
    } else {
        level_reach(&points, n)
    };
    let start = if values.mated || !values.inward {
        reach
    } else {
        reach - t
    };
    // Where the member's edges run through the plate's face.
    let onto = |p: P2| -> V3 { [p[0], p[1], (start - n[0] * p[0] - n[1] * p[1]) / n[2]] };
    let origin = onto(middle(section));
    let place = frame(origin, [1.0, 0.0, 0.0], n);
    let into = crate::build::inverse(&place);
    let seen: Vec<P2> = points
        .iter()
        .map(|p| {
            let q = into.apply_point(onto(*p));
            [q[0], q[1]]
        })
        .collect();
    let (mut min, mut max) = box_of(&seen);
    size_to(values, &mut min, &mut max);
    finish(values, place, min, max, seen)
}

/// The box of some points.
fn box_of(points: &[P2]) -> (P2, P2) {
    points.iter().fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(lo, hi), p| {
            (
                [lo[0].min(p[0]), lo[1].min(p[1])],
                [hi[0].max(p[0]), hi[1].max(p[1])],
            )
        },
    )
}

/// The section's box made the plate's: the width and the depth about its
/// middle, else past it by the overhang.
fn size_to(values: &PlateValues, min: &mut P2, max: &mut P2) {
    for (k, given) in [values.width, values.depth].into_iter().enumerate() {
        match given {
            Some(size) => {
                let at = (min[k] + max[k]) / 2.0;
                min[k] = at - size / 2.0;
                max[k] = at + size / 2.0;
            }
            None => {
                min[k] -= values.overhang[2 * k];
                max[k] += values.overhang[2 * k + 1];
            }
        }
    }
}

fn finish(
    values: &PlateValues,
    frame: Transform,
    min: P2,
    max: P2,
    section: Vec<P2>,
) -> Result<PlateShape, String> {
    let (outline, area) = rectangle(min, max, values.corner, values.corner_size)?;
    let holes = hole_places(values, min, max)?;
    let area = area - holes.iter().map(PlateHole::area).sum::<f64>();
    Ok(PlateShape {
        frame,
        outline,
        holes,
        thickness: values.thickness,
        size: [max[0] - min[0], max[1] - min[1]],
        area,
        section,
    })
}

/// The direction in the end frame a side of the member looks.
pub fn side_normal(side: PlateSide) -> V3 {
    match side {
        PlateSide::X => [1.0, 0.0, 0.0],
        PlateSide::MinusX => [-1.0, 0.0, 0.0],
        PlateSide::Y => [0.0, 1.0, 0.0],
        PlateSide::MinusY => [0.0, -1.0, 0.0],
    }
}

/// A splice plate: flat on a side of two members in line, over their
/// joint. Its width runs across the members, its depth along them.
pub fn over_joint(values: &PlateValues, section: &Section) -> Result<PlateShape, String> {
    if section.is_round() {
        return Err(
            "a splice plate lies on a flat side: a round member has none (join it with end plates)"
                .to_owned(),
        );
    }
    let out = side_normal(values.side);
    let along: V3 = [0.0, 0.0, 1.0];
    let x = cross(along, out);
    let points = section_points(section);
    let of = |d: V3| {
        points
            .iter()
            .map(move |p| d[0] * p[0] + d[1] * p[1])
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            })
    };
    let (_, top) = of(out);
    let (left, right) = of(x);
    let origin = add(scale(out, top), scale(x, (left + right) / 2.0));
    let place = frame(origin, x, out);
    let across = right - left;
    let width = values.width.unwrap_or(across);
    let depth = values.depth.unwrap_or(2.0 * across);
    let (min, max) = ([-width / 2.0, -depth / 2.0], [width / 2.0, depth / 2.0]);
    // The side the plate lies on, as long as the plate: nothing of a hole's
    // surroundings is off it.
    finish(values, place, min, max, Vec::new())
}

/// A gusset in the corner of two members: the first from `section1` along
/// −z of its own end frame, the second placed there by `second` (its end
/// frame) with `section2`; `lengths` the members' lengths.
pub fn in_corner(
    values: &PlateValues,
    section1: &Section,
    second: &Transform,
    section2: &Section,
    lengths: [f64; 2],
) -> Result<PlateShape, String> {
    let not_meeting = || "the members do not meet: a gusset stands in their corner".to_owned();
    let u1: V3 = [0.0, 0.0, -1.0];
    let u2 = unit(second.apply_vector([0.0, 0.0, -1.0])).ok_or_else(not_meeting)?;
    let n = cross(u1, u2);
    let Some(n) = unit(n).filter(|_| dot(n, n).sqrt() > 1e-3) else {
        return Err("the members run in line: there is no corner for a gusset".to_owned());
    };
    let o1 = {
        let m = middle(section1);
        [m[0], m[1], 0.0]
    };
    let o2 = {
        let m = middle(section2);
        second.apply_point([m[0], m[1], 0.0])
    };
    let corners1: Vec<V3> = section_points(section1)
        .iter()
        .map(|p| [p[0], p[1], 0.0])
        .collect();
    let corners2: Vec<V3> = section_points(section2)
        .iter()
        .map(|p| second.apply_point([p[0], p[1], 0.0]))
        .collect();
    let span = |points: &[V3], from: V3, d: V3| {
        points
            .iter()
            .map(|p| dot(sub(*p, from), d))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            })
    };
    // Across both members: where both have material.
    let (a, b) = (span(&corners1, o1, n), span(&corners2, o1, n));
    let (low, high) = (a.0.max(b.0), a.1.min(b.1));
    if high - low <= 1e-6 {
        return Err(not_meeting());
    }
    let c = dot(u1, u2);
    let v1 = unit(sub(u2, scale(u1, c))).ok_or_else(not_meeting)?;
    let v2 = unit(sub(u1, scale(u2, c))).ok_or_else(not_meeting)?;
    let h1 = span(&corners1, o1, v1).1;
    let h2 = span(&corners2, o2, v2).1;
    // The corner of the two inner sides, in the plane of the members.
    let sine = dot(u2, v1);
    let a0 = add(o1, scale(v1, h1));
    let b0 = add(o2, scale(v2, h2));
    let d = sub(b0, a0);
    let t2 = -dot(d, v1) / sine;
    let t1 = dot(d, u1) + t2 * c;
    let corner = add(a0, scale(u1, t1));
    // Along each member from its end to the corner.
    let from_end = [dot(sub(corner, o1), u1), dot(sub(corner, o2), u2)];
    for k in 0..2 {
        if from_end[k] < -MEET || from_end[k] > lengths[k] + MEET {
            return Err(not_meeting());
        }
    }
    for (k, leg) in [values.leg1, values.leg2].into_iter().enumerate() {
        if leg.is_nan() || leg <= 0.0 {
            return Err("the gusset's legs must be longer than zero".to_owned());
        }
        let room = lengths[k] - from_end[k];
        if leg > room + 1e-6 {
            return Err(format!(
                "the gusset is longer than its member: Leg {} is {} mm and the member has {} mm \
                 from the corner on",
                k + 1,
                mm(leg),
                mm(room.max(0.0))
            ));
        }
    }
    let t = values.thickness;
    let bottom = values.offset
        + match values.position {
            PlatePosition::Middle => (low + high - t) / 2.0,
            PlatePosition::Side1 => high - t,
            PlatePosition::Side2 => low,
        };
    if bottom < low - 1e-6 || bottom + t > high + 1e-6 {
        return Err("the gusset stands beside the members: make its offset smaller".to_owned());
    }
    let origin = add(corner, scale(n, bottom - dot(sub(corner, o1), n)));
    let place = frame(origin, u1, n);
    // In the plate's x (along the first member) and y.
    let w2: P2 = [c, sine];
    let end1: P2 = [values.leg1, 0.0];
    let end2: P2 = [values.leg2 * w2[0], values.leg2 * w2[1]];
    let cut = values.corner_cut;
    if cut.is_nan() || cut < 0.0 {
        return Err("the inner corner cut must be zero or more".to_owned());
    }
    if cut >= values.leg1.min(values.leg2) - 1e-6 {
        return Err("the inner corner cut is as long as the gusset's leg".to_owned());
    }
    let mut points: Vec<P2> = if cut > 1e-9 {
        vec![[w2[0] * cut, w2[1] * cut], [cut, 0.0]]
    } else {
        vec![[0.0, 0.0]]
    };
    points.push(end1);
    if values.shape == GussetShape::Clipped {
        let nose = values.nose.unwrap_or(t);
        if nose.is_nan() || nose <= 0.0 {
            return Err("the gusset's nose must be greater than zero".to_owned());
        }
        // Each tip cut off square to its leg.
        let tip1 = [end1[0], nose];
        let tip2 = [end2[0] + nose * sine, end2[1] - nose * c];
        // The long edge still runs from the first tip to the second.
        let long: P2 = [end2[0] - end1[0], end2[1] - end1[1]];
        let left: P2 = [tip2[0] - tip1[0], tip2[1] - tip1[1]];
        if long[0] * left[0] + long[1] * left[1] <= 1e-9 {
            return Err("the gusset's nose leaves nothing of its long edge".to_owned());
        }
        points.push(tip1);
        points.push(tip2);
    }
    points.push(end2);
    let area = polygon_area(&points);
    if area <= 1e-6 {
        return Err("the gusset has no area".to_owned());
    }
    let (min, max) = box_of(&points);
    Ok(PlateShape {
        frame: place,
        outline: polygon(&points),
        holes: Vec::new(),
        thickness: t,
        size: [max[0] - min[0], max[1] - min[1]],
        area,
        section: Vec::new(),
    })
}

impl PlateShape {
    /// The plate's volume, mm³.
    pub fn volume(&self) -> f64 {
        self.area * self.thickness
    }

    /// The outline and the holes as a profile region: curves `c1`, `c2`, …
    /// round the outline, then those of each hole.
    pub fn region(&self) -> ProfileRegion {
        let mut next = 1;
        let mut loops = vec![keyed(&self.outline, &mut next)];
        for hole in &self.holes {
            loops.push(keyed(&hole_segments(hole), &mut next));
        }
        let key = RegionKey::new(
            loops
                .iter()
                .flat_map(|l| &l.segments)
                .map(|s| s.key.clone()),
        )
        .expect("a loop");
        ProfileRegion { key, loops }
    }

    /// Points round the outline (a preview's polygon), arcs in `steps`.
    pub fn outline_points(&self, steps: usize) -> Vec<P2> {
        points_of(&self.outline, steps)
    }

    /// Points round each hole.
    pub fn hole_points(&self, steps: usize) -> Vec<Vec<P2>> {
        self.holes
            .iter()
            .map(|h| points_of(&hole_segments(h), steps))
            .collect()
    }

    /// The middles of the cells of a grid over the plate that lie inside
    /// its outline: some 10 mm apart, 24 at most each way.
    pub fn inside_points(&self) -> Vec<P2> {
        let outline = self.outline_points(8);
        let (min, max) = box_of(&outline);
        let cells = [0, 1].map(|k| ((max[k] - min[k]) / 10.0).ceil().clamp(4.0, 24.0));
        let mut out = Vec::new();
        for i in 0..cells[0] as usize {
            for j in 0..cells[1] as usize {
                let p = [
                    min[0] + (max[0] - min[0]) * (i as f64 + 0.5) / cells[0],
                    min[1] + (max[1] - min[1]) * (j as f64 + 0.5) / cells[1],
                ];
                if inside(p, &outline) {
                    out.push(p);
                }
            }
        }
        out
    }

    /// The holes too near an edge, too near the member for a bolt's head
    /// (`head` across, under it) or on the member's wall, in words.
    pub fn problems(&self, head: Option<f64>) -> Vec<HoleProblem> {
        let outline = self.outline_points(24);
        let mut out = Vec::new();
        for (i, hole) in self.holes.iter().enumerate() {
            let reach = hole.reach();
            let r = hole.diameter / 2.0;
            // A slot's two round ends, a round hole's middle.
            let shift = [reach[0] - r, reach[1] - r];
            let ends = [
                [hole.center[0] - shift[0], hole.center[1] - shift[1]],
                [hole.center[0] + shift[0], hole.center[1] + shift[1]],
            ];
            let edge = ends
                .iter()
                .map(|e| {
                    if inside(*e, &outline) {
                        (0..outline.len())
                            .map(|k| from_segment(*e, outline[k], outline[(k + 1) % outline.len()]))
                            .fold(f64::INFINITY, f64::min)
                    } else {
                        0.0
                    }
                })
                .fold(f64::INFINITY, f64::min);
            let mut say = |said: String| out.push(HoleProblem { hole: i, said });
            if edge < EDGE_RATIO * hole.diameter - 1e-6 {
                say(format!(
                    "a hole is {} mm from the edge of the plate: at least {} mm keeps it clear",
                    mm(edge),
                    mm(EDGE_RATIO * hole.diameter)
                ));
            }
            let wall = ends
                .iter()
                .map(|e| from_polygon(*e, &self.section))
                .fold(f64::INFINITY, f64::min);
            if wall < r - 1e-6 {
                say("a hole meets the member's wall".to_owned());
            } else if let Some(head) = head
                && (wall < head / 2.0 - 1e-6 || edge < head / 2.0 - 1e-6)
            {
                say("a bolt's head does not lie flat on the plate".to_owned());
            }
        }
        out
    }
}

/// A hole's outline, clockwise or not as a loop of its own.
pub fn hole_segments(hole: &PlateHole) -> Vec<SegmentGeometry> {
    let r = hole.diameter / 2.0;
    let [x, y] = hole.center;
    let Some((length, direction)) = hole.slot else {
        return vec![SegmentGeometry::Circle {
            center: hole.center,
            radius: r,
            start: 0.0,
        }];
    };
    let half = length / 2.0 - r;
    let arc = |center: P2, start: f64| SegmentGeometry::Arc {
        center,
        radius: r,
        start_angle: start,
        end_angle: start + PI,
    };
    match direction {
        SlotDirection::X => vec![
            line([x - half, y - r], [x + half, y - r]),
            arc([x + half, y], -PI / 2.0),
            line([x + half, y + r], [x - half, y + r]),
            arc([x - half, y], PI / 2.0),
        ],
        SlotDirection::Y => vec![
            line([x + r, y - half], [x + r, y + half]),
            arc([x, y + half], 0.0),
            line([x - r, y + half], [x - r, y - half]),
            arc([x, y - half], PI),
        ],
    }
}

/// A loop's segments with keys from curve `next` on.
pub(crate) fn keyed(geometries: &[SegmentGeometry], next: &mut u32) -> ProfileLoop {
    let first = *next;
    let n = geometries.len() as u32;
    *next += n;
    let id = |i: u32| EntityUid(first + i % n);
    let segments = geometries
        .iter()
        .enumerate()
        .map(|(i, geometry)| {
            let i = i as u32;
            ProfileSegment {
                key: if n == 1 {
                    SegmentKey::closed(id(0))
                } else {
                    SegmentKey::between(id(i), id(i + n - 1), id(i + 1))
                },
                geometry: geometry.clone(),
            }
        })
        .collect();
    ProfileLoop { segments }
}

fn points_of(segments: &[SegmentGeometry], steps: usize) -> Vec<P2> {
    let steps = steps.max(1);
    let mut points = Vec::new();
    for segment in segments {
        match segment {
            SegmentGeometry::Line { start, .. } => points.push(*start),
            SegmentGeometry::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                for i in 0..steps {
                    let a = start_angle + (end_angle - start_angle) * i as f64 / steps as f64;
                    points.push([center[0] + radius * a.cos(), center[1] + radius * a.sin()]);
                }
            }
            SegmentGeometry::Circle { center, radius, .. } => {
                for i in 0..4 * steps {
                    let a = TAU * i as f64 / (4 * steps) as f64;
                    points.push([center[0] + radius * a.cos(), center[1] + radius * a.sin()]);
                }
            }
            _ => {}
        }
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square_tube(size: f64) -> Section {
        let h = size / 2.0;
        Section::new([-h, -h], [h, h], &[])
    }

    fn values(kind: PlateKind) -> PlateValues {
        PlateValues {
            kind,
            thickness: 10.0,
            width: None,
            depth: None,
            overhang: [50.0; 4],
            corner: PlateCorner::Sharp,
            corner_size: 0.0,
            holes: 4,
            hole_diameter: 14.0,
            edge_distance: 25.0,
            slot_length: None,
            slot_direction: SlotDirection::X,
            inward: false,
            mated: false,
            side: PlateSide::X,
            leg1: 100.0,
            leg2: 100.0,
            shape: GussetShape::Triangle,
            nose: None,
            corner_cut: 0.0,
            position: PlatePosition::Middle,
            offset: 0.0,
        }
    }

    #[test]
    fn a_base_plate_reaches_past_the_section_and_has_its_holes_from_the_edges() {
        let v = values(PlateKind::Base);
        let plate = across_end(&v, &square_tube(50.0), [0.0, 0.0, 1.0]).unwrap();
        assert_eq!(plate.size, [150.0, 150.0]);
        let hole = PI * 49.0;
        assert!((plate.area - (22500.0 - 4.0 * hole)).abs() < 1e-9);
        let centres: Vec<P2> = plate.holes.iter().map(|h| h.center).collect();
        assert_eq!(
            centres,
            [[-50.0, -50.0], [50.0, -50.0], [-50.0, 50.0], [50.0, 50.0]]
        );
        assert_eq!(plate.frame.translation, [0.0; 3]);
        assert!(plate.problems(Some(24.0)).is_empty());
        // The outline and four holes.
        assert_eq!(plate.region().loops.len(), 5);
    }

    #[test]
    fn corners_and_slots_take_their_area() {
        let mut v = values(PlateKind::Base);
        v.holes = 0;
        v.corner = PlateCorner::Round;
        v.corner_size = 10.0;
        let round = across_end(&v, &square_tube(50.0), [0.0, 0.0, 1.0]).unwrap();
        assert!((round.area - (22500.0 - (4.0 - PI) * 100.0)).abs() < 1e-9);
        assert_eq!(round.outline.len(), 8);
        v.corner = PlateCorner::Chamfer;
        let chamfered = across_end(&v, &square_tube(50.0), [0.0, 0.0, 1.0]).unwrap();
        assert!((chamfered.area - (22500.0 - 200.0)).abs() < 1e-9);
        v.corner_size = 80.0;
        assert!(across_end(&v, &square_tube(50.0), [0.0, 0.0, 1.0]).is_err());
        v.corner = PlateCorner::Sharp;
        v.holes = 2;
        v.slot_length = Some(30.0);
        let slotted = across_end(&v, &square_tube(50.0), [0.0, 0.0, 1.0]).unwrap();
        assert!((slotted.area - (22500.0 - 2.0 * (PI * 49.0 + 16.0 * 14.0))).abs() < 1e-9);
        v.slot_length = Some(10.0);
        assert!(across_end(&v, &square_tube(50.0), [0.0, 0.0, 1.0]).is_err());
    }

    #[test]
    fn a_level_plate_lies_across_the_leaning_member() {
        let mut v = values(PlateKind::Base);
        v.holes = 0;
        v.overhang = [0.0; 4];
        // The member leans 30 degrees about x.
        let a: f64 = PI / 6.0;
        let n = [0.0, a.sin(), a.cos()];
        let plate = across_end(&v, &square_tube(50.0), n).unwrap();
        // As wide as the section, and its slanting cut the other way.
        assert!((plate.size[0] - 50.0).abs() < 1e-9);
        assert!((plate.size[1] - 50.0 / a.cos()).abs() < 1e-9);
        // The member keeps its long side: the plate's face runs through its
        // end's lowest edge.
        let z = crate::build::z_axis(&plate.frame);
        assert!((dot(plate.frame.translation, z) + 25.0 * a.sin()).abs() < 1e-9);
        assert!(across_end(&v, &square_tube(50.0), [0.0, 1.0, 0.0]).is_err());
    }

    #[test]
    fn a_splice_plate_s_holes_keep_clear_of_the_joint() {
        let mut v = values(PlateKind::Splice);
        v.width = Some(50.0);
        v.depth = Some(200.0);
        v.edge_distance = 15.0;
        v.hole_diameter = 9.0;
        for holes in [2, 4, 6, 8] {
            v.holes = holes;
            let plate = over_joint(&v, &square_tube(50.0)).unwrap();
            assert_eq!(plate.holes.len(), holes as usize);
            assert!(plate.holes.iter().all(|h| h.center[1].abs() > 9.0));
        }
        let plate = over_joint(&v, &square_tube(50.0)).unwrap();
        // On the side at +x, its depth along the members.
        assert_eq!(plate.frame.translation, [25.0, 0.0, 0.0]);
        let y = crate::build::parts(&plate.frame)[2];
        assert!((y[2].abs() - 1.0).abs() < 1e-12);
    }

    /// The second member's end frame, square to the first in x.
    fn beside() -> Transform {
        // Its −z (away from its end) runs along +x.
        crate::build::frame([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0])
    }

    #[test]
    fn a_gusset_stands_in_the_corner_of_the_inner_sides() {
        let mut v = values(PlateKind::Gusset);
        let tube = square_tube(50.0);
        let plate = in_corner(&v, &tube, &beside(), &tube, [500.0; 2]).unwrap();
        assert!((plate.area - 5000.0).abs() < 1e-9);
        // The corner: 25 from the second's axis, 25 from the first's, its
        // middle on both.
        let p = plate.frame.apply_point([0.0, 0.0, 5.0]);
        for (k, want) in [25.0, 0.0, -25.0].into_iter().enumerate() {
            assert!((p[k] - want).abs() < 1e-9, "{p:?}");
        }
        v.corner_cut = 15.0;
        let cut = in_corner(&v, &tube, &beside(), &tube, [500.0; 2]).unwrap();
        assert!((cut.area - (5000.0 - 112.5)).abs() < 1e-9);
        v.corner_cut = 0.0;
        v.shape = GussetShape::Clipped;
        v.nose = Some(10.0);
        let clipped = in_corner(&v, &tube, &beside(), &tube, [500.0; 2]).unwrap();
        // The tips' two triangles less, the strip along the long edge more.
        assert_eq!(clipped.outline.len(), 5);
        assert!((clipped.area - 5950.0).abs() < 1e-9, "{}", clipped.area);
        v.leg1 = 600.0;
        let long = in_corner(&v, &tube, &beside(), &tube, [500.0; 2]).unwrap_err();
        assert!(long.contains("longer than its member"), "{long}");
        // Two members in line, and two that pass each other.
        let line = crate::build::frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
        v.leg1 = 100.0;
        assert!(in_corner(&v, &tube, &line, &tube, [500.0; 2]).is_err());
        let apart = crate::build::frame([0.0, 80.0, 0.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]);
        let refused = in_corner(&v, &tube, &apart, &tube, [500.0; 2]).unwrap_err();
        assert!(refused.contains("do not meet"), "{refused}");
    }

    #[test]
    fn holes_too_near_an_edge_or_the_wall_are_said() {
        let mut v = values(PlateKind::Base);
        v.edge_distance = 15.0;
        let near = across_end(&v, &square_tube(50.0), [0.0, 0.0, 1.0]).unwrap();
        assert_eq!(near.problems(None).len(), 4);
        v.overhang = [30.0; 4];
        v.edge_distance = 28.0;
        let wall = across_end(&v, &square_tube(50.0), [0.0, 0.0, 1.0]).unwrap();
        assert!(
            wall.problems(None)
                .iter()
                .all(|p| p.said.contains("member's wall")),
            "{:?}",
            wall.problems(None)
        );
    }
}
