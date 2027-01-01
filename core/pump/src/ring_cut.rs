// SPDX-License-Identifier: MIT
//! Which part of a circle around an axis lies in the material
//! (mitcad#6075): what a body that spins shows at one radius and height.
//! From the bodies' triangulations alone, so it works on every kind of
//! body, and on several that touch or overlap (an impeller with its shroud
//! as a body of its own).
//!
//! A circle all in the material is a hub's or a shroud's; one that leaves
//! and enters it several times crosses blades. (A blade's outline at one
//! radius, which a propeller needs, is another cut: `mitcad-airfoil`,
//! mitcad#6074.)

use std::f64::consts::TAU;

use mitcad_vec3::{self as v3, Vec3};

/// Where every circle begins, rad: an angle no design uses, so that the
/// line through it does not run along an edge.
const START: f64 = 0.7391;
/// Arcs and gaps shorter than this (rad) are the triangulation's, not the
/// body's.
const SLIVER: f64 = 1e-5;

/// A body's closed surface: its points and triangles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Body {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
}

/// Coordinates about an axis: x and y across it, z along it.
#[derive(Clone, Copy, Debug)]
pub struct SpinFrame {
    pub origin: Vec3,
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
}

impl SpinFrame {
    /// The frame of the axis through `origin`; none when it has no
    /// direction.
    pub fn new(origin: Vec3, direction: Vec3) -> Option<Self> {
        let z = v3::unit(direction)?;
        // Across the component the axis runs least along.
        let least = if z[0].abs() <= z[1].abs() && z[0].abs() <= z[2].abs() {
            [1.0, 0.0, 0.0]
        } else if z[1].abs() <= z[2].abs() {
            [0.0, 1.0, 0.0]
        } else {
            [0.0, 0.0, 1.0]
        };
        let x = v3::unit(v3::cross(least, z))?;
        Some(Self {
            origin,
            x,
            y: v3::cross(z, x),
            z,
        })
    }

    /// A point across the axis (x, y) and along it (z).
    pub fn local(&self, p: Vec3) -> Vec3 {
        let d = v3::sub(p, self.origin);
        [v3::dot(d, self.x), v3::dot(d, self.y), v3::dot(d, self.z)]
    }

    /// The point at a radius, an angle and a height, in the design.
    pub fn point(&self, radius: f64, angle: f64, height: f64) -> Vec3 {
        let across = v3::scale(self.outward(angle), radius);
        v3::add_scaled(v3::add(self.origin, across), self.z, height)
    }

    /// The direction away from the axis at an angle.
    pub fn outward(&self, angle: f64) -> Vec3 {
        v3::combine(self.x, angle.cos(), self.y, angle.sin())
    }

    /// The direction of growing angle at an angle.
    pub fn around(&self, angle: f64) -> Vec3 {
        v3::combine(self.x, -angle.sin(), self.y, angle.cos())
    }
}

/// What a circle meets.
#[derive(Clone, Debug, PartialEq)]
pub enum Ring {
    /// All in the material, or all out of it.
    Full,
    Empty,
    /// The arcs in the material: where each begins and ends, rad, growing,
    /// the last one past 2π when it crosses the start.
    Arcs(Vec<[f64; 2]>),
    /// The circle runs along a face: ask a little beside it.
    Unclear,
}

impl Ring {
    /// How many teeth it shows: two or more arcs.
    pub fn teeth(&self) -> usize {
        match self {
            Ring::Arcs(arcs) if arcs.len() >= 2 => arcs.len(),
            _ => 0,
        }
    }
}

/// A triangle in the axis' coordinates.
struct Triangle {
    corners: [Vec3; 3],
    /// The corners' numbers: an edge is cut the same way from both of its
    /// triangles.
    ids: [usize; 3],
    normal: Vec3,
    radii: [f64; 2],
    heights: [f64; 2],
}

/// The bodies ready to be cut by circles.
pub struct RingCut {
    triangles: Vec<Triangle>,
    heights: [f64; 2],
    radius: f64,
}

/// The distance of a segment (x, y) from the axis.
fn segment_distance(a: Vec3, b: Vec3) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let length = d[0] * d[0] + d[1] * d[1];
    let t = if length > 0.0 {
        (-(a[0] * d[0] + a[1] * d[1]) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a[0] + t * d[0]).hypot(a[1] + t * d[1])
}

/// The least and the largest distance of a triangle from the axis.
fn radii(c: &[Vec3; 3]) -> [f64; 2] {
    let largest = c.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f64::max);
    let sides = [0, 1, 2].map(|i| {
        let (a, b) = (c[i], c[(i + 1) % 3]);
        a[0] * b[1] - a[1] * b[0]
    });
    let around_axis = sides.iter().all(|s| *s > 0.0) || sides.iter().all(|s| *s < 0.0);
    let least = if around_axis {
        0.0
    } else {
        segment_distance(c[0], c[1])
            .min(segment_distance(c[1], c[2]))
            .min(segment_distance(c[2], c[0]))
    };
    [least, largest]
}

impl RingCut {
    /// The bodies, each closed, in the frame's coordinates.
    pub fn new(bodies: &[Body], frame: &SpinFrame) -> Self {
        let mut triangles = Vec::new();
        let mut first = 0;
        for body in bodies {
            let points: Vec<Vec3> = body.points.iter().map(|p| frame.local(*p)).collect();
            // Seen from outside, whatever way the body lists its corners.
            let volume: f64 = body
                .triangles
                .iter()
                .map(|t| {
                    let [a, b, c] = t.map(|i| points[i as usize]);
                    v3::dot(a, v3::cross(b, c))
                })
                .sum();
            for t in &body.triangles {
                let [a, b, c] = t.map(|i| i as usize);
                let ids = if volume < 0.0 { [a, c, b] } else { [a, b, c] };
                let corners = ids.map(|i| points[i]);
                let normal = v3::cross(
                    v3::sub(corners[1], corners[0]),
                    v3::sub(corners[2], corners[0]),
                );
                let z = corners.map(|p| p[2]);
                triangles.push(Triangle {
                    corners,
                    ids: ids.map(|i| i + first),
                    normal,
                    radii: radii(&corners),
                    heights: [z[0].min(z[1]).min(z[2]), z[0].max(z[1]).max(z[2])],
                });
            }
            first += points.len();
        }
        let heights = triangles
            .iter()
            .fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], t| {
                [lo.min(t.heights[0]), hi.max(t.heights[1])]
            });
        let radius = triangles.iter().map(|t| t.radii[1]).fold(0.0, f64::max);
        Self {
            triangles,
            heights,
            radius,
        }
    }

    /// The bodies' lowest and highest points along the axis.
    pub fn heights(&self) -> [f64; 2] {
        self.heights
    }

    /// The bodies' largest radius.
    pub fn radius(&self) -> f64 {
        self.radius
    }

    /// The circles of one radius.
    pub fn at(&self, radius: f64) -> Cylinder<'_> {
        let near: Vec<&Triangle> = self
            .triangles
            .iter()
            .filter(|t| t.radii[0] <= radius && radius <= t.radii[1])
            .collect();
        // The line along the axis where the circles begin: how deep in
        // material a height on it is.
        let (x, y) = (radius * START.cos(), radius * START.sin());
        let mut column: Vec<(f64, i32)> = near
            .iter()
            .filter_map(|t| {
                let c = &t.corners;
                let side = [0, 1, 2].map(|i| {
                    let (a, b) = (c[i], c[(i + 1) % 3]);
                    (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
                });
                let sum = side[0] + side[1] + side[2];
                let inside =
                    side.iter().all(|s| *s > 0.0) || (side.iter().all(|s| *s <= 0.0) && sum < 0.0);
                inside.then(|| {
                    let height = (side[1] * c[0][2] + side[2] * c[1][2] + side[0] * c[2][2]) / sum;
                    (height, if t.normal[2] < 0.0 { 1 } else { -1 })
                })
            })
            .collect();
        column.sort_by(|a, b| a.0.total_cmp(&b.0));
        Cylinder {
            radius,
            near,
            column,
        }
    }

    /// The circle at a radius and a height.
    pub fn ring(&self, radius: f64, height: f64) -> Ring {
        self.at(radius).ring(height)
    }
}

/// The circles of one radius.
pub struct Cylinder<'a> {
    radius: f64,
    near: Vec<&'a Triangle>,
    column: Vec<(f64, i32)>,
}

impl Cylinder<'_> {
    /// Where the circle at a height crosses the bodies' surfaces: the angle
    /// from the start, and +1 into the material or −1 out of it.
    fn crossings(&self, height: f64) -> Vec<(f64, i32)> {
        let square = self.radius * self.radius;
        let mut out = Vec::new();
        for t in &self.near {
            if !(t.heights[0] < height && t.heights[1] >= height) {
                continue;
            }
            // The triangle's cut at this height: a segment. An edge is cut
            // from its lower-numbered corner, so that its two triangles
            // agree to the last digit.
            let mut ends = [[0.0; 2]; 2];
            let mut count = 0;
            for i in 0..3 {
                let j = (i + 1) % 3;
                let (a, b) = if t.ids[i] < t.ids[j] { (i, j) } else { (j, i) };
                let (a, b) = (t.corners[a], t.corners[b]);
                if (a[2] < height) != (b[2] < height) && count < 2 {
                    let s = (height - a[2]) / (b[2] - a[2]);
                    ends[count] = [a[0] + s * (b[0] - a[0]), a[1] + s * (b[1] - a[1])];
                    count += 1;
                }
            }
            if count != 2 {
                continue;
            }
            let [p, q] = ends;
            let d = [q[0] - p[0], q[1] - p[1]];
            let a = d[0] * d[0] + d[1] * d[1];
            if a == 0.0 {
                continue;
            }
            let outside = |e: [f64; 2]| e[0] * e[0] + e[1] * e[1] - square;
            let (from, to) = (outside(p), outside(q));
            let b = p[0] * d[0] + p[1] * d[1];
            let discriminant = b * b - a * from;
            let root = discriminant.max(0.0).sqrt();
            let mut add = |s: f64| {
                let (x, y) = (p[0] + s * d[0], p[1] + s * d[1]);
                let along = t.normal[1] * x - t.normal[0] * y;
                let angle = (y.atan2(x) - START).rem_euclid(TAU);
                out.push((angle, if along < 0.0 { 1 } else { -1 }));
            };
            match (from < 0.0, to < 0.0) {
                (true, false) => add((-b + root) / a),
                (false, true) => add((-b - root) / a),
                (false, false) if discriminant > 0.0 && -b > 0.0 && -b < a => {
                    add((-b - root) / a);
                    add((-b + root) / a);
                }
                _ => {}
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    /// The circle at a height.
    pub fn ring(&self, height: f64) -> Ring {
        let depth: i32 = self
            .column
            .iter()
            .take_while(|(z, _)| *z < height)
            .map(|(_, step)| step)
            .sum();
        let mut arcs: Vec<[f64; 2]> = Vec::new();
        let mut inside = depth;
        let mut start = (depth > 0).then_some(0.0);
        for (angle, step) in self.crossings(height) {
            let next = inside + step;
            if inside <= 0 && next > 0 {
                start = Some(angle);
            } else if inside > 0
                && next <= 0
                && let Some(from) = start.take()
            {
                arcs.push([from, angle]);
            }
            inside = next;
        }
        if inside != depth {
            return Ring::Unclear;
        }
        if let Some(from) = start {
            arcs.push([from, TAU]);
        }
        let mut joined: Vec<[f64; 2]> = Vec::new();
        for arc in arcs {
            match joined.last_mut() {
                Some(last) if arc[0] - last[1] < SLIVER => last[1] = arc[1],
                _ => joined.push(arc),
            }
        }
        // The arc across the start.
        if let [first, .., last] = joined.as_mut_slice()
            && first[0] + TAU - last[1] < SLIVER
        {
            last[1] = first[1] + TAU;
            joined.remove(0);
        }
        joined.retain(|arc| arc[1] - arc[0] > SLIVER);
        match joined.as_slice() {
            [] => Ring::Empty,
            [only] if only[1] - only[0] > TAU - 10.0 * SLIVER => Ring::Full,
            _ => Ring::Arcs(joined),
        }
    }
}

/// The angle in the frame of an angle a [`Ring`] gives.
pub fn frame_angle(angle: f64) -> f64 {
    angle + START
}
