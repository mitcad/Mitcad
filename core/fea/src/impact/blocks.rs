// SPDX-License-Identifier: MIT
//! The elements' part of a time step: strains, stresses, the forces they
//! put on their nodes and the longest step they allow.
//!
//! **Element.** The linear tetrahedron with its volume change averaged at
//! the nodes (Bonet and Burton, "A simple average nodal pressure
//! tetrahedral element", Commun. Numer. Meth. Engng 14, 1998), in rate form:
//! a node's volume strain is the volume-weighted mean of its tetrahedra's, a
//! tetrahedron's the mean of its nodes'. It does not lock where a material
//! flows without changing its volume.
//!
//! **Large motion.** The strain increment is taken in the middle of the
//! step, and the stress is turned with the step's rotation (Hughes and
//! Winget, IJNME 15, 1980).
//!
//! **Longest step.** With each node carrying a quarter of the element's
//! mass, no vibration of the mesh is faster than its fastest element, whose
//! `ω² ≤ (4 V / m) (λ tr S + 2 μ max S)`, `S = Σ ∇N ∇Nᵀ`: the stiffness with
//! the averaged volume change is never more than each element's own. The
//! viscosity's share is `Δt ≤ (2/ω) (√(1 + ξ²) − ξ)` (Belytschko, Liu,
//! Moran and Elkhodary, 2014, section 6.3).
//!
//! **Threads.** The elements are in blocks of a fixed size, each adding up
//! its own nodes' sums; the blocks' sums are added in the blocks' order. So
//! the numbers are the same, bit for bit, with any number of threads.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use mitcad_vec3::{self as v3, Vec3};

use super::material::Law;
use crate::error::FeaError;
use crate::mesh::Mesh;
use crate::tensor::SymTensor;

use super::linear::{Linear, PIECES};

/// The elements of a block.
const BLOCK: usize = 1024;
/// The viscosity that spreads a stress wave's front over a few elements
/// (von Neumann and Richtmyer, 1950): its linear and quadratic parts, for
/// compression only.
const LINEAR_VISCOSITY: f64 = 0.06;
const QUADRATIC_VISCOSITY: f64 = 1.5;

/// What a step's phases read: the nodes as they are.
pub(super) struct Nodal {
    /// Where the nodes are now.
    pub place: Vec<Vec3>,
    /// How far they came in the step that ends now.
    pub moved: Vec<Vec3>,
    /// Their averaged volume strain in it.
    pub swelling: Vec<f64>,
    /// Its length; 0 at the start.
    pub step: f64,
    /// Whether the stresses are wanted at the nodes.
    pub record: bool,
}

/// The parts of a step the elements do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    /// The strain increments and the nodes' volume strains.
    Strain,
    /// The stresses, the forces and the next step.
    Stress,
}

/// An element's own numbers.
#[derive(Clone, Debug)]
struct Element {
    /// Its nodes in its block's list.
    nodes: [u32; 4],
    /// Its number in the linear mesh.
    number: u32,
    body: u32,
    /// A quarter of its mass.
    quarter: f64,
    alive: bool,
    stress: [f64; 6],
    /// The equivalent plastic strain.
    plastic: f64,
    /// 1: broken.
    damage: f64,
    /// The displacement increment's gradient, by rows.
    gradient: [f64; 9],
}

/// What a block found in the last phase.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Found {
    /// The longest step its elements allow.
    pub step: f64,
    /// The plastic work of the step.
    pub plastic: f64,
    /// The viscosity's work of the step.
    pub viscous: f64,
    /// Whether an element turned inside out.
    pub inverted: bool,
}

/// Elements near each other, with the sums at their nodes.
pub(super) struct Block {
    /// Their nodes in the mesh.
    pub nodes: Vec<u32>,
    elements: Vec<Element>,
    laws: Arc<Vec<Law>>,
    /// The volume at each node and its volume strain times it.
    pub volume: Vec<f64>,
    pub swelling: Vec<f64>,
    /// The force each node is pulled with by the elements' stresses, to be
    /// taken from its loads.
    pub force: Vec<Vec3>,
    /// At each node the volume, the stress times it and the plastic strain
    /// times it, when asked for.
    pub recorded: Vec<[f64; 8]>,
    /// At each node the von Mises stress and the stress of its most stressed
    /// element, when asked for.
    pub peaks: Vec<(f64, [f64; 6])>,
    /// The elements that broke in the last phase.
    pub broken: Vec<u32>,
    pub found: Found,
}

/// The four gradients of an element's shape functions times its volume, and
/// its volume.
fn gradients(p: [Vec3; 4]) -> ([Vec3; 4], f64) {
    let a = v3::sub(p[1], p[0]);
    let b = v3::sub(p[2], p[0]);
    let c = v3::sub(p[3], p[0]);
    let g1 = v3::scale(v3::cross(b, c), 1.0 / 6.0);
    let g2 = v3::scale(v3::cross(c, a), 1.0 / 6.0);
    let g3 = v3::scale(v3::cross(a, b), 1.0 / 6.0);
    let g0 = [
        -(g1[0] + g2[0] + g3[0]),
        -(g1[1] + g2[1] + g3[1]),
        -(g1[2] + g2[2] + g3[2]),
    ];
    ([g0, g1, g2, g3], v3::dot(a, g1))
}

/// The turn of a step whose displacement increment has the gradient `g`:
/// Cayley's transform of its antisymmetric part.
fn turn(g: &[f64; 9]) -> [f64; 9] {
    let w = [
        0.5 * (g[7] - g[5]),
        0.5 * (g[2] - g[6]),
        0.5 * (g[3] - g[1]),
    ];
    let size = v3::dot(w, w);
    let k = 1.0 / (1.0 + 0.25 * size);
    let half = 0.5 * k;
    [
        1.0 + half * (w[0] * w[0] - size),
        half * w[0] * w[1] - k * w[2],
        half * w[0] * w[2] + k * w[1],
        half * w[0] * w[1] + k * w[2],
        1.0 + half * (w[1] * w[1] - size),
        half * w[1] * w[2] - k * w[0],
        half * w[0] * w[2] - k * w[1],
        half * w[1] * w[2] + k * w[0],
        1.0 + half * (w[2] * w[2] - size),
    ]
}

/// `R t Rᵀ` of a symmetric tensor by its components xx, yy, zz, xy, yz, zx.
fn turned(t: &[f64; 6], r: &[f64; 9]) -> [f64; 6] {
    let [xx, yy, zz, xy, yz, zx] = *t;
    let full = [[xx, xy, zx], [xy, yy, yz], [zx, yz, zz]];
    let mut half = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            half[i][j] =
                r[3 * i] * full[0][j] + r[3 * i + 1] * full[1][j] + r[3 * i + 2] * full[2][j];
        }
    }
    let entry = |i: usize, j: usize| {
        half[i][0] * r[3 * j] + half[i][1] * r[3 * j + 1] + half[i][2] * r[3 * j + 2]
    };
    [
        entry(0, 0),
        entry(1, 1),
        entry(2, 2),
        entry(0, 1),
        entry(1, 2),
        entry(2, 0),
    ]
}

/// `ω²` of an element's fastest vibration at most.
fn fastest(gradients: &[Vec3; 4], volume: f64, quarter: f64, law: &Law) -> (f64, f64) {
    let mut s = [0.0; 6];
    for g in gradients {
        s[0] += g[0] * g[0];
        s[1] += g[1] * g[1];
        s[2] += g[2] * g[2];
        s[3] += g[0] * g[1];
        s[4] += g[1] * g[2];
        s[5] += g[2] * g[0];
    }
    let trace = s[0] + s[1] + s[2];
    let mean = trace / 3.0;
    let spread = (s[0] - mean).powi(2)
        + (s[1] - mean).powi(2)
        + (s[2] - mean).powi(2)
        + 2.0 * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5]);
    // No eigenvalue of a 3×3 matrix is above its mean and this.
    let largest = mean + 2.0 * (spread / 6.0).sqrt();
    let scale = 1.0 / (volume * quarter);
    (
        scale * (law.lambda.max(0.0) * trace + 2.0 * law.mu * largest),
        scale * trace,
    )
}

impl Element {
    /// The strain increment of the step that ends now.
    fn strain(&mut self, nodes: &[u32], nodal: &Nodal) -> Option<(f64, f64)> {
        let at = self.nodes.map(|n| nodes[n as usize] as usize);
        let moved = at.map(|n| nodal.moved[n]);
        let middle = at.map(|n| v3::add_scaled(nodal.place[n], nodal.moved[n], -0.5));
        let (b, volume) = gradients(middle);
        // Not a number is no volume either.
        if volume.is_nan() || volume <= 0.0 {
            return None;
        }
        let mut g = [0.0; 9];
        for k in 1..4 {
            let d = v3::sub(moved[k], moved[0]);
            for i in 0..3 {
                for j in 0..3 {
                    g[3 * i + j] += d[i] * b[k][j];
                }
            }
        }
        self.gradient = g.map(|x| x / volume);
        Some((
            volume,
            self.gradient[0] + self.gradient[4] + self.gradient[8],
        ))
    }

    /// The stress after the step, the nodes' forces and the next step.
    fn stress(
        &mut self,
        nodes: &[u32],
        nodal: &Nodal,
        law: &Law,
        found: &mut Found,
    ) -> Option<([Vec3; 4], f64)> {
        let at = self.nodes.map(|n| nodes[n as usize] as usize);
        let (b, volume) = gradients(at.map(|n| nodal.place[n]));
        if volume.is_nan() || volume <= 0.0 {
            found.inverted = true;
            return None;
        }
        let g = &self.gradient;
        let trace = g[0] + g[4] + g[8];
        let swelling = 0.25 * at.iter().map(|n| nodal.swelling[*n]).sum::<f64>();
        let shared = trace / 3.0;
        let strain = [
            g[0] - shared,
            g[4] - shared,
            g[8] - shared,
            0.5 * (g[1] + g[3]),
            0.5 * (g[5] + g[7]),
            0.5 * (g[2] + g[6]),
        ];
        let mut deviator = turned(&self.stress, &turn(g));
        let before = (deviator[0] + deviator[1] + deviator[2]) / 3.0;
        for value in &mut deviator[..3] {
            *value -= before;
        }
        for (s, e) in deviator.iter_mut().zip(&strain) {
            *s += 2.0 * law.mu * e;
        }
        let mean = before + law.bulk * swelling;
        if law.curve.is_some() {
            let size = deviator[0] * deviator[0]
                + deviator[1] * deviator[1]
                + deviator[2] * deviator[2]
                + 2.0
                    * (deviator[3] * deviator[3]
                        + deviator[4] * deviator[4]
                        + deviator[5] * deviator[5]);
            let q = (1.5 * size).sqrt();
            let gamma = law.plastic_increment(q, self.plastic, nodal.step);
            if gamma > 0.0 {
                let left = 1.0 - 3.0 * law.mu * gamma / q;
                for value in &mut deviator {
                    *value *= left;
                }
                self.plastic += gamma;
                found.plastic += left * q * gamma * volume;
                self.damage += law.damage(gamma, mean, left * q);
                if self.damage >= 1.0 {
                    self.alive = false;
                    self.stress = [0.0; 6];
                    return None;
                }
            }
        }
        self.stress = deviator;
        for value in &mut self.stress[..3] {
            *value += mean;
        }
        // The next step and the viscosity.
        let (square, spread) = fastest(&b, volume, self.quarter, law);
        let omega = square.sqrt();
        let density = 4.0 * self.quarter / volume;
        let speed = ((law.lambda + 2.0 * law.mu) / density).sqrt();
        let length = 2.0 * speed / omega;
        let rate = if nodal.step > 0.0 {
            trace / nodal.step
        } else {
            0.0
        };
        let squeezing = (-rate).max(0.0);
        let thickness = density
            * length
            * (LINEAR_VISCOSITY * speed + QUADRATIC_VISCOSITY * length * squeezing);
        // `fastest` gives tr S times V/quarter over V²: the damping's own.
        let xi = 0.5 * thickness * spread / omega;
        let step = 2.0 / omega * ((1.0 + xi * xi).sqrt() - xi);
        // Not a number must not pass for a long step.
        if step.is_nan() || step < found.step {
            found.step = if step.is_nan() { 0.0 } else { step };
        }
        let push = thickness * squeezing;
        found.viscous += push * -trace.min(0.0) * volume;
        let [xx, yy, zz, xy, yz, zx] = self.stress;
        let (xx, yy, zz) = (xx - push, yy - push, zz - push);
        let force = b.map(|b| {
            [
                xx * b[0] + xy * b[1] + zx * b[2],
                xy * b[0] + yy * b[1] + yz * b[2],
                zx * b[0] + yz * b[1] + zz * b[2],
            ]
        });
        Some((force, volume))
    }
}

impl Block {
    fn work(&mut self, phase: Phase, nodal: &Nodal) {
        match phase {
            Phase::Strain => self.strains(nodal),
            Phase::Stress => self.stresses(nodal),
        }
    }

    fn strains(&mut self, nodal: &Nodal) {
        self.volume.fill(0.0);
        self.swelling.fill(0.0);
        self.found = Found::default();
        for element in self.elements.iter_mut().filter(|e| e.alive) {
            let Some((volume, trace)) = element.strain(&self.nodes, nodal) else {
                self.found.inverted = true;
                continue;
            };
            for n in element.nodes {
                self.volume[n as usize] += volume;
                self.swelling[n as usize] += volume * trace;
            }
        }
    }

    fn stresses(&mut self, nodal: &Nodal) {
        self.force.fill([0.0; 3]);
        self.broken.clear();
        if nodal.record {
            self.recorded.fill([0.0; 8]);
            self.peaks.fill((0.0, [0.0; 6]));
        }
        let mut found = Found {
            step: f64::INFINITY,
            ..Found::default()
        };
        for element in self.elements.iter_mut().filter(|e| e.alive) {
            let law = &self.laws[element.body as usize];
            let Some((force, volume)) = element.stress(&self.nodes, nodal, law, &mut found) else {
                if !element.alive {
                    self.broken.push(element.number);
                }
                continue;
            };
            for (n, f) in element.nodes.iter().zip(force) {
                let sum = &mut self.force[*n as usize];
                *sum = v3::add(*sum, f);
            }
            if nodal.record {
                let von_mises = SymTensor(element.stress).von_mises();
                for n in element.nodes {
                    let peak = &mut self.peaks[n as usize];
                    if von_mises > peak.0 {
                        *peak = (von_mises, element.stress);
                    }
                    let sum = &mut self.recorded[n as usize];
                    sum[0] += volume;
                    for (s, value) in sum[1..7].iter_mut().zip(&element.stress) {
                        *s += volume * value;
                    }
                    sum[7] += volume * element.plastic;
                }
            }
        }
        self.found = found;
    }
}

/// The bits of `x` spread out with two zeros between each.
fn spread_bits(x: u64) -> u64 {
    let mut x = x & 0x1f_ffff;
    x = (x | (x << 32)) & 0x001f_0000_0000_ffff;
    x = (x | (x << 16)) & 0x001f_0000_ff00_00ff;
    x = (x | (x << 8)) & 0x100f_00f0_0f00_f00f;
    x = (x | (x << 4)) & 0x10c3_0c30_c30c_30c3;
    (x | (x << 2)) & 0x1249_2492_4924_9249
}

/// The elements of `linear` in blocks of neighbours: in the order of a
/// Morton curve through their middles. `quarters` has each one's quarter of
/// its mass.
pub(super) fn blocks(mesh: &Mesh, linear: &Linear, laws: Vec<Law>, quarters: &[f64]) -> Vec<Block> {
    let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &linear.nodes {
        for k in 0..3 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    let side = (0..3)
        .map(|k| high[k] - low[k])
        .fold(f64::MIN_POSITIVE, f64::max);
    let mut order: Vec<(u64, u32)> = linear
        .tets
        .iter()
        .enumerate()
        .map(|(index, tet)| {
            let mut code = 0;
            for k in 0..3 {
                let middle = 0.25
                    * tet
                        .iter()
                        .map(|n| linear.nodes[*n as usize][k])
                        .sum::<f64>();
                let cell = ((middle - low[k]) / side * 1_048_575.0).clamp(0.0, 1_048_575.0);
                code |= spread_bits(cell as u64) << k;
            }
            (code, index as u32)
        })
        .collect();
    order.sort_unstable();
    let laws = Arc::new(laws);
    let mut local = vec![u32::MAX; linear.nodes.len()];
    order
        .chunks(BLOCK)
        .map(|chunk| {
            let mut nodes: Vec<u32> = Vec::new();
            let mut elements = Vec::with_capacity(chunk.len());
            for &(_, number) in chunk {
                let own = linear.tets[number as usize].map(|n| {
                    let seen = &mut local[n as usize];
                    if *seen == u32::MAX {
                        *seen = nodes.len() as u32;
                        nodes.push(n);
                    }
                    *seen
                });
                elements.push(Element {
                    nodes: own,
                    number,
                    body: mesh.elements[number as usize / PIECES].body as u32,
                    quarter: quarters[number as usize],
                    alive: true,
                    stress: [0.0; 6],
                    plastic: 0.0,
                    damage: 0.0,
                    gradient: [0.0; 9],
                });
            }
            for n in &nodes {
                local[*n as usize] = u32::MAX;
            }
            let count = nodes.len();
            Block {
                nodes,
                elements,
                laws: Arc::clone(&laws),
                volume: vec![0.0; count],
                swelling: vec![0.0; count],
                force: vec![[0.0; 3]; count],
                recorded: vec![[0.0; 8]; count],
                peaks: vec![(0.0, [0.0; 6]); count],
                broken: Vec::new(),
                found: Found::default(),
            }
        })
        .collect()
}

/// The longest step an element allows by its shape, before any viscosity.
pub(super) fn element_step(p: [Vec3; 4], quarter: f64, law: &Law) -> f64 {
    let (b, volume) = gradients(p);
    2.0 / fastest(&b, volume, quarter, law).0.sqrt()
}

struct Task {
    phase: Phase,
    nodal: Arc<Nodal>,
    blocks: Vec<Block>,
}

/// The threads that move the blocks, for the whole of a solve: a step is
/// too short to start threads for.
pub(super) struct Team {
    /// Each thread's blocks: block `i` is with thread `i` modulo their
    /// number. The first are the caller's own.
    parts: Vec<Vec<Block>>,
    links: Vec<(Sender<Task>, Receiver<Vec<Block>>)>,
}

fn stopped() -> FeaError {
    FeaError::Setup("a part of the solver stopped unexpectedly".to_owned())
}

impl Team {
    /// Runs `work` with `blocks` shared out over `threads` threads.
    pub fn with<R>(blocks: Vec<Block>, threads: usize, work: impl FnOnce(&mut Team) -> R) -> R {
        let threads = threads.clamp(1, blocks.len().max(1));
        let mut parts: Vec<Vec<Block>> = (0..threads).map(|_| Vec::new()).collect();
        for (index, block) in blocks.into_iter().enumerate() {
            parts[index % threads].push(block);
        }
        std::thread::scope(|scope| {
            let links = (1..threads)
                .map(|_| {
                    let (send, tasks) = channel::<Task>();
                    let (done, receive) = channel::<Vec<Block>>();
                    scope.spawn(move || {
                        while let Ok(Task {
                            phase,
                            nodal,
                            mut blocks,
                        }) = tasks.recv()
                        {
                            for block in &mut blocks {
                                block.work(phase, &nodal);
                            }
                            // Before the answer: the caller takes the nodes
                            // back as their only owner.
                            drop(nodal);
                            if done.send(blocks).is_err() {
                                break;
                            }
                        }
                    });
                    (send, receive)
                })
                .collect();
            let mut team = Team { parts, links };
            // The team's end closes the channels, which ends the threads.
            work(&mut team)
        })
    }

    /// One phase over every block.
    pub fn run(&mut self, phase: Phase, nodal: Nodal) -> Result<Nodal, FeaError> {
        let nodal = Arc::new(nodal);
        for (index, (send, _)) in self.links.iter().enumerate() {
            send.send(Task {
                phase,
                nodal: Arc::clone(&nodal),
                blocks: std::mem::take(&mut self.parts[index + 1]),
            })
            .map_err(|_| stopped())?;
        }
        for block in &mut self.parts[0] {
            block.work(phase, &nodal);
        }
        for (index, (_, receive)) in self.links.iter().enumerate() {
            self.parts[index + 1] = receive.recv().map_err(|_| stopped())?;
        }
        Arc::try_unwrap(nodal).map_err(|_| stopped())
    }

    /// The blocks in their order.
    pub fn blocks(&self) -> impl Iterator<Item = &Block> {
        let threads = self.parts.len();
        let count = self.parts.iter().map(Vec::len).sum::<usize>();
        (0..count).map(move |index| &self.parts[index % threads][index / threads])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gradients_are_those_of_the_shape_functions() {
        let p = [
            [0.1, 0.0, 0.0],
            [2.0, 0.1, 0.0],
            [0.0, 1.5, 0.2],
            [0.1, 0.0, 1.0],
        ];
        let (b, volume) = gradients(p);
        assert!(volume > 0.0);
        for (i, g) in b.iter().enumerate() {
            for (j, q) in p.iter().enumerate() {
                let along = v3::dot(*g, v3::sub(*q, p[(i + 1) % 4])) / volume;
                let wanted = if i == j { 1.0 } else { 0.0 };
                assert!((along - wanted).abs() < 1e-12, "{i} {j}: {along}");
            }
        }
    }

    #[test]
    fn a_turn_keeps_lengths_and_turns_the_right_way() {
        // A small rotation about Z: u = θ × x.
        let angle = 0.02;
        let g = [0.0, -angle, 0.0, angle, 0.0, 0.0, 0.0, 0.0, 0.0];
        let r = turn(&g);
        for i in 0..3 {
            for j in 0..3 {
                let dot: f64 = (0..3).map(|k| r[3 * i + k] * r[3 * j + k]).sum();
                assert!((dot - f64::from(u8::from(i == j))).abs() < 1e-14);
            }
        }
        assert!((r[3] - angle).abs() < 1e-5 && (r[1] + angle).abs() < 1e-5);
        // Tension along X becomes tension along the turned X.
        let t = turned(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0], &r);
        assert!((t[0] - r[0] * r[0]).abs() < 1e-14);
        assert!((t[3] - r[0] * r[3]).abs() < 1e-14);
    }

    #[test]
    fn bits_are_spread_apart() {
        assert_eq!(spread_bits(0b111), 0b100_1001);
        assert_eq!(spread_bits(1 << 20), 1 << 60);
    }
}
