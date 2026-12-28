// SPDX-License-Identifier: MIT
//! The edges between picked ones: the `cam_edge_path` query. The larger
//! edges round an area are picked, and the small ones between them are found:
//! the shortest way along the body's edges from one pick to the next. A way
//! that goes down a wall and up again and so leads straight across, where
//! another one goes round at the height of its ends, is taken too and named
//! ([`Net::goes_across`]): the user is told, as the area is another one. That
//! wall leans: an upright edge has no length seen from above and is in no way,
//! so between upright walls the way goes round.

#[allow(unused_imports)]
use crate::ops::*;

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use serde_json::{Value, json};

use super::chain::{BoundaryEdge, signed_area};
use super::{Document, ModelError, SetupRef, invalid};
use crate::cam::outline::{JOIN, Seg};
use crate::cam::{CamInput, EdgeWay, engine};
use crate::features::OccurrencePath;
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::topo::{EdgeName, FaceName};

const NO_WAY: &str =
    "No edges of the body lead from the picked edges to this one: pick the edges between them.";
const NO_WAY_ROUND: &str =
    "No edges of the body close the picked ones: pick the edges still missing round the area.";

/// The body's edges as a net: where their ends meet.
struct Net {
    edges: Vec<BoundaryEdge>,
    ends: Vec<[usize; 2]>,
    length: Vec<f64>,
    /// The edges at each place.
    at: Vec<Vec<usize>>,
    /// The places.
    places: Vec<[f64; 3]>,
}

/// A way from one place to another: its edges and their length.
struct Way {
    edges: Vec<usize>,
    length: f64,
    /// The places it leads from and to.
    ends: [usize; 2],
}

/// What two ways between the same ends enclose, seen from above, for each mm
/// of the shorter one's length, before they count as two ways (mm): a wall
/// with a little draft is the same way at its foot.
const APART: f64 = 0.05;

/// The picked edges that hang together.
struct Run {
    edges: Vec<usize>,
    /// The places where it can go on.
    free: Vec<usize>,
}

impl Net {
    fn new(edges: Vec<BoundaryEdge>) -> Net {
        let mut places: Vec<[f64; 3]> = Vec::new();
        let mut cells: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
        let mut place = |p: [f64; 3]| -> usize {
            let cell = p.map(|v| (v / JOIN).floor() as i64);
            for n in 0..27 {
                let near = [n % 3, n / 3 % 3, n / 9].map(|k| k - 1);
                let key = [0, 1, 2].map(|k| cell[k] + near[k]);
                let found = cells.get(&key).into_iter().flatten().copied().find(|&i| {
                    let q = places[i];
                    (0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f64>().sqrt() <= JOIN
                });
                if let Some(i) = found {
                    return i;
                }
            }
            places.push(p);
            cells.entry(cell).or_default().push(places.len() - 1);
            places.len() - 1
        };
        let ends: Vec<[usize; 2]> = edges
            .iter()
            .map(|e| [place(e.start), place(e.end)])
            .collect();
        let mut at = vec![Vec::new(); places.len()];
        for (i, e) in ends.iter().enumerate() {
            at[e[0]].push(i);
            if e[0] != e[1] {
                at[e[1]].push(i);
            }
        }
        let length = edges
            .iter()
            .map(|e| {
                e.segs
                    .iter()
                    .map(|s| {
                        (0..3)
                            .map(|k| (s.a[k] - s.b[k]).powi(2))
                            .sum::<f64>()
                            .sqrt()
                    })
                    .sum()
            })
            .collect();
        Net {
            edges,
            ends,
            length,
            at,
            places,
        }
    }

    /// The runs of the edges `picked`.
    fn runs(&self, picked: &[usize]) -> Vec<Run> {
        let mut left: Vec<usize> = picked.to_vec();
        let mut runs = Vec::new();
        while let Some(first) = left.pop() {
            let mut edges = vec![first];
            let mut places = self.ends[first].to_vec();
            while let Some(k) = left
                .iter()
                .position(|&e| self.ends[e].iter().any(|p| places.contains(p)))
            {
                let e = left.swap_remove(k);
                edges.push(e);
                places.extend(self.ends[e]);
            }
            let mut free = places.clone();
            free.retain(|p| places.iter().filter(|q| *q == p).count() == 1);
            runs.push(Run { edges, free });
        }
        runs
    }

    /// The shortest way from one of `from` to one of `to`, a place on no
    /// picked edge in between; an edge beside none of `faces` counts twice.
    /// None once Cancel was pressed.
    fn way(
        &self,
        picked: &[usize],
        faces: &[&FaceName],
        from: &[usize],
        to: &[usize],
    ) -> Option<Way> {
        self.way_by(picked, faces, from, to, &|_| true)
    }

    /// [`Net::way`] along edges that `may` be taken.
    fn way_by(
        &self,
        picked: &[usize],
        faces: &[&FaceName],
        from: &[usize],
        to: &[usize],
        may: &dyn Fn(usize) -> bool,
    ) -> Option<Way> {
        let taken = |place: usize| self.at[place].iter().any(|e| picked.contains(e));
        let mut best: HashMap<usize, (f64, Option<usize>)> = HashMap::new();
        let mut next = BinaryHeap::new();
        for &p in from {
            best.insert(p, (0.0, None));
            // (The bits of positive numbers are in their order.)
            next.push(Reverse((0.0f64.to_bits(), p)));
        }
        while let Some(Reverse((bits, p))) = next.pop() {
            if engine::stop::asked() {
                return None;
            }
            let cost = f64::from_bits(bits);
            if cost > best[&p].0 {
                continue;
            }
            let start = from.contains(&p);
            if to.contains(&p) && !start {
                let (mut edges, mut at) = (Vec::new(), p);
                while let Some(e) = best[&at].1 {
                    edges.push(e);
                    let [a, b] = self.ends[e];
                    at = if a == at { b } else { a };
                }
                edges.reverse();
                let length = edges.iter().map(|&e| self.length[e]).sum();
                return Some(Way {
                    edges,
                    length,
                    ends: [at, p],
                });
            }
            if !start && taken(p) {
                continue;
            }
            for &e in &self.at[p] {
                if picked.contains(&e) || !may(e) {
                    continue;
                }
                let beside = self.edges[e]
                    .name
                    .as_ref()
                    .is_some_and(|n| n.faces().iter().any(|f| faces.contains(&f)));
                let cost = cost + self.length[e] * if beside { 1.0 } else { 2.0 };
                let [a, b] = self.ends[e];
                let there = if a == p { b } else { a };
                if best.get(&there).is_none_or(|(c, _)| cost < *c) {
                    best.insert(there, (cost, Some(e)));
                    next.push(Reverse((cost.to_bits(), there)));
                }
            }
        }
        None
    }

    /// The segments along `edges` from the place `from` on.
    fn along(&self, from: usize, edges: &[usize]) -> Vec<Seg> {
        let mut at = from;
        let mut out = Vec::new();
        for &e in edges {
            let [a, b] = self.ends[e];
            let segs = &self.edges[e].segs;
            if a == at {
                out.extend(segs.iter().copied());
                at = b;
            } else {
                out.extend(segs.iter().rev().map(|s| Seg {
                    a: s.b,
                    b: s.a,
                    bulge: -s.bulge,
                }));
                at = a;
            }
        }
        out
    }

    /// Whether `way` leads straight across where the outline goes round: it
    /// leaves the height of its ends, down a wall and up again, and another
    /// way between them that leaves it less encloses something else, seen
    /// from above. (Down the wall beside a corner it is the same.)
    fn goes_across(&self, picked: &[usize], way: &Way) -> bool {
        let [a, b] = way.ends.map(|p| self.places[p][2]);
        let (low, high) = (a.min(b), a.max(b));
        let off = |e: usize| -> f64 {
            let segs = self.edges[e].segs.iter();
            segs.flat_map(|s| [s.a[2], s.b[2]])
                .map(|z| (low - z).max(z - high))
                .fold(0.0, f64::max)
        };
        let most = way.edges.iter().map(|&e| off(e)).fold(0.0, f64::max);
        if most <= JOIN {
            return false;
        }
        let mut without = picked.to_vec();
        without.extend(&way.edges);
        let faces = self.faces(picked);
        let nearer = |e: usize| off(e) < most - JOIN;
        let [from, to] = way.ends;
        self.way_by(&without, &faces, &[from], &[to], &nearer)
            .is_some_and(|other| {
                let there = signed_area(&self.along(from, &way.edges));
                let round = signed_area(&self.along(from, &other.edges));
                (there - round).abs() > APART * way.length.min(other.length)
            })
    }

    /// The faces beside the edges `picked`.
    fn faces(&self, picked: &[usize]) -> Vec<&FaceName> {
        picked
            .iter()
            .filter_map(|&e| self.edges[e].name.as_ref())
            .flat_map(|n| n.faces())
            .collect()
    }

    fn longest(&self, run: &Run) -> f64 {
        run.edges
            .iter()
            .map(|&e| self.length[e])
            .fold(0.0, f64::max)
    }

    /// Whether every edge of `way`, which closes `run`, is shorter than each
    /// one clicked (those not `brought`): a side as long as a clicked one is
    /// left for a click of its own.
    fn closes_small(&self, run: &Run, way: &Way, brought: &[usize]) -> bool {
        let all: f64 = run.edges.iter().map(|&e| self.length[e]).sum();
        let clicked = run.edges.iter().filter(|e| !brought.contains(e));
        let shortest = clicked
            .map(|&e| self.length[e])
            .fold(f64::INFINITY, f64::min);
        way.length <= all / 2.0 && way.edges.iter().all(|&e| self.length[e] < shortest - JOIN)
    }

    /// Whether `way` from the run `own` to `next` must be meant: another one
    /// to any of `others` is much longer, or the one between the two ends
    /// that `way` leaves `fits` too, and both together close the two runs.
    fn only_way(
        &self,
        picked: &[usize],
        way: &Way,
        own: &Run,
        next: &Run,
        others: &[usize],
        fits: &dyn Fn(&Way) -> bool,
    ) -> bool {
        let mut without = picked.to_vec();
        without.extend(&way.edges);
        let faces = self.faces(picked);
        if self
            .way(&without, &faces, &own.free, others)
            .is_none_or(|w| w.length > 1.5 * way.length)
        {
            return true;
        }
        let left = |run: &Run| -> Vec<usize> {
            let free = run.free.iter().copied();
            free.filter(|p| !way.ends.contains(p)).collect()
        };
        let (from, to) = (left(own), left(next));
        from.len() == 1
            && to.len() == 1
            && self
                .way(&without, &faces, &from, &to)
                .is_some_and(|w| fits(&w))
    }

    /// The gap filled next: from the run that holds `to`, or for a way
    /// round from any. `any`: any of two ways to the next run will do, else
    /// [`Net::only_way`] says. `brought`: the picks nobody clicked.
    fn gap(
        &self,
        picked: &[usize],
        brought: &[usize],
        to: Option<usize>,
        how: EdgeWay,
        any: bool,
    ) -> Option<Way> {
        let runs = self.runs(picked);
        let faces = self.faces(picked);
        let small = |way: &Way, longest: f64, most: f64| {
            how != EdgeWay::Between
                || (way.length <= most && way.edges.iter().all(|&e| self.length[e] < longest))
        };
        if let Some(to) = to {
            let own = runs.iter().position(|r| r.edges.contains(&to))?;
            let others: Vec<usize> = (0..runs.len())
                .filter(|&i| i != own)
                .flat_map(|i| runs[i].free.iter().copied())
                .collect();
            // The last small gap of the run itself.
            let last = match runs[own].free[..] {
                [a, b] if how == EdgeWay::Between => self
                    .way(picked, &faces, &[a], &[b])
                    .filter(|way| self.closes_small(&runs[own], way, brought)),
                _ => None,
            };
            let Some(way) = self.way(picked, &faces, &runs[own].free, &others) else {
                return last;
            };
            // It closes nearer than another run lies: that one is another
            // area, and stays so.
            if last.as_ref().is_some_and(|l| l.length <= way.length) {
                return last;
            }
            let next = runs
                .iter()
                .enumerate()
                .find(|(i, r)| *i != own && r.free.iter().any(|p| way.ends.contains(p)))
                .map(|(_, r)| r)?;
            let (a, b) = (self.longest(&runs[own]), self.longest(next));
            let fits = |way: &Way| small(way, a.max(b), a + b);
            let meant = how == EdgeWay::To
                || any
                || self.only_way(picked, &way, &runs[own], next, &others, &fits);
            return if meant && fits(&way) { Some(way) } else { last };
        }
        let free: Vec<usize> = runs.iter().flat_map(|r| r.free.iter().copied()).collect();
        free.iter()
            .filter_map(|&a| {
                let others: Vec<usize> = free.iter().copied().filter(|&b| b != a).collect();
                self.way(picked, &faces, &[a], &others)
            })
            .min_by(|a, b| a.length.total_cmp(&b.length))
    }
}

/// Commands and queries of this file, on a document.
pub trait CamEdgePathCommands<K: Kernel> {
    /// The `cam_edge_path` query: `{"edges", "closed"}`, the edges of `body`
    /// that `how` adds to the edges `picked` (with `to`, the edge clicked,
    /// among them or not; `brought` names those that came by themselves), and
    /// whether they then close; `"across"` those of them that lead straight
    /// across where others go round, when any do. Refused as canceled when
    /// its job is. Without `any_height` only edges level with `to` in the
    /// work plane count.
    /// [`EdgeWay::Between`] without `to` adds none: whether they close.
    #[allow(clippy::too_many_arguments)]
    fn cam_edge_path_json(
        &self,
        setup: &SetupRef,
        body: BodyUid,
        occurrence: &OccurrencePath,
        picked: &[EdgeName],
        brought: &[EdgeName],
        to: Option<&EdgeName>,
        how: EdgeWay,
        any_height: bool,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamEdgePathCommands<K> for Document<K> {
    fn cam_edge_path_json(
        &self,
        setup: &SetupRef,
        body: BodyUid,
        occurrence: &OccurrencePath,
        picked: &[EdgeName],
        brought: &[EdgeName],
        to: Option<&EdgeName>,
        how: EdgeWay,
        any_height: bool,
    ) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let sf = self
            .cam_setup_frame(&self.state().cam.setups[index])
            .map_err(invalid)?;
        let shape = self
            .body_shape(body)
            .ok_or_else(|| invalid("The body is not in the design at the timeline marker."))?;
        let input = CamInput::Edges {
            body,
            edges: picked.iter().chain(to).cloned().collect(),
            occurrence: occurrence.clone(),
        };
        let placement = self.cam_nest_placement(&sf, &input).map_err(invalid)?;
        let names: Vec<EdgeName> = self
            .kernel()
            .edges(shape)
            .map_err(|_| invalid(NO_WAY))?
            .into_iter()
            .filter_map(|e| e.name?.parse().ok())
            .collect();
        // The search asks whether Cancel was pressed; what it finds then is
        // not used.
        let asking = self.monitor().cloned().map(|monitor| {
            std::sync::Arc::new(move || monitor.is_cancelled()) as engine::stop::Asking
        });
        let _stop = engine::stop::stop_when(asking);
        let going_on = || match engine::stop::asked() {
            true => Err(ModelError::Cancelled),
            false => Ok(()),
        };
        let mut edges = self.cam_boundary_edges(shape, names, &placement, &sf);
        going_on()?;
        if !any_height {
            let level = |e: &BoundaryEdge, z: f64| {
                e.segs
                    .iter()
                    .all(|s| (s.a[2] - z).abs() <= JOIN && (s.b[2] - z).abs() <= JOIN)
            };
            let first = to.or(picked.first());
            let z = edges
                .iter()
                .find(|e| e.name.as_ref() == first)
                .map(|e| e.start[2]);
            edges.retain(|e| z.is_some_and(|z| level(e, z)));
        }
        let net = Net::new(edges);
        let named = |name: &EdgeName| {
            let all = net.edges.iter().enumerate();
            all.filter(|(_, e)| e.name.as_ref() == Some(name))
                .map(|(i, _)| i)
                .collect::<Vec<usize>>()
        };
        let mut held: Vec<usize> = picked.iter().chain(to).flat_map(named).collect();
        held.sort_unstable();
        held.dedup();
        let mut by_itself: Vec<usize> = brought
            .iter()
            .filter(|name| Some(*name) != to)
            .flat_map(named)
            .collect();
        let target = to.and_then(|to| named(to).first().copied());
        let mut added: Vec<EdgeName> = Vec::new();
        let mut across: Vec<String> = Vec::new();
        if (to.is_none() && how == EdgeWay::Close) || target.is_some() {
            // (Each way joins two ends: no more ways than picks and one.)
            for _ in 0..=held.len() {
                let Some(way) = net.gap(&held, &by_itself, target, how, any_height) else {
                    break;
                };
                if any_height && net.goes_across(&held, &way) {
                    let names = way.edges.iter().filter_map(|&e| net.edges[e].name.as_ref());
                    across.extend(names.map(ToString::to_string));
                }
                for name in way.edges.iter().filter_map(|&e| net.edges[e].name.clone()) {
                    held.extend(named(&name));
                    by_itself.extend(named(&name));
                    added.push(name);
                }
                if how == EdgeWay::To {
                    break;
                }
            }
        }
        going_on()?;
        let runs = net.runs(&held);
        let closed = !runs.is_empty() && runs.iter().all(|r| r.free.is_empty());
        match how {
            EdgeWay::To if added.is_empty() && runs.len() != 1 => return Err(invalid(NO_WAY)),
            EdgeWay::Close if !closed => return Err(invalid(NO_WAY_ROUND)),
            _ => {}
        }
        let edges: Vec<String> = added.iter().map(ToString::to_string).collect();
        let mut answer = json!({"edges": edges, "closed": closed});
        if !across.is_empty() {
            answer["across"] = json!(across);
        }
        Ok(answer)
    }
}
