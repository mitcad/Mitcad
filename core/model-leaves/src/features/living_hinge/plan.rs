// SPDX-License-Identifier: MIT
//! The planning of Living Hinge (mitcad#7214; reference/build.md "Living
//! Hinge"): a pure 2D function from the area's loops, the plate's outline
//! and the slits' values to the slits. No kernel: the feature (`super`)
//! reads the outline and sweeps the planned slits into one tool.
//!
//! The lattice and the rules at the edges are SolidCraft's planner's
//! ([`planner`]), so that a design made there has its slits in the same
//! places here. This module gives it the loops (the area's as Cell Grid
//! reads them, nested: a loop inside the area is kept clear) and takes its
//! slits back into the sketch's plane, each with a place in the lattice
//! that its faces are named after.
//!
//! A slit is named by its row and its place along it, counted from the
//! middle of the area (or from the anchor), so that a wider area adds
//! slits at its edges and the others keep their names.

use std::f64::consts::{FRAC_PI_2, PI};

use serde::{Deserialize, Serialize};

use super::planner::{
    self, HingeClip, HingeSlot, LivingHingeError, LivingHingeSpec, Loop2, NearEdge, ON_EDGE, Seg2,
    SlotKind, Vec2,
};
use crate::features::cell_grid::plan::{MAX_CELLS, flatten, once_each, short};
use crate::ids::EntityUid;
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry};
use crate::topo::{RegionKey, SegmentKey};

/// The most slits one Living Hinge cuts: Cell Grid's most cells.
pub const MAX_SLITS: usize = MAX_CELLS;
/// The side numbers of one piece of a slit ([`Slit::region`]).
pub const SIDES: u32 = 4;
/// A centre line shorter than this makes a round hole, mm.
const NO_LENGTH: f64 = 1e-6;

/// What happens to the slits at the plate's own edge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeSlits {
    /// Of two neighbouring rows one runs out through the edge.
    #[default]
    RunOut,
    /// Every slit ends inside.
    Shorten,
    /// Only whole slits.
    Whole,
}

/// The slits' values, mm and radians, in the sketch's coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HingeSpec {
    /// Tip to tip.
    pub slit_length: f64,
    /// The material between two slits of a row.
    pub gap: f64,
    /// Between the centre lines of two rows.
    pub pitch: f64,
    pub slit_width: f64,
    /// The slits' direction from the sketch's x axis.
    pub angle: f64,
    /// A slit's middle; none: the slits are centred on the area.
    pub anchor: Option<[f64; 2]>,
    pub edge_slits: EdgeSlits,
    pub margin: f64,
}

/// One planned slit: its centre line in the sketch's plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slit {
    /// Its row and its place along it (see the module).
    pub index: [i64; 2],
    /// Which piece of that slit it is, where a loop kept clear splits one.
    pub piece: u32,
    pub start: [f64; 2],
    pub end: [f64; 2],
    pub width: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HingePlan {
    pub slits: Vec<Slit>,
    /// Rows with a slit.
    pub rows: usize,
    pub whole: usize,
    pub shortened: usize,
    pub run_out: usize,
    /// How many slits end before the plate's edge that would run out of it
    /// with [`EdgeSlits::RunOut`]: a solid border is left there.
    pub stopped: usize,
    /// The slits' area inside the plate, mm² (a slit that runs through a
    /// hole of the plate counts whole).
    pub open_area: f64,
}

/// Refuses values that make no slits.
pub fn check(spec: &HingeSpec) -> Result<(), String> {
    let positive = |what: &str, value: f64| {
        if value.is_finite() && value > 0.0 {
            Ok(())
        } else {
            Err(format!("the {what} must be greater than zero"))
        }
    };
    positive("slit length", spec.slit_length)?;
    positive("slit gap", spec.gap)?;
    positive("slit width", spec.slit_width)?;
    if !(spec.pitch.is_finite() && spec.pitch - spec.slit_width >= planner::MIN_SIZE) {
        return Err(format!(
            "the row pitch must be larger than the slit width of {} mm",
            short(spec.slit_width)
        ));
    }
    if spec.slit_length - spec.slit_width < planner::MIN_SIZE {
        return Err(format!(
            "a slit must be longer than its width of {} mm",
            short(spec.slit_width)
        ));
    }
    if !(spec.margin.is_finite() && spec.margin >= 0.0) {
        return Err("the margin must not be negative".to_owned());
    }
    if spec.slit_width < planner::MIN_SIZE || spec.gap < planner::MIN_SIZE {
        return Err(format!(
            "the slit width and the slit gap must be at least {} mm",
            planner::MIN_SIZE
        ));
    }
    if !spec.angle.is_finite()
        || spec
            .anchor
            .is_some_and(|a| a.iter().any(|v| !v.is_finite()))
    {
        return Err("the slits' angle and anchor must be numbers".to_owned());
    }
    Ok(())
}

/// The slits of `spec` over the area of `area` in the plate whose outline
/// is `plate` (its curves in any order; see the module).
pub fn plan(
    area: &[ProfileLoop],
    plate: &[SegmentGeometry],
    spec: &HingeSpec,
) -> Result<HingePlan, String> {
    check(spec)?;
    let turned = |loops: &[Loop2]| -> Vec<Vec<NearEdge>> {
        loops
            .iter()
            .map(|l| planner::frame_loop(l, spec.angle))
            .collect()
    };
    let mut field = Vec::new();
    for profile_loop in once_each(area) {
        let curves = profile_loop.segments.iter().map(|s| &s.geometry);
        field.extend(loops_of(curves).ok_or("the area's outline is not closed")?);
    }
    let field = turned(&field);
    let plate =
        turned(&loops_of(plate).ok_or("the outline of the plate could not be read as loops")?);
    // The area's edges inside the plate, less those two profiles picked
    // side by side share: the area goes on across them.
    let shared = shared_edges(&field);
    let closed: Vec<NearEdge> = planner::closed_edges(&field, &plate)
        .into_iter()
        .filter(|edge| !shared.contains(edge))
        .collect();
    let anchor = spec
        .anchor
        .map(|a| planner::frame_point((a[0], a[1]), spec.angle));
    let values = LivingHingeSpec {
        slot_length: spec.slit_length,
        bridge: spec.gap,
        row_spacing: spec.pitch,
        slot_width: spec.slit_width,
        margin: spec.margin,
        clip: HingeClip::RunOut,
    };
    let run = |clip: HingeClip| {
        let values = LivingHingeSpec { clip, ..values };
        planner::plan(&field, &plate, Some(&closed), &values, anchor).map_err(said)
    };
    let mut planned = run(match spec.edge_slits {
        EdgeSlits::RunOut => HingeClip::RunOut,
        EdgeSlits::Shorten => HingeClip::Shorten,
        EdgeSlits::Whole => HingeClip::Whole,
    })?;
    if planned.slots.is_empty() {
        return Err(
            "no slit fits in the area: use shorter slits, a smaller gap or margin, or a larger area"
                .to_owned(),
        );
    }
    if planned.slots.len() > MAX_SLITS {
        return Err(too_many(planned.slots.len() as u64));
    }
    let stopped = match spec.edge_slits {
        EdgeSlits::RunOut => 0,
        _ => run(HingeClip::RunOut)?.count(SlotKind::RunOut),
    };
    let (whole, shortened, run_out) = (
        planned.count(SlotKind::Whole),
        planned.count(SlotKind::Shortened),
        planned.count(SlotKind::RunOut),
    );
    let open_area = planned.open_area(spec.slit_width);
    join_in_the_air(&mut planned.slots, spec.slit_width);
    // Rows are counted from the middle one (see the module): the planner's
    // row numbers start at the area's first row.
    let middle = match spec.anchor {
        Some(_) => 0,
        // The middle one, or the lower of the middle two.
        None => (planner::lattice::rows_that_fit(&values, planned.band_width) as i64 - 1) / 2,
    };
    let mut slits: Vec<Slit> = Vec::with_capacity(planned.slots.len());
    for slot in &planned.slots {
        let row = slot.row - middle;
        // In half periods along the row, every other one of a row.
        let index = [row, 2 * slot.index + row];
        let piece = match slits.last() {
            Some(last) if last.index == index => last.piece + 1,
            _ => 0,
        };
        let at = |u: f64| {
            let (x, y) = planner::frame_point((u, slot.v), -spec.angle);
            [x, y]
        };
        slits.push(Slit {
            index,
            piece,
            start: at(slot.a0),
            end: at(slot.a1),
            width: spec.slit_width,
        });
    }
    Ok(HingePlan {
        slits,
        rows: planned.rows,
        whole,
        shortened,
        run_out,
        stopped,
        open_area,
    })
}

/// The planner's refusal in MitCad's words.
fn said(error: LivingHingeError) -> String {
    match error {
        LivingHingeError::TooManySlots { slots, .. } => too_many(slots),
        LivingHingeError::Field(_) => "the profiles enclose no area to cut slits in".to_owned(),
        LivingHingeError::Plate(_) => "there is no plate to cut the slits in".to_owned(),
        LivingHingeError::Parameter(_) => "the slits' sizes are too large to plan".to_owned(),
    }
}

/// The refusal of a hinge of `count` slits.
fn too_many(count: u64) -> String {
    format!(
        "the hinge has {count} slits, more than the {MAX_SLITS} one Living Hinge cuts: use longer \
         slits, a larger row pitch or a smaller area"
    )
}

/// Two slits of a row that run out into one hole from either side and meet
/// in the air become one, so that the tool's prisms stay apart.
fn join_in_the_air(slots: &mut Vec<HingeSlot>, width: f64) {
    slots.dedup_by(|next, last| {
        let meet = next.row == last.row && next.a0 - last.a1 <= width + ON_EDGE;
        if meet && last.crossing.is_some() && next.crossing.is_some() {
            last.a1 = last.a1.max(next.a1);
            true
        } else {
            false
        }
    });
}

/// The edges of `loops` that two of them share, side by side.
fn shared_edges(loops: &[Vec<NearEdge>]) -> Vec<NearEdge> {
    let near = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).hypot(p.1 - q.1) <= ON_EDGE;
    let same = |a: &NearEdge, b: &NearEdge| {
        let ([a0, am, a1], [b0, bm, b1]) = (planner::probes(a), planner::probes(b));
        near(am, bm) && ((near(a0, b0) && near(a1, b1)) || (near(a0, b1) && near(a1, b0)))
    };
    let mut out = Vec::new();
    for (k, one) in loops.iter().enumerate() {
        for edge in one {
            let others = loops.iter().enumerate().filter(|(m, _)| *m != k);
            if others.flat_map(|(_, l)| l).any(|e| same(edge, e)) {
                out.push(*edge);
            }
        }
    }
    out
}

/// `curves` sorted into closed loops, each curve as it is and in the order
/// they meet; none where they do not close.
pub fn closed_loops(curves: &[SegmentGeometry]) -> Option<Vec<Vec<SegmentGeometry>>> {
    let near = |p: Vec2, q: Vec2| (p.x - q.x).hypot(p.y - q.y) <= ON_EDGE;
    let mut left: Vec<(Vec2, Vec2, &SegmentGeometry)> = curves
        .iter()
        .filter_map(|curve| {
            let pieces = pieces(curve);
            Some((ends(pieces.first()?).0, ends(pieces.last()?).1, curve))
        })
        .collect();
    let mut out = Vec::new();
    while let Some((start, mut end, curve)) = left.pop() {
        let mut run = vec![curve.clone()];
        while !near(start, end) {
            let next = left
                .iter()
                .position(|(a, b, _)| near(*a, end) || near(*b, end))?;
            let (a, b, curve) = left.swap_remove(next);
            end = if near(a, end) { b } else { a };
            run.push(curve.clone());
        }
        out.push(run);
    }
    Some(out)
}

/// `curves` as the planner's closed loops, each running end to end; none
/// where they do not close.
fn loops_of<'a>(curves: impl IntoIterator<Item = &'a SegmentGeometry>) -> Option<Vec<Loop2>> {
    let mut left: Vec<Vec<Seg2>> = curves
        .into_iter()
        .map(pieces)
        .filter(|p| !p.is_empty())
        .collect();
    let near = |p: Vec2, q: Vec2| (p.x - q.x).hypot(p.y - q.y) <= ON_EDGE;
    let first = |run: &[Seg2]| run.first().map(|s| ends(s).0);
    let last = |run: &[Seg2]| run.last().map(|s| ends(s).1);
    let mut out = Vec::new();
    while let Some(mut run) = left.pop() {
        while !near(first(&run)?, last(&run)?) {
            let end = last(&run)?;
            let next = left.iter().position(|other| {
                first(other).is_some_and(|p| near(p, end))
                    || last(other).is_some_and(|p| near(p, end))
            })?;
            let mut other = left.swap_remove(next);
            if !first(&other).is_some_and(|p| near(p, end)) {
                other = other.iter().rev().map(reversed).collect();
            }
            // Neighbours share their end exactly: the planner counts the
            // crossings of a row by it.
            if let (Some(Seg2::Line { b, .. } | Seg2::Chord { b, .. }), Some(at)) =
                (run.last_mut(), first(&other))
            {
                *b = at;
            } else if let Some(Seg2::Line { a, .. } | Seg2::Chord { a, .. }) = other.first_mut() {
                *a = end;
            }
            run.extend(other);
        }
        let start = first(&run)?;
        if let Some(Seg2::Line { b, .. } | Seg2::Chord { b, .. }) = run.last_mut() {
            *b = start;
        }
        out.push(Loop2 { segs: run });
    }
    Some(out)
}

/// A curve as the planner's pieces: lines and arcs as they are, any other
/// as its chords.
fn pieces(curve: &SegmentGeometry) -> Vec<Seg2> {
    let point = |p: [f64; 2]| Vec2::new(p[0], p[1]);
    match curve {
        SegmentGeometry::Line { start, end } => vec![Seg2::Line {
            a: point(*start),
            b: point(*end),
        }],
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => {
            let mut sweep = end_angle - start_angle;
            while sweep <= 0.0 {
                sweep += 2.0 * PI;
            }
            vec![Seg2::Arc {
                center: point(*center),
                radius: *radius,
                start: *start_angle,
                sweep,
            }]
        }
        SegmentGeometry::Circle {
            center,
            radius,
            start,
        } => [*start, start + PI]
            .map(|start| Seg2::Arc {
                center: point(*center),
                radius: *radius,
                start,
                sweep: PI,
            })
            .to_vec(),
        _ => flatten(curve)
            .0
            .windows(2)
            .map(|w| Seg2::Chord {
                a: point(w[0]),
                b: point(w[1]),
            })
            .collect(),
    }
}

fn ends(seg: &Seg2) -> (Vec2, Vec2) {
    match *seg {
        Seg2::Line { a, b } | Seg2::Chord { a, b } => (a, b),
        Seg2::Arc {
            center,
            radius,
            start,
            sweep,
        } => {
            let at = |t: f64| Vec2::new(center.x + radius * t.cos(), center.y + radius * t.sin());
            (at(start), at(start + sweep))
        }
    }
}

fn reversed(seg: &Seg2) -> Seg2 {
    match *seg {
        Seg2::Line { a, b } => Seg2::Line { a: b, b: a },
        Seg2::Chord { a, b } => Seg2::Chord { a: b, b: a },
        Seg2::Arc {
            center,
            radius,
            start,
            sweep,
        } => Seg2::Arc {
            center,
            radius,
            start: start + sweep,
            sweep: -sweep,
        },
    }
}

impl Slit {
    /// Its stadium as a profile region, counter-clockwise: side 0 along it,
    /// 1 round its end, 2 back, 3 round its start. `curve` names a side of
    /// the lattice's slit `index`.
    pub fn region(&self, curve: impl Fn([i64; 2], u32) -> EntityUid) -> ProfileRegion {
        let id = |side: u32| curve(self.index, SIDES * self.piece + side);
        let d = [self.end[0] - self.start[0], self.end[1] - self.start[1]];
        let length = d[0].hypot(d[1]);
        let r = self.width / 2.0;
        let segments = if length < NO_LENGTH {
            vec![ProfileSegment {
                key: SegmentKey::closed(id(1)),
                geometry: SegmentGeometry::Circle {
                    center: self.start,
                    radius: r,
                    start: 0.0,
                },
            }]
        } else {
            let along = d[1].atan2(d[0]);
            let out = [r * d[1] / length, -r * d[0] / length];
            let right = |p: [f64; 2]| [p[0] + out[0], p[1] + out[1]];
            let left = |p: [f64; 2]| [p[0] - out[0], p[1] - out[1]];
            let arc = |center: [f64; 2], from: f64| SegmentGeometry::Arc {
                center,
                radius: r,
                start_angle: from,
                end_angle: from + PI,
            };
            let line = |start: [f64; 2], end: [f64; 2]| SegmentGeometry::Line { start, end };
            [
                line(right(self.start), right(self.end)),
                arc(self.end, along - FRAC_PI_2),
                line(left(self.end), left(self.start)),
                arc(self.start, along + FRAC_PI_2),
            ]
            .into_iter()
            .zip(0..SIDES)
            .map(|(geometry, side)| ProfileSegment {
                key: SegmentKey::between(
                    id(side),
                    id((side + SIDES - 1) % SIDES),
                    id((side + 1) % SIDES),
                ),
                geometry,
            })
            .collect()
        };
        ProfileRegion {
            key: RegionKey::new(segments.iter().map(|s| s.key.clone())).expect("a slit has sides"),
            loops: vec![ProfileLoop { segments }],
        }
    }
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
