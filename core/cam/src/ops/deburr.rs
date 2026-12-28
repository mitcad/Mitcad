// SPDX-License-Identifier: MIT
//! Deburr (docs/cam.md, "Deburr"): a chamfer mill breaks every sharp edge
//! of the bodies that it reaches from above, level or running up and down.
//!
//! **Edges.** The bodies' meshes ([`edges::sharp_edges`]) have their faces'
//! edges as they are, so an edge between two faces that turn away from each
//! other by at least the Minimum Edge Angle is found with nothing picked;
//! picks keep to theirs, and some may be left out.
//!
//! **The break.** Along an edge with the direction `t` a cone of half angle
//! `a` leaves a plane that contains `t` and whose normal rises by `a`: there
//! are two at most, and it breaks the edge when one of them lies between the
//! edge's faces ([`edges::Break`]). Otherwise no cone of that angle can, and
//! the angle that could is told. The break is as wide as asked, seen from
//! above square to the edge: on a level edge over an upright wall that is 2D
//! Chamfer's width.
//!
//! A ball touches a plane of any angle, so its break lies where a 90 degree
//! cone's would, or where that is not between the faces in the middle of
//! them ([`edges::Break::under_ball`]).
//!
//! **How deep.** The wedges of all the breaks are taken off the part's mesh
//! ([`trimmed`]), and the tool comes down on what is left (the drop-cutter
//! of [`super::surface`]). It rests on both sides of the break it makes, so
//! it follows a ramp, a valley between two ramps and a corner by itself and
//! never makes a break wider than asked; where anything else of the part is
//! in the way it rests higher. A piece where nothing is left to cut so, or
//! where a fixture, a shank wider than the cutter or the holder is in the
//! way, is left out and told.
//!
//! **From below** ([`below`]): an undercut tool (a lollipop, a dovetail)
//! breaks the edges of the underside, all of the above upside down.

use serde::{Deserialize, Serialize};

mod below;
#[cfg(test)]
mod below_tests;
mod edges;
#[cfg(test)]
mod tests;
mod trimmed;
mod uncovered;

pub use self::uncovered::deburr_uncovered;

use self::edges::{Break, Chain, Flank, Sharp, along, dot, sub};
use super::contour::shape_loops;
use super::path::{Path, dist2};
use super::pocket::{open_offset, shape_offset};
use super::surface::{SHANK_CLEAR, Surface, SurfaceCutter};
use super::{Direction, Heights};
use crate::CamError;
use crate::collision::TriMesh;
use crate::geom::{Contour, Vertex};
use crate::tool::{Cutting, Tool, ToolShape};
use crate::toolpath::{P3, PathBuilder, Toolpath};

use cavalier_contours::shape_algorithms::Shape;

/// How far apart the cone is let down along an edge (mm).
const STEP: f64 = 0.1;

/// How far the lines of the cut may leave the places it was let down at
/// (mm).
const JOIN: f64 = 0.001;

/// A cut raised by more than this share of the break's depth cuts next to
/// nothing.
const RAISED: f64 = 0.9;

/// A cut raised by more than this share of the break's depth, over more than
/// [`TOLD`] (mm), is told as a narrow one.
const NARROW: f64 = 0.5;
const TOLD: f64 = 1.0;

/// How near a picked edge's line an edge of the mesh lies (mm).
const PICKED: f64 = 0.03;

/// The shortest cut worth going to (mm).
const SHORTEST: f64 = 0.3;

const NOT_A_CHAMFER_MILL: &str = "Deburr needs a chamfer mill, a V-bit or a ball end mill.";

/// The holder over the tool: cylinders, each its radius and how far its
/// lower end is above the tip (mm).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeburrHolder {
    pub cylinders: Vec<[f64; 2]>,
}

/// A Deburr.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeburrOp {
    /// Break Width: how wide the break is, seen from above (mm).
    pub width: f64,
    /// How far the tip goes below the break (mm), so that the sharp tip
    /// does not cut it; less where the tool is too small for it.
    #[serde(default)]
    pub tip_offset: f64,
    /// Minimum Edge Angle: how far an edge's faces turn at least (degrees).
    pub min_angle: f64,
    /// Number of Passes, each as much wider.
    #[serde(default = "one")]
    pub passes: u32,
    #[serde(default)]
    pub direction: Direction,
    pub heights: Heights,
    pub cutting: Cutting,
    /// The edges to break, each as its points; none: every sharp edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picked: Option<Vec<Vec<P3>>>,
    /// The edges to leave as they are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<Vec<P3>>,
    /// Round holes from one diameter to another left as they are (mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_holes: Option<[f64; 2]>,
    /// Only the outside edges, or only the holes' rims; none, both and the
    /// pockets' too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only: Option<DeburrOnly>,
    /// The lowest the tip goes (work Z).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<f64>,
    /// How far the tool comes in from the side, and goes out (mm).
    #[serde(default)]
    pub lead: f64,
    /// How far the tool and its holder keep from the fixtures, and the
    /// holder from the part (mm).
    #[serde(default)]
    pub clearance: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holder: Option<DeburrHolder>,
}

/// The edges a Deburr keeps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeburrOnly {
    /// The part's outside: no rim the tool would run inside of.
    Outside,
    /// The rims of round holes.
    Holes,
}

fn one() -> u32 {
    1
}

/// What a Deburr works on: the bodies and the fixtures, as meshes in the
/// work's coordinates.
#[derive(Clone, Copy, Debug)]
pub struct DeburrPart<'a> {
    pub bodies: &'a TriMesh,
    /// The part's other bodies, whose edges are left: in the way as `bodies`
    /// are.
    pub others: Option<&'a TriMesh>,
    pub fixtures: Option<&'a TriMesh>,
    /// The stock before anything is cut, which an undercut tool must find
    /// gone under the edges it breaks; none: it is not looked at.
    pub stock: Option<&'a TriMesh>,
}

/// The whole part: the bodies deburred and the others.
fn whole(on: DeburrPart<'_>) -> std::borrow::Cow<'_, TriMesh> {
    let Some(others) = on.others else {
        return std::borrow::Cow::Borrowed(on.bodies);
    };
    let mut all = on.bodies.clone();
    let base = all.vertices.len() as u32;
    all.vertices.extend_from_slice(&others.vertices);
    all.triangles
        .extend(others.triangles.iter().map(|t| t.map(|i| i + base)));
    std::borrow::Cow::Owned(all)
}

/// Why an edge, or a piece of one, was left as it is.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// It stands upright.
    Upright,
    /// It is on the part's underside.
    Underside,
    /// The tool's flank does not lie between its faces: the nearest tool
    /// angle that would (degrees), if one does.
    Angle(Option<f64>),
    /// The part is in the way.
    Part,
    /// A fixture is in the way.
    Fixture,
    /// The holder would touch.
    Holder,
    /// The tool's shank, wider than its cutter, would touch the part.
    Shank,
    /// The tool does not fit in where it would run.
    NoRoom,
    /// The tip would go below the bottom height.
    Below,
    /// It is broken, but less than half as wide as asked: the part holds the
    /// tool up.
    Narrow,
    /// From below: the head does not go down through the hole.
    Head,
    /// From below: the neck is too thick to reach under the edge.
    Neck,
    /// From below: the shank would touch, the neck is too short: how long
    /// it must be (mm).
    ShortNeck(f64),
    /// From below: there is stock under the edge.
    Stock,
}

/// Edges left as they are, or broken too narrow, for one reason.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Left {
    pub why: Why,
    /// How long they are together (mm), and in how many places.
    pub length: f64,
    pub places: usize,
    /// One of the places.
    pub at: P3,
}

/// A Deburr's cut and what it left.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Deburred {
    pub path: Toolpath,
    /// How much edge it breaks (mm), and in how many chains.
    pub length: f64,
    pub chains: usize,
    pub left: Vec<Left>,
    /// From below: each way under the part, none from above.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ways: Vec<Way>,
}

/// An undercut tool's way under the part and back up. It starts and ends at
/// the clearance height, so that the path may do without it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Way {
    /// Its first move, and the first one after it.
    pub first: usize,
    pub end: usize,
    /// The box its axis stays in, seen from above, and its lowest tip.
    pub min: [f64; 2],
    pub max: [f64; 2],
    pub lowest: f64,
    /// The hole it goes through (its diameter); none beside the part.
    pub hole: Option<f64>,
    /// How much edge it breaks (mm), and a place of it.
    pub length: f64,
    pub at: P3,
}

/// The side of the tool that breaks the edges.
fn flank(tool: &Tool) -> Result<Flank, CamError> {
    let flank = match tool.shape {
        ToolShape::VBit {
            angle,
            tip_diameter,
        } => Flank::Cone {
            half: (angle / 2.0).to_radians(),
            tip: tip_diameter / 2.0,
        },
        ToolShape::BallEndMill => Flank::Ball {
            radius: tool.radius(),
        },
        _ => return Err(CamError::new(NOT_A_CHAMFER_MILL)),
    };
    tool.validate().map_err(CamError::new)?;
    Ok(flank)
}

impl DeburrOp {
    fn validate(&self) -> Result<(), CamError> {
        let bad = |words: &str| Err(CamError::new(words));
        if !(self.width.is_finite() && self.width > 0.0) {
            return bad("The break width must be more than zero.");
        }
        if !(self.tip_offset.is_finite() && self.tip_offset >= 0.0) {
            return bad("The tip offset must be zero or more.");
        }
        if !(self.min_angle.is_finite() && self.min_angle > 0.0 && self.min_angle < 180.0) {
            return bad("The minimum edge angle must be more than 0 and less than 180 degrees.");
        }
        if self.passes == 0 || self.passes > 100 {
            return bad("The number of passes must be 1 to 100.");
        }
        if ![self.lead, self.clearance]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0)
        {
            return bad("The lead and the clearance must be zero or more.");
        }
        self.cutting.validate().map_err(CamError::new)
    }
}

/// Whether both ends and the middle of `edge` lie on one of the lines.
fn on_lines(edge: &Sharp, lines: &[Vec<P3>]) -> bool {
    let near = |p: P3, line: &[P3]| {
        line.windows(2).any(|w| {
            let d = sub(w[1], w[0]);
            let l = dot(d, d);
            let s = if l > 0.0 {
                (dot(sub(p, w[0]), d) / l).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let off = sub(p, along(w[0], d, s));
            dot(off, off) <= PICKED * PICKED
        })
    };
    lines.iter().any(|line| {
        [edge.a, edge.middle(), edge.b]
            .into_iter()
            .all(|p| near(p, line))
    })
}

/// What was left, added up by its reason.
#[derive(Default)]
struct Tally(Vec<Left>);

impl Tally {
    fn add(&mut self, why: Why, length: f64, at: P3) {
        if let Some(l) = self.0.iter_mut().find(|l| l.why == why) {
            l.length += length;
            l.places += 1;
        } else {
            self.0.push(Left {
                why,
                length,
                places: 1,
                at,
            });
        }
    }
}

/// The places the axis goes along beside a chain, `offset` from it seen
/// from above, an open one's ends run on by `past`.
fn center_lines(chain: &Chain, offset: f64, past: f64) -> Vec<Contour> {
    let mut points = chain.plan();
    points.dedup_by(|a, b| dist2(*a, *b) < 1e-5);
    if chain.closed {
        if points.len() > 2 && dist2(points[0], points[points.len() - 1]) < 1e-5 {
            points.pop();
        }
    } else if let [a, b, ..] = points[..] {
        let on = |from: [f64; 2], to: [f64; 2]| {
            let l = dist2(from, to).max(1e-12);
            [
                to[0] + (to[0] - from[0]) / l * past,
                to[1] + (to[1] - from[1]) / l * past,
            ]
        };
        let n = points.len();
        let end = on(points[n - 2], points[n - 1]);
        points[0] = on(b, a);
        points[n - 1] = end;
    }
    let vertices: Vec<Vertex> = points.iter().map(|p| Vertex::line(p[0], p[1])).collect();
    // (A ball right over a ridge: an offset of nothing gives no line.)
    if offset.abs() < 1e-6 && vertices.len() > 1 {
        return vec![if chain.closed && vertices.len() > 2 {
            Contour::closed(vertices)
        } else {
            Contour::open(vertices)
        }];
    }
    if chain.closed && vertices.len() > 2 {
        let outline = Contour::closed(vertices);
        let ccw = outline.is_ccw();
        let shape = Shape::from_plines([outline.oriented(true).to_pline()]);
        // The left of one drawn counter-clockwise is its inside.
        shape_loops(
            &shape_offset(&shape, if ccw { offset } else { -offset }),
            false,
        )
        .into_iter()
        .map(|c| c.oriented(ccw))
        .collect()
    } else if vertices.len() > 1 {
        open_offset(&Contour::open(vertices).to_pline(), offset)
            .iter()
            .map(Contour::from_pline)
            .filter(|c| c.vertices.len() > 1 && c.length() > 1e-6)
            .collect()
    } else {
        Vec::new()
    }
}

/// The break of the chain nearest `q` seen from above, how far along it
/// and whether `q` is past the chain's open end.
fn nearest(chain: &Chain, q: [f64; 2]) -> (usize, bool) {
    let mut best = (f64::INFINITY, 0, false);
    let last = chain.breaks.len() - 1;
    for (i, b) in chain.breaks.iter().enumerate() {
        let d = [b.b[0] - b.a[0], b.b[1] - b.a[1]];
        let l = d[0] * d[0] + d[1] * d[1];
        let s = ((q[0] - b.a[0]) * d[0] + (q[1] - b.a[1]) * d[1]) / l.max(1e-18);
        let c = s.clamp(0.0, 1.0);
        let far = (q[0] - b.a[0] - d[0] * c).hypot(q[1] - b.a[1] - d[1] * c);
        if far < best.0 - 1e-9 {
            let past = !chain.closed && ((i == 0 && s < -1e-9) || (i == last && s > 1.0 + 1e-9));
            best = (far, i, past);
        }
    }
    (best.1, best.2)
}

/// What a place along a chain must keep clear of.
struct Room<'a> {
    cutter: SurfaceCutter,
    flank: Flank,
    /// From below: what is over the head and under it.
    under: Option<&'a below::Under<'a>>,
    part: &'a Surface,
    fixtures: Option<Surface>,
    holder: Option<&'a DeburrHolder>,
    /// A shank wider than the cutter: its radius, and how far over the tip
    /// it starts.
    shank: Option<[f64; 2]>,
    clearance: f64,
    bottom: Option<f64>,
}

impl Room<'_> {
    /// Whether a fixture, the shank or the holder is in the way of the tip at `z`.
    fn blocked(&self, q: [f64; 2], z: f64) -> Option<Why> {
        if let Some(under) = self.under {
            return under.blocked(q, z);
        }
        if self.bottom.is_some_and(|b| z < b - 1e-6) {
            return Some(Why::Below);
        }
        let grown = self.cutter.grown(self.clearance);
        if let Some(f) = &self.fixtures
            && f.drop_cutter(&grown, q)
                .is_some_and(|c| c.z + self.clearance > z + 1e-6)
        {
            return Some(Why::Fixture);
        }
        if let Some([radius, over]) = self.shank {
            let hits = |s: &Surface, off: f64| {
                s.drop_cutter(&SurfaceCutter::flat(radius + off), q)
                    .is_some_and(|c| c.z + off > z + over + 1e-6)
            };
            if hits(self.part, self.clearance.min(SHANK_CLEAR)) {
                return Some(Why::Shank);
            }
            if (self.fixtures.as_ref()).is_some_and(|f| hits(f, self.clearance)) {
                return Some(Why::Fixture);
            }
        }
        for &[radius, over] in self.holder.iter().flat_map(|h| &h.cylinders) {
            let flat = SurfaceCutter::flat(radius + self.clearance);
            let hits = |s: &Surface| {
                s.drop_cutter(&flat, q)
                    .is_some_and(|c| c.z + self.clearance > z + over + 1e-6)
            };
            if hits(self.part) || self.fixtures.as_ref().is_some_and(hits) {
                return Some(Why::Holder);
            }
        }
        None
    }

    /// Whether the tool stands clear of everything at `z`.
    fn free(&self, q: [f64; 2], z: f64) -> bool {
        self.part
            .drop_cutter(&self.cutter, q)
            .is_none_or(|c| c.z <= z + 1e-6)
            && self.blocked(q, z).is_none()
    }
}

/// A piece of the cut: the tip's places, and which way is off the edge at
/// its start and its end.
#[derive(Clone, Debug)]
struct Run {
    points: Vec<P3>,
    closed: bool,
    off: [[f64; 2]; 2],
}

/// The places the cone is let down at along a line: its corners, and
/// [`STEP`] apart between them.
fn places(line: &Contour) -> Vec<[f64; 2]> {
    let whole = Path::of(line);
    let mut out: Vec<[f64; 2]> = Vec::new();
    for (seg, len) in whole.segs.iter().zip(&whole.lens) {
        let one = Path {
            segs: vec![*seg],
            lens: vec![*len],
        };
        out.extend(one.samples(STEP));
    }
    out.dedup_by(|a, b| dist2(*a, *b) < 1e-6);
    out
}

/// One pass along a chain: the pieces that are clear, those left told.
fn pass(
    chain: &Chain,
    lines: &[Contour],
    rest: &Surface,
    room: &Room,
    width: f64,
    mut left: impl FnMut(Why, f64, P3),
) -> Vec<Run> {
    let mut out = Vec::new();
    for line in lines {
        let mut places = places(line);
        if line.closed && places.len() > 1 && dist2(places[0], places[places.len() - 1]) < 1e-6 {
            places.pop();
        }
        let mut narrow = vec![false; places.len()];
        let looked: Vec<(P3, usize, Option<Why>)> = places
            .iter()
            .enumerate()
            .map(|(k, &q)| {
                let (i, past) = nearest(chain, q);
                let law = chain.breaks[i].tip_at(q, width, room.flank);
                let stop = rest.drop_cutter(&room.cutter, q).map(|c| c.z);
                // (Past the end of an edge nothing holds it: it runs on as
                // the edge does.)
                let z = match stop {
                    Some(z) if !past => z,
                    Some(z) => z.max(law),
                    None => law,
                };
                let deep = chain.breaks[i].deep(width, room.flank);
                let why = if z - law > RAISED * deep {
                    Some(Why::Part)
                } else {
                    room.blocked(q, z)
                };
                narrow[k] = why.is_none() && !past && z - law > NARROW * deep;
                ([q[0], q[1], z], i, why)
            })
            .collect();
        let n = looked.len();
        if n < 2 {
            continue;
        }
        // What is broken too narrow, a piece at a time.
        let mut k = 0;
        while k < n {
            let mut e = k;
            while e + 1 < n && narrow[e + 1] == narrow[k] {
                e += 1;
            }
            let length: f64 = looked[k..=e]
                .windows(2)
                .map(|w| dist2([w[0].0[0], w[0].0[1]], [w[1].0[0], w[1].0[1]]))
                .sum();
            if narrow[k] && length > TOLD {
                left(Why::Narrow, length, looked[(k + e) / 2].0);
            }
            k = e + 1;
        }
        let whole = line.closed && looked.iter().all(|p| p.2.is_none());
        // Round from just after a place that is left, so that no piece of a
        // closed line is cut in two at its start.
        let first = if line.closed && !whole {
            looked.iter().position(|p| p.2.is_some()).unwrap_or(0)
        } else {
            0
        };
        let turned = |k: usize| looked[(first + k) % n];
        let count = if line.closed && !whole { n + 1 } else { n };
        let mut k = 0;
        while k < count {
            let why = turned(k).2;
            let mut e = k;
            while e + 1 < count && turned(e + 1).2 == why {
                e += 1;
            }
            let points: Vec<P3> = (k..=e).map(|j| turned(j).0).collect();
            let length: f64 = points
                .windows(2)
                .map(|w| dist2([w[0][0], w[0][1]], [w[1][0], w[1][1]]))
                .sum();
            match why {
                Some(why) if length > SHORTEST => left(why, length, points[points.len() / 2]),
                None if whole || length > SHORTEST => {
                    let off = [turned(k).1, turned(e).1].map(|i| chain.breaks[i].out);
                    out.push(Run {
                        points,
                        closed: whole,
                        off,
                    });
                }
                _ => {}
            }
            k = e + 1;
        }
    }
    out
}

/// The points without those that lie on the lines between the rest.
fn thinned(points: &[P3]) -> Vec<P3> {
    let mut keep = vec![false; points.len()];
    let mut todo = vec![(0, points.len() - 1)];
    keep[0] = true;
    keep[points.len() - 1] = true;
    while let Some((i, j)) = todo.pop() {
        let d = sub(points[j], points[i]);
        let l = dot(d, d);
        let mut far = (JOIN, None);
        for k in i + 1..j {
            let v = sub(points[k], points[i]);
            let s = if l > 0.0 {
                (dot(v, d) / l).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let off = sub(v, d.map(|x| x * s));
            let by = dot(off, off).sqrt();
            if by > far.0 {
                far = (by, Some(k));
            }
        }
        if let Some(k) = far.1 {
            keep[k] = true;
            todo.push((i, k));
            todo.push((k, j));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(p, k)| k.then_some(*p))
        .collect()
}

/// Cuts one piece: down beside the edge, in from the side where there is
/// room, along it and out again.
fn cut(b: &mut PathBuilder, op: &DeburrOp, room: &Room, run: &Run) {
    let xy = |p: P3| [p[0], p[1]];
    let mut points = thinned(&run.points);
    if run.closed {
        points.push(points[0]);
    }
    let beside = |p: P3, off: [f64; 2]| {
        let at = |s: f64| [p[0] + off[0] * op.lead * s, p[1] + off[1] * op.lead * s];
        let clear = op.lead > 0.0 && [0.34, 0.67, 1.0].iter().all(|&s| room.free(at(s), p[2]));
        clear.then(|| at(1.0))
    };
    let (first, last) = (points[0], points[points.len() - 1]);
    let feed = op.cutting.feed;
    let start = beside(first, run.off[0]);
    let down = start.unwrap_or(xy(first));
    b.retract_to(down, op.heights.clearance);
    b.rapid([down[0], down[1], op.heights.approach().max(first[2])]);
    b.line([down[0], down[1], first[2]], op.cutting.plunge_feed);
    if start.is_some() {
        b.line(first, feed);
    }
    for &p in &points[1..] {
        b.line(p, feed);
    }
    if let Some(end) = beside(last, run.off[if run.closed { 0 } else { 1 }]) {
        b.line([end[0], end[1], last[2]], feed);
    }
}

/// The chains of the edges the operation asks for and the tool's side
/// breaks, each with the diameter of the round hole it is the rim of; the
/// edges it does not break told.
fn chains_of(
    op: &DeburrOp,
    flank: Flank,
    bodies: &TriMesh,
    tally: &mut Tally,
) -> Vec<(Chain, Option<f64>)> {
    let least = if op.picked.is_some() {
        op.min_angle.min(5.0)
    } else {
        op.min_angle
    };
    let mut breaks = Vec::new();
    let mut missed: Vec<(Why, Vec<Sharp>)> = Vec::new();
    let sharp = edges::sharp_edges(bodies, least);
    let holes = edges::round_rims(&sharp, op.min_angle);
    let mut rims: Vec<(edges::Key, f64)> = Vec::new();
    for (edge, hole) in sharp.into_iter().zip(holes) {
        if op.picked.as_ref().is_some_and(|p| !on_lines(&edge, p)) || on_lines(&edge, &op.left_out)
        {
            continue;
        }
        let small = op
            .no_holes
            .zip(hole)
            .is_some_and(|([lo, hi], d)| d >= lo - 0.02 && d <= hi + 0.02);
        let other = match op.only {
            None => false,
            Some(DeburrOnly::Outside) => hole.is_some(),
            Some(DeburrOnly::Holes) => hole.is_none(),
        };
        if small || other {
            continue;
        }
        if let Some(b) = flank.breaks(&edge) {
            breaks.push(b);
            rims.extend(hole.map(|d| (edges::key(b.a), d)));
            continue;
        }
        let why = flank.why_not(&edge);
        match missed.iter_mut().find(|m| m.0 == why) {
            Some(m) => m.1.push(edge),
            None => missed.push((why, vec![edge])),
        }
    }
    for (why, list) in &missed {
        for run in edges::runs(list) {
            let length = run.iter().map(Sharp::length).sum();
            tally.add(*why, length, run[run.len() / 2].middle());
        }
    }
    edges::run_on(&mut breaks);
    let mut chains = edges::chains(&breaks);
    if op.only == Some(DeburrOnly::Outside) {
        chains.retain(|c| !c.tool_inside());
    }
    let rims: std::collections::HashMap<edges::Key, f64> = rims.into_iter().collect();
    chains
        .into_iter()
        .map(|c| {
            let hole = c.breaks.iter().find_map(|b| rims.get(&edges::key(b.a)));
            let hole = hole.copied().filter(|_| c.closed);
            (c, hole)
        })
        .collect()
}

/// Whether the tool of `radius` is wide enough for the breaks.
fn fits(op: &DeburrOp, flank: Flank, radius: f64, chains: &[Chain]) -> Result<(), CamError> {
    let breaks: Vec<Break> = chains.iter().flat_map(|c| c.breaks.clone()).collect();
    // Beside the edge: the break's own reach, the flat tip, and the tip
    // offset as far as the cone is wide enough for it.
    let most = |of: fn(&Break) -> f64| breaks.iter().map(of).fold(0.0, f64::max) * op.width;
    match flank {
        Flank::Cone { tip, .. } if most(|b| b.into + b.over) + tip > radius - 1e-3 => {
            return Err(CamError::new(format!(
                "The break is wider than the chamfer mill's cone: {:.2} mm of its radius are cone, make the break narrower or use a larger tool.",
                radius - tip
            )));
        }
        // (Its hollow would be deeper than a seventh of its radius.)
        Flank::Ball { radius } if most(|b| b.across) > radius => {
            return Err(CamError::new(format!(
                "The break is too wide for a ball of {:.2} mm: make it narrower or use a larger tool.",
                2.0 * radius
            )));
        }
        _ => {}
    }
    Ok(())
}

/// How far beside the edge the axis runs, and how far an open cut runs
/// on past the edge's ends: to where the tool's side touches them. (A
/// cone runs along the same line for every pass, a ball beside the middle
/// of each one's own break.)
fn offset_of(op: &DeburrOp, flank: Flank, radius: f64, c: &Chain, width: f64) -> (f64, f64) {
    let most = |of: &dyn Fn(&Break) -> f64| c.breaks.iter().map(of).fold(0.0, f64::max);
    match flank {
        Flank::Cone { half, tip } => {
            let (over, into) = (most(&|b| b.over) * op.width, most(&|b| b.into) * op.width);
            let more = (op.tip_offset * half.tan()).min(radius - 1e-3 - tip - over - into);
            let offset = over + tip + more.max(0.0);
            let steepest = most(&|b| b.slope().abs());
            (offset, (offset + into) * (steepest * half.tan()).min(1.0))
        }
        Flank::Ball { radius } => {
            let beside = |b: &Break| b.ball_beside(width, radius);
            let least = c.breaks.iter().map(beside).fold(f64::INFINITY, f64::min);
            (
                (most(&beside) + least) / 2.0,
                most(&|b| b.ball_ahead(radius)),
            )
        }
    }
}

/// The cuts along chains.
struct Cuts {
    /// Of each chain, all its passes together.
    jobs: Vec<Vec<Run>>,
    /// How much edge they break (mm).
    length: f64,
    /// The part with all the breaks made.
    rest: Surface,
}

/// The cuts along each of the `chains`, the breaks of `all` taken off
/// `part`.
fn runs_of(
    op: &DeburrOp,
    (flank, radius): (Flank, f64),
    part: &Surface,
    (chains, all): (&[Chain], &[Chain]),
    room: &Room,
    tally: &mut Tally,
) -> Result<Cuts, CamError> {
    let mut rest = None;
    let mut jobs: Vec<Vec<Run>> = vec![Vec::new(); chains.len()];
    let mut length = 0.0;
    for k in 1..=op.passes {
        let width = op.width * f64::from(k) / f64::from(op.passes);
        let rest = rest.insert(trimmed::trimmed(part, all, width)?);
        for (chain, runs) in chains.iter().zip(&mut jobs) {
            crate::stop::check()?;
            let (offset, past) = offset_of(op, flank, radius, chain, width);
            let past = past + 0.1 * op.width;
            let lines = center_lines(chain, offset, past);
            let last = k == op.passes;
            if lines.is_empty() && last {
                tally.add(
                    Why::NoRoom,
                    chain.length(),
                    chain.breaks[chain.breaks.len() / 2].a,
                );
            }
            // (Under a hole the axis runs along a much smaller circle than
            // the edge.)
            let long: f64 = lines.iter().map(Contour::length).sum();
            let share = if room.under.is_some() && chain.closed && long > 0.0 {
                chain.length() / long
            } else {
                1.0
            };
            // (Its first passes leave what the last one leaves.)
            let found = pass(chain, &lines, rest, room, width, |why, l, at| {
                if last {
                    tally.add(why, l * share, at);
                }
            });
            if last {
                length += found
                    .iter()
                    .flat_map(|r| r.points.windows(2))
                    .map(|w| dist2([w[0][0], w[0][1]], [w[1][0], w[1][1]]))
                    .sum::<f64>();
            }
            runs.extend(found);
        }
    }
    let rest = match rest {
        Some(rest) => rest,
        None => part.clone(),
    };
    Ok(Cuts { jobs, length, rest })
}

/// The toolpath of a Deburr, and the edges it left.
pub fn deburr(op: &DeburrOp, tool: &Tool, on: DeburrPart) -> Result<Deburred, CamError> {
    op.validate()?;
    if let Some(head) = tool.undercut() {
        tool.validate().map_err(CamError::new)?;
        return below::deburr_below(op, tool, &head, on);
    }
    let flank = flank(tool)?;
    let part = Surface::new(&whole(on))?;
    let highest = on.bodies.vertices.iter().map(|v| v[2]);
    op.heights
        .validate(highest.fold(f64::NEG_INFINITY, f64::max))?;
    let mut tally = Tally::default();
    let radius = tool.radius();
    // The edges, and what the tool makes of them.
    let found = chains_of(op, flank, on.bodies, &mut tally);
    let chains: Vec<Chain> = found.into_iter().map(|(c, _)| c).collect();
    fits(op, flank, radius, &chains)?;
    let room = Room {
        cutter: SurfaceCutter::of_tool_or_v_bit(tool)?,
        flank,
        under: None,
        part: &part,
        fixtures: on.fixtures.map(Surface::new).transpose()?,
        holder: op.holder.as_ref(),
        shank: tool.wide_shank(),
        clearance: op.clearance,
        bottom: op.bottom,
    };
    let Cuts { jobs, length, .. } = runs_of(
        op,
        (flank, radius),
        &part,
        (&chains, &chains),
        &room,
        &mut tally,
    )?;
    // The nearest chain next, all its passes at once.
    let mut b = PathBuilder::new();
    let mut waiting: Vec<Vec<Run>> = jobs.into_iter().filter(|r| !r.is_empty()).collect();
    let cut_chains = waiting.len();
    while !waiting.is_empty() {
        let at = b.at().map_or([0.0, 0.0], |p| [p[0], p[1]]);
        let far = |r: &Run| {
            if r.closed {
                r.points
                    .iter()
                    .map(|p| dist2([p[0], p[1]], at))
                    .fold(f64::INFINITY, f64::min)
            } else {
                let p = r.points[if op.direction == Direction::Climb {
                    0
                } else {
                    r.points.len() - 1
                }];
                dist2([p[0], p[1]], at)
            }
        };
        let next = (0..waiting.len())
            .min_by(|&i, &j| far(&waiting[i][0]).total_cmp(&far(&waiting[j][0])))
            .unwrap_or(0);
        for mut run in waiting.remove(next) {
            let at = b.at().map_or([0.0, 0.0], |p| [p[0], p[1]]);
            if run.closed {
                let k = (0..run.points.len())
                    .min_by(|&i, &j| {
                        let d = |k: usize| dist2([run.points[k][0], run.points[k][1]], at);
                        d(i).total_cmp(&d(j))
                    })
                    .unwrap_or(0);
                run.points.rotate_left(k);
                run.off = [off_edge(&run.points); 2];
            }
            // The tool is on the edge's left: the part on the right of the
            // travel, a climb cut.
            if op.direction == Direction::Conventional {
                run.points.reverse();
                run.off.reverse();
            }
            cut(&mut b, op, &room, &run);
        }
    }
    if let Some(at) = b.at() {
        b.rapid([at[0], at[1], op.heights.clearance]);
    }
    Ok(Deburred {
        path: b.finish(),
        length,
        chains: cut_chains,
        left: tally.0,
        ways: Vec::new(),
    })
}

/// Away from the edge at the start of a closed piece: on the left of it as
/// the chain runs.
fn off_edge(points: &[P3]) -> [f64; 2] {
    let (a, b) = (points[points.len() - 1], points[1 % points.len()]);
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0].hypot(d[1]).max(1e-12);
    [-d[1] / l, d[0] / l]
}
