// SPDX-License-Identifier: MIT
//! The Manufacturing Check of a sheet's flat pattern (mitcad#7292): how far
//! its holes are from the bends, the edge and one another, how wide they
//! are, and whether the blank fits the machine's sheet. Everything is
//! measured in the flat pattern's plane; round holes exactly, other
//! outlines as polygons of a given fineness.

use crate::monitor::Cancelled;

type P = [f64; 2];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn along(a: P, d: P, s: f64) -> P {
    [a[0] + d[0] * s, a[1] + d[1] * s]
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn length(a: P) -> f64 {
    a[0].hypot(a[1])
}
fn between(a: P, b: P) -> f64 {
    length(sub(a, b))
}

/// A closed outline: a circle, or a polygon (its last corner joins the
/// first).
#[derive(Debug, Clone, PartialEq)]
pub struct Contour {
    pub points: Vec<P>,
    pub circle: Option<(P, f64)>,
    min: P,
    max: P,
}

impl Contour {
    pub fn circle(center: P, radius: f64) -> Self {
        Self {
            points: Vec::new(),
            circle: Some((center, radius)),
            min: [center[0] - radius, center[1] - radius],
            max: [center[0] + radius, center[1] + radius],
        }
    }

    pub fn polygon(points: Vec<P>) -> Self {
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for p in &points {
            min = [min[0].min(p[0]), min[1].min(p[1])];
            max = [max[0].max(p[0]), max[1].max(p[1])];
        }
        Self {
            points,
            circle: None,
            min,
            max,
        }
    }

    pub fn center(&self) -> P {
        self.circle.map_or(
            [
                (self.min[0] + self.max[0]) / 2.0,
                (self.min[1] + self.max[1]) / 2.0,
            ],
            |(c, _)| c,
        )
    }

    /// The polygon that pieces make end to end, each given as points in
    /// either way round.
    pub fn chained(pieces: Vec<Vec<P>>) -> Self {
        let mut points: Vec<P> = Vec::new();
        let count = pieces.len();
        for i in 0..count {
            let piece = &pieces[i];
            let (Some(&first), Some(&last)) = (piece.first(), piece.last()) else {
                continue;
            };
            // It starts where the outline is; the first where the next one
            // does not meet it.
            let turned = match points.last() {
                Some(at) => between(*at, last) < between(*at, first),
                None => pieces.get(i + 1).filter(|_| count > 1).is_some_and(|next| {
                    let meets = |p: P| {
                        next.first()
                            .into_iter()
                            .chain(next.last())
                            .map(|q| between(p, *q))
                            .fold(f64::INFINITY, f64::min)
                    };
                    meets(first) < meets(last)
                }),
            };
            let mut put = |p: P| {
                if points.last().is_none_or(|at| between(*at, p) > 1e-9) {
                    points.push(p);
                }
            };
            if turned {
                piece.iter().rev().for_each(|p| put(*p));
            } else {
                piece.iter().for_each(|p| put(*p));
            }
        }
        if points.len() > 1 && between(points[0], points[points.len() - 1]) < 1e-9 {
            points.pop();
        }
        Self::polygon(points)
    }

    /// The outline in other coordinates (moved, turned or mirrored).
    pub fn moved(&self, to: &dyn Fn(P) -> P) -> Self {
        match self.circle {
            Some((c, r)) => Self::circle(to(c), r),
            None => Self::polygon(self.points.iter().map(|p| to(*p)).collect()),
        }
    }

    /// Points round the outline, `off` outside it (mm; less than 0:
    /// inside): `n` on a circle, a polygon's own corners, no more than 4 `n`
    /// of them.
    pub fn rim(&self, n: usize, off: f64) -> Vec<P> {
        if let Some((c, r)) = self.circle {
            return (0..n)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / n as f64;
                    along(c, [a.cos(), a.sin()], r + off)
                })
                .collect();
        }
        let c = self.center();
        let step = self.points.len().div_ceil(4 * n.max(1)).max(1);
        self.points
            .iter()
            .step_by(step)
            .map(|p| {
                let out = sub(*p, c);
                let far = length(out);
                if far > 0.0 {
                    along(*p, out, off / far)
                } else {
                    *p
                }
            })
            .collect()
    }

    /// The shorter side of the box round it.
    pub fn narrow_side(&self) -> f64 {
        (self.max[0] - self.min[0]).min(self.max[1] - self.min[1])
    }

    /// Whether a point is on the outline, or no farther from it than
    /// `within`.
    pub fn beside(&self, p: P, within: f64) -> bool {
        match self.circle {
            Some((c, r)) => (between(p, c) - r).abs() <= within,
            None => self
                .sides()
                .any(|(a, b)| between(p, nearest_on(p, a, b)) <= within),
        }
    }

    fn sides(&self) -> impl Iterator<Item = (P, P)> + '_ {
        let n = self.points.len();
        (0..n).map(move |i| (self.points[i], self.points[(i + 1) % n]))
    }

    /// No nearer than this: their boxes' distance.
    fn at_least(&self, other: &Contour) -> f64 {
        let gap = |a: usize| (other.min[a] - self.max[a]).max(self.min[a] - other.max[a]);
        gap(0).max(0.0).hypot(gap(1).max(0.0))
    }

    /// Whether a point is inside the outline.
    pub fn holds(&self, p: P) -> bool {
        if let Some((c, r)) = self.circle {
            return between(p, c) < r;
        }
        let mut inside = false;
        for (a, b) in self.sides() {
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
            {
                inside = !inside;
            }
        }
        inside
    }
}

/// A distance and the points it is between.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub distance: f64,
    pub from: P,
    pub to: P,
}

fn nearest_on(p: P, a: P, b: P) -> P {
    let d = sub(b, a);
    let l2 = dot(d, d);
    if l2 <= 0.0 {
        return a;
    }
    along(a, d, (dot(sub(p, a), d) / l2).clamp(0.0, 1.0))
}

fn segments(a: (P, P), b: (P, P)) -> Span {
    let (r, s) = (sub(a.1, a.0), sub(b.1, b.0));
    let denominator = cross(r, s);
    if denominator.abs() > 1e-12 {
        let q = sub(b.0, a.0);
        let (t, u) = (cross(q, s) / denominator, cross(q, r) / denominator);
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            let at = along(a.0, r, t);
            return Span {
                distance: 0.0,
                from: at,
                to: at,
            };
        }
    }
    let ends = [
        (a.0, nearest_on(a.0, b.0, b.1)),
        (a.1, nearest_on(a.1, b.0, b.1)),
        (nearest_on(b.0, a.0, a.1), b.0),
        (nearest_on(b.1, a.0, a.1), b.1),
    ];
    let mut best = Span {
        distance: f64::INFINITY,
        from: a.0,
        to: b.0,
    };
    for (from, to) in ends {
        let distance = between(from, to);
        if distance < best.distance {
            best = Span { distance, from, to };
        }
    }
    best
}

fn towards(from: P, to: P, by: f64) -> P {
    let d = between(from, to);
    if d > 0.0 {
        along(from, sub(to, from), by / d)
    } else {
        from
    }
}

/// The least distance between two outlines (0 where they cross); none
/// farther than `within`.
pub fn distance(a: &Contour, b: &Contour, within: f64) -> Option<Span> {
    if a.at_least(b) > within {
        return None;
    }
    let found = match (a.circle, b.circle) {
        (Some((ca, ra)), Some((cb, rb))) => {
            let apart = between(ca, cb);
            let distance = if apart >= ra + rb {
                apart - ra - rb
            } else {
                (ra - rb).abs() - apart
            };
            Span {
                distance: distance.max(0.0),
                from: towards(ca, cb, ra),
                to: towards(cb, ca, rb),
            }
        }
        (Some((c, r)), None) => circle_to(c, r, b),
        (None, Some((c, r))) => {
            let found = circle_to(c, r, a);
            Span {
                distance: found.distance,
                from: found.to,
                to: found.from,
            }
        }
        (None, None) => {
            let mut best = Span {
                distance: f64::INFINITY,
                from: a.min,
                to: b.min,
            };
            for side in a.sides() {
                for other in b.sides() {
                    let found = segments(side, other);
                    if found.distance < best.distance {
                        best = found;
                    }
                }
            }
            best
        }
    };
    (found.distance <= within).then_some(found)
}

fn circle_to(c: P, r: f64, polygon: &Contour) -> Span {
    let mut near = polygon.min;
    let mut least = f64::INFINITY;
    let mut most: f64 = 0.0;
    for (a, b) in polygon.sides() {
        let q = nearest_on(c, a, b);
        let d = between(c, q);
        if d < least {
            least = d;
            near = q;
        }
        most = most.max(between(c, a));
    }
    // Inside the circle, across it, or outside.
    let distance = if most <= r {
        r - most
    } else if least < r {
        0.0
    } else {
        least - r
    };
    Span {
        distance,
        from: towards(c, near, r),
        to: near,
    }
}

/// How far one goes from a point along a unit direction until the first of
/// the outlines; none is met.
pub fn reach(from: P, direction: P, stops: &[&Contour]) -> Option<f64> {
    let mut least: Option<f64> = None;
    let mut meet = |s: f64| {
        if s >= 0.0 && least.is_none_or(|l| s < l) {
            least = Some(s);
        }
    };
    for stop in stops {
        if let Some((c, r)) = stop.circle {
            let to = sub(c, from);
            let (ahead, aside) = (dot(to, direction), cross(direction, to));
            let half = r * r - aside * aside;
            if half >= 0.0 {
                meet(ahead - half.sqrt());
                meet(ahead + half.sqrt());
            }
            continue;
        }
        for (a, b) in stop.sides() {
            let side = sub(b, a);
            let across = cross(direction, side);
            if across.abs() < 1e-12 {
                continue;
            }
            let to = sub(a, from);
            let u = cross(to, direction) / across;
            if (-1e-9..=1.0 + 1e-9).contains(&u) {
                meet(cross(to, side) / across);
            }
        }
    }
    least
}

/// How wide a hole is at its narrowest: a circle's diameter; else the least
/// distance across it between two sides that face each other, or its
/// narrowest measure as a whole.
pub fn width(contour: &Contour) -> Span {
    if let Some((c, r)) = contour.circle {
        return Span {
            distance: 2.0 * r,
            from: [c[0] - r, c[1]],
            to: [c[0] + r, c[1]],
        };
    }
    let sides: Vec<(P, P)> = contour
        .sides()
        .filter(|(a, b)| between(*a, *b) > 1e-9)
        .collect();
    let area: f64 = sides.iter().map(|(a, b)| cross(*a, *b)).sum();
    let turn = if area < 0.0 { -1.0 } else { 1.0 };
    let units: Vec<P> = sides
        .iter()
        .map(|(a, b)| {
            let d = sub(*b, *a);
            let l = length(d);
            [d[0] / l * turn, d[1] / l * turn]
        })
        .collect();
    let mut best = hull_width(&contour.points);
    for (i, (a, b)) in sides.iter().enumerate() {
        // Into the hole from the side.
        let inward = [-units[i][1], units[i][0]];
        for (j, (c, d)) in sides.iter().enumerate().skip(i + 1) {
            if dot(units[i], units[j]) > -0.985 {
                continue; // more than 10 degrees from facing each other
            }
            let middle = [(c[0] + d[0]) / 2.0, (c[1] + d[1]) / 2.0];
            if dot(sub(middle, *a), inward) <= 0.0 {
                continue;
            }
            // Over the length they face each other along.
            let at = |p: P| dot(sub(p, *a), units[i]);
            let (mut a0, mut a1) = (at(*a), at(*b));
            if a0 > a1 {
                std::mem::swap(&mut a0, &mut a1);
            }
            let (mut c0, mut c1) = (at(*c), at(*d));
            if c0 > c1 {
                std::mem::swap(&mut c0, &mut c1);
            }
            let (low, high) = (a0.max(c0), a1.min(c1));
            if high - low <= 1e-9 {
                continue;
            }
            let from = along(*a, units[i], (low + high) / 2.0);
            let across = sub(*d, *c);
            let facing = dot(across, units[i]);
            let to = along(*c, across, (at(from) - at(*c)) / facing);
            let found = dot(sub(to, from), inward);
            if found > 0.0 && found < best.distance {
                best = Span {
                    distance: found,
                    from,
                    to,
                };
            }
        }
    }
    best
}

fn hull(points: &[P]) -> Vec<P> {
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    sorted.dedup();
    if sorted.len() < 3 {
        return sorted;
    }
    let half = |points: &mut dyn Iterator<Item = P>| {
        let mut out: Vec<P> = Vec::new();
        for p in points {
            while out.len() >= 2
                && cross(
                    sub(out[out.len() - 1], out[out.len() - 2]),
                    sub(p, out[out.len() - 1]),
                ) <= 0.0
            {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut lower = half(&mut sorted.iter().copied());
    lower.extend(half(&mut sorted.iter().rev().copied()));
    lower
}

fn hull_width(points: &[P]) -> Span {
    let corners = hull(points);
    let mut best = Span {
        distance: f64::INFINITY,
        from: [0.0; 2],
        to: [0.0; 2],
    };
    let n = corners.len();
    for i in 0..n {
        let (a, b) = (corners[i], corners[(i + 1) % n]);
        let d = sub(b, a);
        let l = length(d);
        if l <= 0.0 {
            continue;
        }
        let far = corners
            .iter()
            .map(|p| (cross(d, sub(*p, a)) / l, *p))
            .max_by(|x, y| x.0.total_cmp(&y.0));
        if let Some((distance, p)) = far
            && distance < best.distance
        {
            best = Span {
                distance,
                from: along(a, d, dot(sub(p, a), d) / (l * l)),
                to: p,
            };
        }
    }
    best
}

/// The blank's sides, the longer first, turned so that it goes on the
/// machine's sheet if it can: the turn that needs the least of what the
/// sheet lacks, or without a sheet the smallest box. `sheet`: its sides.
pub fn blank(points: &[P], sheet: Option<[f64; 2]>) -> Option<[f64; 2]> {
    let corners = hull(points);
    let n = corners.len();
    let sheet = sheet.map(|[a, b]| [a.max(b), a.min(b)]);
    let mut best: Option<(f64, [f64; 2])> = None;
    for i in 0..n {
        let d = sub(corners[(i + 1) % n], corners[i]);
        let l = length(d);
        if l <= 0.0 {
            continue;
        }
        let u = [d[0] / l, d[1] / l];
        let v = [-u[1], u[0]];
        let extent = |axis: P| {
            let (low, high) = corners
                .iter()
                .map(|p| dot(*p, axis))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), x| {
                    (l.min(x), h.max(x))
                });
            high - low
        };
        let (a, b) = (extent(u), extent(v));
        let sides = [a.max(b), a.min(b)];
        let cost = match sheet {
            Some([x, y]) => (sides[0] - x).max(0.0) + (sides[1] - y).max(0.0),
            None => sides[0] * sides[1],
        };
        let better = best.is_none_or(|(least, kept)| {
            cost < least - 1e-9
                || (cost < least + 1e-9 && sides[0] * sides[1] < kept[0] * kept[1] - 1e-9)
        });
        if better {
            best = Some((cost, sides));
        }
    }
    best.map(|(_, sides)| sides)
}

/// What a flat pattern is made of: its outer edges, its holes, and its
/// bends' zones, each the area between the lines where the bend starts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sheet {
    pub outer: Vec<Contour>,
    pub holes: Vec<Contour>,
    pub bends: Vec<Contour>,
}

/// The sizes a flat pattern keeps, mm; none: not checked.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SheetLimits {
    pub hole_to_bend: Option<f64>,
    pub hole_to_edge: Option<f64>,
    pub smallest_hole: Option<f64>,
    pub smallest_web: Option<f64>,
}

/// What is wrong in a flat pattern.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fault {
    /// A hole nearer a bend than it may be (0: in the bend).
    HoleToBend {
        hole: usize,
        bend: usize,
    },
    HoleToEdge {
        hole: usize,
    },
    /// Two holes with too little between them.
    Web {
        first: usize,
        second: usize,
    },
    /// A round hole too small.
    SmallHole {
        hole: usize,
    },
    /// Another hole too narrow.
    NarrowSlot {
        hole: usize,
    },
}

/// A fault with what was measured, what is needed and between where.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub fault: Fault,
    pub span: Span,
    pub needed: f64,
}

/// Under a limit by more than the measuring's own accuracy, mm.
const SLACK: f64 = 1e-3;

/// The faults of a flat pattern, by the sizes given.
pub fn check(
    sheet: &Sheet,
    limits: &SheetLimits,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<Found>, Cancelled> {
    let mut out = Vec::new();
    for (i, hole) in sheet.holes.iter().enumerate() {
        if cancelled() {
            return Err(Cancelled);
        }
        if let Some(needed) = limits.smallest_hole {
            let span = width(hole);
            if span.distance < needed - SLACK {
                out.push(Found {
                    fault: if hole.circle.is_some() {
                        Fault::SmallHole { hole: i }
                    } else {
                        Fault::NarrowSlot { hole: i }
                    },
                    span,
                    needed,
                });
            }
        }
        if let Some(needed) = limits.hole_to_bend {
            // The nearest bend's alone: a hole is moved once.
            let nearest = sheet
                .bends
                .iter()
                .enumerate()
                .filter_map(|(bend, zone)| {
                    let span = if zone.holds(hole.center()) {
                        Span {
                            distance: 0.0,
                            from: hole.center(),
                            to: hole.center(),
                        }
                    } else {
                        distance(hole, zone, needed - SLACK)?
                    };
                    Some((bend, span))
                })
                .min_by(|a, b| a.1.distance.total_cmp(&b.1.distance));
            if let Some((bend, span)) = nearest {
                out.push(Found {
                    fault: Fault::HoleToBend { hole: i, bend },
                    span,
                    needed,
                });
            }
        }
        if let Some(needed) = limits.hole_to_edge {
            let nearest = sheet
                .outer
                .iter()
                .filter_map(|edge| distance(hole, edge, needed - SLACK))
                .min_by(|a, b| a.distance.total_cmp(&b.distance));
            if let Some(span) = nearest {
                out.push(Found {
                    fault: Fault::HoleToEdge { hole: i },
                    span,
                    needed,
                });
            }
        }
        if let Some(needed) = limits.smallest_web {
            for (j, other) in sheet.holes.iter().enumerate().skip(i + 1) {
                if let Some(span) = distance(hole, other, needed - SLACK) {
                    out.push(Found {
                        fault: Fault::Web {
                            first: i,
                            second: j,
                        },
                        span,
                        needed,
                    });
                }
            }
        }
    }
    Ok(out)
}
