// SPDX-License-Identifier: MIT
//! The spars' members (`docs/wings.md`, "Spars"): the axis of each and the
//! body around it, as straight runs between two planes.

use mitcad_model_base::segments::NamedSegment;
use mitcad_vec3::vec2::{self, Vec2};
use mitcad_vec3::{Vec3, add, add_scaled, cross, distance, dot, norm, scale, sub, unit};

use crate::cut::{Cutter, SideCurve};
use crate::fit::line;
use crate::layout::{Plane, along_panel, chosen};
use crate::planar::{Ellipse, LEAST_EDGE};
use crate::refusal::Refusal;
use crate::spec::{Along, Side, SparEnd, SparPath, SparSection, SparSpec, VerticalReference};
use crate::wing::Wing;

/// How far a bent member may be from the wing's own line between two of its
/// corners, mm.
const FOLLOWS: f64 = 0.005;

/// What the skin leaves of the wing, square to its surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Allowances {
    pub upper: f64,
    pub lower: f64,
}

impl Allowances {
    pub(crate) fn of(&self, side: Side) -> f64 {
        match side {
            Side::Upper => self.upper,
            Side::Lower => self.lower,
        }
    }
}

/// Seen from the wing's tip with the leading edge on the left: the upper
/// front, upper rear, lower rear and lower front corner.
pub type Corners = [[f64; 3]; 4];

/// A run's section.
// The corners are plain numbers and a member has few runs: boxing them would
// only make a section that cannot be copied.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum RunSection {
    /// A circle square to the axis, with a bore of this radius.
    Round { radius: f64, bore: Option<f64> },
    /// Four corners in the plane of each end, and an edge straight from each
    /// corner to the same one of the other end.
    Corners {
        outer: [Corners; 2],
        bore: Option<[Corners; 2]>,
        /// The edges are parallel: the section of one end moved along
        /// `to - from`.
        parallel: bool,
    },
}

/// A straight piece of a member between two planes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run {
    /// The axis' points in the two planes.
    pub from: [f64; 3],
    pub to: [f64; 3],
    /// The planes it is cut off in, both normals along the member.
    pub ends: [Plane; 2],
    pub section: RunSection,
    /// Of a round run in a rib's opening that goes through another one of
    /// the same radius: square to the axis and of length 1, where the kernel
    /// has the seam of its round face, away from the two points at which the
    /// two only touch.
    pub seam: Option<[f64; 3]>,
}

/// A run's section in a plane, in its coordinates.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Flat {
    Round(Ellipse),
    Corners([Vec2; 4]),
}

/// The same four corners as edges, counter-clockwise.
fn edges(corners: &[Vec2; 4], prefix: &str) -> Vec<NamedSegment> {
    let [a, b, c, d] = *corners;
    [
        ("front", a, d),
        ("lower", d, c),
        ("rear", c, b),
        ("upper", b, a),
    ]
    .into_iter()
    .map(|(name, from, to)| line(format!("{prefix}{name}"), from, to))
    .collect()
}

/// The ellipse a round member has in a plane.
fn ellipse(from: Vec3, axis: Vec3, radius: f64, plane: &Plane) -> Option<Ellipse> {
    let normal = plane.normal();
    let across = dot(axis, normal);
    if across.abs() < 1e-6 {
        return None;
    }
    let way = dot(sub(plane.origin, from), normal) / across;
    let center = plane.coordinates(add_scaled(from, axis, way));
    let lean = plane.along(axis);
    // Square to the plane but for rounding: a circle.
    Some(if vec2::norm(lean) < 1e-9 {
        Ellipse {
            center,
            major: radius,
            minor: radius,
            rotation: 0.0,
        }
    } else {
        Ellipse {
            center,
            major: radius / across.abs(),
            minor: radius,
            rotation: lean[1].atan2(lean[0]),
        }
    })
}

impl Run {
    /// Along the axis, of length 1.
    pub(crate) fn axis(&self) -> Vec3 {
        unit(sub(self.to, self.from)).unwrap_or([0.0, 0.0, 1.0])
    }

    /// The section in a plane, the run going on straight past its ends.
    /// None when it runs along the plane.
    pub(crate) fn cut(&self, plane: &Plane) -> Option<Flat> {
        match &self.section {
            RunSection::Round { radius, .. } => {
                ellipse(self.from, self.axis(), *radius, plane).map(Flat::Round)
            }
            RunSection::Corners { outer, .. } => corners_in(outer, plane).map(Flat::Corners),
        }
    }

    /// The exact section in the plane of an end (0 or 1), in its
    /// coordinates: the outer loop, then the bore's, counter-clockwise. The
    /// names are `side` (a circle or an ellipse), or `front`, `lower`,
    /// `rear`, `upper`; the bore's have `bore_` before them.
    pub fn loops(&self, end: usize) -> Vec<Vec<NamedSegment>> {
        let plane = &self.ends[end.min(1)];
        match &self.section {
            RunSection::Round { radius, bore } => [("side", Some(*radius)), ("bore_side", *bore)]
                .into_iter()
                .filter_map(|(name, radius)| {
                    let whole = ellipse(self.from, self.axis(), radius?, plane)?;
                    Some(vec![NamedSegment {
                        name: name.to_owned(),
                        geometry: whole.whole(),
                    }])
                })
                .collect(),
            RunSection::Corners { outer, bore, .. } => {
                [("", Some(outer)), ("bore_", bore.as_ref())]
                    .into_iter()
                    .filter_map(|(prefix, corners)| {
                        let corners = corners?[end.min(1)].map(|p| plane.coordinates(p));
                        Some(edges(&corners, prefix))
                    })
                    .collect()
            }
        }
    }

    /// The run without its bore and with an end moved along it to another
    /// plane. None when it runs along that.
    pub(crate) fn until(&self, end: usize, plane: Plane) -> Option<Self> {
        let mut ends = self.ends;
        ends[end] = plane;
        match &self.section {
            RunSection::Round { radius, .. } => {
                let (axis, normal) = (self.axis(), plane.normal());
                let across = dot(axis, normal);
                if across.abs() < 1e-6 {
                    return None;
                }
                let way = dot(sub(plane.origin, self.from), normal) / across;
                let mut axis_ends = [self.from, self.to];
                axis_ends[end] = add_scaled(self.from, axis, way);
                let [from, to] = axis_ends;
                Some(Self {
                    from,
                    to,
                    ends,
                    section: RunSection::Round {
                        radius: *radius,
                        bore: None,
                    },
                    seam: self.seam,
                })
            }
            RunSection::Corners { outer, .. } => {
                let mut outer = *outer;
                outer[end] = corners_in(&outer, &plane)?.map(|p| plane.point(p));
                Some(corner_run(ends, outer, None))
            }
        }
    }

    /// What of the run is on one side of a plane parallel to the root: 0
    /// nearer the root, 1 farther out. Its bore stays. None where nothing is,
    /// or where the run goes along the plane.
    pub(crate) fn side(&self, plane: &Plane, side: usize) -> Option<Self> {
        const NONE: f64 = 1e-6;
        let z = plane.origin[2];
        // Which end is the outer one: a path of its own may run inwards.
        let outer = usize::from(self.to[2] >= self.from[2]);
        let ends = [self.from[2], self.to[2]];
        let (low, high) = (ends[1 - outer], ends[outer]);
        let whole = if side == 0 {
            high <= z + NONE
        } else {
            low >= z - NONE
        };
        if whole {
            return Some(*self);
        }
        let gone = if side == 0 {
            low >= z - NONE
        } else {
            high <= z + NONE
        };
        if gone {
            return None;
        }
        let end = if side == 0 { outer } else { 1 - outer };
        let mut planes = self.ends;
        planes[end] = *plane;
        match &self.section {
            RunSection::Round { .. } => {
                let mut axis = [self.from, self.to];
                let share = (z - self.from[2]) / (self.to[2] - self.from[2]);
                axis[end] = add_scaled(self.from, sub(self.to, self.from), share);
                Some(Self {
                    from: axis[0],
                    to: axis[1],
                    ends: planes,
                    ..*self
                })
            }
            RunSection::Corners { outer, bore, .. } => {
                let cut = |corners: &[Corners; 2]| -> Option<[Corners; 2]> {
                    let mut cut = *corners;
                    cut[end] = corners_at(corners, plane)?;
                    Some(cut)
                };
                let bore = match bore {
                    Some(bore) => Some(cut(bore)?),
                    None => None,
                };
                Some(corner_run(planes, cut(outer)?, bore))
            }
        }
    }

    /// The same run on the other half of the wing, from its outer end to its
    /// inner one.
    pub(crate) fn mirrored(&self) -> Self {
        let over = |p: Vec3| [p[0], p[1], -p[2]];
        let plane = |p: &Plane| Plane {
            origin: over(p.origin),
            x_axis: over(p.x_axis),
            y_axis: over(p.y_axis),
        };
        let turned = |c: &[Corners; 2]| [c[1].map(over), c[0].map(over)];
        Self {
            from: over(self.to),
            to: over(self.from),
            ends: [plane(&self.ends[1]), plane(&self.ends[0])],
            section: match &self.section {
                RunSection::Round { .. } => self.section,
                RunSection::Corners {
                    outer,
                    bore,
                    parallel,
                } => RunSection::Corners {
                    outer: turned(outer),
                    bore: bore.as_ref().map(turned),
                    parallel: *parallel,
                },
            },
            seam: self.seam.map(over),
        }
    }

    /// Two half diameters, conjugate to each other, of the section that a
    /// round run has in the plane of an end.
    fn rim(&self, end: usize, radius: f64) -> Option<[Vec3; 2]> {
        let (axis, normal) = (self.axis(), self.ends[end].normal());
        let square = Plane::across(axis, self.from)?;
        let across = dot(axis, normal);
        let in_plane = |v: Vec3| scale(add_scaled(v, axis, -dot(v, normal) / across), radius);
        Some([in_plane(square.x_axis), in_plane(square.y_axis)])
    }

    /// From where to where the section in the plane of an end reaches along
    /// a unit vector.
    pub(crate) fn extent(&self, end: usize, along: Vec3) -> [f64; 2] {
        match &self.section {
            RunSection::Round { radius, .. } => {
                let at = dot([self.from, self.to][end], along);
                let [a, b] = self.rim(end, *radius).unwrap_or([[0.0; 3]; 2]);
                let reach = dot(a, along).hypot(dot(b, along));
                [at - reach, at + reach]
            }
            RunSection::Corners { outer, .. } => outer[end]
                .iter()
                .map(|p| dot(*p, along))
                .fold([f64::INFINITY, f64::NEG_INFINITY], |r, at| {
                    [r[0].min(at), r[1].max(at)]
                }),
        }
    }

    /// From where to where it is along z, its whole section.
    pub fn span(&self) -> [f64; 2] {
        const OUT: Vec3 = [0.0, 0.0, 1.0];
        let [a, b] = [0, 1].map(|end| self.extent(end, OUT));
        [a[0].min(b[0]), a[1].max(b[1])]
    }

    /// The point of the section parallel to the root at `z` that reaches
    /// farthest along a vector; None when the run goes along that plane.
    pub(crate) fn nearest_along(&self, z: f64, along: Vec3) -> Option<Vec3> {
        let plane = crate::level::level(z);
        let way = plane.along(along);
        let p = match self.cut(&plane)? {
            Flat::Round(ellipse) => ellipse.point(ellipse.farthest(way[1].atan2(way[0]))),
            Flat::Corners([first, others @ ..]) => others.into_iter().fold(first, |best, p| {
                if vec2::dot(p, way) > vec2::dot(best, way) {
                    p
                } else {
                    best
                }
            }),
        };
        Some(plane.point(p))
    }

    /// The point of the section in the plane of an end that reaches farthest
    /// along a vector.
    pub(crate) fn farthest(&self, end: usize, along: Vec3) -> Vec3 {
        match &self.section {
            RunSection::Round { radius, .. } => {
                let center = [self.from, self.to][end];
                let [a, b] = self.rim(end, *radius).unwrap_or([[0.0; 3]; 2]);
                let (i, j) = (dot(a, along), dot(b, along));
                let reach = i.hypot(j);
                if reach > 0.0 {
                    add_scaled(add_scaled(center, a, i / reach), b, j / reach)
                } else {
                    center
                }
            }
            RunSection::Corners { outer, .. } => {
                let [first, others @ ..] = outer[end];
                others.into_iter().fold(first, |best, p| {
                    if dot(p, along) > dot(best, along) {
                        p
                    } else {
                        best
                    }
                })
            }
        }
    }

    /// The section in the plane of an end as it is seen along the normal of
    /// another plane, in that one's coordinates.
    pub(crate) fn seen(&self, end: usize, plane: &Plane) -> Option<Flat> {
        Some(match &self.section {
            RunSection::Round { radius, .. } => {
                let [a, b] = self.rim(end, *radius)?.map(|v| plane.along(v));
                let center = plane.coordinates([self.from, self.to][end]);
                Flat::Round(Ellipse::conjugate(center, a, b))
            }
            RunSection::Corners { outer, .. } => {
                Flat::Corners(outer[end].map(|p| plane.coordinates(p)))
            }
        })
    }

    /// The run let into a rib from outside: the face that looks along `out`
    /// moved out by `by`, the ones beside it longer by as much. None for a
    /// round one, and when no face looks that way with those beside it along
    /// `out` by `least` or more (the cosine between them).
    pub(crate) fn opened(&self, out: Vec3, by: f64, least: f64) -> Option<Self> {
        let RunSection::Corners { outer, .. } = &self.section else {
            return None;
        };
        // The two corners that go out and the ones they go away from.
        let sides = if dot(sub(outer[0][0], outer[0][3]), out) > 0.0 {
            [(0, 3), (1, 2)]
        } else {
            [(3, 0), (2, 1)]
        };
        let mut moved = *outer;
        for (corners, moved) in outer.iter().zip(&mut moved) {
            for (far, near) in sides {
                let way = unit(sub(corners[far], corners[near]))?;
                if dot(way, out) < least {
                    return None;
                }
                moved[far] = add_scaled(corners[far], way, by);
            }
        }
        Some(corner_run(self.ends, moved, None))
    }
}

/// The most by which the opening for a member with corners is wider at a bend
/// so that the two runs that meet there have one section, mm.
pub(crate) const ALIKE: f64 = 0.001;

/// Runs that follow each other with every side moved out by `by`, their ends
/// where they are.
///
/// In a plane that two runs share the faces of each lean by themselves, and
/// so far each side goes out in it. Where the two are nearly alike there, as
/// at the bends of a member that follows a curve, they get the very same
/// corners ([`shared_corners`]): else a face as narrow as the difference
/// would be between them. Where they are not, each has its own.
pub(crate) fn grown(runs: &[&Run], by: f64) -> Vec<Run> {
    let mut shared: Vec<Option<Corners>> = runs
        .windows(2)
        .map(|w| shared_corners(w[0], w[1], by))
        .collect();
    // Nothing is before the first one and after the last one.
    shared.insert(0, None);
    shared.push(None);
    runs.iter()
        .zip(shared.windows(2))
        .map(|(run, shared)| match &run.section {
            RunSection::Round { radius, .. } => Run {
                section: RunSection::Round {
                    radius: radius + by,
                    bore: None,
                },
                ..**run
            },
            RunSection::Corners { outer, .. } => {
                let outer = [0, 1].map(|end: usize| {
                    shared[end].unwrap_or_else(|| {
                        let plane = &run.ends[end];
                        grown_corners(&outer[end], plane, &grown_offsets(outer, end, plane, by))
                    })
                });
                Run {
                    section: RunSection::Corners {
                        outer,
                        bore: None,
                        parallel: parallel(&outer),
                    },
                    ..**run
                }
            }
        })
        .collect()
}

/// The corners both of two runs have in the plane they meet in when their
/// sides are moved out by `by`: each side by the larger of what the two need,
/// so that the faces of either are as far from both. None where the two are
/// not alike there.
fn shared_corners(before: &Run, after: &Run, by: f64) -> Option<Corners> {
    let (RunSection::Corners { outer: a, .. }, RunSection::Corners { outer: b, .. }) =
        (&before.section, &after.section)
    else {
        return None;
    };
    let plane = &before.ends[1];
    if *plane != after.ends[0] {
        return None;
    }
    let own = [
        grown_offsets(a, 1, plane, by),
        grown_offsets(b, 0, plane, by),
    ];
    let mut offsets = own[0];
    for (most, other) in offsets.iter_mut().zip(own[1]) {
        *most = most.max(other);
    }
    let corners = grown_corners(&a[1], plane, &offsets);
    if a[1] == b[0] {
        // One section: only the faces' lean differs.
        let near = own[0]
            .iter()
            .zip(own[1])
            .all(|(a, b)| (a - b).abs() < LEAST_EDGE);
        return near.then_some(corners);
    }
    let other = grown_corners(&b[0], plane, &offsets);
    if !(0..4).all(|k| distance(corners[k], other[k]) <= ALIKE) {
        return None;
    }
    // Out to the other one's corners as well.
    let (here, _, outwards) = sides(&corners, plane);
    let other = other.map(|p| plane.coordinates(p));
    let more = [0, 1, 2, 3].map(|i: usize| {
        other
            .iter()
            .map(|p| vec2::dot(outwards[i], vec2::sub(*p, here[i])))
            .fold(0.0, f64::max)
    });
    Some(grown_corners(&corners, plane, &more))
}

/// Of two round runs that meet in a point of the plane both end in: how much
/// farther from the axis of the one, as a share of the radius, the other's
/// rim in that plane goes. 0 where the rims are the same, as in the plane
/// halfway between the two directions.
///
/// With `p` and `q` for the parts of the directions in the plane, a point `x`
/// of it is `sqrt(x·x - (x·p)²)` from the first axis. The most that has where
/// the same with `q` is 1 is the larger root of a quadratic equation.
pub(crate) fn rim_excess(axes: [Vec3; 2], plane: &Plane) -> f64 {
    let [p, q] = axes.map(|axis| plane.along(axis));
    let past = |p: Vec2, q: Vec2| {
        let (pp, qq, pq) = (vec2::dot(p, p), vec2::dot(q, q), vec2::dot(p, q));
        let upright = 1.0 - qq;
        let half = 0.5 * (qq - pp + (qq * qq - pq * pq) / upright);
        let turned = vec2::cross(p, q);
        // Of the square; the root of it is taken without losing digits.
        let square = (half + (half * half + turned * turned / upright).sqrt()).max(0.0);
        square / (1.0 + (1.0 + square).sqrt())
    };
    past(p, q).max(past(q, p))
}

/// The points where the four edges, gone on, go through a plane.
pub(crate) fn corners_at(outer: &[Corners; 2], plane: &Plane) -> Option<Corners> {
    corners_in(outer, plane).map(|corners| corners.map(|p| plane.point(p)))
}

/// Where the four edges go through a plane.
fn corners_in(outer: &[Corners; 2], plane: &Plane) -> Option<[Vec2; 4]> {
    let normal = plane.normal();
    let mut out = [[0.0; 2]; 4];
    for (i, p) in out.iter_mut().enumerate() {
        let (a, b) = (outer[0][i], outer[1][i]);
        let way = sub(b, a);
        let across = dot(way, normal);
        if across.abs() < 1e-6 * norm(way) {
            return None;
        }
        let share = dot(sub(plane.origin, a), normal) / across;
        *p = plane.coordinates(add_scaled(a, way, share));
    }
    Some(out)
}

/// Four corners in the coordinates of a plane, the way from each to the next,
/// and square to that the way out, of length 1.
fn sides(corners: &Corners, plane: &Plane) -> ([Vec2; 4], [Vec2; 4], [Vec2; 4]) {
    let here = corners.map(|p| plane.coordinates(p));
    let middle = vec2::scale(here.iter().fold([0.0; 2], |a, b| vec2::add(a, *b)), 0.25);
    let ways = [0, 1, 2, 3].map(|i: usize| vec2::sub(here[(i + 1) % 4], here[i]));
    let outwards = [0, 1, 2, 3].map(|i: usize| {
        let out = vec2::unit(vec2::perp(ways[i])).unwrap_or([0.0; 2]);
        if vec2::dot(out, vec2::sub(here[i], middle)) < 0.0 {
            vec2::scale(out, -1.0)
        } else {
            out
        }
    });
    (here, ways, outwards)
}

/// How far out each side of the section goes in the plane of an end when the
/// face it is of is moved out by `by`, square to itself.
fn grown_offsets(outer: &[Corners; 2], end: usize, plane: &Plane, by: f64) -> [f64; 4] {
    let (_, _, outwards) = sides(&outer[end], plane);
    [0, 1, 2, 3].map(|i: usize| {
        let j = (i + 1) % 4;
        // The face leans against the plane: by more than `by` in the plane.
        let along = |k: usize| sub(outer[1][k], outer[0][k]);
        let side = sub(outer[end][j], outer[end][i]);
        let face = unit(cross(side, add(along(i), along(j))));
        let out = add_scaled(
            scale(plane.x_axis, outwards[i][0]),
            plane.y_axis,
            outwards[i][1],
        );
        by / face.map_or(1.0, |f| dot(f, out).abs()).max(1e-3)
    })
}

/// The corners in a plane with each side between two of them moved out.
fn grown_corners(corners: &Corners, plane: &Plane, offsets: &[f64; 4]) -> Corners {
    let (here, ways, outwards) = sides(corners, plane);
    // Each side's line moved: a point of it and its direction.
    let lines = [0, 1, 2, 3].map(|i: usize| {
        let moved = vec2::add(here[i], vec2::scale(outwards[i], offsets[i]));
        (moved, ways[i])
    });
    [0, 1, 2, 3].map(|i: usize| {
        // The corner is where its two sides meet: the one that ends in it
        // and the one that starts there.
        let (p, r) = lines[(i + 3) % 4];
        let (q, s) = lines[i];
        let det = vec2::cross(r, s);
        let corner = if det.abs() > 1e-12 * vec2::norm(r) * vec2::norm(s) {
            let share = vec2::cross(vec2::sub(q, p), s) / det;
            vec2::add(p, vec2::scale(r, share))
        } else {
            q
        };
        plane.point(corner)
    })
}

/// A body of a spar.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub spar: u32,
    /// The panel's number; 0 when the spar is one body.
    pub panel: u32,
    /// One after the other, each starting in the plane the one before ends
    /// in: one for a straight member.
    pub runs: Vec<Run>,
    /// A custom path: the body is `profile` swept along the caller's own
    /// curve. The runs follow the curve's points, for openings and checks.
    pub swept: bool,
    /// The section at its start, the bore's after the outer one, in the
    /// plane `frame`: square to the axis, but a cap's or a web's, which is
    /// parallel to the root.
    pub profile: Vec<Vec<NamedSegment>>,
    pub frame: Plane,
    pub(crate) against: Against,
}

/// What of the wing's surfaces a member lies against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Against {
    Nothing,
    /// A cap, which is flat: at most so far under the curved surface. A web
    /// that ends under it at the cap's thickness from the surface reaches as
    /// far into it.
    Cap {
        hollow: f64,
    },
    Web,
}

impl Member {
    /// What clears it by `by` on every side, without its bore: cut from what
    /// it goes through.
    pub fn cleared(&self, by: f64) -> Vec<Run> {
        let runs: Vec<&Run> = self.runs.iter().collect();
        grown(&runs, by)
    }

    /// From where to where it goes along z.
    pub fn span(&self) -> [f64; 2] {
        self.runs
            .iter()
            .flat_map(|run| [run.from[2], run.to[2]])
            .fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], z| {
                [low.min(z), high.max(z)]
            })
    }

    /// The length of its axis.
    pub fn length(&self) -> f64 {
        self.runs
            .iter()
            .map(|run| norm(sub(run.to, run.from)))
            .sum()
    }

    /// How far the cuts at its start and its end lean from square to its
    /// axis, radians.
    pub fn end_angles(&self) -> [f64; 2] {
        let lean = |run: Option<&Run>, end: usize| {
            run.map_or(0.0, |run| {
                dot(run.axis(), run.ends[end].normal())
                    .abs()
                    .clamp(0.0, 1.0)
                    .acos()
            })
        };
        [lean(self.runs.first(), 0), lean(self.runs.last(), 1)]
    }
}

/// A size that has to be longer than nothing.
fn size(value: f64, message: &str) -> Result<f64, String> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(message.to_owned())
    }
}

/// Half the sizes of a section square to its axis: the outer ones and the
/// bore's.
pub(crate) enum Solid {
    Round(f64, Option<f64>),
    Box([f64; 2], Option<[f64; 2]>),
    /// Against the wing's surfaces.
    Cap(Side, f64, f64),
    Web(f64, Allowances),
}

fn solid(section: &SparSection) -> Result<Solid, String> {
    const DIAMETER: &str = "a spar's diameter must be greater than zero";
    const SIDES: &str = "a spar's width and height must be greater than zero";
    const WALL: &str = "the wall of a tube must be thicker than zero and thinner than half the \
                        tube";
    let wall = |wall: f64, least: f64| -> Result<f64, String> {
        if wall.is_finite() && wall > 0.0 && 2.0 * wall < least {
            Ok(wall)
        } else {
            Err(WALL.to_owned())
        }
    };
    Ok(match *section {
        SparSection::Rod { diameter } => Solid::Round(0.5 * size(diameter, DIAMETER)?, None),
        SparSection::Tube { diameter, wall: t } => {
            let radius = 0.5 * size(diameter, DIAMETER)?;
            Solid::Round(radius, Some(radius - wall(t, diameter)?))
        }
        SparSection::Rectangle { width, height } => Solid::Box(
            [0.5 * size(width, SIDES)?, 0.5 * size(height, SIDES)?],
            None,
        ),
        SparSection::RectangularTube {
            width,
            height,
            wall: t,
        } => {
            let half = [0.5 * size(width, SIDES)?, 0.5 * size(height, SIDES)?];
            let t = wall(t, width.min(height))?;
            Solid::Box(half, Some([half[0] - t, half[1] - t]))
        }
        SparSection::Cap {
            side,
            width,
            thickness,
        } => {
            const CAP: &str = "a spar cap's width and thickness must be greater than zero";
            Solid::Cap(side, size(width, CAP)?, size(thickness, CAP)?)
        }
        SparSection::Web {
            thickness,
            lower_margin,
            upper_margin,
        } => {
            let thickness = size(
                thickness,
                "a spar web's thickness must be greater than zero",
            )?;
            if !(lower_margin.is_finite()
                && upper_margin.is_finite()
                && lower_margin >= 0.0
                && upper_margin >= 0.0)
            {
                return Err("a spar web's margins must not be negative".to_owned());
            }
            Solid::Web(
                thickness,
                Allowances {
                    upper: upper_margin,
                    lower: lower_margin,
                },
            )
        }
    })
}

/// Where a spar is along the span and the chord.
struct Line<'a> {
    wing: &'a Wing,
    spar: &'a SparSpec,
    /// Along z.
    from: f64,
    to: f64,
    /// The panels it starts and ends in, by index.
    panels: [usize; 2],
}

impl<'a> Line<'a> {
    fn new(wing: &'a Wing, panels: &[u32], spar: &'a SparSpec) -> Result<Self, String> {
        let structure = chosen(wing, panels)?;
        let end = |end: &SparEnd| -> Result<(usize, f64), String> {
            let panel = wing
                .panels()
                .iter()
                .position(|p| p.number == end.panel)
                .filter(|i| structure.contains(i))
                .ok_or_else(|| {
                    "a spar starts or ends in a wing panel that the structure does not have"
                        .to_owned()
                })?;
            let z = along_panel(wing, panel, end.at, "a spar ends outside its wing panel")?;
            Ok((panel, z))
        };
        let ((first, from), (last, to)) = (end(&spar.start)?, end(&spar.end)?);
        if to - from <= 1e-6 {
            return Err("a spar must end farther from the wing's root than it starts".to_owned());
        }
        let line = Self {
            wing,
            spar,
            from,
            to,
            panels: [first, last],
        };
        for z in [from, to] {
            line.chord_ratio(z)?;
        }
        if !spar.offset.is_finite() || !spar.rotation.is_finite() {
            return Err("a spar's offset and rotation must be numbers".to_owned());
        }
        Ok(line)
    }

    /// The share of the chord at `z`: between the two ends' the share, or
    /// the distance from the leading edge when both ends have one, goes
    /// over evenly.
    fn chord_ratio(&self, z: f64) -> Result<f64, String> {
        let chord = |z: f64| self.wing.placement(z).chord;
        let part = (z - self.from) / (self.to - self.from);
        let mix = |a: f64, b: f64| a + part * (b - a);
        let ratio = match (self.spar.start.chord, self.spar.end.chord) {
            (Along::Distance(a), Along::Distance(b)) => mix(a, b) / chord(z),
            (a, b) => {
                let share = |at: Along, z: f64| match at {
                    Along::Ratio(ratio) => ratio,
                    Along::Distance(distance) => distance / chord(z),
                };
                mix(share(a, self.from), share(b, self.to))
            }
        };
        if (-1e-9..=1.0 + 1e-9).contains(&ratio) {
            Ok(ratio.clamp(0.0, 1.0))
        } else {
            Err("a spar's place on the chord lies outside the wing".to_owned())
        }
    }

    /// The wing's point the member goes through at `z`.
    fn point(&self, z: f64) -> Result<Vec3, String> {
        let ratio = self.chord_ratio(z)?;
        let at = || self.wing.at(z, ratio);
        let mut p = match self.spar.reference {
            VerticalReference::Chord => self.wing.chord_point(z, ratio),
            VerticalReference::Camber => at().camber,
            VerticalReference::Middle => {
                let at = at();
                scale(add(at.upper, at.lower), 0.5)
            }
            VerticalReference::Upper => at().upper,
            VerticalReference::Lower => at().lower,
        };
        p[1] += self.spar.offset;
        Ok(p)
    }

    /// Along the chord, aft, with the incidence midway between two places.
    fn chord_direction(&self, from: f64, to: f64) -> Vec3 {
        let turn = |z: f64| self.wing.placement(z).incidence_angle;
        let (sin, cos) = (0.5 * (turn(from) + turn(to))).sin_cos();
        [cos, -sin, 0.0]
    }

    /// Its start, the stations between and its end.
    fn stations(&self) -> Vec<f64> {
        let panels = self.wing.panels();
        let mut at = vec![self.from];
        at.extend(
            panels[self.panels[0]..self.panels[1]]
                .iter()
                .map(|p| p.end)
                .filter(|z| *z > self.from + 1e-6 && *z < self.to - 1e-6),
        );
        at.push(self.to);
        at
    }
}

/// The section's two directions square to an axis: along `chord` and up,
/// turned by the spar's rotation (positive: the front edge goes up).
fn directions(axis: Vec3, chord: Vec3, rotation: f64) -> Option<[Vec3; 2]> {
    let along = unit(add_scaled(chord, axis, -dot(chord, axis)))?;
    let up = cross(axis, along);
    let (sin, cos) = rotation.sin_cos();
    Some([
        add_scaled(scale(along, cos), up, -sin),
        add_scaled(scale(up, cos), along, sin),
    ])
}

/// The corners of a rectangle with half the sizes `half` on `directions`.
fn rectangle(half: [f64; 2], [along, up]: [Vec3; 2]) -> [Vec3; 4] {
    [[-1.0, 1.0], [1.0, 1.0], [1.0, -1.0], [-1.0, -1.0]]
        .map(|[a, b]| add_scaled(scale(along, a * half[0]), up, b * half[1]))
}

/// The edges between two ends' corners are parallel.
fn parallel(outer: &[Corners; 2]) -> bool {
    let way = |i: usize| sub(outer[1][i], outer[0][i]);
    let first = way(0);
    (1..4).all(|i| distance(way(i), first) <= 1e-9)
}

pub(crate) fn corner_run(ends: [Plane; 2], outer: [Corners; 2], bore: Option<[Corners; 2]>) -> Run {
    let middle =
        |corners: &Corners| scale(corners.iter().fold([0.0; 3], |sum, p| add(sum, *p)), 0.25);
    Run {
        from: middle(&outer[0]),
        to: middle(&outer[1]),
        ends,
        section: RunSection::Corners {
            parallel: parallel(&outer) && bore.as_ref().is_none_or(parallel),
            outer,
            bore,
        },
        seam: None,
    }
}

const ALONG: &str = "a spar runs along the wing's section instead of along its span";
const NO_ROOM: &str = "a spar cap or web does not fit into the wing's section at its place: make \
     it narrower or thinner, or move it towards the thickest part";

/// The runs through `points`, one after the other. `ends` are the normals of
/// the first and the last plane; between two runs it is the one halfway, in
/// which both have the same section. `chords` is the section's direction at
/// each point.
pub(crate) fn chain(
    solid: &Solid,
    points: &[Vec3],
    ends: [Option<Vec3>; 2],
    chords: &[Vec3],
    rotation: f64,
) -> Result<Vec<Run>, String> {
    let along = || ALONG.to_owned();
    let ways: Vec<Vec3> = points
        .windows(2)
        .map(|w| unit(sub(w[1], w[0])))
        .collect::<Option<_>>()
        .ok_or_else(along)?;
    let last = ways.len() - 1;
    let mut planes = Vec::with_capacity(points.len());
    // The corners at each point, relative to it: the outer and the bore's.
    let mut corners: Vec<Option<(Corners, Option<Corners>)>> = Vec::with_capacity(points.len());
    for (i, p) in points.iter().enumerate() {
        let (before, after) = (ways[i.saturating_sub(1)], ways[i.min(last)]);
        let normal = if i == 0 {
            ends[0].unwrap_or(after)
        } else if i == ways.len() {
            ends[1].unwrap_or(before)
        } else {
            unit(add(before, after)).ok_or_else(along)?
        };
        let across = dot(normal, after);
        if across < 0.05 {
            return Err(ALONG.to_owned());
        }
        planes.push(Plane::across(normal, *p).ok_or_else(along)?);
        let Solid::Box(half, bore) = solid else {
            corners.push(None);
            continue;
        };
        // The section in the plane of a bar that goes on as the runs do on
        // either side, whose section square to it is the rectangle.
        let inner = i > 0 && i < ways.len();
        let square = if inner { normal } else { after };
        let directions = directions(square, chords[i], rotation).ok_or_else(along)?;
        let in_plane = |v: Vec3| -> Vec3 {
            if inner {
                let lean = add_scaled(after, normal, -across);
                match unit(lean) {
                    Some(lean) => add_scaled(v, lean, dot(v, lean) * (1.0 / across - 1.0)),
                    None => v,
                }
            } else {
                add_scaled(v, after, -dot(v, normal) / across)
            }
        };
        let place = |half: [f64; 2]| rectangle(half, directions).map(|v| add(*p, in_plane(v)));
        corners.push(Some((place(*half), bore.map(place))));
    }
    let mut runs = Vec::with_capacity(ways.len());
    for i in 0..ways.len() {
        let ends = [planes[i], planes[i + 1]];
        let run = match (solid, corners[i], corners[i + 1]) {
            (_, Some((a, bore_a)), Some((b, bore_b))) => {
                corner_run(ends, [a, b], bore_a.zip(bore_b).map(|(a, b)| [a, b]))
            }
            (Solid::Round(radius, bore), ..) => Run {
                from: points[i],
                to: points[i + 1],
                ends,
                section: RunSection::Round {
                    radius: *radius,
                    bore: *bore,
                },
                seam: None,
            },
            _ => return Err(NO_ROOM.to_owned()),
        };
        runs.push(run);
    }
    Ok(runs)
}

/// A cap's or a web's corners in the plane parallel to the root at `z`, and
/// how far the cap's flat side lies under the surface.
fn against(
    wing: &Wing,
    solid: &Solid,
    z: f64,
    x: f64,
    axis: Vec3,
    skin: Allowances,
) -> Result<(Corners, f64), String> {
    let no_room = || NO_ROOM.to_owned();
    let level = Cutter::level(wing, z);
    let up = |p: Vec2| [p[0], p[1], z];
    // The part of a direction in the section that is square to the axis.
    let square = |v: Vec2| {
        let v = [v[0], v[1], 0.0];
        norm(add_scaled(v, axis, -dot(v, axis)))
    };
    match solid {
        Solid::Cap(side, width, thickness) => {
            let curve = SideCurve::new(level, *side, skin.of(*side))?;
            let mut along = [1.0, 0.0];
            let mut ends = [[0.0; 2]; 2];
            for _ in 0..12 {
                let half = 0.5 * width / square(along) * along[0];
                let [a, b] = [x - half, x + half].map(|x| curve.height(x).map(|y| [x, y]));
                ends = [a.ok_or_else(no_room)?, b.ok_or_else(no_room)?];
                let now = vec2::unit(vec2::sub(ends[1], ends[0])).ok_or_else(no_room)?;
                let turned = vec2::distance(now, along);
                along = now;
                if turned < 1e-12 {
                    break;
                }
            }
            let inwards = match side {
                Side::Upper => [along[1], -along[0]],
                Side::Lower => [-along[1], along[0]],
            };
            // The cap's flat faces have the width and the axis in them.
            let face = unit(cross([along[0], along[1], 0.0], axis)).ok_or_else(no_room)?;
            let across = dot([inwards[0], inwards[1], 0.0], face).abs();
            let deep = vec2::scale(inwards, thickness / across);
            let mut hollow = 0.0f64;
            for i in 1..8 {
                let on = vec2::lerp(ends[0], ends[1], f64::from(i) / 8.0);
                let y = curve.height(on[0]).ok_or_else(no_room)?;
                hollow = hollow.max((y - on[1]) * -inwards[1]);
            }
            let [front, rear] = ends;
            let (front_in, rear_in) = (vec2::add(front, deep), vec2::add(rear, deep));
            let corners = match side {
                Side::Upper => [front, rear, rear_in, front_in],
                Side::Lower => [front_in, rear_in, rear, front],
            };
            Ok((corners.map(up), hollow))
        }
        Solid::Web(thickness, margins) => {
            let half = 0.5 * thickness / square([1.0, 0.0]);
            let heights = |side: Side| -> Result<[f64; 2], String> {
                let depth = skin.of(side) + margins.of(side);
                let curve = SideCurve::behind(level, side, depth, x - half)?;
                Ok([
                    curve.height(x - half).ok_or_else(no_room)?,
                    curve.height(x + half).ok_or_else(no_room)?,
                ])
            };
            let (upper, lower) = (heights(Side::Upper)?, heights(Side::Lower)?);
            if upper[0] - lower[0] <= 1e-3 || upper[1] - lower[1] <= 1e-3 {
                return Err(NO_ROOM.to_owned());
            }
            let corners = [
                [x - half, upper[0]],
                [x + half, upper[1]],
                [x + half, lower[1]],
                [x - half, lower[0]],
            ];
            Ok((corners.map(up), 0.0))
        }
        _ => Err(NO_ROOM.to_owned()),
    }
}

/// The members of a spar on the panels with the numbers `panels` (empty:
/// all). What is refused is about that spar.
pub fn members(
    wing: &Wing,
    panels: &[u32],
    spar: &SparSpec,
    skin: Allowances,
) -> Result<Vec<Member>, Refusal> {
    made(wing, panels, spar, skin).map_err(|why| Refusal::spar(why, spar.number))
}

fn made(
    wing: &Wing,
    panels: &[u32],
    spar: &SparSpec,
    skin: Allowances,
) -> Result<Vec<Member>, String> {
    let solid = solid(&spar.section)?;
    if !(spar.cutout.clearance.is_finite() && spar.cutout.clearance >= 0.0) {
        return Err("a spar's clearance must not be negative".to_owned());
    }
    let line = Line::new(wing, panels, spar)?;
    let on_surface = matches!(solid, Solid::Cap(..) | Solid::Web(..));
    if on_surface && (spar.rotation != 0.0 || spar.offset != 0.0) {
        return Err(
            "a spar cap and a spar web lie against the wing's surfaces: they take no rotation and \
             no vertical offset"
                .to_owned(),
        );
    }
    const LEVEL: [Option<Vec3>; 2] = [Some([0.0, 0.0, 1.0]); 2];
    let structure = chosen(wing, panels)?;
    let member = |panel: u32, runs: Vec<Run>, hollow: f64, swept: bool| {
        finish(spar, &solid, panel, runs, hollow, swept)
    };
    // One straight run between two places; its section turns with the chord
    // midway.
    let straight = |from: f64, to: f64| -> Result<(Vec<Run>, f64), String> {
        let ends = [line.point(from)?, line.point(to)?];
        if on_surface {
            let axis = unit(sub(ends[1], ends[0])).ok_or_else(|| ALONG.to_owned())?;
            return pressed(
                wing,
                &solid,
                &[from, to],
                &[ends[0][0], ends[1][0]],
                &[axis],
                skin,
            );
        }
        let turned = line.chord_direction(from, to);
        let runs = chain(&solid, &ends, LEVEL, &[turned; 2], spar.rotation)?;
        Ok((runs, 0.0))
    };
    match &spar.path {
        SparPath::Straight => {
            let (runs, hollow) = straight(line.from, line.to)?;
            Ok(vec![member(0, runs, hollow, false)?])
        }
        SparPath::PerPanel => {
            let stations = line.stations();
            let mut out = Vec::with_capacity(stations.len() - 1);
            for w in stations.windows(2) {
                let i = wing.panel_at(0.5 * (w[0] + w[1]));
                if !structure.contains(&i) {
                    continue;
                }
                let (runs, hollow) = straight(w[0], w[1])?;
                out.push(member(wing.panels()[i].number, runs, hollow, false)?);
            }
            Ok(out)
        }
        SparPath::Follow {
            sweep,
            dihedral,
            twist,
        } => {
            let ends = [line.point(line.from)?, line.point(line.to)?];
            let point = |z: f64| -> Result<Vec3, String> {
                let mut p = line.point(z)?;
                let share = (z - line.from) / (line.to - line.from);
                for (k, follows) in [(0, *sweep), (1, *dihedral)] {
                    if !follows {
                        p[k] = ends[0][k] + share * (ends[1][k] - ends[0][k]);
                    }
                }
                Ok(p)
            };
            // What shows how far a member between two places is from the wing.
            // One against the surfaces goes with them, which on an elliptical
            // panel bend also where the axis does not.
            let track = |z: f64, bent: bool| -> Result<[Vec3; 2], String> {
                if on_surface && bent {
                    let at = wing.at(z, line.chord_ratio(z)?);
                    return Ok([at.upper, at.lower]);
                }
                Ok([point(z)?; 2])
            };
            let round = matches!(solid, Solid::Round(..));
            let reach = match &solid {
                Solid::Box(half, _) if *twist => half[0].hypot(half[1]),
                Solid::Cap(_, width, _) => 0.5 * width,
                _ => 0.0,
            };
            let mut places = vec![line.from];
            for w in line.stations().windows(2) {
                divide(&line, &track, [w[0], w[1]], reach, 0, &mut places)?;
            }
            let points: Vec<Vec3> = places.iter().map(|z| point(*z)).collect::<Result<_, _>>()?;
            if on_surface {
                let x: Vec<f64> = points.iter().map(|p| p[0]).collect();
                let axes: Vec<Vec3> = points
                    .windows(2)
                    .map(|w| unit(sub(w[1], w[0])))
                    .collect::<Option<_>>()
                    .ok_or_else(|| ALONG.to_owned())?;
                let (runs, hollow) = pressed(wing, &solid, &places, &x, &axes, skin)?;
                return Ok(vec![member(0, runs, hollow, false)?]);
            }
            let chords: Vec<Vec3> = places
                .iter()
                .map(|z| if *twist && !round { *z } else { line.from })
                .map(|z| line.chord_direction(z, z))
                .collect();
            let runs = chain(&solid, &points, LEVEL, &chords, spar.rotation)?;
            Ok(vec![member(0, runs, 0.0, false)?])
        }
        SparPath::Custom(points) => {
            if on_surface {
                return Err(
                    "a spar cap and a spar web follow the wing's surfaces: they take no path of \
                     their own"
                        .to_owned(),
                );
            }
            let mut path: Vec<Vec3> = Vec::with_capacity(points.len());
            for p in points {
                if path.last().is_none_or(|q| distance(*p, *q) > 1e-6) {
                    path.push(*p);
                }
            }
            if path.len() < 2 {
                return Err("a spar's path must have a length".to_owned());
            }
            let turned = line.chord_direction(path[0][2], path[0][2]);
            let chords = vec![turned; path.len()];
            let runs = chain(&solid, &path, [None; 2], &chords, spar.rotation)?;
            Ok(vec![member(0, runs, 0.0, true)?])
        }
    }
}

/// Adds the places between `from` and `to`, and `to`, at which a member that
/// follows the wing bends, so that it stays within [`FOLLOWS`] of it: a
/// panel that twists or whose chord goes along an arc has no straight line.
/// `track` are the points at a place that have to stay so near, given
/// whether the panel's chord goes along an arc.
fn divide(
    line: &Line<'_>,
    track: &dyn Fn(f64, bool) -> Result<[Vec3; 2], String>,
    [from, to]: [f64; 2],
    reach: f64,
    depth: u32,
    places: &mut Vec<f64>,
) -> Result<(), String> {
    let middle = 0.5 * (from + to);
    // An arc bends most at its narrow end.
    let bent = line.wing.is_bent(line.wing.panel_at(middle));
    let (shares, deepest): (&[f64], u32) = if bent {
        (&[0.25, 0.5, 0.75], 12)
    } else {
        (&[0.5], 7)
    };
    let (a, b) = (track(from, bent)?, track(to, bent)?);
    let mut off = 0.0f64;
    for share in shares {
        let on = track(from + share * (to - from), bent)?;
        for ((p, a), b) in on.iter().zip(&a).zip(&b) {
            off = off.max(distance(*p, add_scaled(*a, sub(*b, *a), *share)));
        }
    }
    // A section that turns by an angle between its ends is thinner by the
    // cosine of half of it midway.
    let turn = |z: f64| line.wing.placement(z).incidence_angle;
    let thinner = reach * (1.0 - (0.5 * (turn(to) - turn(from))).cos());
    if off.max(thinner) > FOLLOWS && depth < deepest {
        divide(line, track, [from, middle], reach, depth + 1, places)?;
        divide(line, track, [middle, to], reach, depth + 1, places)?;
    } else {
        places.push(to);
    }
    Ok(())
}

/// The runs of a cap or a web between planes parallel to the root at
/// `places`, its middle at `x` there; `axes` are the runs' directions.
fn pressed(
    wing: &Wing,
    solid: &Solid,
    places: &[f64],
    x: &[f64],
    axes: &[Vec3],
    skin: Allowances,
) -> Result<(Vec<Run>, f64), String> {
    let mut sections = Vec::with_capacity(places.len());
    let mut hollow = 0.0f64;
    for (i, (z, x)) in places.iter().zip(x).enumerate() {
        let sum = add(axes[i.saturating_sub(1)], axes[i.min(axes.len() - 1)]);
        let axis = unit(sum).ok_or_else(|| ALONG.to_owned())?;
        let (corners, under) = against(wing, solid, *z, *x, axis, skin)?;
        hollow = hollow.max(under);
        sections.push((Cutter::level(wing, *z).plane, corners));
    }
    let runs = sections
        .windows(2)
        .map(|w| corner_run([w[0].0, w[1].0], [w[0].1, w[1].1], None))
        .collect();
    Ok((runs, hollow))
}

fn finish(
    spar: &SparSpec,
    solid: &Solid,
    panel: u32,
    runs: Vec<Run>,
    hollow: f64,
    swept: bool,
) -> Result<Member, String> {
    let first = runs.first().ok_or_else(|| ALONG.to_owned())?;
    let (frame, profile) = match (&first.section, solid) {
        // Square to the axis, with x along the section's width.
        (RunSection::Corners { outer, bore, .. }, Solid::Box(..)) => {
            let axis = first.axis();
            let across = |corners: &Corners| {
                corners.map(|p| add_scaled(p, axis, -dot(sub(p, first.from), axis)))
            };
            let corners = across(&outer[0]);
            let x_axis = unit(sub(corners[1], corners[0])).ok_or_else(|| ALONG.to_owned())?;
            let frame = Plane {
                origin: first.from,
                x_axis,
                y_axis: cross(axis, x_axis),
            };
            let flat = |corners: &Corners| across(corners).map(|p| frame.coordinates(p));
            let mut profile = vec![edges(&flat(&outer[0]), "")];
            if let Some(bore) = bore {
                profile.push(edges(&flat(&bore[0]), "bore_"));
            }
            (frame, profile)
        }
        (RunSection::Round { .. }, _) => {
            let frame = Plane::across(first.axis(), first.from).ok_or_else(|| ALONG.to_owned())?;
            let square = Run {
                ends: [frame; 2],
                ..*first
            };
            (frame, square.loops(0))
        }
        _ => (first.ends[0], first.loops(0)),
    };
    Ok(Member {
        spar: spar.number,
        panel,
        runs,
        swept,
        profile,
        frame,
        against: match solid {
            Solid::Cap(..) => Against::Cap { hollow },
            Solid::Web(..) => Against::Web,
            Solid::Round(..) | Solid::Box(..) => Against::Nothing,
        },
    })
}

/// Along a straight spar, outwards, in the panel with the index `panel`: for
/// ribs square to it.
pub(crate) fn direction(
    wing: &Wing,
    panels: &[u32],
    spar: &SparSpec,
    panel: usize,
) -> Result<Vec3, String> {
    let line = Line::new(wing, panels, spar)?;
    let (from, to) = match spar.path {
        SparPath::Straight => (line.from, line.to),
        SparPath::PerPanel => {
            let p = &wing.panels()[panel];
            let (from, to) = (line.from.max(p.start), line.to.min(p.end));
            if to - from <= 1e-6 || !chosen(wing, panels)?.contains(&panel) {
                return Err(
                    "ribs are square to a spar that does not reach their wing panel: choose \
                     another orientation"
                        .to_owned(),
                );
            }
            (from, to)
        }
        SparPath::Follow { .. } | SparPath::Custom(_) => {
            return Err(
                "ribs can only be square to a straight spar: choose another spar or another \
                 orientation"
                    .to_owned(),
            );
        }
    };
    unit(sub(line.point(to)?, line.point(from)?)).ok_or_else(|| ALONG.to_owned())
}
