// SPDX-License-Identifier: MIT
//! A closed triangulation cut into outlines: the loops along which a
//! function of the place is zero. A plane cuts a wing (mitcad#6073), a
//! cylinder about the axis a blade (mitcad#6074) or an impeller
//! (mitcad#6075); the loops are joined here for all of them.

use std::collections::HashMap;

use mitcad_vec3::{self as v3, Vec3};

/// The loops of a cut. An open one tells that the triangulation is not
/// closed there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cut {
    /// Closed loops, each point once.
    pub closed: Vec<Vec<Vec3>>,
    /// Chains that end at an open edge of the triangulation.
    pub open: Vec<Vec<Vec3>>,
}

/// Points closer than `tolerance` made one, and the triangles that vanish
/// by it left out: a kernel gives the points along two faces' common edge
/// once for each face.
pub fn weld(points: &[Vec3], triangles: &[[u32; 3]], tolerance: f64) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let size = tolerance.max(f64::MIN_POSITIVE);
    let cell = |p: Vec3| p.map(|x| (x / size).floor() as i64);
    let mut cells: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    let mut kept: Vec<Vec3> = Vec::new();
    let mut to = Vec::with_capacity(points.len());
    for &p in points {
        let c = cell(p);
        let mut found = None;
        'near: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(list) = cells.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) else {
                        continue;
                    };
                    for &i in list {
                        if v3::distance(kept[i as usize], p) <= tolerance {
                            found = Some(i);
                            break 'near;
                        }
                    }
                }
            }
        }
        to.push(found.unwrap_or_else(|| {
            let i = kept.len() as u32;
            kept.push(p);
            cells.entry(c).or_default().push(i);
            i
        }));
    }
    let triangles = triangles
        .iter()
        .map(|t| t.map(|i| to[i as usize]))
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0])
        .collect();
    (kept, triangles)
}

/// The triangulation with every edge longer than `longest` halved until
/// none is, neighbors alike (a long edge could pass through a cylinder
/// between its ends). The surface does not change.
pub fn refine(points: &mut Vec<Vec3>, triangles: Vec<[u32; 3]>, longest: f64) -> Vec<[u32; 3]> {
    let mut middles: HashMap<(u32, u32), u32> = HashMap::new();
    let mut open = triangles;
    let mut done = Vec::with_capacity(open.len());
    while let Some(t) = open.pop() {
        let mut split = [None; 3];
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if v3::distance(points[a as usize], points[b as usize]) > longest {
                let middle = *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let sum = v3::add(points[a as usize], points[b as usize]);
                    points.push(v3::scale(sum, 0.5));
                    points.len() as u32 - 1
                });
                split[k] = Some(middle);
            }
        }
        match split {
            [None, None, None] => done.push(t),
            [Some(x), Some(y), Some(z)] => {
                open.extend([[t[0], x, z], [x, t[1], y], [z, y, t[2]], [x, y, z]]);
            }
            _ => {
                // The corners in order with the middles between them, a fan
                // from a middle that has one side of it free.
                let mut ring = Vec::with_capacity(5);
                for k in 0..3 {
                    ring.push(t[k]);
                    ring.extend(split[k]);
                }
                let first = split.iter().position(Option::is_some).unwrap_or(0);
                let start = ring
                    .iter()
                    .position(|v| Some(*v) == split[first])
                    .unwrap_or(0);
                ring.rotate_left(start);
                open.extend((1..ring.len() - 1).map(|k| [ring[0], ring[k], ring[k + 1]]));
            }
        }
    }
    done
}

/// Where `value` is zero on the edge from `a` (where it is `fa`) to `b`
/// (`fb`, of the other sign).
fn crossing(a: Vec3, b: Vec3, fa: f64, fb: f64, value: &dyn Fn(Vec3) -> f64) -> Vec3 {
    let at = |t: f64| v3::combine(a, 1.0 - t, b, t);
    let (mut low, mut high, mut f_low, mut f_high) = (0.0, 1.0, fa, fb);
    let mut t = 0.5;
    for _ in 0..60 {
        // The straight line's zero, kept off the ends, so that the bracket
        // shrinks from both sides.
        let width = high - low;
        t = low + width * (f_low / (f_low - f_high)).clamp(0.01, 0.99);
        let f = value(at(t));
        if f == 0.0 || width < 1e-13 {
            break;
        }
        if (f < 0.0) == (f_low < 0.0) {
            (low, f_low) = (t, f);
        } else {
            (high, f_high) = (t, f);
        }
    }
    at(t)
}

/// Cuts a triangulation where `value` is zero. A corner exactly on the cut
/// counts as beside it, so every loop passes through edges only.
pub fn cut(points: &[Vec3], triangles: &[[u32; 3]], value: &dyn Fn(Vec3) -> f64) -> Cut {
    let values: Vec<f64> = points.iter().map(|&p| value(p)).collect();
    let mut places: HashMap<(u32, u32), usize> = HashMap::new();
    let mut found: Vec<Vec3> = Vec::new();
    // The crossings joined through the triangles: from one to the next with
    // the positive side always on the same hand.
    let mut next: Vec<Option<usize>> = Vec::new();
    let mut entered: Vec<bool> = Vec::new();
    for t in triangles {
        let positive = t.map(|i| values[i as usize] >= 0.0);
        let (mut out, mut into) = (None, None);
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if positive[k] == positive[(k + 1) % 3] {
                continue;
            }
            let (low, high) = (a.min(b), a.max(b));
            let index = *places.entry((low, high)).or_insert_with(|| {
                let (i, j) = (low as usize, high as usize);
                found.push(crossing(points[i], points[j], values[i], values[j], value));
                next.push(None);
                entered.push(false);
                found.len() - 1
            });
            if positive[k] {
                out = Some(index);
            } else {
                into = Some(index);
            }
        }
        if let (Some(from), Some(to)) = (out, into) {
            next[from] = Some(to);
            entered[to] = true;
        }
    }
    let mut result = Cut::default();
    let mut used = vec![false; found.len()];
    // The open chains first, from where nothing leads in.
    let starts = (0..found.len())
        .filter(|&i| !entered[i])
        .chain((0..found.len()).filter(|&i| entered[i]));
    for start in starts {
        if used[start] {
            continue;
        }
        let mut chain = Vec::new();
        let mut at = Some(start);
        while let Some(i) = at.filter(|&i| !used[i]) {
            used[i] = true;
            chain.push(found[i]);
            at = next[i];
        }
        if at == Some(start) && chain.len() > 2 {
            result.closed.push(chain);
        } else {
            result.open.push(chain);
        }
    }
    result
}
