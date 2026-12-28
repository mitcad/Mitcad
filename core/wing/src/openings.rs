// SPDX-License-Identifier: MIT
//! The openings a rib has for the members through it (`docs/wings.md`,
//! "Cutouts").
//!
//! What clears a member through a rib's thickness, seen along the rib's
//! normal, is the convex hull of its sections in the rib's two faces and,
//! where it bends between them, in the bend: of a round member ellipses
//! joined by the lines that touch two, of a cornered one a polygon. (On a
//! curved path the runs beside a face go on straight to it: a hole that such
//! a member goes through askew is wider than the curve needs by some
//! thousandths of a millimeter, never narrower.) Sections that differ by so
//! little that the hull would have edges shorter than about a hundredth of a
//! millimeter are taken together, outwards by less than that. A member
//! that ends within the thickness is taken to go on straight, as the
//! opening goes through the whole sheet.

use std::collections::BTreeMap;

use mitcad_model_base::segments::NamedSegment;
use mitcad_vec3::vec2::{self, Vec2};
use mitcad_vec3::{Vec3, add_scaled, cross, distance, dot, scale, unit};

use crate::envelope::RibOutline;
use crate::fit::{line, numbered};
use crate::layout::Seat;
use crate::planar::{Ellipse, Outline, common, ellipse_hull, point_hull, without_short_edges};
use crate::refusal::Refusal;
use crate::spars::{Flat, Member, Run, RunSection, grown, rim_excess};
use crate::spec::{Cutout, CutoutKind, RibMode};

/// A member that only touches a rib, or stands into it by less than this,
/// needs no opening, mm.
const TOUCHES: f64 = 1e-6;

/// What two rims may differ by and be the same, mm: points nearer to each
/// other than this are one to the geometry kernel.
const ONE_RIM: f64 = 1e-7;

/// A member goes through a rib when its axis is at least this much along
/// the rib's normal.
const THROUGH: f64 = 0.05;

/// A bar's outer side looks up or down when the cosine to that is more than
/// this.
const SQUARE: f64 = 0.7;

/// One member's opening in a rib.
#[derive(Debug, Clone, PartialEq)]
pub struct Opening {
    pub spar: u32,
    /// The member's; the innermost one's where a spar's members meet in the
    /// rib and have one opening.
    pub panel: u32,
    pub kind: CutoutKind,
    /// Closed, counter-clockwise, in the rib's plane: what clears the member
    /// through the whole thickness. A slot or a recess reaches past the
    /// rib's outline. Of a round member the segments are `round`, of one
    /// with corners `front`, `lower`, `rear` and `upper` as the member's own
    /// ([`Run::loops`]); the straight pieces between two sections are
    /// `side`. What comes again is numbered: `side2`.
    pub outline: Vec<NamedSegment>,
    /// It lies wholly inside the rib's outline and clear of the other
    /// openings: a hole of a flat rib's profile, no Boolean needed. Else
    /// the outline, extruded through the rib, is cut from it.
    pub inside: bool,
    /// In a conforming rib: the member grown by the clearance, from one side
    /// of the rib to the other, which is cut from it in place of the outline;
    /// for a member with corners let into the rib with its outer side moved
    /// out of it. Runs that bend in the rib follow each other; of members that
    /// end apart in it, each one's goes through the whole rib, and they lie in
    /// each other. Empty in a flat rib and where the opening has no sides of
    /// the member's own: a round one's slot.
    pub volume: Vec<Run>,
}

/// The runs of one spar that go through a rib, one after the other.
struct Passing<'a> {
    spar: u32,
    panel: u32,
    runs: Vec<&'a Run>,
}

/// Where the rib is along its normal, from its middle plane. Of one that is
/// centered on the root's plane this half's part: the other half's member
/// is the mirror image, and seen along the normal the same.
fn slab(seat: &Seat) -> [f64; 2] {
    let half = 0.5 * seat.thickness;
    [if seat.shared { 0.0 } else { -half }, half]
}

/// From where to where along the rib's normal, from its middle plane, the
/// section at an end of a run is.
fn heights(seat: &Seat, run: &Run, end: usize) -> [f64; 2] {
    let middle = dot(seat.at, seat.normal);
    run.extent(end, seat.normal).map(|at| at - middle)
}

/// Whether something from `low` to `high` is between the rib's faces.
fn within(seat: &Seat, [low, high]: [f64; 2]) -> bool {
    let [from, to] = slab(seat);
    low < to - TOUCHES && high > from + TOUCHES
}

/// The spars through a rib, by the parts of them between its faces.
fn passing<'a>(seat: &Seat, members: &'a [Member]) -> Vec<Passing<'a>> {
    let mut out: Vec<Passing<'a>> = Vec::new();
    for member in members {
        let mut open: Option<usize> = None;
        for run in &member.runs {
            let ([a, b], [c, d]) = (heights(seat, run, 0), heights(seat, run, 1));
            if !within(seat, [a.min(c), b.max(d)]) {
                open = None;
                continue;
            }
            // Runs that follow each other in the rib have one opening, and
            // so have two members of a spar that meet in it.
            let joins = open.or_else(|| {
                out.iter().position(|p| {
                    p.spar == member.spar
                        && p.runs
                            .last()
                            .is_some_and(|last| distance(last.to, run.from) <= 0.5 * seat.thickness)
                })
            });
            let i = joins.unwrap_or(out.len());
            if i == out.len() {
                out.push(Passing {
                    spar: member.spar,
                    panel: member.panel,
                    runs: Vec::new(),
                });
            }
            out[i].runs.push(run);
            open = Some(i);
        }
    }
    out
}

/// Whether a run is cut off by the rib's face at an end of it, instead of by
/// the run beside it in the rib; and where that face is along the rib's
/// normal, from its middle plane.
///
/// Of a bend that is only partly in the rib the part that sticks out clears
/// nothing: both runs go to the face it sticks out of instead, and what of
/// the second one is in the rib before that lies between that face and the
/// first one. One that sticks out of both faces of a thin rib has each run
/// go all through it.
fn face(seat: &Seat, runs: &[Run], i: usize, end: usize) -> (bool, f64) {
    let last = if end == 0 {
        i == 0
    } else {
        i + 1 == runs.len()
    };
    // Outwards or inwards: a path of its own may run either way.
    let outwards = dot(runs[i].axis(), seat.normal) > 0.0;
    let [from, to] = slab(seat);
    let side = if outwards == (end == 1) { to } else { from };
    let [low, high] = heights(seat, &runs[i], end);
    match (low >= from - TOUCHES, high <= to + TOUCHES) {
        _ if last => (true, side),
        (true, true) => (false, side),
        (true, false) => (true, to),
        (false, true) => (true, from),
        (false, false) => (true, side),
    }
}

/// The sections a grown member has through the rib, in the rib's plane, from
/// the inner face to the outer one: in the faces, and where it bends in the
/// rib the one in its bend.
fn sections(seat: &Seat, runs: &[Run]) -> Option<Vec<Flat>> {
    let mut flats = Vec::with_capacity(2 * runs.len());
    for (i, run) in runs.iter().enumerate() {
        for end in 0..2 {
            let (through, side) = face(seat, runs, i, end);
            flats.push(if through {
                run.cut(&seat.plane.moved(seat.normal, side))?
            } else {
                run.seen(end, &seat.plane)?
            });
        }
    }
    if dot(runs[0].axis(), seat.normal) < 0.0 {
        flats.reverse();
    }
    Some(flats)
}

/// Whether a run and the next one have the same section where they meet.
/// Where not, the rim of the one is past the other's opening there, or nearer
/// to it than the clearance.
fn meet_alike(before: &Run, after: &Run) -> bool {
    let plane = before.ends[1];
    if plane != after.ends[0] {
        return false;
    }
    match (&before.section, &after.section) {
        (RunSection::Corners { outer: a, .. }, RunSection::Corners { outer: b, .. }) => {
            a[1] == b[0]
        }
        (RunSection::Round { radius, .. }, RunSection::Round { radius: other, .. }) => {
            radius == other
                && distance(before.to, after.from) <= TOUCHES
                && radius * rim_excess([before.axis(), after.axis()], &plane) <= ONE_RIM
        }
        _ => false,
    }
}

/// Where the seams go of two round runs that go through each other.
///
/// Two cylinders of one radius whose axes meet cross in two ellipses, and
/// these in two points, straight above and below the bend: there the
/// cylinders only touch. A seam that lies along such a point, or two that
/// cross the ellipses next to each other, leave the kernel edges of no length
/// or no crossing at all. So both seams lie in the plane of the bend, a
/// quarter turn from both points, and on opposite sides of it. This holds for
/// every angle, so nothing is chosen by trying.
fn seams(before: &Run, after: &Run) -> Option<[Vec3; 2]> {
    let round = |run: &Run| matches!(run.section, RunSection::Round { .. });
    if !(round(before) && round(after)) {
        return None;
    }
    let axes = [before.axis(), after.axis()];
    let upright = unit(cross(axes[0], axes[1]))?;
    let [first, second] = axes.map(|axis| cross(axis, upright));
    // One that also bends at its other end has its seam already.
    let first = before.seam.unwrap_or(first);
    let side = if dot(first, second) > 0.0 { -1.0 } else { 1.0 };
    Some([first, scale(second, side)])
}

/// The grown member through the rib and as far past its faces as it is
/// thick; through one centered on the root's plane both halves' members.
///
/// Two runs with the same section where they meet have one opening that
/// bends there. Of two others, as a spar's members in two panels are, each
/// goes on straight through the whole rib: all of a member is in its own
/// run gone on for ever, so nothing outside that is nearer to it than the
/// clearance, and no step is left at the bend.
///
/// The two of a bar have edges that pass each other, and where they do so
/// very close to a rib's face there is a short edge in it. It stays: unlike in
/// a flat rib's outline ([`without_short_edges`]) it could only be left out by
/// moving a whole side of the opening, and the opening would no longer be the
/// clearance from the member.
fn volume(seat: &Seat, mut runs: Vec<Run>) -> Option<Vec<Run>> {
    let alike: Vec<bool> = runs.windows(2).map(|w| meet_alike(&w[0], &w[1])).collect();
    for (i, _) in alike.iter().enumerate().filter(|(_, alike)| !**alike) {
        if let Some([first, second]) = seams(&runs[i], &runs[i + 1]) {
            runs[i].seam = Some(first);
            runs[i + 1].seam = Some(second);
        }
    }
    let half = 0.5 * seat.thickness;
    for (i, run) in runs.iter_mut().enumerate() {
        let outwards = dot(run.axis(), seat.normal) > 0.0;
        for end in 0..2 {
            let beside = if end == 0 { i.checked_sub(1) } else { Some(i) };
            let faces = match beside.and_then(|joint| alike.get(joint)) {
                Some(true) => continue,
                Some(false) => [-half, half],
                None => slab(seat),
            };
            let side = faces[usize::from(outwards == (end == 1))];
            let mut plane = seat.plane.moved(seat.normal, 3.0 * side);
            if !outwards {
                plane.x_axis = scale(plane.x_axis, -1.0);
            }
            *run = run.until(end, plane)?;
        }
    }
    if seat.shared {
        let mut both: Vec<Run> = runs.iter().rev().map(Run::mirrored).collect();
        both.extend(runs);
        runs = both;
    }
    Some(runs)
}

/// [`volume`] of a slot or a recess: each run open towards `out`, a vector in
/// the rib's plane that reaches out of the rib. None where the member's own
/// sides do not go that way: the opening is its outline then.
fn let_in(seat: &Seat, runs: &[Run], kind: CutoutKind, out: Vec2) -> Option<Vec<Run>> {
    // A recess goes square to the member's outer side, as its sides do but
    // where it turns along the span; a slot straight up or down.
    let least = match kind {
        CutoutKind::SlotAbove | CutoutKind::SlotBelow => 1.0 - 1e-12,
        _ => SQUARE,
    };
    let far = vec2::norm(out);
    let way = add_scaled(
        scale(seat.plane.x_axis, out[0] / far),
        seat.plane.y_axis,
        out[1] / far,
    );
    volume(seat, runs.to_vec())?
        .iter()
        .map(|run| run.opened(way, far, least))
        .collect()
}

/// Where a cutout that is open goes out of the rib: up or down in the rib's
/// plane, or for a recess square to the member's outer face.
fn way_out(kind: CutoutKind, flats: &[Flat]) -> Option<Vec2> {
    let square = |up: bool| -> Vec2 {
        let straight = if up { [0.0, 1.0] } else { [0.0, -1.0] };
        match flats.first() {
            Some(Flat::Corners([a, b, c, d])) => {
                let face = if up {
                    vec2::sub(*b, *a)
                } else {
                    vec2::sub(*d, *c)
                };
                vec2::unit(vec2::perp(face))
                    .map(|out| {
                        if vec2::dot(out, straight) < 0.0 {
                            vec2::scale(out, -1.0)
                        } else {
                            out
                        }
                    })
                    // A bar turned on its side has no outer face there.
                    .filter(|out| vec2::dot(*out, straight) > SQUARE)
                    .unwrap_or(straight)
            }
            _ => straight,
        }
    };
    match kind {
        CutoutKind::Hole | CutoutKind::None => None,
        CutoutKind::SlotAbove => Some([0.0, 1.0]),
        CutoutKind::SlotBelow => Some([0.0, -1.0]),
        CutoutKind::RecessUpper => Some(square(true)),
        CutoutKind::RecessLower => Some(square(false)),
    }
}

/// What the edge of an opening between two corners of the member's section
/// is called: after the member's face between them (the corners' order is
/// that of [`Flat::Corners`]), and `side` where it joins one corner in two
/// sections.
fn edge_name(from: usize, to: usize) -> &'static str {
    match (from.min(to), from.max(to)) {
        (0, 1) => "upper",
        (1, 2) => "rear",
        (2, 3) => "lower",
        (0, 3) => "front",
        _ => "side",
    }
}

/// The convex hull of the corners of several sections, each with its place
/// in its section, counter-clockwise; without its very short edges
/// ([`without_short_edges`]).
fn corner_hull(points: &[(usize, Vec2)]) -> Vec<NamedSegment> {
    let places: Vec<Vec2> = points.iter().map(|(_, at)| *at).collect();
    let corners = point_hull(&places);
    // (The hull's corners are among the points: at no distance.)
    let which = |corner: Vec2| {
        points
            .iter()
            .min_by(|a, b| vec2::distance(a.1, corner).total_cmp(&vec2::distance(b.1, corner)))
            .map_or(0, |(i, _)| *i)
    };
    let edges = (0..corners.len())
        .map(|i| {
            let (from, to) = (corners[i], corners[(i + 1) % corners.len()]);
            (edge_name(which(from), which(to)), [from, to])
        })
        .collect();
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    without_short_edges(edges)
        .into_iter()
        .map(|(name, [from, to])| {
            let count = seen.entry(name).or_default();
            let segment = line(numbered(name, *count), from, to);
            *count += 1;
            segment
        })
        .collect()
}

/// The hull of the sections, and of them moved out of the rib by `out`.
fn hull(flats: &[Flat], out: Option<Vec2>) -> Vec<NamedSegment> {
    let mut ellipses: Vec<Ellipse> = Vec::new();
    let mut points: Vec<(usize, Vec2)> = Vec::new();
    for flat in flats {
        match flat {
            Flat::Round(ellipse) => ellipses.push(*ellipse),
            Flat::Corners(corners) => {
                points.extend(corners.iter().copied().enumerate());
                points.extend(out.iter().flat_map(|by| {
                    let moved = corners.map(|p| vec2::add(p, *by));
                    moved.into_iter().enumerate()
                }));
            }
        }
    }
    if points.is_empty() {
        ellipse_hull(&ellipses, out)
    } else {
        corner_hull(&points)
    }
}

/// An opening with what tells whether another one is in it.
struct Found {
    opening: Opening,
    shape: Outline,
    /// A hole's sections through the rib, as [`sections`] gives them.
    sections: Vec<Flat>,
}

impl Found {
    /// Whether the other one is a hole that lies wholly in this hole, as a
    /// joiner's in its tube's. In a conforming rib each is cut with its
    /// member: there the one member has to lie in the other, from face to
    /// face.
    fn holds(&self, other: &Self, mode: RibMode) -> bool {
        let holes = [self, other].map(|f| f.opening.kind == CutoutKind::Hole);
        if holes != [true, true] || !self.shape.holds(&other.shape) {
            return false;
        }
        let ([a, b], [c, d]) = match (&self.sections[..], &other.sections[..]) {
            _ if mode == RibMode::Flat => return true,
            ([a, b], [c, d]) => ([a, b], [c, d]),
            _ => return false,
        };
        let outline = |flat: &Flat| Outline::of(&hull(&[*flat], None));
        outline(a).holds(&outline(c)) && outline(b).holds(&outline(d))
    }
}

/// The openings of a rib. `cutout` gives each spar's cutout in this rib
/// (its own, with the rib's override laid over it) by the spar's number.
///
/// A spar that does not reach the rib's outline, such as one behind a half
/// rib, has none, and neither has one in the hole for another.
pub fn openings(
    seat: &Seat,
    outline: &RibOutline,
    mode: RibMode,
    members: &[Member],
    cutout: &dyn Fn(u32) -> Cutout,
) -> Result<Vec<Opening>, Refusal> {
    let rib = Outline::of(&outline.segments);
    // Farther than the rib is large: out of it from anywhere in it.
    let far = 2.0 * vec2::distance(rib.low, rib.high);
    let along = |spar: u32| {
        let why = "a spar runs along a rib instead of through it: turn the rib, or give the spar \
                   no cutout there";
        Refusal::spar(why.to_owned(), spar)
    };
    let mut found: Vec<Found> = Vec::new();
    for passing in passing(seat, members) {
        let Cutout { kind, clearance } = cutout(passing.spar);
        if kind == CutoutKind::None {
            continue;
        }
        if !(clearance.is_finite() && clearance >= 0.0) {
            let why = "a spar's clearance must not be negative".to_owned();
            return Err(Refusal::spar(why, passing.spar));
        }
        if passing
            .runs
            .iter()
            .any(|run| dot(run.axis(), seat.normal).abs() < THROUGH)
        {
            return Err(along(passing.spar));
        }
        let runs = grown(&passing.runs, clearance);
        let flats = sections(seat, &runs).ok_or_else(|| along(passing.spar))?;
        let out = way_out(kind, &flats).map(|out| vec2::scale(out, far));
        let segments = hull(&flats, out);
        let shape = Outline::of(&segments);
        let reaches = rib.near(&shape, 0.0)
            && (rib.distance(&shape, TOUCHES, &|_| true).is_some()
                || rib.contains(shape.points[0]));
        if !reaches {
            continue;
        }
        let closed = kind == CutoutKind::Hole;
        let opening = Opening {
            spar: passing.spar,
            panel: passing.panel,
            kind,
            outline: segments,
            inside: closed && is_inside(&rib, &shape),
            volume: match out {
                _ if mode == RibMode::Flat => Vec::new(),
                None => volume(seat, runs).ok_or_else(|| along(passing.spar))?,
                Some(out) => let_in(seat, &runs, kind, out).unwrap_or_default(),
            },
        };
        found.push(Found {
            opening,
            shape,
            sections: if closed { flats } else { Vec::new() },
        });
    }
    // What goes through another spar's bore needs no hole of its own.
    for i in (0..found.len()).rev() {
        let within = |j: usize| j != i && found[j].holds(&found[i], mode);
        if (0..found.len()).any(within) {
            found.remove(i);
        }
    }
    // Two that run into each other are no two holes of one profile.
    let apart: Vec<bool> = (0..found.len())
        .map(|i| (0..found.len()).all(|j| i == j || !meet(&found[i].shape, &found[j].shape)))
        .collect();
    Ok(found
        .into_iter()
        .zip(apart)
        .map(|(Found { opening, .. }, apart)| Opening {
            inside: opening.inside && apart,
            ..opening
        })
        .collect())
}

/// Whether an opening lies in the rib without touching its outline.
pub(crate) fn is_inside(rib: &Outline, opening: &Outline) -> bool {
    rib.contains(opening.points[0]) && rib.distance(opening, TOUCHES, &|_| true).is_none()
}

/// Whether two convex openings touch or have a part in common.
fn meet(a: &Outline, b: &Outline) -> bool {
    a.near(b, 0.0) && (!common(a, b).is_empty() || a.distance(b, TOUCHES, &|_| true).is_some())
}
