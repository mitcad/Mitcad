// SPDX-License-Identifier: MIT
//! A part's fatigue at its surface nodes (mitcad#6150): the stress cycles
//! the events make of a static analysis' load cases, corrected for their
//! mean stress, each counted against the part's S-N curve and summed by
//! Miner's rule. Cycles under the endurance limit do nothing where every
//! cycle is under it; where one is over it they count by the curve's line
//! under the limit (`PartCurve::life_beside_larger`).
//!
//! The stresses follow the loads in proportion, so a cycle of a load case
//! is its stress times the cycle's amplitude and mean factors. Between two
//! load cases the amplitude is half the difference of the two stress
//! tensors and the mean half their sum, so that a stress that turns its
//! direction is not lost.
//!
//! Several events count as if they took turns, the careful side: what is
//! highest of one and lowest of another is a cycle too, larger than either
//! event's own (ASME III NB-3222.4(e)(5), cycles of various origins).

use std::sync::atomic::{AtomicBool, Ordering};

use super::curve::PartCurve;
use crate::analysis::StaticSolution;
use crate::error::FeaError;
use crate::mesh::{Mesh, TET10_FACES};
use crate::surface::outer_faces;
use crate::tensor::SymTensor;

/// The stress a tensor is counted by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Criterion {
    /// The von Mises stress. A mean stress counts whole where the mean of the
    /// normal stresses pulls or cannot be told, not at all where nothing
    /// pulls, and by the pull's share of the pressure between them.
    SignedVonMises,
    /// The highest and the lowest principal stress, each with its own mean:
    /// the more harmful of them.
    LargestPrincipal,
}

/// How a mean stress lowers the amplitude that is stood (Shigley chapter 6:
/// Goodman's line, Eq. 6-41, Gerber's, Eq. 6-48, and Soderberg's). A
/// compressive mean stress is not counted as a help.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeanStress {
    Goodman,
    Gerber,
    Soderberg,
    None,
}

impl MeanStress {
    /// The fully reversed amplitude that does as much damage as `amplitude`
    /// about `mean` (MPa), which reaches a material of the tensile and the
    /// yield strength given: infinite where the mean alone breaks it.
    pub fn reversed(self, amplitude: f64, mean: f64, tensile: f64, yielding: f64) -> f64 {
        if mean <= 0.0 || amplitude <= 0.0 {
            return amplitude.max(0.0);
        }
        let left = match self {
            Self::None => 1.0,
            Self::Goodman => 1.0 - mean / tensile,
            Self::Gerber => 1.0 - (mean / tensile).powi(2),
            Self::Soderberg => 1.0 - mean / yielding,
        };
        if left > 0.0 {
            amplitude / left
        } else {
            f64::INFINITY
        }
    }
}

/// A cycle of a load case: its amplitude and its mean as factors of the
/// case, and how often it comes in one pass of its event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CyclePart {
    pub amplitude: f64,
    pub mean: f64,
    pub count: f64,
}

/// What repeats.
#[derive(Clone, Debug, PartialEq)]
pub enum EventLoad {
    /// Cycles of one load case (its index).
    Case { case: usize, parts: Vec<CyclePart> },
    /// From one load case to another and back.
    Between { first: usize, second: usize },
}

/// Something that happens to the part a number of times.
#[derive(Clone, Debug, PartialEq)]
pub struct FatigueEvent {
    pub cycles: f64,
    pub load: EventLoad,
}

/// A body's curve and strengths (MPa).
#[derive(Clone, Debug, PartialEq)]
pub struct BodyFatigue {
    pub curve: PartCurve,
    /// The notch factor in the curve: a mean stress is raised by it too.
    pub notch: f64,
    /// Infinite when the mean stress is not counted by it.
    pub tensile: f64,
    pub yielding: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FatigueSettings {
    pub criterion: Criterion,
    pub mean: MeanStress,
}

/// The factor the loads may be multiplied by is told up to here.
pub const MOST_SAFETY: f64 = 100.0;
/// And down to here.
const LEAST_SAFETY: f64 = 1e-4;

/// A cycle's stresses at a point (MPa).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CycleStress {
    pub amplitude: f64,
    pub mean: f64,
    /// The fully reversed amplitude as damaging, with the notch's share of
    /// the mean but not of the amplitude: what is read against the part's
    /// curve. Infinite where the mean alone breaks it.
    pub reversed: f64,
    /// How often it comes, every pass of its event counted, without the turns
    /// in which it is part of a larger cycle with another event's.
    pub cycles: f64,
    /// The cycles the part stands of it alone.
    pub life: f64,
}

/// An event's share of the damage at a point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EventShare {
    /// Its own cycle of the largest reversed amplitude.
    pub largest: CycleStress,
    /// Its own cycles', and of those it makes with another event the part
    /// its own stress amplitude has of the two's.
    pub damage: f64,
}

/// A cycle from one event's stress to another's, when they take turns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Together {
    pub events: [usize; 2],
    pub cycle: CycleStress,
}

/// A body's worst surface node.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyWorst {
    pub node: usize,
    /// Miner's sum of the events.
    pub damage: f64,
    /// What the loads can be multiplied by until the events use up `node`.
    pub safety: f64,
    /// The node whose loads can grow the least and what they can be
    /// multiplied by: the body's safety factor. Not always `node`, since the
    /// damage of today and what is left to grow follow different stresses.
    pub lowest_safety: (usize, f64),
    /// By event, in their order.
    pub events: Vec<EventShare>,
    /// The body's largest von Mises stress on its surface while the events
    /// last, and its node.
    pub largest_stress: (usize, f64),
    /// The most damaging cycle two events make together, where it is more so
    /// than any event's own.
    pub together: Option<Together>,
}

/// The fatigue of every surface node, by the mesh's nodes. A node inside a
/// body has no damage and the highest safety: a crack starts at the surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FatigueField {
    pub damage: Vec<f64>,
    pub safety: Vec<f64>,
    /// The largest reversed amplitude of the events (MPa); infinite where a
    /// mean stress alone breaks the part.
    pub reversed: Vec<f64>,
    /// By body; none for a body without a surface node.
    pub bodies: Vec<Option<BodyWorst>>,
}

/// The share of the size within which a stress counts as neither pulling
/// nor pressing: the noise of a finite element stress.
const NEITHER: f64 = 0.01;

impl Criterion {
    /// The size of a stress, as an amplitude counts it.
    fn size(self, stress: &SymTensor) -> f64 {
        match self {
            Self::SignedVonMises => stress.von_mises(),
            Self::LargestPrincipal => {
                let [most, _, least] = stress.principal();
                most.abs().max(least.abs())
            }
        }
    }

    /// What a mean stress counts as: above zero as far as it does harm,
    /// under zero its size where nothing in it pulls.
    fn mean(self, stress: &SymTensor) -> f64 {
        let [most, _, least] = stress.principal();
        match self {
            Self::SignedVonMises => {
                let size = stress.von_mises();
                if stress.trace() / 3.0 >= -NEITHER * size {
                    return size;
                }
                // A twist with some pressure still opens a crack.
                let share = (most / -least).min(1.0);
                if share > NEITHER { share * size } else { -size }
            }
            Self::LargestPrincipal if most > NEITHER * least.abs() => most,
            Self::LargestPrincipal => least,
        }
    }
}

/// A stress amplitude about a mean stress (MPa).
#[derive(Clone, Copy, Default)]
struct Swing {
    amplitude: f64,
    mean: f64,
}

/// A cycle at a node before the loads are multiplied by anything.
#[derive(Clone, Copy)]
struct NodeCycle {
    /// By the largest principal stress the highest's and the lowest's, of
    /// which the more harmful counts; else the second is nothing.
    swings: [Swing; 2],
    cycles: f64,
}

impl NodeCycle {
    fn amplitude(&self) -> f64 {
        let [one, other] = self.swings;
        one.amplitude.max(other.amplitude)
    }
}

/// An event's largest cycle at a node, between its highest and its lowest
/// stress.
struct Outer {
    event: usize,
    /// Its place among the node's cycles.
    cycle: usize,
    states: [SymTensor; 2],
    /// The passes not yet taken in turn with another event.
    passes: f64,
}

/// Two events' stresses that are further apart than either event's own.
struct Pair {
    /// Places in `NodeCycles::outer`, and of each which of its states.
    outer: [usize; 2],
    states: [usize; 2],
    amplitude: f64,
}

/// The cycles at a node; kept from node to node for its memory.
#[derive(Default)]
struct NodeCycles {
    /// Each event's own, one event after another, then those two events make
    /// together.
    cycles: Vec<NodeCycle>,
    /// Where each event's own end.
    ends: Vec<usize>,
    /// The two events of each cycle after the events' own.
    shared: Vec<[usize; 2]>,
    outer: Vec<Outer>,
    pairs: Vec<Pair>,
}

/// How much larger, as a share, a cycle of two events must be than their own
/// to be another one: over the rounding of a solved stress.
const SAME: f64 = 1e-4;

/// `factor` times a stress.
fn scaled(stress: &SymTensor, factor: f64) -> SymTensor {
    let mut out = SymTensor::default();
    out.add_scaled(stress, factor);
    out
}

/// The way from `b` to `a`.
fn difference(a: &SymTensor, b: &SymTensor) -> SymTensor {
    let mut out = *a;
    out.add_scaled(b, -1.0);
    out
}

/// Whether two ways between stresses go against each other.
fn opposite(a: &SymTensor, b: &SymTensor) -> bool {
    let product = |i: usize| a.0[i] * b.0[i];
    let normal: f64 = (0..3).map(product).sum();
    let shear: f64 = (3..6).map(product).sum();
    normal + 2.0 * shear < 0.0
}

struct Evaluation<'a> {
    settings: FatigueSettings,
    events: &'a [FatigueEvent],
    bodies: &'a [BodyFatigue],
    /// By load case, each node's averaged stress; empty for a case no event
    /// names.
    stress: Vec<Vec<SymTensor>>,
}

impl BodyFatigue {
    fn reversed(&self, mean: MeanStress, cycle: &NodeCycle, scale: f64) -> f64 {
        self.harmful(mean, cycle, scale).1
    }

    /// The more harmful of a cycle's swings and its reversed amplitude.
    fn harmful(&self, mean: MeanStress, cycle: &NodeCycle, scale: f64) -> (Swing, f64) {
        let [one, other] = cycle.swings.map(|swing| {
            let reversed = mean.reversed(
                scale * swing.amplitude,
                scale * self.notch * swing.mean,
                self.tensile,
                self.yielding,
            );
            (swing, reversed)
        });
        if other.1 > one.1 { other } else { one }
    }

    /// Whether any of a node's cycles is over the endurance limit.
    fn over_limit(&self, mean: MeanStress, cycles: &[NodeCycle], scale: f64) -> bool {
        cycles
            .iter()
            .filter(|c| c.cycles > 0.0)
            .any(|c| self.curve.over_limit(self.reversed(mean, c, scale)))
    }

    /// Miner's sum of some of a node's cycles; `beside_larger`: one of all
    /// the node's cycles is over the endurance limit.
    fn sum(&self, mean: MeanStress, cycles: &[NodeCycle], scale: f64, beside_larger: bool) -> f64 {
        cycles
            .iter()
            .filter(|c| c.cycles > 0.0)
            .map(|c| {
                let reversed = self.reversed(mean, c, scale);
                let life = if beside_larger {
                    self.curve.life_beside_larger(reversed)
                } else {
                    self.curve.life(reversed)
                };
                c.cycles / life
            })
            .sum()
    }

    /// The damage of all of a node's cycles.
    fn damage(&self, mean: MeanStress, cycles: &[NodeCycle], scale: f64) -> f64 {
        let beside_larger = self.over_limit(mean, cycles, scale);
        self.sum(mean, cycles, scale, beside_larger)
    }

    /// The largest factor on the loads with which the cycles do not use the
    /// part up: where the damage, which only grows with it, reaches 1. The
    /// logarithm of the damage is nearly a straight line over the factor's,
    /// so a step along the line between the two sides comes close; halving
    /// after it takes the step the damage makes where the first cycle goes
    /// over the endurance limit.
    fn safety(&self, mean: MeanStress, cycles: &[NodeCycle]) -> f64 {
        let damage = |scale: f64| self.damage(mean, cycles, scale.exp()).ln();
        let (mut stood, mut broken) = (LEAST_SAFETY.ln(), MOST_SAFETY.ln());
        let (mut below, mut above) = (damage(stood), damage(broken));
        if above < 0.0 {
            return MOST_SAFETY;
        }
        if below >= 0.0 {
            return LEAST_SAFETY;
        }
        while broken - stood > 1e-10 {
            let along = stood + (broken - stood) * below / (below - above);
            for halving in [false, true] {
                let at = if halving {
                    0.5 * (stood + broken)
                } else if along > stood && along < broken {
                    along
                } else {
                    // A side without damage or without bound has no line.
                    continue;
                };
                let found = damage(at);
                if found.abs() < 1e-10 {
                    return at.exp();
                }
                if found > 0.0 {
                    (broken, above) = (at, found);
                } else {
                    (stood, below) = (at, found);
                }
            }
        }
        stood.exp()
    }
}

/// What a node gives.
struct NodeResult {
    node: usize,
    damage: f64,
    safety: f64,
    reversed: f64,
    largest_stress: f64,
}

impl Evaluation<'_> {
    /// The cycle from a stress to another and back.
    fn between(&self, a: &SymTensor, b: &SymTensor, cycles: f64) -> NodeCycle {
        let criterion = self.settings.criterion;
        let mut mean = scaled(a, 0.5);
        mean.add_scaled(b, 0.5);
        let swing = Swing {
            amplitude: criterion.size(&scaled(&difference(a, b), 0.5)),
            mean: criterion.mean(&mean),
        };
        NodeCycle {
            swings: [swing, Swing::default()],
            cycles,
        }
    }

    /// The swings of a stress that a cycle multiplies, by its part: each of
    /// the numbers the stress is counted by with its amplitude and its mean.
    fn swings(&self, stress: &SymTensor) -> impl Fn(&CyclePart) -> [Swing; 2] {
        let criterion = self.settings.criterion;
        let size = criterion.size(stress);
        // The mean one way and the other.
        let means = [1.0, -1.0].map(|way| criterion.mean(&scaled(stress, way)));
        let [most, _, least] = stress.principal();
        move |part| {
            let amplitude = part.amplitude.abs();
            match criterion {
                Criterion::SignedVonMises => {
                    let mean = means[usize::from(part.mean < 0.0)];
                    let swing = Swing {
                        amplitude: amplitude * size,
                        mean: part.mean.abs() * mean,
                    };
                    [swing, Swing::default()]
                }
                Criterion::LargestPrincipal => [most, least].map(|principal| Swing {
                    amplitude: amplitude * principal.abs(),
                    mean: part.mean * principal,
                }),
            }
        }
    }

    /// The cycles at a node, and the largest von Mises stress while they
    /// last.
    fn cycles(&self, node: usize, found: &mut NodeCycles) -> f64 {
        let NodeCycles {
            cycles: out,
            ends,
            shared,
            outer,
            ..
        } = found;
        out.clear();
        ends.clear();
        shared.clear();
        outer.clear();
        let mut largest: f64 = 0.0;
        for (index, event) in self.events.iter().enumerate() {
            let start = out.len();
            let states = match &event.load {
                EventLoad::Case { case, parts } => {
                    let stress = self.stress[*case][node];
                    let swings = self.swings(&stress);
                    let von_mises = stress.von_mises();
                    for part in parts {
                        largest = largest.max(von_mises * (part.mean.abs() + part.amplitude.abs()));
                        out.push(NodeCycle {
                            swings: swings(part),
                            cycles: part.count * event.cycles,
                        });
                    }
                    // The largest cycle of a history reaches from its highest
                    // to its lowest value.
                    let most = parts
                        .iter()
                        .enumerate()
                        .max_by(|a, b| a.1.amplitude.abs().total_cmp(&b.1.amplitude.abs()));
                    most.map(|(at, part)| {
                        let states = [part.mean + part.amplitude, part.mean - part.amplitude];
                        (start + at, states.map(|factor| scaled(&stress, factor)))
                    })
                }
                EventLoad::Between { first, second } => {
                    let (a, b) = (self.stress[*first][node], self.stress[*second][node]);
                    largest = largest.max(a.von_mises()).max(b.von_mises());
                    out.push(self.between(&a, &b, event.cycles));
                    Some((start, [a, b]))
                }
            };
            if let Some((cycle, states)) = states {
                outer.push(Outer {
                    event: index,
                    cycle,
                    states,
                    passes: event.cycles,
                });
            }
            ends.push(out.len());
        }
        self.take_turns(found);
        largest
    }

    /// The cycles the events make together when they take turns: the two
    /// whose stresses are furthest apart first, as often as both come, then
    /// the next with what is left of them. A turn of two events is one cycle
    /// between those stresses, and a smaller one between the events' other
    /// two where the stress goes back between them; it takes the place of
    /// both events' own largest cycles. Events of which one's stresses are
    /// all between the other's make nothing larger and are left as they are.
    fn take_turns(&self, found: &mut NodeCycles) {
        let NodeCycles {
            cycles,
            shared,
            outer,
            pairs,
            ..
        } = found;
        pairs.clear();
        for (i, a) in outer.iter().enumerate() {
            for (j, b) in outer.iter().enumerate().skip(i + 1) {
                let own = cycles[a.cycle].amplitude().max(cycles[b.cycle].amplitude());
                let mut most = Pair {
                    outer: [i, j],
                    states: [0, 0],
                    amplitude: 0.0,
                };
                for states in [[0, 0], [0, 1], [1, 0], [1, 1]] {
                    let way = difference(&a.states[states[0]], &b.states[states[1]]);
                    let amplitude = 0.5 * self.settings.criterion.size(&way);
                    if amplitude > most.amplitude {
                        most.states = states;
                        most.amplitude = amplitude;
                    }
                }
                if most.amplitude > own * (1.0 + SAME) {
                    pairs.push(most);
                }
            }
        }
        pairs.sort_by(|a, b| b.amplitude.total_cmp(&a.amplitude));
        for pair in pairs.iter() {
            let [i, j] = pair.outer;
            let turns = outer[i].passes.min(outer[j].passes);
            if turns <= 0.0 {
                continue;
            }
            for at in [i, j] {
                outer[at].passes -= turns;
                let own = &mut cycles[outer[at].cycle].cycles;
                *own = (*own - turns).max(0.0);
            }
            let (a, b) = (&outer[i], &outer[j]);
            let [from, to] = pair.states;
            let [far, near] = [
                [&a.states[from], &b.states[to]],
                [&a.states[1 - from], &b.states[1 - to]],
            ];
            cycles.push(self.between(far[0], far[1], turns));
            shared.push([a.event, b.event]);
            if opposite(&difference(far[0], far[1]), &difference(near[0], near[1])) {
                cycles.push(self.between(near[0], near[1], turns));
                shared.push([a.event, b.event]);
            }
        }
    }

    fn node(&self, node: usize, body: &BodyFatigue, found: &mut NodeCycles) -> NodeResult {
        let largest_stress = self.cycles(node, found);
        let cycles = &found.cycles;
        let mean = self.settings.mean;
        NodeResult {
            node,
            damage: body.damage(mean, cycles, 1.0),
            safety: body.safety(mean, cycles),
            reversed: cycles
                .iter()
                .filter(|c| c.cycles > 0.0)
                .map(|c| body.reversed(mean, c, 1.0))
                .fold(0.0, f64::max),
            largest_stress,
        }
    }

    /// Each event's share at a node, and the cycle two of them make together
    /// where it is the most damaging one.
    fn shares(&self, node: usize, body: &BodyFatigue) -> (Vec<EventShare>, Option<Together>) {
        let mut found = NodeCycles::default();
        self.cycles(node, &mut found);
        let NodeCycles {
            cycles,
            ends,
            shared,
            outer,
            ..
        } = &found;
        let mean = self.settings.mean;
        let beside_larger = body.over_limit(mean, cycles, 1.0);
        let told = |c: &NodeCycle| {
            let (swing, reversed) = body.harmful(mean, c, 1.0);
            CycleStress {
                amplitude: swing.amplitude,
                mean: swing.mean,
                reversed,
                cycles: c.cycles,
                life: body.curve.life(reversed),
            }
        };
        let mut from = 0;
        let mut shares: Vec<EventShare> = ends
            .iter()
            .map(|&end| {
                let own = &cycles[from..end];
                from = end;
                EventShare {
                    damage: body.sum(mean, own, 1.0, beside_larger),
                    largest: own
                        .iter()
                        .map(told)
                        .max_by(|a, b| a.reversed.total_cmp(&b.reversed))
                        .unwrap_or_default(),
                }
            })
            .collect();
        let own = shares
            .iter()
            .map(|share| share.largest.reversed)
            .fold(0.0, f64::max);
        let mut together: Option<Together> = None;
        let amplitude = |event: usize| {
            let own = outer.iter().find(|o| o.event == event);
            own.map_or(0.0, |o| cycles[o.cycle].amplitude())
        };
        for (cycle, events) in cycles[from..].iter().zip(shared) {
            let damage = body.sum(mean, std::slice::from_ref(cycle), 1.0, beside_larger);
            let parts = events.map(amplitude);
            let both = parts[0] + parts[1];
            for (event, part) in events.iter().zip(parts) {
                // No part of a damage without bound is none.
                if both <= 0.0 {
                    shares[*event].damage += 0.5 * damage;
                } else if part > 0.0 {
                    shares[*event].damage += damage * (part / both);
                }
            }
            let cycle = told(cycle);
            let most = together.map_or(own * (1.0 + NEITHER), |t| t.cycle.reversed);
            if cycle.reversed > most {
                together = Some(Together {
                    events: *events,
                    cycle,
                });
            }
        }
        (shares, together)
    }
}

/// How many nodes a thread takes before it looks whether to stop.
const BATCH: usize = 256;

/// The fatigue of every surface node of `mesh` under `events`, whose load
/// cases are `solution`'s. `bodies` are by the elements' body index. Stops
/// soon after `cancel` is set.
pub fn evaluate(
    mesh: &Mesh,
    solution: &StaticSolution,
    bodies: &[BodyFatigue],
    events: &[FatigueEvent],
    settings: FatigueSettings,
    cancel: Option<&AtomicBool>,
) -> Result<FatigueField, FeaError> {
    let mut named = vec![false; solution.cases.len()];
    for event in events {
        let cases = match &event.load {
            EventLoad::Case { case, .. } => [*case, *case],
            EventLoad::Between { first, second } => [*first, *second],
        };
        for case in cases {
            *named.get_mut(case).ok_or_else(|| {
                FeaError::Setup("a load cycle names a load case that was not solved".to_owned())
            })? = true;
        }
    }
    let node_bodies = mesh.node_bodies();
    if node_bodies.iter().any(|body| *body >= bodies.len()) {
        return Err(FeaError::Setup(
            "a body has no curve for its fatigue".to_owned(),
        ));
    }
    let evaluation = Evaluation {
        settings,
        events,
        bodies,
        stress: solution
            .cases
            .iter()
            .zip(&named)
            .map(|(case, named)| {
                if *named {
                    case.nodal_stress(mesh)
                } else {
                    Vec::new()
                }
            })
            .collect(),
    };
    let mut nodes: Vec<usize> = outer_faces(mesh)
        .into_iter()
        .flat_map(|(element, local)| TET10_FACES[local].map(|l| mesh.elements[element].nodes[l]))
        .collect();
    nodes.sort_unstable();
    nodes.dedup();

    let stopped = || cancel.is_some_and(|flag| flag.load(Ordering::Relaxed));
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let share = nodes.len().div_ceil(threads).max(1);
    let found: Vec<NodeResult> = std::thread::scope(|scope| {
        let handles: Vec<_> = nodes
            .chunks(share)
            .map(|own| {
                let (evaluation, node_bodies, stopped) = (&evaluation, &node_bodies, &stopped);
                scope.spawn(move || {
                    let mut cycles = NodeCycles::default();
                    let mut out = Vec::with_capacity(own.len());
                    for batch in own.chunks(BATCH) {
                        if stopped() {
                            break;
                        }
                        out.extend(batch.iter().map(|&node| {
                            let body = &evaluation.bodies[node_bodies[node]];
                            evaluation.node(node, body, &mut cycles)
                        }));
                    }
                    out
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| match handle.join() {
                Ok(out) => out,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    if stopped() {
        return Err(FeaError::Cancelled);
    }

    let count = mesh.nodes.len();
    let mut field = FatigueField {
        damage: vec![0.0; count],
        safety: vec![MOST_SAFETY; count],
        reversed: vec![0.0; count],
        bodies: vec![None; bodies.len()],
    };
    for result in &found {
        field.damage[result.node] = result.damage;
        field.safety[result.node] = result.safety;
        field.reversed[result.node] = result.reversed;
        let worst = &mut field.bodies[node_bodies[result.node]];
        let worst = worst.get_or_insert_with(|| BodyWorst {
            node: result.node,
            damage: result.damage,
            safety: result.safety,
            lowest_safety: (result.node, result.safety),
            events: Vec::new(),
            largest_stress: (result.node, result.largest_stress),
            together: None,
        });
        if result.safety < worst.lowest_safety.1 {
            worst.lowest_safety = (result.node, result.safety);
        }
        // The most damage is the shortest life; without any, the place the
        // loads can grow the least at.
        let worse = result.damage > worst.damage
            || (result.damage == worst.damage && result.safety < worst.safety);
        if worse {
            worst.node = result.node;
            worst.damage = result.damage;
            worst.safety = result.safety;
        }
        if result.largest_stress > worst.largest_stress.1 {
            worst.largest_stress = (result.node, result.largest_stress);
        }
    }
    for (body, worst) in bodies.iter().zip(&mut field.bodies) {
        if let Some(worst) = worst {
            (worst.events, worst.together) = evaluation.shares(worst.node, body);
        }
    }
    Ok(field)
}
