// SPDX-License-Identifier: MIT
//! Exact check of the direction constraints (horizontal, vertical, parallel,
//! perpendicular, collinear, angle) on a graph of line directions.
//!
//! These constraints relate line angles modulo pi: `theta_a - theta_b = c`.
//! A cycle whose offsets do not add up to zero contradicts itself even when
//! the polynomial equations have a degenerate solution (a horizontal and
//! vertical line can collapse to a point), so contradictions are found here
//! and not only by the rank analysis. Union-find with offsets detects the
//! cycles; the cycle's constraints are reported.
//!
//! Perpendicular circles or arcs with a common center are found here too
//! (mitcad#2114): only zero radii would satisfy them.
//!
//! A failed solve is explained with the directions of the fixed lines in the
//! graph as well (mitcad#6365, [`complete`]).

use std::collections::{HashMap, VecDeque};
use std::f64::consts::{FRAC_PI_2, PI};

use crate::system::{EntityData, System};
use crate::types::{Constraint, ConstraintId, Dependency, EntityId};

const ANGLE_TOL: f64 = 1e-8;

struct Graph {
    parent: Vec<usize>,
    /// `theta_i - theta_parent`.
    off: Vec<f64>,
    /// Spanning forest: neighbour, `theta_self - theta_neighbour`, constraint.
    adj: Vec<Vec<(usize, usize)>>,
}

impl Graph {
    fn node(&mut self) -> usize {
        self.parent.push(self.parent.len());
        self.off.push(0.0);
        self.adj.push(Vec::new());
        self.parent.len() - 1
    }

    fn find(&self, mut i: usize) -> (usize, f64) {
        let mut phi = 0.0;
        while self.parent[i] != i {
            phi += self.off[i];
            i = self.parent[i];
        }
        (i, phi)
    }

    /// Constraints on the tree path between `a` and `b`.
    fn path(&self, a: usize, b: usize) -> Vec<usize> {
        let mut prev: HashMap<usize, (usize, usize)> = HashMap::new();
        let mut queue = VecDeque::from([a]);
        prev.insert(a, (a, usize::MAX));
        while let Some(n) = queue.pop_front() {
            if n == b {
                break;
            }
            for &(m, c) in &self.adj[n] {
                if let std::collections::hash_map::Entry::Vacant(e) = prev.entry(m) {
                    e.insert((n, c));
                    queue.push_back(m);
                }
            }
        }
        let mut out = Vec::new();
        let mut n = b;
        while n != a {
            let Some(&(p, c)) = prev.get(&n) else { break };
            out.push(c);
            n = p;
        }
        out
    }
}

/// Reduces an angle modulo pi to (-pi/2, pi/2].
fn wrap_pi(x: f64) -> f64 {
    x - PI * (x / PI).round()
}

/// `classes` with the classes of every two points that are both
/// horizontal and vertical to each other merged.
fn coincident_by_directions(sys: &System, classes: &[usize]) -> Vec<usize> {
    use std::collections::HashSet;
    let mut horizontal = HashSet::new();
    let mut vertical = Vec::new();
    for (_, rec) in sys.live_constraints() {
        match rec.def {
            Constraint::HorizontalPoints(p, q) => {
                let (a, b) = (classes[p.index()], classes[q.index()]);
                horizontal.insert((a.min(b), a.max(b)));
            }
            Constraint::VerticalPoints(p, q) => {
                let (a, b) = (classes[p.index()], classes[q.index()]);
                vertical.push((a.min(b), a.max(b)));
            }
            _ => {}
        }
    }
    let both: Vec<(usize, usize)> = vertical
        .into_iter()
        .filter(|pair| pair.0 != pair.1 && horizontal.contains(pair))
        .collect();
    if both.is_empty() {
        return classes.to_vec();
    }
    // Union-find over the classes.
    let mut parent: Vec<usize> = (0..=classes.iter().copied().max().unwrap_or(0)).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (a, b) in both {
        let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
        if ra != rb {
            parent[ra] = rb;
        }
    }
    classes.iter().map(|&c| root(&mut parent, c)).collect()
}

/// Returns the contradicting and the redundant direction constraints.
pub(crate) fn check(sys: &System, classes: &[usize]) -> (Vec<Dependency>, Vec<Dependency>) {
    walk(sys, classes, &[])
}

// The directions of fixed lines (mitcad#6365).

/// A fixed line contradicts the constraints on its direction from this
/// angle on. Fixed geometry is not exact (a projected edge has its stored
/// ends), so far more is let pass than between constraints.
const FIXED_ANGLE_TOL: f64 = 1e-6;

/// A line that cannot turn: its two end points and the constraints that fix
/// them.
struct FixedLine {
    ends: (usize, usize),
    angle: f64,
    fixes: Vec<ConstraintId>,
}

/// The point classes that a `FixPoint`, or a `FixEntity` of a line, holds,
/// each with those constraints.
fn fixed_classes(sys: &System, classes: &[usize]) -> HashMap<usize, Vec<ConstraintId>> {
    let mut out: HashMap<usize, Vec<ConstraintId>> = HashMap::new();
    for (cid, rec) in sys.live_constraints() {
        let id = ConstraintId(cid as u32);
        match rec.def {
            Constraint::FixPoint(p) => out.entry(classes[p.index()]).or_default().push(id),
            Constraint::FixEntity(e) => {
                if let Some((p, q)) = line_ends(sys, e) {
                    out.entry(classes[p]).or_default().push(id);
                    out.entry(classes[q]).or_default().push(id);
                }
            }
            _ => {}
        }
    }
    out
}

/// Whether each point is held where it is by a fix, by point index.
pub(crate) fn fixed_points(sys: &System, classes: &[usize]) -> Vec<bool> {
    let fixed = fixed_classes(sys, classes);
    classes.iter().map(|c| fixed.contains_key(c)).collect()
}

/// The end points of a line; None for any other entity.
pub(crate) fn line_ends(sys: &System, e: EntityId) -> Option<(usize, usize)> {
    match sys.entities[e.index()].as_ref().map(|r| &r.data) {
        Some(EntityData::Line { p1, p2 }) => Some((*p1, *p2)),
        _ => None,
    }
}

fn fixed_lines(sys: &System, classes: &[usize]) -> Vec<FixedLine> {
    let fixed = fixed_classes(sys, classes);
    if fixed.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for rec in sys.entities.iter().flatten() {
        let EntityData::Line { p1, p2 } = rec.data else {
            continue;
        };
        let (Some(a), Some(b)) = (fixed.get(&classes[p1]), fixed.get(&classes[p2])) else {
            continue;
        };
        let d = sys.xy(p2).sub(sys.xy(p1));
        if d.norm() > 0.0 {
            out.push(FixedLine {
                ends: (p1, p2),
                angle: d.y.atan2(d.x),
                fixes: a.iter().chain(b).copied().collect(),
            });
        }
    }
    out
}

/// The contradictions between the direction constraints and the directions
/// of the fixed lines, exactly, each with all the constraints of its cycle.
/// [`check`] does not look at fixed lines, so that a fixed line that is only
/// almost along its constraints still solves within the tolerance; this is
/// asked where the solve found no solution.
pub(crate) fn against_fixed(sys: &System, classes: &[usize]) -> Vec<Dependency> {
    let fixed = fixed_lines(sys, classes);
    if fixed.is_empty() {
        return Vec::new();
    }
    walk(sys, classes, &fixed).0
}

/// The conflicts that the rank analysis found, those it told only in part
/// replaced by the whole contradiction ([`against_fixed`]). A horizontal
/// line made perpendicular to a fixed horizontal one stays where the
/// perpendicular's row does not depend on the line (its slope vanishes for
/// parallel lines): the analysis then finds the perpendicular against the
/// fixed line alone, which the line could meet by turning, and not the
/// horizontal that keeps it from it. Leaving any constraint out of a cycle
/// lifts the contradiction, so a smaller set within one is never the whole.
pub(crate) fn complete(sys: &System, classes: &[usize], conflicts: &mut Vec<Dependency>) {
    for whole in against_fixed(sys, classes) {
        let part = |d: &Dependency| {
            d.involved.len() < whole.involved.len()
                && d.involved.iter().all(|c| whole.involved.contains(c))
        };
        let before = conflicts.len();
        conflicts.retain(|d| !part(d));
        if conflicts.len() < before {
            conflicts.push(whole);
        }
    }
    conflicts.sort_by_key(|d| d.constraint);
}

/// [`check`], with the directions of `fixed` lines given.
fn walk(
    sys: &System,
    classes: &[usize],
    fixed: &[FixedLine],
) -> (Vec<Dependency>, Vec<Dependency>) {
    let mut g = Graph {
        parent: Vec::new(),
        off: Vec::new(),
        adj: Vec::new(),
    };
    let x_axis = g.node();
    // Two points both horizontal and vertical to each other coincide: they
    // give no direction, and their pair is no line that both cannot hold (a
    // sketch places a point so on another one's projection, mitcad#235).
    let classes = coincident_by_directions(sys, classes);
    let mut nodes: HashMap<(usize, usize), usize> = HashMap::new();
    let mut node_of = |g: &mut Graph, p: usize, q: usize| -> Option<usize> {
        let (a, b) = (classes[p], classes[q]);
        if a == b {
            return None;
        }
        let key = (a.min(b), a.max(b));
        Some(*nodes.entry(key).or_insert_with(|| g.node()))
    };
    let line = |e: EntityId| line_ends(sys, e);
    // The fixed lines' edges to the x axis come first, numbered after the
    // constraints; a second fixed line between the same points adds nothing.
    let count = sys.constraints.len();
    let tolerance = if fixed.is_empty() {
        ANGLE_TOL
    } else {
        FIXED_ANGLE_TOL
    };
    for (i, f) in fixed.iter().enumerate() {
        let Some(n) = node_of(&mut g, f.ends.0, f.ends.1) else {
            continue;
        };
        if g.find(n).0 != g.find(x_axis).0 {
            // A new node is its own root, and so is the x axis so far.
            g.parent[n] = x_axis;
            g.off[n] = f.angle;
            g.adj[n].push((x_axis, count + i));
            g.adj[x_axis].push((n, count + i));
        }
    }
    let mut conflicts = Vec::new();
    let mut redundant = Vec::new();
    for (cid, rec) in sys.live_constraints() {
        use Constraint::*;
        // Edge theta_a - theta_b = c.
        let (pa, pb, c) = match rec.def {
            Horizontal(l) | Vertical(l) => {
                let Some((p, q)) = line(l) else { continue };
                let c = if matches!(rec.def, Horizontal(_)) {
                    0.0
                } else {
                    FRAC_PI_2
                };
                ((p, q), None, c)
            }
            HorizontalPoints(p, q) => ((p.index(), q.index()), None, 0.0),
            VerticalPoints(p, q) => ((p.index(), q.index()), None, FRAC_PI_2),
            Parallel(a, b) | Perpendicular(a, b) | Collinear(a, b) => {
                let (Some(la), Some(lb)) = (line(a), line(b)) else {
                    continue;
                };
                let c = if matches!(rec.def, Perpendicular(..)) {
                    FRAC_PI_2
                } else {
                    0.0
                };
                (la, Some(lb), c)
            }
            Angle { a, b, value, .. } => {
                let (Some(la), Some(lb)) = (line(a), line(b)) else {
                    continue;
                };
                (lb, Some(la), rec.side * value)
            }
            _ => continue,
        };
        let Some(na) = node_of(&mut g, pa.0, pa.1) else {
            continue;
        };
        let nb = match pb {
            Some(l) => match node_of(&mut g, l.0, l.1) {
                Some(n) => n,
                None => continue,
            },
            None => x_axis,
        };
        let ((ra, fa), (rb, fb)) = (g.find(na), g.find(nb));
        if ra != rb {
            g.parent[ra] = rb;
            g.off[ra] = c + fb - fa;
            g.adj[na].push((nb, cid));
            g.adj[nb].push((na, cid));
            continue;
        }
        let mut involved: Vec<ConstraintId> = Vec::new();
        for c in g.path(na, nb) {
            match c.checked_sub(count) {
                Some(i) => involved.extend(&fixed[i].fixes),
                None => involved.push(ConstraintId(c as u32)),
            }
        }
        involved.push(ConstraintId(cid as u32));
        involved.sort_unstable();
        involved.dedup();
        let dep = Dependency {
            constraint: ConstraintId(cid as u32),
            involved,
        };
        if wrap_pi(fa - fb - c).abs() < tolerance {
            redundant.push(dep);
        } else {
            conflicts.push(dep);
        }
    }
    conflicts.extend(common_center(sys, &classes));
    (conflicts, redundant)
}

/// Perpendicular circles or arcs with a common center (mitcad#2114): their
/// coincident centers, or centers joined by concentric constraints, leave
/// `|c1 c2|^2 = r1^2 + r2^2` only zero radii, so the pair is reported as a
/// conflict here instead of being solved to a point. The involved
/// constraints are the perpendicular and the concentric ones that join the
/// centers.
fn common_center(sys: &System, classes: &[usize]) -> Vec<Dependency> {
    let center = |e: EntityId| match sys.entities[e.index()].as_ref().map(|r| &r.data) {
        Some(d @ (EntityData::Circle { .. } | EntityData::Arc { .. })) => {
            d.centre().map(|c| classes[c])
        }
        _ => None,
    };
    // Center classes joined by concentric constraints.
    let mut adj: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for (cid, rec) in sys.live_constraints() {
        if let Constraint::Concentric(a, b) = rec.def {
            let ends = [a, b].map(|e| {
                sys.entities[e.index()]
                    .as_ref()
                    .and_then(|r| r.data.centre())
                    .map(|c| classes[c])
            });
            if let [Some(ca), Some(cb)] = ends
                && ca != cb
            {
                adj.entry(ca).or_default().push((cb, cid));
                adj.entry(cb).or_default().push((ca, cid));
            }
        }
    }
    let mut out = Vec::new();
    for (cid, rec) in sys.live_constraints() {
        let Constraint::Perpendicular(a, b) = rec.def else {
            continue;
        };
        let (Some(ca), Some(cb)) = (center(a), center(b)) else {
            continue;
        };
        // The concentric constraints on a path from one center to the other.
        let mut prev: HashMap<usize, (usize, usize)> = HashMap::new();
        let mut queue = VecDeque::from([ca]);
        prev.insert(ca, (ca, usize::MAX));
        while let Some(n) = queue.pop_front() {
            if n == cb {
                break;
            }
            for &(m, c) in adj.get(&n).map(Vec::as_slice).unwrap_or_default() {
                if let std::collections::hash_map::Entry::Vacant(e) = prev.entry(m) {
                    e.insert((n, c));
                    queue.push_back(m);
                }
            }
        }
        if !prev.contains_key(&cb) {
            continue;
        }
        let mut involved = vec![ConstraintId(cid as u32)];
        let mut n = cb;
        while n != ca {
            let (p, c) = prev[&n];
            involved.push(ConstraintId(c as u32));
            n = p;
        }
        involved.sort_unstable();
        involved.dedup();
        out.push(Dependency {
            constraint: ConstraintId(cid as u32),
            involved,
        });
    }
    out
}
