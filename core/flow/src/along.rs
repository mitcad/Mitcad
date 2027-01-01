// SPDX-License-Identifier: MIT
//! The flow at places one after another along a path (mitcad#8145): on the
//! bodies' surface as their colors have it, in the open flow as the cells do,
//! and nothing inside a body.

use mitcad_vec3::{self as v3, Vec3};

use crate::field::{At, Field, When};
use crate::surface::Surface;

/// A body's edge lies on its triangles to within this share of a cell: they
/// deviate from the body by a quarter of one.
const ON_EDGE: f64 = 0.3;
/// Any other place is on the surface when it is this near, in cells.
const ON_SURFACE: f64 = 1e-3;

/// A place of a path in the tunnel's coordinates; `edge`: on an edge of a
/// body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathPlace {
    pub point: Vec3,
    pub edge: bool,
}

/// What a place reads: flows with their shares, which make 1. The value of a
/// quantity there is the sum of its values by share, as the body's colors are
/// mixed between a triangle's corners.
#[derive(Clone, Debug, PartialEq)]
pub struct Read(Vec<(At, f64)>);

impl Read {
    pub fn value(&self, of: impl Fn(&At) -> f64) -> f64 {
        self.0.iter().map(|(at, share)| share * of(at)).sum()
    }
}

/// The nearest triangle to a place so far, and how often the surface winds
/// round the place.
#[derive(Clone, Copy)]
struct Near {
    distance: f64,
    triangle: usize,
    shares: [f64; 3],
    winds: i32,
}

/// What each place reads; none inside a body, outside the tunnel and on a
/// surface beside which the cells hold no flow.
pub fn along(
    surface: &Surface,
    field: &Field,
    when: When,
    places: &[PathPlace],
) -> Vec<Option<Read>> {
    let cell = field.boxes.last().map_or(1.0, |b| b.grid.size);
    let reach = ON_EDGE * cell;
    let mut near = vec![
        Near {
            distance: f64::INFINITY,
            triangle: 0,
            shares: [0.0; 3],
            winds: 0,
        };
        places.len()
    ];
    // The places by their second coordinate, so that each triangle meets only
    // those beside it.
    let mut order: Vec<usize> = (0..places.len()).collect();
    order.sort_by(|a, b| places[*a].point[1].total_cmp(&places[*b].point[1]));
    for (index, t) in surface.triangles.iter().enumerate() {
        let corners = t.map(|i| surface.points[i as usize]);
        let low = |d: usize| corners.iter().fold(f64::INFINITY, |v, p| v.min(p[d]));
        let high = |d: usize| corners.iter().fold(f64::NEG_INFINITY, |v, p| v.max(p[d]));
        let (y0, y1) = (low(1) - reach, high(1) + reach);
        let first = order.partition_point(|i| places[*i].point[1] < y0);
        for i in &order[first..] {
            let p = places[*i].point;
            if p[1] > y1 {
                break;
            }
            if p[2] < low(2) - reach || p[2] > high(2) + reach || p[0] > high(0) + reach {
                continue;
            }
            let near = &mut near[*i];
            near.winds += crossing(p, corners);
            if p[0] < low(0) - reach {
                continue;
            }
            let shares = nearest(p, corners);
            let at = mixed(corners, shares);
            let distance = v3::distance(p, at);
            if distance < near.distance {
                near.distance = distance;
                near.triangle = index;
                near.shares = shares;
            }
        }
    }
    places
        .iter()
        .zip(near)
        .map(|(place, near)| {
            let on = if place.edge { ON_EDGE } else { ON_SURFACE };
            if near.distance <= on * cell {
                let corners = surface.triangles[near.triangle];
                let mut read = Vec::with_capacity(3);
                for (corner, share) in corners.into_iter().zip(near.shares) {
                    if share > 0.0 {
                        read.push((surface.beside_point(field, when, corner as usize)?, share));
                    }
                }
                return Some(Read(read));
            }
            if near.winds != 0 {
                return None;
            }
            field.at(place.point, when).map(|at| Read(vec![(at, 1.0)]))
        })
        .collect()
}

/// The way (1 or -1) the line from `p` along the first axis goes through a
/// triangle, 0 when it does not. A line through an edge that two triangles
/// share goes through one of them.
fn crossing(p: Vec3, corners: [Vec3; 3]) -> i32 {
    let mut winds = 0;
    for k in 0..3 {
        let (a, b) = (corners[k], corners[(k + 1) % 3]);
        if (a[2] <= p[2]) == (b[2] <= p[2]) {
            continue;
        }
        // From the lower end, whichever triangle asks.
        let (low, high) = if a[2] <= p[2] { (a, b) } else { (b, a) };
        let y = low[1] + (p[2] - low[2]) / (high[2] - low[2]) * (high[1] - low[1]);
        if p[1] < y {
            winds += if a[2] <= p[2] { 1 } else { -1 };
        }
    }
    if winds == 0 {
        return 0;
    }
    let normal = v3::cross(
        v3::sub(corners[1], corners[0]),
        v3::sub(corners[2], corners[0]),
    );
    if normal[0] == 0.0 {
        return 0;
    }
    let x = corners[0][0]
        - (normal[1] * (p[1] - corners[0][1]) + normal[2] * (p[2] - corners[0][2])) / normal[0];
    if x > p[0] { winds } else { 0 }
}

fn mixed(corners: [Vec3; 3], shares: [f64; 3]) -> Vec3 {
    let [a, b, c] = corners;
    v3::add_scaled(v3::combine(a, shares[0], b, shares[1]), c, shares[2])
}

/// The shares of a triangle's corners in its point nearest to `p`.
fn nearest(p: Vec3, [a, b, c]: [Vec3; 3]) -> [f64; 3] {
    let on_edge = |from: Vec3, to: Vec3| -> f64 {
        let way = v3::sub(to, from);
        let square = v3::dot(way, way);
        if square > 0.0 {
            (v3::dot(v3::sub(p, from), way) / square).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let normal = v3::cross(v3::sub(b, a), v3::sub(c, a));
    let square = v3::dot(normal, normal);
    if square > 0.0 {
        let part =
            |u: Vec3, v: Vec3| v3::dot(v3::cross(v3::sub(u, p), v3::sub(v, p)), normal) / square;
        let shares = [part(b, c), part(c, a), part(a, b)];
        if shares.iter().all(|s| *s >= 0.0) {
            let sum: f64 = shares.iter().sum();
            return shares.map(|s| s / sum);
        }
    }
    let (ab, bc, ca) = (on_edge(a, b), on_edge(b, c), on_edge(c, a));
    [
        [1.0 - ab, ab, 0.0],
        [0.0, 1.0 - bc, bc],
        [ca, 0.0, 1.0 - ca],
    ]
    .into_iter()
    .min_by(|s, t| {
        v3::distance(p, mixed([a, b, c], *s)).total_cmp(&v3::distance(p, mixed([a, b, c], *t)))
    })
    .unwrap_or([1.0, 0.0, 0.0])
}
