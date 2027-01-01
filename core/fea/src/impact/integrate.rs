// SPDX-License-Identifier: MIT
//! The impact's steps: central differences in the order of box 6.1 of
//! Belytschko, Liu, Moran and Elkhodary (2014), with the speeds at the
//! middles of the steps.
//!
//! The energies are the solve's own check. The work of the elements'
//! forces, of gravity and of contact is summed by the trapezoidal rule; the
//! floor and the supports change the speeds, and what they take follows
//! from the change and the mean of the speeds before and after it. Their sum
//! with the energy of motion must stay what it was at the start.

use std::time::Instant;

use mitcad_vec3::{self as v3, Vec3};

use super::blocks::{Nodal, Phase, Team, blocks, element_step};
use super::contact::{Bodies, FlyingBall, Tie, ties};
use super::estimate::{Estimate, Impact, settling, solve_seconds, threads_for};
use super::linear::{Linear, PIECES, facets};
use super::material::{BodyLaw, Law};
use super::results::{
    BodyImpact, BrokenElement, END, Energies, Frame, HIGHEST, ImpactResults, Peak, case_of,
    outside_area, shape_change,
};
use super::{ImpactProblem, MAX_FRAMES, SAMPLES, automatic_end};
use crate::analysis::StaticSolution;
use crate::constraints::Constraints;
use crate::control::{Control, Stage};
use crate::error::FeaError;
use crate::material::Material;
use crate::mesh::Mesh;
use crate::setup::SupportKind;
use crate::solver::Method;
use crate::tensor::SymTensor;

/// The stresses are looked at every this many steps for the highest: a wave
/// takes about as many to pass an element.
const LOOK: usize = 8;
/// Steps between looks at the cancel flag.
const CANCEL: usize = 16;
/// A step this much shorter than the first one means an element is squashed
/// flat.
const SQUASHED: f64 = 1e-3;
/// The most steps a solve takes.
const MAX_STEPS: usize = 50_000_000;

/// What an impact analysis answers.
#[derive(Clone, Debug, PartialEq)]
pub struct ImpactSolution {
    /// The problem's mesh, some mid nodes moved onto their edges' middles
    /// ([`ImpactResults::straightened`]).
    pub mesh: Mesh,
    /// The cases [`HIGHEST`] and [`END`].
    pub solution: StaticSolution,
    pub impact: ImpactResults,
}

fn finite(v: Vec3) -> bool {
    v.iter().all(|x| x.is_finite())
}

/// The floor where the bodies first touch it.
#[derive(Clone, Copy)]
struct Ground {
    normal: Vec3,
    level: f64,
    friction: f64,
}

/// A problem checked and made ready to move.
pub(super) struct Setup {
    pub linear: Linear,
    laws: Vec<Law>,
    /// A quarter of each linear element's mass, with what scaling added.
    quarters: Vec<f64>,
    /// The nodes' masses.
    masses: Vec<f64>,
    /// The bodies' masses without what was added.
    body_masses: Vec<f64>,
    added: f64,
    constraints: Constraints,
    ground: Option<Ground>,
    ball: Option<FlyingBall>,
    /// The nodes' speeds at the start.
    speeds: Vec<Vec3>,
    /// The first step.
    step: f64,
    impact: Impact,
    end: f64,
}

/// The material of body `index`.
fn material_of(problem: &ImpactProblem, index: usize) -> Result<&Material, FeaError> {
    let body = &problem.bodies[index];
    problem
        .materials
        .get(body.material)
        .ok_or_else(|| FeaError::Material(format!("body {} has no material", body.name)))
}

fn bad(text: &str) -> FeaError {
    FeaError::Setup(text.to_owned())
}

fn inverted() -> FeaError {
    bad(
        "an element is turned inside out where the body is crushed: make the elements smaller there, or give the material the strain it breaks at",
    )
}

/// The supports, refused where one gives or moves.
fn supports(problem: &ImpactProblem, mesh: &Mesh) -> Result<Constraints, FeaError> {
    for support in &problem.supports {
        let moves = match &support.kind {
            SupportKind::Elastic { .. } => {
                return Err(FeaError::Setup(format!(
                    "support {} gives; an impact takes supports that hold",
                    support.name
                )));
            }
            SupportKind::Displacement { values, .. } => {
                values.iter().flatten().any(|value| *value != 0.0)
            }
            _ => false,
        };
        if moves {
            return Err(FeaError::Setup(format!(
                "support {} moves the bodies; an impact takes supports that hold them where they are",
                support.name
            )));
        }
    }
    Constraints::build(mesh, &problem.supports)
}

impl Setup {
    pub fn of(problem: &ImpactProblem) -> Result<Self, FeaError> {
        let mesh = &problem.mesh;
        mesh.validate(problem.bodies.len())?;
        if mesh.elements.is_empty() {
            return Err(bad("there is no body to solve"));
        }
        let settings = &problem.settings;
        if !(settings.step_share > 0.0 && settings.step_share <= 1.0) {
            return Err(bad(
                "the share of the longest step must be above 0 and at most 1",
            ));
        }
        if settings.friction.is_nan() || settings.friction < 0.0 {
            return Err(bad("the coefficient of friction must not be negative"));
        }
        if !(1..=MAX_FRAMES).contains(&settings.frames) {
            return Err(FeaError::Setup(format!(
                "an impact keeps 1 to {MAX_FRAMES} moments"
            )));
        }
        if !finite(problem.gravity) || !problem.velocities.iter().copied().all(finite) {
            return Err(bad("the bodies' speeds must be numbers"));
        }
        let mut laws = Vec::with_capacity(problem.bodies.len());
        let mut densities = Vec::with_capacity(problem.bodies.len());
        let elastic = BodyLaw::default();
        for index in 0..problem.bodies.len() {
            let material = material_of(problem, index)?;
            laws.push(Law::of(
                material,
                problem.laws.get(index).unwrap_or(&elastic),
            )?);
            let density = material.required_density()?;
            if density <= 0.0 {
                return Err(FeaError::Material(format!(
                    "the density of {} must be above 0: an impact is about its mass",
                    material.name
                )));
            }
            densities.push(density);
        }
        let linear = Linear::of(mesh)?;
        let body_of = |tet: usize| mesh.elements[tet / PIECES].body;
        // Masses and the longest step, elements that allow only a shorter
        // one made heavier when asked.
        let mut quarters = Vec::with_capacity(linear.tets.len());
        let mut masses = vec![0.0; linear.nodes.len()];
        let mut body_masses = vec![0.0; problem.bodies.len()];
        let (mut added, mut volume) = (0.0, 0.0);
        let mut step = f64::INFINITY;
        if let Some(target) = settings.mass_scaling
            && !(target.is_finite() && target > 0.0)
        {
            return Err(bad("the time step of mass scaling must be above 0"));
        }
        for (index, tet) in linear.tets.iter().enumerate() {
            let body = body_of(index);
            let size = linear.six_volumes(index, &linear.nodes) / 6.0;
            volume += size;
            let mut quarter = 0.25 * densities[body] * size;
            body_masses[body] += 4.0 * quarter;
            let corners = tet.map(|n| linear.nodes[n as usize]);
            let mut own = settings.step_share * element_step(corners, quarter, &laws[body]);
            if let Some(target) = settings.mass_scaling
                && own < target
            {
                let heavier = quarter * (target / own).powi(2);
                added += 4.0 * (heavier - quarter);
                quarter = heavier;
                own = target;
            }
            step = step.min(own);
            quarters.push(quarter);
            for n in tet {
                masses[*n as usize] += quarter;
            }
        }
        if !(step.is_finite() && step > 0.0) {
            return Err(FeaError::InvalidMesh(
                "an element is inverted or flat; try another element size".to_owned(),
            ));
        }
        let constraints = supports(problem, mesh)?;
        let node_bodies = mesh.node_bodies();
        let speeds: Vec<Vec3> = node_bodies
            .iter()
            .map(|body| problem.velocities.get(*body).copied().unwrap_or_default())
            .collect();
        let ground = match &problem.floor {
            None => None,
            Some(floor) => {
                let normal =
                    v3::unit(floor.normal).ok_or_else(|| bad("the floor has no direction"))?;
                if floor.friction.is_nan() || floor.friction < 0.0 {
                    return Err(bad("the coefficient of friction must not be negative"));
                }
                let level = linear
                    .nodes
                    .iter()
                    .map(|p| v3::dot(*p, normal))
                    .fold(f64::INFINITY, f64::min);
                Some(Ground {
                    normal,
                    level,
                    friction: floor.friction,
                })
            }
        };
        let ball = problem
            .ball
            .as_ref()
            .map(|ball| FlyingBall::of(ball, &linear.nodes))
            .transpose()?;
        // What is stopped, for the time it takes.
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &linear.nodes {
            for k in 0..3 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
        let fastest = problem
            .velocities
            .iter()
            .map(|v| v3::norm(*v))
            .fold(0.0, f64::max);
        let impact = Impact {
            mass: ball.map_or_else(|| body_masses.iter().sum::<f64>(), |b| b.mass),
            speed: ball.map_or(fastest, |b| v3::norm(b.velocity)),
            ball: ball.map(|b| b.radius),
            volume,
            area: outside_area(mesh, &linear),
            diagonal: v3::distance(low, high),
        };
        let end = match settings.end {
            Some(end) if end.is_finite() && end > 0.0 => end,
            Some(_) => return Err(bad("the time to solve must be above 0")),
            None => automatic_end(&impact, problem.materials.iter()).ok_or_else(|| {
                bad("nothing moves at the start, so the time to solve must be given")
            })?,
        };
        Ok(Self {
            linear,
            laws,
            quarters,
            masses,
            body_masses,
            added,
            constraints,
            ground,
            ball,
            speeds,
            step,
            impact,
            end,
        })
    }

    /// What the solve will be.
    pub fn estimate(&self, problem: &ImpactProblem) -> Estimate {
        let elements = self.linear.tets.len() as f64;
        let steps = (self.end / self.step).ceil();
        let whole = solve_seconds(elements, steps);
        // Fewer threads than it would take by itself.
        let own = threads_for(self.linear.tets.len());
        let slower = problem
            .settings
            .threads
            .map_or(1.0, |t| (own as f64 / t.max(1) as f64).max(1.0));
        Estimate {
            end: self.end,
            automatic: problem.settings.end.is_none(),
            step: self.step,
            steps,
            elements,
            seconds: whole * slower,
        }
    }

    fn held(&self, node: usize) -> bool {
        self.constraints
            .bases
            .get(node)
            .is_some_and(|b| b.fixed > 0)
    }
}

/// Checks a problem without solving it.
pub fn precheck_impact(problem: &ImpactProblem) -> Result<(), FeaError> {
    Setup::of(problem).map(|_| ())
}

/// The works done since the start.
#[derive(Clone, Copy, Debug, Default)]
struct Works {
    /// On the elements.
    inner: f64,
    plastic: f64,
    viscous: f64,
    gravity: f64,
    /// On the bodies and the ball by contact.
    contact: f64,
    /// Taken by the floor and the supports.
    landing: f64,
    /// Taken by friction on the floor and between the bodies.
    floor_friction: f64,
    body_friction: f64,
}

/// The pushes since the last point of the curves.
#[derive(Clone, Copy, Debug, Default)]
struct Pushes {
    floor: f64,
    ball: Vec3,
    supports: Vec3,
}

/// A solve as it goes.
struct Run<'a> {
    problem: &'a ImpactProblem,
    setup: &'a Setup,
    node_bodies: Vec<usize>,
    /// The nodes' masses as they move: a tied node's is with its triangle.
    moving: Vec<f64>,
    ties: Vec<Tie>,
    /// The nodes the ball and the other bodies push: 0 where one is tied.
    struck: Vec<f64>,
    bodies: Option<Bodies>,
    ball: Option<FlyingBall>,
    speeds: Vec<Vec3>,
    /// How far each node has come.
    moved: Vec<Vec3>,
    /// The elements' and the contacts' forces, now and a step before.
    pull: Vec<Vec3>,
    pull_before: Vec<Vec3>,
    push: Vec<Vec3>,
    push_before: Vec<Vec3>,
    /// What moves each node: the contacts' forces less the elements'.
    load: Vec<Vec3>,
    works: Works,
    kinetic: f64,
    kinetic_start: f64,
    pushes: Pushes,
    momenta: Vec<Vec3>,
    /// The bodies' masses as they move, with what scaling added.
    weights: Vec<f64>,
    time: f64,
    end: f64,
    steps: usize,
    shortest: f64,
    gone: Vec<bool>,
    highest: Vec<f64>,
    highest_stress: Vec<[f64; 6]>,
    highest_shape: Vec<Vec3>,
    results: ImpactResults,
    /// The nodes' volumes, stresses and plastic strains when looked at.
    looked: Vec<[f64; 8]>,
    /// The most stressed element's von Mises stress and stress at each.
    peaks: Vec<(f64, [f64; 6])>,
    hits: Vec<(usize, Vec3)>,
}

impl<'a> Run<'a> {
    fn new(problem: &'a ImpactProblem, setup: &'a Setup) -> Result<Self, FeaError> {
        let mesh = &problem.mesh;
        let count = setup.linear.nodes.len();
        let (ties, joined) = ties(mesh, &setup.linear, &problem.contacts, |n| setup.held(n))?;
        let mut moving = setup.masses.clone();
        let mut struck = setup.masses.clone();
        let mut tied = vec![false; count];
        for tie in &ties {
            let node = tie.node as usize;
            for (n, w) in tie.to.iter().zip(tie.weights) {
                moving[*n as usize] += w * setup.masses[node];
            }
            moving[node] = 0.0;
            struck[node] = 0.0;
            tied[node] = true;
        }
        let bodies = Bodies::of(
            mesh,
            &setup.linear,
            facets(mesh, &setup.linear),
            &problem.contacts,
            &joined,
            problem.bodies.len(),
            problem.settings.friction,
            &tied,
        );
        let node_bodies = mesh.node_bodies();
        let mut momenta = vec![[0.0; 3]; problem.bodies.len()];
        let mut weights = vec![0.0; problem.bodies.len()];
        let mut kinetic = setup
            .ball
            .map_or(0.0, |b| 0.5 * b.mass * v3::dot(b.velocity, b.velocity));
        for (node, speed) in setup.speeds.iter().enumerate() {
            let mass = setup.masses[node];
            let sum = &mut momenta[node_bodies[node]];
            *sum = v3::add_scaled(*sum, *speed, mass);
            weights[node_bodies[node]] += mass;
            kinetic += 0.5 * mass * v3::dot(*speed, *speed);
        }
        let results = ImpactResults {
            planned: setup.end,
            automatic: problem.settings.end.is_none(),
            elements: setup.linear.tets.len(),
            straightened: setup.linear.straightened,
            added_mass: setup.added,
            mass: setup.body_masses.iter().sum(),
            bodies: setup
                .laws
                .iter()
                .zip(&setup.body_masses)
                .enumerate()
                .map(|(index, (law, mass))| {
                    let material = material_of(problem, index).ok();
                    BodyImpact {
                        mass: *mass,
                        yields: law.curve.is_some(),
                        breaks: law.breaking.is_some(),
                        follows_speed: law.rate.is_some_and(|r| r.coefficient > 0.0),
                        elastic: material.map_or([0.0; 2], |m| {
                            [
                                m.youngs_modulus.unwrap_or(0.0),
                                m.poisson_ratio.unwrap_or(0.0),
                            ]
                        }),
                        ..BodyImpact::default()
                    }
                })
                .collect(),
            highest_times: vec![0.0; count],
            ..ImpactResults::default()
        };
        Ok(Self {
            problem,
            setup,
            node_bodies,
            moving,
            ties,
            struck,
            bodies,
            ball: setup.ball,
            speeds: setup.speeds.clone(),
            moved: vec![[0.0; 3]; count],
            pull: vec![[0.0; 3]; count],
            pull_before: vec![[0.0; 3]; count],
            push: vec![[0.0; 3]; count],
            push_before: vec![[0.0; 3]; count],
            load: vec![[0.0; 3]; count],
            works: Works::default(),
            kinetic,
            kinetic_start: kinetic,
            pushes: Pushes::default(),
            momenta,
            weights,
            time: 0.0,
            end: setup.end,
            steps: 0,
            shortest: f64::INFINITY,
            gone: vec![false; setup.linear.tets.len()],
            highest: vec![0.0; count],
            highest_stress: vec![[0.0; 6]; count],
            highest_shape: vec![[0.0; 3]; count],
            results,
            looked: vec![[0.0; 8]; count],
            peaks: vec![(0.0, [0.0; 6]); count],
            hits: Vec::new(),
        })
    }

    /// The steps from the start to the end.
    fn go(&mut self, team: &mut Team, control: &Control) -> Result<(), FeaError> {
        let count = self.moved.len();
        let mut nodal = Nodal {
            place: self.setup.linear.nodes.clone(),
            moved: vec![[0.0; 3]; count],
            swelling: vec![0.0; count],
            step: 0.0,
            record: true,
        };
        let sample = self.end / SAMPLES as f64;
        let frame = self.end / self.problem.settings.frames as f64;
        let (mut next_sample, mut next_frame) = (0.0, 0.0);
        let mut sampled = 0.0;
        let mut volumes = vec![0.0; count];
        loop {
            if self.steps.is_multiple_of(CANCEL) {
                control.check()?;
                control.report(Stage::Solve, self.time / self.end);
            }
            let last = self.time >= self.end * (1.0 - 1e-9);
            let samples = last || self.time >= next_sample;
            let frames = last || self.time >= next_frame;
            // The strains and the nodes' volume strains.
            nodal = team.run(Phase::Strain, nodal)?;
            volumes.fill(0.0);
            nodal.swelling.fill(0.0);
            for block in team.blocks() {
                if block.found.inverted {
                    return Err(inverted());
                }
                for ((n, volume), swelling) in
                    block.nodes.iter().zip(&block.volume).zip(&block.swelling)
                {
                    volumes[*n as usize] += volume;
                    nodal.swelling[*n as usize] += swelling;
                }
            }
            for (swelling, volume) in nodal.swelling.iter_mut().zip(&volumes) {
                *swelling = if *volume > 0.0 {
                    *swelling / volume
                } else {
                    0.0
                };
            }
            nodal.record = samples || frames || self.steps.is_multiple_of(LOOK);
            // The stresses, forces and the next step.
            nodal = team.run(Phase::Stress, nodal)?;
            let longest = self.collect(team, &nodal)?;
            if nodal.record {
                self.look(team, frames);
            }
            let mut step = self.problem.settings.step_share * longest;
            if step < SQUASHED * self.setup.step {
                return Err(bad(
                    "an element is squashed flat where the body is crushed: make the elements larger there, or give the material the strain it breaks at",
                ));
            }
            if !step.is_finite() {
                // Everything broke: nothing is left to bound the step.
                step = self.setup.step;
            }
            let left = self.end - self.time;
            if !last {
                if step >= left {
                    step = left;
                } else if 2.0 * step > left {
                    step = 0.5 * left;
                }
            }
            let touched = self.touch(&nodal, step);
            let landed = self.turn(nodal.step, step, &nodal.place);
            if touched || landed {
                let first = self.results.touched.map_or(self.time, |t| t[0]);
                self.results.touched = Some([first, self.time]);
            }
            if samples {
                self.sample(self.time - sampled);
                sampled = self.time;
                next_sample += sample * ((self.time - next_sample) / sample).floor().max(0.0);
                next_sample += sample;
            }
            if frames {
                next_frame += frame * ((self.time - next_frame) / frame).floor().max(0.0);
                next_frame += frame;
            }
            if last {
                break;
            }
            if samples && self.results.automatic && self.over(&nodal.place) {
                // One more step, whose end is kept as the last moment.
                self.end = self.time + step;
            }
            if self.steps >= MAX_STEPS {
                return Err(bad(
                    "the time is too long for the smallest element: solve a shorter time, or make the elements larger",
                ));
            }
            self.shortest = self.shortest.min(step);
            self.steps += 1;
            self.time += step;
            self.advance(&mut nodal, step);
        }
        control.report(Stage::Solve, 1.0);
        Ok(())
    }

    /// The blocks' forces at the nodes, their works, and the longest step
    /// they allow.
    fn collect(&mut self, team: &Team, nodal: &Nodal) -> Result<f64, FeaError> {
        std::mem::swap(&mut self.pull, &mut self.pull_before);
        self.pull.fill([0.0; 3]);
        let mut longest = f64::INFINITY;
        for block in team.blocks() {
            if block.found.inverted {
                return Err(inverted());
            }
            longest = longest.min(block.found.step);
            self.works.plastic += block.found.plastic;
            self.works.viscous += block.found.viscous;
            for (n, force) in block.nodes.iter().zip(&block.force) {
                let sum = &mut self.pull[*n as usize];
                *sum = v3::add(*sum, *force);
            }
            for number in &block.broken {
                self.gone[*number as usize] = true;
                self.results.broken.push(BrokenElement {
                    number: *number,
                    time: self.time,
                });
                let body = self.problem.mesh.elements[*number as usize / PIECES].body;
                self.results.bodies[body].broken += 1;
            }
        }
        let gravity = self.problem.gravity;
        for (node, moved) in nodal.moved.iter().enumerate() {
            let mean = v3::combine(self.pull[node], 0.5, self.pull_before[node], 0.5);
            self.works.inner += v3::dot(mean, *moved);
            self.works.gravity += self.setup.masses[node] * v3::dot(gravity, *moved);
        }
        Ok(longest)
    }

    /// The stresses at the nodes: the highest so far, and the moment kept
    /// when `keep`.
    ///
    /// The highest is the most stressed element's around the node. Their mean,
    /// which the moments keep, is lower where they are pulled in different
    /// ways: at a corner that yields it lies below the yield stress.
    fn look(&mut self, team: &Team, keep: bool) {
        self.looked.fill([0.0; 8]);
        self.peaks.fill((0.0, [0.0; 6]));
        for block in team.blocks() {
            for (n, values) in block.nodes.iter().zip(&block.recorded) {
                for (sum, value) in self.looked[*n as usize].iter_mut().zip(values) {
                    *sum += value;
                }
            }
            for (n, peak) in block.nodes.iter().zip(&block.peaks) {
                let highest = &mut self.peaks[*n as usize];
                if peak.0 > highest.0 {
                    *highest = *peak;
                }
            }
        }
        let mut risen = false;
        for (node, values) in self.looked.iter_mut().enumerate() {
            let volume = values[0];
            if volume > 0.0 {
                for value in &mut values[1..] {
                    *value /= volume;
                }
            }
            let (von_mises, stress) = self.peaks[node];
            if von_mises > self.highest[node] {
                self.highest[node] = von_mises;
                self.highest_stress[node] = stress;
                self.results.highest_times[node] = self.time as f32;
                if von_mises > self.results.highest.value {
                    self.results.highest = Peak {
                        value: von_mises,
                        time: self.time,
                    };
                    self.results.highest_node = node;
                    risen = true;
                }
            }
            let body = &mut self.results.bodies[self.node_bodies[node]];
            if values[7] > body.plastic {
                body.plastic = values[7];
                body.plastic_node = node;
            }
        }
        if risen {
            self.highest_shape.clone_from(&self.moved);
        }
        if keep {
            let yields = self.results.bodies.iter().any(|b| b.yields);
            self.results.frames.push(Frame {
                time: self.time,
                displacement: self.moved.iter().map(|u| u.map(|x| x as f32)).collect(),
                stress: self
                    .looked
                    .iter()
                    .map(|v| [1, 2, 3, 4, 5, 6].map(|k| v[k] as f32))
                    .collect(),
                plastic: if yields {
                    self.looked.iter().map(|v| v[7] as f32).collect()
                } else {
                    Vec::new()
                },
            });
        }
    }

    /// The forces of the ball and between the bodies for the next `step`,
    /// and their work in the last one. Whether the ball touched, or the
    /// bodies did where there is neither ball nor floor.
    fn touch(&mut self, nodal: &Nodal, step: f64) -> bool {
        if self.ball.is_none() && self.bodies.is_none() {
            return false;
        }
        std::mem::swap(&mut self.push, &mut self.push_before);
        self.push.fill([0.0; 3]);
        let mut touched = false;
        if let Some(ball) = &mut self.ball {
            let before = ball.force;
            touched = ball.push(
                &nodal.place,
                &self.struck,
                step,
                &mut self.push,
                &mut self.hits,
            );
            let came = v3::scale(ball.velocity, nodal.step);
            let mean = v3::combine(before, 0.5, ball.force, 0.5);
            self.works.contact += v3::dot(mean, came);
        }
        if let Some(bodies) = &mut self.bodies {
            let gone = &self.gone;
            let touch = bodies.push(
                &nodal.place,
                &nodal.moved,
                &self.setup.masses,
                step,
                &|tet| gone[tet as usize],
                &mut self.push,
            );
            self.works.body_friction += touch.friction;
            if self.setup.ground.is_none() && self.ball.is_none() {
                touched |= touch.touched;
            }
        }
        for (node, moved) in nodal.moved.iter().enumerate() {
            let mean = v3::combine(self.push[node], 0.5, self.push_before[node], 0.5);
            self.works.contact += v3::dot(mean, *moved);
        }
        touched
    }

    /// The nodes' speeds in the middle of the next `step` from those in the
    /// middle of the one `before`, with the supports and the floor. Whether
    /// a node landed on the floor.
    fn turn(&mut self, before: f64, step: f64, places: &[Vec3]) -> bool {
        let half = 0.5 * (before + step);
        let gravity = self.problem.gravity;
        for (load, (push, pull)) in self.load.iter_mut().zip(self.push.iter().zip(&self.pull)) {
            *load = v3::sub(*push, *pull);
        }
        // A tied node's forces are its triangle's.
        for tie in &self.ties {
            let own = self.load[tie.node as usize];
            for (n, w) in tie.to.iter().zip(tie.weights) {
                let sum = &mut self.load[*n as usize];
                *sum = v3::add_scaled(*sum, own, w);
            }
        }
        let mut landed = false;
        let mut kinetic = 0.0;
        for node in 0..self.speeds.len() {
            let mass = self.moving[node];
            if mass <= 0.0 {
                continue;
            }
            let earlier = self.speeds[node];
            let free = v3::add_scaled(
                v3::add_scaled(earlier, self.load[node], half / mass),
                gravity,
                half,
            );
            let mut speed = free;
            let basis = &self.setup.constraints.bases[node];
            if basis.fixed > 0 {
                for axis in &basis.axes[..basis.fixed] {
                    speed = v3::add_scaled(speed, *axis, -v3::dot(speed, *axis));
                }
                self.pushes.supports =
                    v3::add_scaled(self.pushes.supports, v3::sub(speed, free), mass);
            }
            let standing = speed;
            let mut rubbed = [0.0; 3];
            if let Some(ground) = &self.setup.ground {
                let gap = (v3::dot(places[node], ground.normal) - ground.level).max(0.0);
                let down = v3::dot(speed, ground.normal);
                if gap + step * down < 0.0 {
                    let stop = -gap / step - down;
                    speed = v3::add_scaled(speed, ground.normal, stop);
                    self.pushes.floor += mass * stop;
                    landed = true;
                    let along =
                        v3::add_scaled(speed, ground.normal, -v3::dot(speed, ground.normal));
                    let slide = v3::norm(along);
                    if slide > 0.0 && ground.friction > 0.0 {
                        let share = (ground.friction * stop / slide).min(1.0);
                        rubbed = v3::scale(along, -share);
                        speed = v3::add(speed, rubbed);
                    }
                }
            }
            let mean = v3::combine(earlier, 0.5, speed, 0.5);
            let taken = -mass * v3::dot(v3::sub(speed, free), mean);
            let friction = -mass * v3::dot(rubbed, mean);
            if speed != standing || basis.fixed > 0 {
                self.works.landing += taken - friction;
                self.works.floor_friction += friction;
            }
            kinetic += 0.5 * mass * v3::dot(mean, mean);
            self.speeds[node] = speed;
        }
        for tie in &self.ties {
            let mut speed = [0.0; 3];
            for (n, w) in tie.to.iter().zip(tie.weights) {
                speed = v3::add_scaled(speed, self.speeds[*n as usize], w);
            }
            self.speeds[tie.node as usize] = speed;
        }
        if let Some(ball) = &mut self.ball {
            let velocity = v3::add_scaled(ball.velocity, ball.force, half / ball.mass);
            let mean = v3::combine(ball.velocity, 0.5, velocity, 0.5);
            kinetic += 0.5 * ball.mass * v3::dot(mean, mean);
            ball.velocity = velocity;
            self.pushes.ball = v3::add_scaled(self.pushes.ball, ball.force, half);
        }
        self.kinetic = kinetic;
        landed
    }

    /// Moves everything through the step.
    fn advance(&mut self, nodal: &mut Nodal, step: f64) {
        for (node, speed) in self.speeds.iter().enumerate() {
            let moved = v3::scale(*speed, step);
            nodal.moved[node] = moved;
            self.moved[node] = v3::add(self.moved[node], moved);
            nodal.place[node] = v3::add(self.setup.linear.nodes[node], self.moved[node]);
        }
        nodal.step = step;
        if let Some(ball) = &mut self.ball {
            ball.centre = v3::add_scaled(ball.centre, ball.velocity, step);
        }
    }

    /// A point of the curves, `since` after the one before.
    fn sample(&mut self, since: f64) {
        let mean = |push: f64| if since > 0.0 { push / since } else { 0.0 };
        let mut momenta = vec![[0.0; 3]; self.momenta.len()];
        for (node, speed) in self.speeds.iter().enumerate() {
            let sum = &mut momenta[self.node_bodies[node]];
            *sum = v3::add_scaled(*sum, *speed, self.setup.masses[node]);
        }
        let history = &mut self.results.history;
        history.times.push(self.time);
        let floor = mean(self.pushes.floor);
        let ball = mean(v3::norm(self.pushes.ball));
        history.floor.push(floor);
        history.ball.push(ball);
        history.supports.push(mean(v3::norm(self.pushes.supports)));
        for (index, body) in self.results.bodies.iter_mut().enumerate() {
            let change = v3::norm(v3::sub(momenta[index], self.momenta[index]));
            // The first point is at the start, where nothing has happened.
            let value = mean(change) / self.weights[index].max(f64::MIN_POSITIVE);
            history.accelerations.push(value);
            if value > body.acceleration.value {
                body.acceleration = Peak {
                    value,
                    time: self.time,
                };
            }
        }
        for (peak, value) in [
            (&mut self.results.floor_force, floor),
            (&mut self.results.ball_force, ball),
        ] {
            if value > peak.value {
                *peak = Peak {
                    value,
                    time: self.time,
                };
            }
        }
        // At the start the first step's push is already in both: it belongs to
        // the next point.
        if since > 0.0 {
            self.momenta = momenta;
            self.pushes = Pushes::default();
        }
        let works = &self.works;
        let friction = works.floor_friction + works.body_friction;
        let elastic = works.inner - works.plastic - works.viscous;
        let contact = -works.contact - works.body_friction;
        let held = self.kinetic
            + elastic
            + works.plastic
            + works.viscous
            + works.landing
            + friction
            + contact;
        history.energies.push(Energies {
            kinetic: self.kinetic,
            elastic,
            plastic: works.plastic,
            viscous: works.viscous,
            landing: works.landing,
            friction,
            contact,
            gravity: works.gravity,
            missing: self.kinetic_start + works.gravity - held,
        });
    }

    /// Whether the impact is over: nothing has touched for the time the
    /// bodies ring, and nothing is on its way to the floor again.
    fn over(&self, places: &[Vec3]) -> bool {
        let Some([_, touched]) = self.results.touched else {
            return false;
        };
        let quiet = settling(&self.setup.impact, self.problem.materials.iter());
        if self.time - touched <= quiet {
            return false;
        }
        let Some(ground) = &self.setup.ground else {
            return true;
        };
        let left = self.setup.end - self.time;
        places.iter().zip(&self.speeds).all(|(place, speed)| {
            let gap = v3::dot(*place, ground.normal) - ground.level;
            gap + left * v3::dot(*speed, ground.normal) > 0.0
        })
    }

    /// The change of shape the bodies that yielded are left with: the mean
    /// over the last moments kept, so that their ringing falls out of it.
    fn left_with(&mut self) {
        if self.results.bodies.iter().all(|b| b.plastic <= 0.0) {
            return;
        }
        let places = &self.setup.linear.nodes;
        let quiet = self.results.touched.map_or(0.0, |t| t[1]);
        let free = self
            .results
            .frames
            .iter()
            .filter(|f| f.time > quiet)
            .count()
            .clamp(1, 10);
        let from = self.results.frames.len().saturating_sub(free);
        let mut sum = vec![[0.0; 3]; places.len()];
        let kept = &self.results.frames[from..];
        for frame in kept {
            let moved: Vec<Vec3> = frame
                .displacement
                .iter()
                .map(|u| u.map(f64::from))
                .collect();
            for (index, body) in self.results.bodies.iter().enumerate() {
                if body.plastic <= 0.0 {
                    continue;
                }
                let nodes: Vec<usize> = (0..places.len())
                    .filter(|n| self.node_bodies[*n] == index)
                    .collect();
                let change = shape_change(places, &moved, &self.setup.masses, &nodes);
                for (n, u) in nodes.iter().zip(change) {
                    sum[*n] = v3::add_scaled(sum[*n], u, 1.0 / kept.len() as f64);
                }
            }
        }
        for (node, change) in sum.iter().enumerate() {
            let size = v3::norm(*change);
            let body = &mut self.results.bodies[self.node_bodies[node]];
            // A node whose elements all broke flies on its own.
            if size > body.permanent && self.looked[node][0] > 0.0 {
                body.permanent = size;
                body.permanent_node = node;
            }
        }
        self.results.permanent = sum.iter().map(|u| u.map(|x| x as f32)).collect();
    }

    fn finish(mut self, estimate: &Estimate, started: Instant) -> ImpactSolution {
        self.left_with();
        let mut mesh = self.problem.mesh.clone();
        mesh.nodes.clone_from(&self.setup.linear.nodes);
        let mut results = self.results;
        results.end = self.time;
        results.steps = self.steps;
        results.shortest_step = if self.shortest.is_finite() {
            self.shortest
        } else {
            0.0
        };
        // Touched within the last hundredth of the time.
        results.touching = results
            .touched
            .is_some_and(|[_, last]| last > 0.99 * self.time);
        results.estimated_seconds = estimate.seconds;
        let highest = case_of(
            &mesh,
            &results.bodies,
            HIGHEST,
            self.highest_shape,
            |node| SymTensor(self.highest_stress[node]),
        );
        let end = results.case_at(&mesh, self.time, END);
        let nodes = mesh.nodes.len();
        let kept = results.frames.len() * nodes * 40;
        let held = results.elements * 200 + nodes * 400 + kept;
        results.seconds = started.elapsed().as_secs_f64();
        ImpactSolution {
            mesh,
            solution: StaticSolution {
                cases: std::iter::once(highest).chain(end).collect(),
                // No system is solved; the nearest there is to say.
                method: Method::Iterative,
                dofs: 3 * nodes,
                memory: held as u64,
                device: "CPU".to_owned(),
                gpu_full: None,
            },
            impact: results,
        }
    }
}

/// Solves an impact. Cancelling stops it within a few steps; the progress is
/// the share of the time solved.
pub fn solve_impact(
    problem: &ImpactProblem,
    control: &Control,
) -> Result<ImpactSolution, FeaError> {
    control.report(Stage::Check, 0.0);
    let setup = Setup::of(problem)?;
    control.check()?;
    let estimate = setup.estimate(problem);
    let started = Instant::now();
    control.report(Stage::Solve, 0.0);
    let threads = problem
        .settings
        .threads
        .unwrap_or_else(|| threads_for(setup.linear.tets.len()));
    let mut run = Run::new(problem, &setup)?;
    let blocks = blocks(
        &problem.mesh,
        &setup.linear,
        setup.laws.clone(),
        &setup.quarters,
    );
    Team::with(blocks, threads, |team| run.go(team, control))?;
    control.report(Stage::Recovery, 0.0);
    Ok(run.finish(&estimate, started))
}
