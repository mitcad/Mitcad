// SPDX-License-Identifier: MIT
//! The sharp edges of a part's mesh, what a cone or a ball makes of each,
//! and the chains they run on in.

use std::collections::HashMap;

use super::Why;
use crate::collision::TriMesh;
use crate::toolpath::P3;

/// How near a face the break may lie (degrees): nearer it is a sliver on
/// that face.
const LEAN: f64 = 5.0;

/// An edge at least this steep is an upright corner (degrees).
const UPRIGHT: f64 = 80.0;

pub(super) fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(super) fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `a` and `by` times `b`.
pub(super) fn along(a: P3, b: P3, by: f64) -> P3 {
    [a[0] + b[0] * by, a[1] + b[1] * by, a[2] + b[2] * by]
}

fn unit(a: P3) -> Option<P3> {
    let l = dot(a, a).sqrt();
    (l > 1e-12).then(|| a.map(|v| v / l))
}

fn angle(a: P3, b: P3) -> f64 {
    dot(a, b).clamp(-1.0, 1.0).acos()
}

/// A place to 0.01 µm, as the faces' meshes share their edges' points.
pub(super) type Key = [i64; 3];

pub(super) fn key(p: P3) -> Key {
    p.map(|v| (v * 1e5).round() as i64)
}

/// A convex edge of the mesh between two faces: its ends and the faces'
/// normals.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sharp {
    pub a: P3,
    pub b: P3,
    pub normals: [P3; 2],
}

impl Sharp {
    pub fn length(&self) -> f64 {
        let d = sub(self.b, self.a);
        dot(d, d).sqrt()
    }

    /// How steep it runs (degrees from level).
    pub fn steepness(&self) -> f64 {
        let d = sub(self.b, self.a);
        d[2].abs().atan2(d[0].hypot(d[1])).to_degrees()
    }

    pub fn middle(&self) -> P3 {
        std::array::from_fn(|k| (self.a[k] + self.b[k]) / 2.0)
    }

    /// The angle between its faces' normals (degrees).
    pub fn turn(&self) -> f64 {
        angle(self.normals[0], self.normals[1]).to_degrees()
    }
}

/// The convex edges of `mesh` whose faces turn by at least `least`
/// (degrees). The mesh's triangles face out of the bodies.
pub(super) fn sharp_edges(mesh: &TriMesh, least: f64) -> Vec<Sharp> {
    struct Side {
        a: P3,
        b: P3,
        normal: P3,
        third: P3,
    }
    let mut sides: HashMap<(Key, Key), Vec<Side>> = HashMap::new();
    let mut order: Vec<(Key, Key)> = Vec::new();
    for t in &mesh.triangles {
        if t.iter().any(|&i| i as usize >= mesh.vertices.len()) {
            continue;
        }
        let p = t.map(|i| mesh.vertices[i as usize]);
        let Some(normal) = unit(cross(sub(p[1], p[0]), sub(p[2], p[0]))) else {
            continue;
        };
        for k in 0..3 {
            let (a, b, third) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
            let (ka, kb) = (key(a), key(b));
            if ka == kb {
                continue;
            }
            let name = if ka < kb { (ka, kb) } else { (kb, ka) };
            let found = sides.entry(name).or_insert_with(|| {
                order.push(name);
                Vec::new()
            });
            found.push(Side {
                a,
                b,
                normal,
                third,
            });
        }
    }
    order
        .iter()
        .filter_map(|name| {
            // (An edge of one triangle, or of more than two, is no edge of
            // a solid.)
            let [one, other] = sides[name].as_slice() else {
                return None;
            };
            let sharp = Sharp {
                a: one.a,
                b: one.b,
                normals: [one.normal, other.normal],
            };
            let convex = dot(one.normal, sub(other.third, one.a)) < 0.0;
            (convex && sharp.turn() >= least - 1e-6).then_some(sharp)
        })
        .collect()
}

/// The side of the tool that lies on a break.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Flank {
    /// A cone: its half angle (radians) and the radius of its flat tip.
    Cone { half: f64, tip: f64 },
    /// A ball, by its radius: it touches a break of any angle.
    Ball { radius: f64 },
}

impl Flank {
    /// The break it makes of an edge; none when it cannot lie between the
    /// edge's faces.
    pub fn breaks(self, edge: &Sharp) -> Option<Break> {
        match self {
            Flank::Cone { half, .. } => Break::of(edge, half),
            Flank::Ball { .. } => Break::under_ball(edge),
        }
    }

    /// Why it breaks no edge like this one.
    pub fn why_not(self, edge: &Sharp) -> Why {
        if edge.steepness() >= UPRIGHT {
            return Why::Upright;
        }
        if edge.normals.iter().any(|n| n[2] < -0.05) && edge.normals.iter().all(|n| n[2] < 0.05) {
            return Why::Underside;
        }
        let Flank::Cone { half, .. } = self else {
            return Why::Angle(None);
        };
        // The nearest tool angle that would do, whole degrees.
        let now = (2.0 * half).to_degrees().round();
        let angle = (1..170).find_map(|k| {
            [now + f64::from(k), now - f64::from(k)]
                .into_iter()
                .find(|a| {
                    (20.0..=170.0).contains(a) && Break::of(edge, (a / 2.0).to_radians()).is_some()
                })
        });
        Why::Angle(angle)
    }
}

/// The break the tool makes of an edge, the tool on the left of it as it
/// runs from `a` to `b`. Its lengths are for a break 1 mm wide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Break {
    pub a: P3,
    pub b: P3,
    /// Its direction.
    pub t: P3,
    /// Out of the break, toward the tool.
    pub m: P3,
    /// From the part to the tool's axis, seen from above.
    pub out: [f64; 2],
    pub normals: [P3; 2],
    /// Where the break ends on each face, from the edge.
    pub ends: [P3; 2],
    /// How far the break lies under the edge, along `m`.
    pub under: f64,
    /// How far it reaches from the edge seen from above: to the part's
    /// side, and to the tool's.
    pub into: f64,
    pub over: f64,
    /// How far it is across from face to face.
    pub across: f64,
    /// How it lies round the edge (radians): breaks that run on into each
    /// other lie alike.
    pub lies: f64,
}

/// How a ball's breaks lie: like a 90 degree cone's where that is this near
/// the middle between the faces, else in the middle (degrees).
const LIKE_A_CONE: f64 = 25.0;

/// The middle between the faces in steps of this (degrees), so that edges
/// that turn little by little are one cut.
const IN_STEPS: f64 = 5.0;

/// A ball touches a break that faces up by at least this much.
const FACES_UP: f64 = 0.1;

impl Break {
    /// The break of a cone of half angle `half` (radians); none when its
    /// flank cannot lie between the edge's faces along it.
    pub fn of(edge: &Sharp, half: f64) -> Option<Break> {
        let t = unit(sub(edge.b, edge.a))?;
        let plan = t[0].hypot(t[1]);
        if plan < 1e-6 {
            return None;
        }
        // The flank's normal out of the break rises by the cone's angle
        // and stands square to the edge.
        let k = t[2] * half.tan() / plan;
        if k.abs() >= 1.0 - 1e-6 {
            return None;
        }
        let ahead = [t[0] / plan, t[1] / plan];
        let left = [-ahead[1], ahead[0]];
        let whole = angle(edge.normals[0], edge.normals[1]);
        let best = [1.0, -1.0]
            .into_iter()
            .filter_map(|side| {
                let across = side * (1.0 - k * k).sqrt();
                let out = [
                    across * left[0] - k * ahead[0],
                    across * left[1] - k * ahead[1],
                ];
                let m = [out[0] * half.cos(), out[1] * half.cos(), half.sin()];
                let (p, q) = (angle(m, edge.normals[0]), angle(m, edge.normals[1]));
                let lean = p.min(q);
                (p + q <= whole + 1e-4 && lean >= LEAN.to_radians()).then_some((side, out, m, lean))
            })
            .max_by(|x, y| x.3.total_cmp(&y.3));
        let (side, out, m, _) = best?;
        Break::lying(edge, t, left, side > 0.0, m, out, half)
    }

    /// The break of a ball: square to the edge, half way up between level
    /// and upright as a 90 degree cone's is over an upright wall, or where
    /// that is not between the faces, in the middle of them. None on an
    /// upright edge and where it does not face up.
    pub fn under_ball(edge: &Sharp) -> Option<Break> {
        if edge.steepness() >= UPRIGHT {
            return None;
        }
        let t = unit(sub(edge.b, edge.a))?;
        let plan = t[0].hypot(t[1]);
        let ahead = [t[0] / plan, t[1] / plan];
        let left = [-ahead[1], ahead[0]];
        let up = [-ahead[0] * t[2], -ahead[1] * t[2], plan];
        // The faces round the edge, from level on its left over the top.
        let round = |n: P3| dot(n, up).atan2(n[0] * left[0] + n[1] * left[1]);
        let (p, q) = (round(edge.normals[0]), round(edge.normals[1]));
        let (mut low, mut high) = (p.min(q), p.max(q));
        if high - low > std::f64::consts::PI {
            (low, high) = (high, low + std::f64::consts::TAU);
        }
        let (low, high) = (low.to_degrees() + LEAN, high.to_degrees() - LEAN);
        if low > high {
            return None;
        }
        let middle = (low + high) / 2.0;
        let lies = [45.0, 135.0]
            .into_iter()
            .find(|a| (low..=high).contains(a) && (middle - a).abs() <= LIKE_A_CONE)
            .unwrap_or_else(|| ((middle / IN_STEPS).round() * IN_STEPS).clamp(low, high));
        let (rise, beside) = lies.to_radians().sin_cos();
        let m = [
            beside * left[0] + rise * up[0],
            beside * left[1] + rise * up[1],
            rise * up[2],
        ];
        if m[2] < FACES_UP {
            return None;
        }
        let on_left = lies <= 90.0;
        let out = if on_left { left } else { left.map(|v| -v) };
        let lies = if on_left { lies } else { 180.0 - lies };
        Break::lying(edge, t, left, on_left, m, out, lies.to_radians()).map(|b| b.square_to())
    }

    /// Its lengths for a break 1 mm wide seen from above, or where it is
    /// steeper than a square corner's as wide as that one is across.
    fn square_to(self) -> Break {
        let by = (self.across * std::f64::consts::FRAC_1_SQRT_2).max(1.0);
        Break {
            ends: self.ends.map(|e| e.map(|v| v / by)),
            under: self.under / by,
            into: self.into / by,
            over: self.over / by,
            across: self.across / by,
            ..self
        }
    }

    /// The break of `edge` that faces along `m`, the tool on its left when
    /// `on_left` as it runs along `t`.
    fn lying(
        edge: &Sharp,
        t: P3,
        left: [f64; 2],
        on_left: bool,
        m: P3,
        out: [f64; 2],
        lies: f64,
    ) -> Option<Break> {
        let (a, b, t, left) = if on_left {
            (edge.a, edge.b, t, left)
        } else {
            (edge.b, edge.a, t.map(|v| -v), left.map(|v| -v))
        };
        // Down each face from the edge, to where the break's plane 1 mm
        // under the edge meets it.
        let mut ends = [[0.0; 3]; 2];
        for (i, end) in ends.iter_mut().enumerate() {
            let d = unit(cross(edge.normals[i], t))?;
            let d = if dot(d, edge.normals[1 - i]) > 0.0 {
                d.map(|v| -v)
            } else {
                d
            };
            let down = -dot(m, d);
            if down < 1e-6 {
                return None;
            }
            *end = d.map(|v| v / down);
        }
        let reach = ends.map(|e| e[0] * left[0] + e[1] * left[1]);
        let wide = (reach[0] - reach[1]).abs();
        if wide < 1e-6 {
            return None;
        }
        let across = sub(ends[0], ends[1]);
        Some(Break {
            a,
            b,
            t,
            m,
            out,
            normals: edge.normals,
            across: dot(across, across).sqrt() / wide,
            lies,
            ends: ends.map(|e| e.map(|v| v / wide)),
            under: 1.0 / wide,
            into: -reach[0].min(reach[1]).min(0.0) / wide,
            over: reach[0].max(reach[1]).max(0.0) / wide,
        })
    }

    /// The same break run the other way.
    fn turned(self) -> Break {
        Break {
            a: self.b,
            b: self.a,
            t: self.t.map(|v| -v),
            out: self.out.map(|v| -v),
            into: self.over,
            over: self.into,
            ..self
        }
    }

    pub fn length(&self) -> f64 {
        let d = sub(self.b, self.a);
        dot(d, d).sqrt()
    }

    /// How steep it runs: its rise over its length seen from above.
    pub fn slope(&self) -> f64 {
        self.t[2] / self.t[0].hypot(self.t[1])
    }

    /// The tip's height with the axis at `q` where the tool's side lies on
    /// the break of `width`.
    pub fn tip_at(&self, q: [f64; 2], width: f64, flank: Flank) -> f64 {
        let on = dot(self.m, self.a) - self.under * width - (self.m[0] * q[0] + self.m[1] * q[1]);
        match flank {
            Flank::Cone { tip, .. } => (on + self.m[0].hypot(self.m[1]) * tip) / self.m[2],
            Flank::Ball { radius } => (on + radius) / self.m[2] - radius,
        }
    }

    /// How deep a break of `width` is at most, straight down.
    pub fn deep(&self, width: f64, flank: Flank) -> f64 {
        match flank {
            Flank::Cone { half, .. } => width / half.tan(),
            Flank::Ball { .. } => self.under * width / self.m[2],
        }
    }

    /// How far beside the edge a ball's middle runs: over the middle of the
    /// break, the ball on both its sides.
    pub fn ball_beside(&self, width: f64, radius: f64) -> f64 {
        let flat = self.t[0].hypot(self.t[1]);
        let left = [-self.t[1] / flat, self.t[0] / flat];
        let beside = |v: P3| v[0] * left[0] + v[1] * left[1];
        let half = self.across * width / 2.0;
        let over = (radius * radius - half * half).max(0.0).sqrt();
        beside(along(self.ends[0], self.ends[1], 1.0)) * width / 2.0 + over * beside(self.m)
    }

    /// How far before its axis, or behind, a ball touches the break.
    pub fn ball_ahead(&self, radius: f64) -> f64 {
        let flat = self.t[0].hypot(self.t[1]);
        radius * (self.m[0] * self.t[0] + self.m[1] * self.t[1]).abs() / flat
    }
}

/// Breaks that run on into each other, the tool on their left.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Chain {
    pub breaks: Vec<Break>,
    pub closed: bool,
}

impl Chain {
    pub fn length(&self) -> f64 {
        self.breaks.iter().map(Break::length).sum()
    }

    /// Its points seen from above, the first again at a closed one's end
    /// left out.
    pub fn plan(&self) -> Vec<[f64; 2]> {
        let mut out: Vec<[f64; 2]> = self.breaks.iter().map(|b| [b.a[0], b.a[1]]).collect();
        if !self.closed
            && let Some(last) = self.breaks.last()
        {
            out.push([last.b[0], last.b[1]]);
        }
        out
    }

    /// Whether it runs round the tool (a pocket's or a hole's rim), not the
    /// tool round it.
    pub fn tool_inside(&self) -> bool {
        self.closed && {
            let p = self.plan();
            let twice: f64 = (0..p.len())
                .map(|i| {
                    let (a, b) = (p[i], p[(i + 1) % p.len()]);
                    a[0] * b[1] - b[0] * a[1]
                })
                .sum();
            twice > 0.0
        }
    }
}

/// Turns the breaks a ball makes right over a ridge, which have no side of
/// their own, so that they run on into each other.
pub(super) fn run_on(breaks: &mut [Break]) {
    let over = |b: &Break| (b.lies - std::f64::consts::FRAC_PI_2).abs() < 1e-3;
    let mut at: HashMap<Key, Vec<usize>> = HashMap::new();
    for (i, b) in breaks.iter().enumerate().filter(|(_, b)| over(b)) {
        at.entry(key(b.a)).or_default().push(i);
        at.entry(key(b.b)).or_default().push(i);
    }
    let mut seen = vec![false; breaks.len()];
    for first in 0..breaks.len() {
        if seen[first] || !over(&breaks[first]) {
            continue;
        }
        seen[first] = true;
        let mut next = vec![first];
        while let Some(i) = next.pop() {
            for (end, is_end) in [(key(breaks[i].b), true), (key(breaks[i].a), false)] {
                for &j in at.get(&end).into_iter().flatten() {
                    if seen[j] {
                        continue;
                    }
                    seen[j] = true;
                    // After this one's end one starts, before its start one
                    // ends.
                    let meets = if is_end { breaks[j].a } else { breaks[j].b };
                    if key(meets) != end {
                        breaks[j] = breaks[j].turned();
                    }
                    next.push(j);
                }
            }
        }
    }
}

/// The breaks as chains: at a point where several meet, those that run on
/// straightest into each other are one.
pub(super) fn chains(breaks: &[Break]) -> Vec<Chain> {
    let mut starts: HashMap<Key, Vec<usize>> = HashMap::new();
    for (i, b) in breaks.iter().enumerate() {
        starts.entry(key(b.a)).or_default().push(i);
    }
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (i, b) in breaks.iter().enumerate() {
        for &j in starts.get(&key(b.b)).into_iter().flatten() {
            if i != j && (b.lies - breaks[j].lies).abs() < 1e-3 {
                pairs.push((dot(b.t, breaks[j].t), i, j));
            }
        }
    }
    pairs.sort_by(|x, y| y.0.total_cmp(&x.0).then((x.1, x.2).cmp(&(y.1, y.2))));
    let mut next = vec![None; breaks.len()];
    let mut before = vec![None; breaks.len()];
    for (_, i, j) in pairs {
        if next[i].is_none() && before[j].is_none() {
            next[i] = Some(j);
            before[j] = Some(i);
        }
    }
    let mut done = vec![false; breaks.len()];
    let mut out = Vec::new();
    let mut follow = |first: usize, done: &mut Vec<bool>| {
        let mut list = Vec::new();
        let mut at = Some(first);
        while let Some(i) = at {
            if done[i] {
                break;
            }
            done[i] = true;
            list.push(breaks[i]);
            at = next[i];
        }
        out.push(Chain {
            breaks: list,
            closed: at.is_some(),
        });
    };
    for i in 0..breaks.len() {
        if before[i].is_none() && !done[i] {
            follow(i, &mut done);
        }
    }
    for i in 0..breaks.len() {
        if !done[i] {
            follow(i, &mut done);
        }
    }
    out
}

/// Edges in the runs they are in the part: those that share a point, for
/// counting them.
pub(super) fn runs(edges: &[Sharp]) -> Vec<Vec<Sharp>> {
    let mut group: Vec<usize> = (0..edges.len()).collect();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    let mut at: HashMap<Key, usize> = HashMap::new();
    for (i, e) in edges.iter().enumerate() {
        for p in [e.a, e.b] {
            let j = *at.entry(key(p)).or_insert(i);
            let (x, y) = (root(&mut group, i), root(&mut group, j));
            group[x.max(y)] = x.min(y);
        }
    }
    let mut out: Vec<Vec<Sharp>> = Vec::new();
    let mut of: HashMap<usize, usize> = HashMap::new();
    for (i, edge) in edges.iter().enumerate() {
        let r = root(&mut group, i);
        let k = *of.entry(r).or_insert_with(|| {
            out.push(Vec::new());
            out.len() - 1
        });
        out[k].push(*edge);
    }
    out
}

/// The diameter of the round hole each of the edges is a rim of, level or
/// where it comes out on a slope or a round face; none for the others and
/// for those whose faces turn by less than `least` (degrees).
pub(super) fn round_rims(edges: &[Sharp], least: f64) -> Vec<Option<f64>> {
    let mut at: HashMap<Key, Vec<usize>> = HashMap::new();
    let sharp = |e: &Sharp| e.turn() >= least - 1e-6;
    for (i, e) in edges.iter().enumerate().filter(|(_, e)| sharp(e)) {
        at.entry(key(e.a)).or_default().push(i);
        at.entry(key(e.b)).or_default().push(i);
    }
    let mut out = vec![None; edges.len()];
    let mut seen: Vec<bool> = edges.iter().map(|e| !sharp(e)).collect();
    for first in 0..edges.len() {
        if seen[first] {
            continue;
        }
        seen[first] = true;
        let mut run = vec![first];
        // (Two at every point: a loop, no edge of another beside it.)
        let mut closed = true;
        let mut k = 0;
        while k < run.len() {
            for p in [edges[run[k]].a, edges[run[k]].b] {
                let here = &at[&key(p)];
                closed &= here.len() == 2;
                for &j in here {
                    if !seen[j] {
                        seen[j] = true;
                        run.push(j);
                    }
                }
            }
            k += 1;
        }
        if closed && let Some(d) = hole_of(edges, &run) {
            for i in run {
                out[i] = Some(d);
            }
        }
    }
    out
}

/// The diameter of the hole whose rim the edges `run` are: a circle seen
/// from above with nothing inside.
fn hole_of(edges: &[Sharp], run: &[usize]) -> Option<f64> {
    if run.len() < 6 {
        return None;
    }
    // (The points of a circle's mesh lie evenly on it, or nearly: the box's
    // middle is the center.)
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in run.iter().flat_map(|&i| [edges[i].a, edges[i].b]) {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let center = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let radii = run.iter().flat_map(|&i| {
        [edges[i].a, edges[i].b].map(|p| (p[0] - center[0]).hypot(p[1] - center[1]))
    });
    let r = radii.clone().sum::<f64>() / (2 * run.len()) as f64;
    let round = radii.into_iter().all(|v| (v - r).abs() < 0.01 * r + 0.02);
    // The faces look to the middle.
    let open = run.iter().all(|&i| {
        let (e, m) = (&edges[i], edges[i].middle());
        let faces = [0, 1].map(|k| e.normals[0][k] + e.normals[1][k]);
        faces[0] * (center[0] - m[0]) + faces[1] * (center[1] - m[1]) > 0.0
    });
    (round && open).then_some(2.0 * r)
}
