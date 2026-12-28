// SPDX-License-Identifier: MIT
//! The reference calculation: parts joined at their ends, and the steady
//! flow in each of their paths.
//!
//! The unknowns are the flow of every path and the pressure of every place
//! (an end with those joined to it, or a node); the equations are each
//! path's drop and each place's balance, solved together by Newton's method:
//! an approach that takes every path to drop more for more flow, then the
//! equations as they are, with a line search. One-way paths that would flow back are shut and
//! those the pressure opens are opened, one at a time, until none changes.
//! Pressures are total and, inside the calculation, without height: a
//! place's height comes back in what [`Answer::pressure`] gives.
//!
//! It refuses to give a number where data are missing ([`Refusal`]).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::GRAVITY;
use crate::block::{Block, Coefficient, StoreKind, Way};
use crate::curve::Curve;
use crate::fluid::Medium;
use crate::laws::{Duty, Ready, State, Unknown, ready, velocity_pressure};
use crate::tee;

/// A part of a network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PartId(usize);

/// An end of a part.
pub type At<'a> = (PartId, &'a str);

/// Why there is no answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Refusal {
    /// The data do not say what a path of a part does.
    Unknown {
        part: String,
        path: String,
        why: String,
    },
    /// A part has no flow data that can be used.
    Part { part: String, why: String },
    /// An end that is neither joined nor given a pressure or a flow.
    Loose { part: String, end: String },
    /// A flow is fed where it has no way out.
    NoWay { part: String, end: String },
    /// The case contradicts itself.
    Case(String),
    /// The equations found no solution.
    NotSettled,
}

struct Part {
    name: String,
    block: Block,
    state: State,
}

/// A place's key: the part and its end or node.
type Key = (usize, String);

/// Parts, how they are joined and what the case gives.
pub struct Network {
    medium: Medium,
    parts: Vec<Part>,
    joins: Vec<(Key, Key)>,
    held: Vec<(Key, f64)>,
    fed: Vec<(Key, f64)>,
    plugged: BTreeSet<Key>,
    heights: BTreeMap<Key, f64>,
}

/// The steady flow through a network.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    flows: BTreeMap<(usize, String), f64>,
    drops: BTreeMap<(usize, String), f64>,
    pressures: BTreeMap<Key, f64>,
    duties: BTreeMap<(usize, String), Duty>,
    /// The paths whose flow is beyond the points their maker gives, as part
    /// and path: what they give there is no published value.
    pub outside: Vec<(String, String)>,
    /// What else has to be said, as part and words.
    pub notes: Vec<(String, String)>,
    /// Whether a place has a pressure given; without one, only differences
    /// of pressures mean something.
    pub has_reference: bool,
}

impl Answer {
    /// The flow of a path (m³/h), from its `from` to its `to`.
    pub fn flow(&self, part: PartId, path: &str) -> Option<f64> {
        self.flows.get(&(part.0, path.to_owned())).copied()
    }

    /// The drop of total pressure along a path (kPa), a junction's loss in
    /// the leg it belongs to.
    pub fn drop(&self, part: PartId, path: &str) -> Option<f64> {
        self.drops.get(&(part.0, path.to_owned())).copied()
    }

    /// The total pressure at an end or a node (kPa gauge).
    pub fn pressure(&self, at: At<'_>) -> Option<f64> {
        self.pressures.get(&(at.0.0, at.1.to_owned())).copied()
    }

    /// What the pump or the fan of a path does.
    pub fn duty(&self, part: PartId, path: &str) -> Option<&Duty> {
        self.duties.get(&(part.0, path.to_owned()))
    }
}

/// A path of the network made ready.
struct Line {
    part: usize,
    id: String,
    from: usize,
    to: usize,
    ready: Ready,
    guess: f64,
}

/// A leg of a junction: its line, and whether the line starts at the node.
struct Leg {
    line: usize,
    leaves: bool,
    end: String,
}

struct Meeting {
    part: usize,
    node: String,
    legs: Vec<Leg>,
    /// By the common end, the leg and the way.
    losses: BTreeMap<(String, String, bool), Curve>,
    /// The formula's, for the patterns left out: the branch, its angle.
    branch: Option<(String, f64)>,
    /// The velocity pressure at 1 m³/h of each leg's end.
    pressure: BTreeMap<String, f64>,
}

/// What a junction adds to a leg, or why it cannot be said.
enum Added {
    Loss { drop: f64, by_formula: bool },
    Missing(String),
}

const NO_FLOW: f64 = 1e-9;
/// How near the equations have to come (kPa and m³/h).
const SETTLED: f64 = 1e-9;

impl Meeting {
    /// The losses of the legs that flow, by line, for the flows `q`.
    fn added(&self, q: &[f64]) -> Vec<(usize, Added)> {
        // Each leg's flow out of the node.
        let out: Vec<f64> = self
            .legs
            .iter()
            .map(|leg| {
                if leg.leaves {
                    q[leg.line]
                } else {
                    -q[leg.line]
                }
            })
            .collect();
        let leaving: Vec<usize> = (0..out.len()).filter(|i| out[*i] > NO_FLOW).collect();
        let coming: Vec<usize> = (0..out.len()).filter(|i| out[*i] < -NO_FLOW).collect();
        let (common, others, dividing) = match (coming.as_slice(), leaving.as_slice()) {
            ([], _) | (_, []) => return Vec::new(),
            ([common], others) => (*common, others.to_vec(), true),
            (others, [common]) => (*common, others.to_vec(), false),
            _ => {
                return leaving
                    .iter()
                    .chain(&coming)
                    .map(|i| {
                        let why = "a crossing of four flows is not calculated".to_owned();
                        (self.legs[*i].line, Added::Missing(why))
                    })
                    .collect();
            }
        };
        let whole: f64 = others.iter().map(|i| out[*i].abs()).sum();
        let end = &self.legs[common].end;
        others
            .iter()
            .map(|i| {
                let leg = &self.legs[*i];
                let share = out[*i].abs() / whole;
                let found = self.zeta(end, &leg.end, dividing, share);
                let added = match (found, self.pressure.get(end)) {
                    (Some((zeta, by_formula)), Some(pressure)) => {
                        // The loss is along the flow, the drop along the path.
                        let drop = zeta * pressure * whole * whole * q[leg.line].signum();
                        Added::Loss { drop, by_formula }
                    }
                    (None, _) if dividing => Added::Missing(
                        "the junction has no coefficient for a flow that divides so".to_owned(),
                    ),
                    (None, _) => Added::Missing(
                        "the junction has no coefficient for a flow that combines so".to_owned(),
                    ),
                    (_, None) => {
                        Added::Missing("the bore of the junction's common end is not given".into())
                    }
                };
                (leg.line, added)
            })
            .collect()
    }

    /// The coefficient between two ends, and whether a formula gave it.
    fn zeta(&self, common: &str, leg: &str, dividing: bool, share: f64) -> Option<(f64, bool)> {
        let key = (common.to_owned(), leg.to_owned(), dividing);
        if let Some(curve) = self.losses.get(&key) {
            return Some((curve.at(share), false));
        }
        let (branch, angle) = self.branch.as_ref()?;
        // The formulas have the common end in the run.
        if common == branch {
            return None;
        }
        let is_branch = leg == branch;
        let areas = (self.pressure.get(common)? / self.pressure.get(branch)?).sqrt();
        let branch_share = if is_branch { share } else { 1.0 - share };
        let zeta = tee::coefficient(dividing, is_branch, *angle, areas, branch_share);
        Some((zeta, true))
    }
}

/// Places joined into one.
struct Places {
    index: BTreeMap<Key, usize>,
    parent: Vec<usize>,
}

impl Places {
    fn of(&mut self, key: &Key) -> usize {
        if let Some(i) = self.index.get(key) {
            return self.root(*i);
        }
        let i = self.parent.len();
        self.parent.push(i);
        self.index.insert(key.clone(), i);
        i
    }

    fn root(&self, mut i: usize) -> usize {
        while self.parent[i] != i {
            i = self.parent[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent[a.max(b)] = a.min(b);
    }
}

/// The equations' solution for a set of open lines.
struct Solution {
    flows: Vec<f64>,
    /// By place; None where no open line comes.
    pressures: Vec<Option<f64>>,
    /// Which places hang together through open lines; those with a pressure
    /// given are one group.
    groups: Vec<usize>,
}

struct Equations<'a> {
    lines: &'a [Line],
    meetings: &'a [Meeting],
    fixed: &'a BTreeMap<usize, f64>,
    fed: &'a [f64],
}

/// Solves `matrix` x = `right`, both taken; None when it has no single
/// solution.
fn solve_linear(mut matrix: Vec<Vec<f64>>, mut right: Vec<f64>) -> Option<Vec<f64>> {
    let n = right.len();
    for column in 0..n {
        let pivot = (column..n).max_by(|a, b| {
            matrix[*a][column]
                .abs()
                .total_cmp(&matrix[*b][column].abs())
        })?;
        if matrix[pivot][column].abs() < 1e-14 {
            return None;
        }
        matrix.swap(column, pivot);
        right.swap(column, pivot);
        let head = matrix[column].clone();
        for row in column + 1..n {
            let factor = matrix[row][column] / head[column];
            if factor != 0.0 {
                for (value, above) in matrix[row][column..].iter_mut().zip(&head[column..]) {
                    *value -= factor * above;
                }
                right[row] -= factor * right[column];
            }
        }
    }
    for row in (0..n).rev() {
        let known: f64 = (row + 1..n).map(|k| matrix[row][k] * right[k]).sum();
        right[row] = (right[row] - known) / matrix[row][row];
    }
    Some(right)
}

impl Equations<'_> {
    /// Every line's drop for the flows, the junctions' losses included when
    /// `meeting`.
    fn drops(&self, q: &[f64], meeting: bool) -> Vec<f64> {
        let mut drops: Vec<f64> = self
            .lines
            .iter()
            .zip(q)
            .map(|(line, flow)| line.ready.drop(*flow))
            .collect();
        for junction in self.meetings.iter().filter(|_| meeting) {
            for (line, added) in junction.added(q) {
                if let Added::Loss { drop, .. } = added {
                    drops[line] += drop;
                }
            }
        }
        drops
    }

    /// Which places hang together through the open lines.
    fn groups(&self, open: &[bool], places: usize) -> Vec<usize> {
        let mut parent: Vec<usize> = (0..places).collect();
        fn root(parent: &[usize], mut i: usize) -> usize {
            while parent[i] != i {
                i = parent[i];
            }
            i
        }
        let mut join = |a: usize, b: usize| {
            let (a, b) = (root(&parent, a), root(&parent, b));
            parent[a.max(b)] = a.min(b);
        };
        for (line, _) in self.lines.iter().zip(open).filter(|(_, open)| **open) {
            join(line.from, line.to);
        }
        let mut fixed = self.fixed.keys();
        if let Some(first) = fixed.next() {
            for other in fixed {
                join(*first, *other);
            }
        }
        (0..places).map(|i| root(&parent, i)).collect()
    }

    /// The flows and pressures with the lines `open`; `Err(Some(place))`
    /// when a flow fed at a place has no way out, `Err(None)` when nothing
    /// is found.
    fn solve(&self, open: &[bool]) -> Result<Solution, Option<usize>> {
        let places = self.fed.len();
        let groups = self.groups(open, places);
        let lines: Vec<usize> = (0..self.lines.len()).filter(|i| open[*i]).collect();
        let mut touched = vec![false; places];
        for i in &lines {
            touched[self.lines[*i].from] = true;
            touched[self.lines[*i].to] = true;
        }
        // One place of a group without a given pressure is its reference,
        // and what is fed into such a group comes out of it again.
        let held: BTreeSet<usize> = self.fixed.keys().map(|i| groups[*i]).collect();
        let mut reference: BTreeMap<usize, usize> = BTreeMap::new();
        let mut fed: BTreeMap<usize, f64> = BTreeMap::new();
        for place in 0..places {
            if held.contains(&groups[place]) {
                continue;
            }
            *fed.entry(groups[place]).or_default() += self.fed[place];
            if touched[place] {
                reference.entry(groups[place]).or_insert(place);
            }
        }
        let stuck = groups.iter().zip(self.fed).position(|(group, flow)| {
            *flow != 0.0 && fed.get(group).is_some_and(|sum| sum.abs() > 1e-9)
        });
        if stuck.is_some() {
            return Err(stuck);
        }
        let known = |place: usize| -> Option<f64> {
            match self.fixed.get(&place) {
                Some(pressure) => Some(*pressure),
                None => (reference.get(&groups[place]) == Some(&place)).then_some(0.0),
            }
        };
        let free: Vec<usize> = (0..places)
            .filter(|p| touched[*p] && known(*p).is_none())
            .collect();
        let row_of: BTreeMap<usize, usize> = free
            .iter()
            .enumerate()
            .map(|(i, place)| (*place, lines.len() + i))
            .collect();
        let size = lines.len() + free.len();
        // The unknowns: the open lines' flows, then the free pressures.
        let mut x = vec![0.0; size];
        for (i, line) in lines.iter().enumerate() {
            x[i] = self.lines[*line].guess;
        }
        let all_flows = |x: &[f64]| {
            let mut q = vec![0.0; self.lines.len()];
            for (i, line) in lines.iter().enumerate() {
                q[*line] = x[i];
            }
            q
        };
        let pressure = |x: &[f64], place: usize| -> f64 {
            known(place).unwrap_or_else(|| row_of.get(&place).map_or(0.0, |row| x[*row]))
        };
        let misses = |x: &[f64], meeting: bool| -> Vec<f64> {
            let drops = self.drops(&all_flows(x), meeting);
            let mut out = vec![0.0; size];
            for (i, index) in lines.iter().enumerate() {
                let line = &self.lines[*index];
                out[i] = pressure(x, line.from) - pressure(x, line.to) - drops[*index];
                if let Some(row) = row_of.get(&line.from) {
                    out[*row] -= x[i];
                }
                if let Some(row) = row_of.get(&line.to) {
                    out[*row] += x[i];
                }
            }
            for (place, row) in &row_of {
                out[*row] += self.fed[*place];
            }
            out
        };
        let far = |out: &[f64]| out.iter().map(|v| v * v).sum::<f64>().sqrt();
        // Newton's step from `x`, where the equations miss by `now`. With
        // `rising`, no path is taken to drop less for more flow.
        let newton = |x: &[f64], now: &[f64], meeting: bool, rising: bool| {
            let mut matrix = vec![vec![0.0; size]; size];
            for (i, index) in lines.iter().enumerate() {
                let line = &self.lines[*index];
                let step = 1e-6_f64.max(x[i].abs() * 1e-6);
                let mut q = all_flows(x);
                q[*index] = x[i] + step;
                let above = self.drops(&q, meeting);
                q[*index] = x[i] - step;
                let below = self.drops(&q, meeting);
                for (row, other) in lines.iter().enumerate() {
                    let mut slope = (above[*other] - below[*other]) / (2.0 * step);
                    let size = if rising { slope } else { slope.abs() };
                    if row == i && size < 1e-7 {
                        slope = 1e-7;
                    }
                    matrix[row][i] = -slope;
                }
                for (place, sign) in [(line.from, 1.0), (line.to, -1.0)] {
                    if let Some(row) = row_of.get(&place) {
                        matrix[i][*row] += sign;
                        matrix[*row][i] -= sign;
                    }
                }
            }
            solve_linear(matrix, now.iter().map(|v| -v).collect())
        };
        // The approach, without the junctions' losses: whole steps, each
        // path taken to drop more for more flow. A pump that raises more
        // with the flow (proportional pressure, a hump) then does not turn
        // the search round, and every leg flows its way before a
        // coefficient is looked up for it.
        let mut now = misses(&x, false);
        let mut nearest = (far(&now), x.clone());
        for _ in 0..60 {
            if far(&now) < SETTLED {
                break;
            }
            let Some(step) = newton(&x, &now, false, true) else {
                return Err(None);
            };
            for (value, step) in x.iter_mut().zip(&step) {
                *value += step;
            }
            now = misses(&x, false);
            if far(&now) < nearest.0 {
                nearest = (far(&now), x.clone());
            }
        }
        x = nearest.1;
        // The equations as they are, first still without those losses.
        for meeting in [false, true] {
            now = misses(&x, meeting);
            for _ in 0..200 {
                let start = far(&now);
                if start < SETTLED {
                    break;
                }
                let Some(step) = newton(&x, &now, meeting, false) else {
                    return Err(None);
                };
                // The whole step, or as much of it as comes nearer.
                let mut best = (start, None);
                let mut share = 1.0;
                for _ in 0..16 {
                    let tried: Vec<f64> = x.iter().zip(&step).map(|(x, s)| x + share * s).collect();
                    let out = misses(&tried, meeting);
                    let distance = far(&out);
                    if distance < best.0 {
                        best = (distance, Some((tried, out)));
                    }
                    if distance < start * (1.0 - 1e-4 * share) {
                        break;
                    }
                    share /= 2.0;
                }
                let Some((tried, out)) = best.1 else {
                    break;
                };
                x = tried;
                now = out;
            }
        }
        // A thousandth of a pascal, a millilitre an hour.
        if now.iter().any(|v| !v.is_finite() || v.abs() > 1e-6) {
            return Err(None);
        }
        Ok(Solution {
            flows: all_flows(&x),
            pressures: (0..places)
                .map(|p| match (touched[p], self.fixed.get(&p)) {
                    (_, Some(given)) => Some(*given),
                    (true, None) => Some(pressure(&x, p)),
                    (false, None) => None,
                })
                .collect(),
            groups,
        })
    }
}

impl Network {
    /// An empty network of a fluid at its temperature.
    pub fn new(medium: Medium) -> Self {
        Self {
            medium,
            parts: Vec::new(),
            joins: Vec::new(),
            held: Vec::new(),
            fed: Vec::new(),
            plugged: BTreeSet::new(),
            heights: BTreeMap::new(),
        }
    }

    /// Adds a part by its evaluated flow block, in a state.
    pub fn add(&mut self, name: &str, block: &Value, state: State) -> PartId {
        self.parts.push(Part {
            name: name.to_owned(),
            block: Block::read(block),
            state,
        });
        PartId(self.parts.len() - 1)
    }

    /// Joins two ends; several joined to one end meet without a loss.
    pub fn join(&mut self, a: At<'_>, b: At<'_>) {
        self.joins.push((key(a), key(b)));
    }

    /// Joins the parts one after another, from each one's `out` end into
    /// the next one's `into` end.
    pub fn line(&mut self, parts: &[PartId], into: &str, out: &str) {
        for pair in parts.windows(2) {
            self.join((pair[0], out), (pair[1], into));
        }
    }

    /// Gives an end a pressure, kPa gauge.
    pub fn hold(&mut self, at: At<'_>, pressure: f64) {
        self.held.push((key(at), pressure));
    }

    /// Lets a flow (m³/h) in at an end; below 0, out.
    pub fn feed(&mut self, at: At<'_>, flow: f64) {
        self.fed.push((key(at), flow));
    }

    /// Closes an end with a plug.
    pub fn plug(&mut self, at: At<'_>) {
        self.plugged.insert(key(at));
    }

    /// The height of an end, in metres.
    pub fn height(&mut self, at: At<'_>, metres: f64) {
        self.heights.insert(key(at), metres);
    }

    fn name(&self, key: &Key) -> String {
        self.parts[key.0].name.clone()
    }

    /// Whether a part has the end or the node of a key.
    fn has(&self, key: &Key) -> bool {
        self.parts.get(key.0).is_some_and(|part| {
            part.block.ends.contains_key(&key.1) || part.block.nodes.contains(&key.1)
        })
    }

    /// The case names only ends that are there, and every end is used.
    fn check(&self) -> Result<(), Refusal> {
        for part in &self.parts {
            if let Some(why) = &part.block.not_calculated {
                return Err(Refusal::Part {
                    part: part.name.clone(),
                    why: why.clone(),
                });
            }
        }
        let mut used: BTreeSet<&Key> = self.plugged.iter().collect();
        used.extend(self.joins.iter().flat_map(|(a, b)| [a, b]));
        used.extend(self.held.iter().chain(&self.fed).map(|(key, _)| key));
        for key in used.iter().copied().chain(self.heights.keys()) {
            if !self.has(key) {
                return Err(Refusal::Case(format!("a part has no end “{}”", key.1)));
            }
        }
        for (i, part) in self.parts.iter().enumerate() {
            for end in part.block.ends.keys() {
                let given = part.block.closed.contains(end)
                    || part.block.stores.iter().any(|s| s.at == *end)
                    || used.contains(&(i, end.clone()));
                if !given {
                    return Err(Refusal::Loose {
                        part: part.name.clone(),
                        end: end.clone(),
                    });
                }
            }
        }
        Ok(())
    }

    /// The paths made ready, their places made.
    fn lines(&self, places: &mut Places) -> Result<Vec<Line>, Refusal> {
        let mut lines = Vec::new();
        for (i, part) in self.parts.iter().enumerate() {
            for path in &part.block.paths {
                let unknown = |u: Unknown| Refusal::Unknown {
                    part: part.name.clone(),
                    path: u.path,
                    why: u.why,
                };
                let ready = ready(path, &part.block, &part.state, &self.medium).map_err(unknown)?;
                let (from, to) = ((i, path.from.clone()), (i, path.to.clone()));
                if !self.has(&from) || !self.has(&to) {
                    return Err(Refusal::Unknown {
                        part: part.name.clone(),
                        path: path.id.clone(),
                        why: "it goes from or to an end the component does not have".to_owned(),
                    });
                }
                // A start for the solver: 0.5 m/s in the path's bore.
                let bore = [&path.from, &path.to]
                    .into_iter()
                    .filter_map(|end| part.block.ends.get(end)?.bore)
                    .fold(f64::INFINITY, f64::min);
                let bore = if bore.is_finite() { bore } else { 25.0 };
                lines.push(Line {
                    part: i,
                    id: path.id.clone(),
                    from: places.of(&from),
                    to: places.of(&to),
                    guess: crate::laws::flow_at_velocity(0.5, bore),
                    ready,
                });
            }
        }
        Ok(lines)
    }

    fn meetings(&self, lines: &[Line]) -> Result<Vec<Meeting>, Refusal> {
        let mut meetings = Vec::new();
        for (i, part) in self.parts.iter().enumerate() {
            for junction in &part.block.junctions {
                let refuse = |why: String| Refusal::Unknown {
                    part: part.name.clone(),
                    path: junction.node.clone(),
                    why,
                };
                let losses = junction
                    .losses
                    .as_ref()
                    .map_err(|why| refuse(why.clone()))?;
                let mut curves = BTreeMap::new();
                for loss in losses {
                    let Coefficient { share, zeta } = &loss.zeta;
                    let curve = Curve::new(share, zeta).map_err(refuse)?;
                    let way = loss.way == Way::Dividing;
                    curves.insert((loss.common.clone(), loss.leg.clone(), way), curve);
                }
                // The part's lines are in its paths' order.
                let own: Vec<usize> = (0..lines.len()).filter(|k| lines[*k].part == i).collect();
                let legs: Vec<Leg> = part
                    .block
                    .paths
                    .iter()
                    .zip(own)
                    .filter_map(|(path, line)| {
                        let leaves = path.from == junction.node;
                        let end = if leaves { &path.to } else { &path.from };
                        (leaves || path.to == junction.node).then(|| Leg {
                            line,
                            leaves,
                            end: end.clone(),
                        })
                    })
                    .collect();
                let pressure = legs
                    .iter()
                    .filter_map(|leg| {
                        let bore = part.block.ends.get(&leg.end)?.bore?;
                        Some((leg.end.clone(), velocity_pressure(&self.medium, bore)))
                    })
                    .collect();
                meetings.push(Meeting {
                    part: i,
                    node: junction.node.clone(),
                    legs,
                    losses: curves,
                    branch: junction.branch.clone().zip(junction.angle),
                    pressure,
                });
            }
        }
        Ok(meetings)
    }

    /// The pressures given, by place, without height: the case's, and the
    /// stores'.
    fn given(
        &self,
        places: &mut Places,
        metre: f64,
        heights: &BTreeMap<usize, f64>,
        notes: &mut Vec<(String, String)>,
    ) -> Result<BTreeMap<usize, f64>, Refusal> {
        let mut all: Vec<(Key, f64)> = Vec::new();
        for (key, pressure) in &self.held {
            let place = places.of(key);
            let height = heights.get(&place).copied().unwrap_or(0.0);
            all.push((key.clone(), pressure + metre * height));
        }
        for (i, part) in self.parts.iter().enumerate() {
            for store in &part.block.stores {
                let refuse = |why: String| Refusal::Unknown {
                    part: part.name.clone(),
                    path: store.id.clone(),
                    why,
                };
                let kind = store.kind.as_ref().map_err(|why| refuse(why.clone()))?;
                let (range, default) = match kind {
                    StoreKind::Open { level, default, .. } => (*level, *default),
                    StoreKind::Gas {
                        precharge, default, ..
                    } => (*precharge, *default),
                };
                let value = part
                    .state
                    .stores
                    .get(&store.id)
                    .copied()
                    .or(default)
                    .ok_or_else(|| refuse("its level or pressure is not set".to_owned()))?;
                if !(range[0]..=range[1]).contains(&value) {
                    return Err(refuse(format!(
                        "it cannot be at {value}: it holds {} to {}",
                        range[0], range[1]
                    )));
                }
                let at: Key = (i, store.at.clone());
                let height_of = |places: &mut Places, end: &str| {
                    let place = places.of(&(i, end.to_owned()));
                    heights.get(&place).copied().unwrap_or(0.0)
                };
                let pressure = match kind {
                    StoreKind::Open { datum, .. } => {
                        metre * (height_of(places, datum) + value / 1000.0)
                    }
                    StoreKind::Gas { .. } => {
                        notes.push((
                            part.name.clone(),
                            "its gas is taken at the pressure it was filled to".to_owned(),
                        ));
                        value + metre * height_of(places, &store.at)
                    }
                };
                all.push((at, pressure));
            }
        }
        let mut given: BTreeMap<usize, f64> = BTreeMap::new();
        for (key, pressure) in all {
            let before = given.insert(places.of(&key), pressure);
            if before.is_some_and(|before| (before - pressure).abs() > 1e-9) {
                return Err(Refusal::Case(
                    "two pressures are given at one place".to_owned(),
                ));
            }
        }
        Ok(given)
    }

    /// The steady flow, or why there is none to give.
    pub fn solve(&self) -> Result<Answer, Refusal> {
        self.check()?;
        let mut places = Places {
            index: BTreeMap::new(),
            parent: Vec::new(),
        };
        for (a, b) in &self.joins {
            let (a, b) = (places.of(a), places.of(b));
            places.join(a, b);
        }
        let lines = self.lines(&mut places)?;
        let meetings = self.meetings(&lines)?;
        let metre = self.medium.density * GRAVITY / 1000.0;
        let mut heights: BTreeMap<usize, f64> = BTreeMap::new();
        for (key, height) in &self.heights {
            let before = heights.insert(places.of(key), *height);
            if before.is_some_and(|before| (before - height).abs() > 1e-9) {
                return Err(Refusal::Case(
                    "ends joined to each other are at two heights".to_owned(),
                ));
            }
        }
        let mut notes = Vec::new();
        let fixed = self.given(&mut places, metre, &heights, &mut notes)?;
        let fed_at: Vec<(usize, &Key, f64)> = self
            .fed
            .iter()
            .map(|(key, flow)| (places.of(key), key, *flow))
            .collect();
        let mut fed = vec![0.0; places.parent.len()];
        for (place, _, flow) in &fed_at {
            fed[*place] += flow;
        }
        let equations = Equations {
            lines: &lines,
            meetings: &meetings,
            fixed: &fixed,
            fed: &fed,
        };
        let mut open: Vec<bool> = lines.iter().map(|line| !line.ready.tight).collect();
        let mut found = None;
        for _ in 0..4 * lines.len() + 8 {
            let solution = equations.solve(&open).map_err(|stuck| {
                let end = stuck.and_then(|place| fed_at.iter().find(|(p, _, _)| *p == place));
                match end {
                    Some((_, key, _)) => Refusal::NoWay {
                        part: self.name(key),
                        end: key.1.clone(),
                    },
                    None => Refusal::NotSettled,
                }
            })?;
            // The one-way path that flows back most is shut.
            let back = (0..lines.len())
                .filter(|i| lines[*i].ready.one_way.is_some() && solution.flows[*i] < -NO_FLOW)
                .min_by(|a, b| solution.flows[*a].total_cmp(&solution.flows[*b]));
            if let Some(i) = back {
                open[i] = false;
                continue;
            }
            // One that the pressure opens is opened.
            let push = (0..lines.len()).find(|i| {
                let line = &lines[*i];
                let ends = (solution.pressures[line.from], solution.pressures[line.to]);
                let (Some(from), Some(to)) = ends else {
                    return false;
                };
                !open[*i]
                    && !line.ready.tight
                    && solution.groups[line.from] == solution.groups[line.to]
                    && from - to > line.ready.drop(0.0) + 1e-6
            });
            if let Some(i) = push {
                open[i] = true;
                continue;
            }
            found = Some(solution);
            break;
        }
        let solution = found.ok_or(Refusal::NotSettled)?;
        self.answer(
            &lines, &meetings, &equations, &solution, &places, &heights, metre, notes,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn answer(
        &self,
        lines: &[Line],
        meetings: &[Meeting],
        equations: &Equations<'_>,
        solution: &Solution,
        places: &Places,
        heights: &BTreeMap<usize, f64>,
        metre: f64,
        mut notes: Vec<(String, String)>,
    ) -> Result<Answer, Refusal> {
        for meeting in meetings {
            let name = &self.parts[meeting.part].name;
            for (line, added) in meeting.added(&solution.flows) {
                match added {
                    Added::Missing(why) => {
                        return Err(Refusal::Unknown {
                            part: name.clone(),
                            path: lines[line].id.clone(),
                            why,
                        });
                    }
                    Added::Loss {
                        by_formula: true, ..
                    } => {
                        let note = (
                            name.clone(),
                            format!("a loss at “{}” is worked out by a formula", meeting.node),
                        );
                        if !notes.contains(&note) {
                            notes.push(note);
                        }
                    }
                    Added::Loss { .. } => {}
                }
            }
        }
        let drops = equations.drops(&solution.flows, true);
        let mut answer = Answer {
            flows: BTreeMap::new(),
            drops: BTreeMap::new(),
            pressures: BTreeMap::new(),
            duties: BTreeMap::new(),
            outside: Vec::new(),
            notes: Vec::new(),
            has_reference: !equations.fixed.is_empty(),
        };
        for (i, line) in lines.iter().enumerate() {
            let flow = solution.flows[i];
            let name = &self.parts[line.part].name;
            let key = (line.part, line.id.clone());
            // A mover has no law for a flow against it.
            if line.ready.machine().is_some() && flow < -NO_FLOW {
                return Err(Refusal::Unknown {
                    part: name.clone(),
                    path: line.id.clone(),
                    why: "the flow goes backwards through it, which its data do not cover"
                        .to_owned(),
                });
            }
            if !line.ready.covers(flow) {
                answer.outside.push((name.clone(), line.id.clone()));
            }
            if let Some(machine) = line.ready.machine() {
                answer.duties.insert(key.clone(), machine.duty(flow));
            }
            // A line that is shut drops what stands across it.
            let across = solution.pressures[line.from]
                .zip(solution.pressures[line.to])
                .map(|(from, to)| from - to);
            let shut = flow == 0.0 && (line.ready.tight || line.ready.one_way.is_some());
            let drop = if shut { across } else { Some(drops[i]) };
            answer.drops.extend(drop.map(|drop| (key.clone(), drop)));
            answer.flows.insert(key, flow);
            for note in &line.ready.notes {
                notes.push((name.clone(), note.clone()));
            }
        }
        for (key, index) in &places.index {
            let place = places.root(*index);
            if let Some(pressure) = solution.pressures[place] {
                let height = heights.get(&place).copied().unwrap_or(0.0);
                answer
                    .pressures
                    .insert(key.clone(), pressure - metre * height);
            }
        }
        answer.notes = notes;
        Ok(answer)
    }
}

fn key(at: At<'_>) -> Key {
    (at.0.0, at.1.to_owned())
}
