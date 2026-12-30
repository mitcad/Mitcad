// SPDX-License-Identifier: MIT
//! The lightest shape (mitcad#6645): the least volume of a design space that
//! carries the loads with the wanted safety factor and, when given, within
//! the wanted displacement. The densities and their analysis are the
//! topology optimisation's ([`super`]). The volume is the objective, and the
//! method of moving asymptotes takes its steps. Every voxel's stress is held
//! under its limit by an augmented Lagrangian ([`super::local_limits`]). The
//! loaded faces' displacement ([`super::lightest::displacement`], one more
//! adjoint solve per load case) is a constraint of the method itself, by the
//! logarithm of how much of its limit is used, so that no multiplier of its own
//! has to be found from step to step.
//!
//! The least volume under stress limits is Michell's problem (A. G. M.
//! Michell, "The limits of economy of material in frame-structures",
//! Phil. Mag. 8, 1904), its numerical form that of P. Duysinx and
//! M. P. Bendsøe, "Topology optimization of continuum structures with local
//! stress constraints", Int. J. Numer. Meth. Engng. 43, 1998, and of the
//! papers named in [`super::local_limits`] and [`super::stress`].
//!
//! - **Start:** the full design space, analysed first: when the voxels say
//!   that it does not hold, its body is asked, and when that does not hold
//!   either nothing lighter can, and the search stops in words
//!   ([`super::lightest::too_weak`]).
//! - **The first round** takes the projection's β from 1 to its largest, as
//!   with a target volume. A later one goes on from the design and the
//!   multipliers it has, from half the largest β: at the largest a design
//!   whose voxels are full or empty has no slopes left to move along. The
//!   steeper the projection, the shorter the steps ([`MOVE_BY_BETA`]).
//! - **When β grows** (mitcad#7197): in the first round not before the design has
//!   settled at the β it has ([`formed`]), as a steeper projection keeps the
//!   members there are. By a count of iterations alone β grew while the volume
//!   still fell by a hundredth with every one: a bracket of two bars was left with
//!   two more between them, half formed, which broke in the first body and had the
//!   whole shape made thicker for their sake. So the first round takes up to as
//!   many iterations again as it is given. That is less work than a further round:
//!   a body's analysis takes as long as some forty iterations.
//! - **Few members first** (mitcad#7197): by the closed form several thin
//!   members side by side weigh as much as one that carries what they do
//!   together (beside Michell's two bars at 45° any lattice of such lines does),
//!   but as bodies they weigh more: each has ends that bend and joints. So the
//!   first round's flatter projections, where the members form, filter with
//!   [`EARLY_RADIUS`] times the smallest member's radius, with which a thin
//!   member costs as much as a thicker one; the steeper ones
//!   ([`EARLY_BETA`]) filter with the radius itself and slim what is there. A
//!   voxel emptied by then has no slope to come back by.
//! - **Formed by their energy** (mitcad#7197): a bar that bends a little where it is
//!   held has its highest stress at its edge, and under a limit for every voxel
//!   members that only brace it against that pay for themselves, the more so the
//!   thicker the wider filter makes it. When the bars are slimmed the bending
//!   goes and the braces stay, with joints where the body is weak. So while the
//!   members form each load case's energy has a limit too: that of a design whose
//!   mean stress lies halfway, as the logarithm, between the full design space's and the
//!   allowed one ([`halfway`]). Bending adds the square of its share to an energy,
//!   and at such a mean the highest stresses of a bent bar stay under their own
//!   limits, which still keep members off a sharp inner corner. The steeper
//!   projections take the bars from there to the allowed stress.
//! - **Settled:** at the largest β, every limit kept within 5 %, one of them
//!   used up ([`SLACK`]), and the design changing by less than the tolerance
//!   or its volume by less than a thousandth over ten iterations.
//! - **Straight and full** (mitcad#7197): the projection asks no more of a voxel
//!   once its filtered density is about two thirds, and whole voxels make a slanted
//!   member crooked. So before a design's first body each voxel gets as full as the
//!   shape fills it ([`super::design::Pipeline::refilled`]), and the members' voxels
//!   are evened out along them ([`super::slender`]), as every step of the surface is
//!   after that. A design that stopped early may not hang together where it is cut:
//!   filled so, it has lost what lay below the cut, and no level brings it back. Then
//!   the design goes on as it was optimised, and a lower level joins it.
//! - **The body** is cut from the filtered densities at a level of their own
//!   ([`super::design::Pipeline::at_level`]), ½ first; when it is too weak or
//!   has too much, at a lower or a higher one
//!   ([`super::lightest::onto_the_limits`]). Then its surface grows where its
//!   own stress is over the limit and shrinks where it is under it
//!   ([`super::growth`]), with the least more that keeps the displacement
//!   ([`super::stiffen`]), until a body is on its limits or one that holds and
//!   one that does not lie on either side of them; then those between the two
//!   are tried. The lightest of these bodies that holds is the round's. When
//!   it is still off its limits it is made evenly thicker or thinner once more,
//!   by its volume ([`HEAVIER`]), unless one hardly lighter does not hold
//!   ([`AS_LIGHT`]).
//!   The result's densities are those of its level.

use mitcad_vec3::{self as v3, Vec3};

use super::growth::{self, Growth};
use super::iso::iso_surface_within;
use super::lightest::{
    self, AIM, Candidates, Checked, Found, LightestEnd, MAX_ROUNDS, OBJECTIVE, OVER, Steering,
    Thickness, Wanted, better, displacement, farthest, on_the_limits, onto_the_limits, too_weak,
    uses_there,
};
use super::local_limits::{self, Judged, Multipliers};
use super::slender::Slender;
use super::stiffen::{self, Movement};
use super::{
    PENALTY, Role, SETTLE_ITERATIONS, SETTLE_SPREAD, TopologyIteration, TopologyResult,
    TopologySettings, TopologySnapshot, TopologyStatus, UpdateMethod, VOID_MODULUS, VoxelModel,
    anchor_cells, cell_couplings, cell_energies, design, hex, mma, multigrid, steps_per_beta,
    stress,
};
use crate::control::{Control, Stage};
use crate::error::FeaError;

/// A body's analysis.
pub struct AnalysedShape<T> {
    pub found: Found,
    /// The nodes of the body's mesh, and the lowest safety factor of each over
    /// the load cases (infinite where nothing is stressed).
    pub nodes: Vec<Vec3>,
    pub factors: Vec<f64>,
    /// Per load case how the loaded node moves that moves the farthest.
    pub moved: Vec<Vec3>,
    /// What the caller keeps of the design that becomes the result.
    pub kept: T,
}

/// Analyses the body of a design.
pub type ShapeChecker<'a, T> =
    dyn FnMut(&TopologyResult) -> Result<AnalysedShape<T>, FeaError> + 'a;

/// The first β of a later round, as a share of the largest.
const LATER_BETA: f64 = 0.5;
/// The move limit is at most this over the projection's β: with a steep one
/// a small change of a variable empties or fills its voxels.
const MOVE_BY_BETA: f64 = 0.4;
/// The filter's radius while the members form, over the smallest member's, and
/// up to which β they do, as a share of the largest: at 1 and 2 of 16.
const EARLY_RADIUS: f64 = 2.0;
const EARLY_BETA: f64 = 0.125;
/// The share by which the volume may still change over [`SETTLE_ITERATIONS`] at
/// one β for the next, steeper one to begin. Where members still give way to
/// others it falls by ten times as much.
const FORMED_SPREAD: f64 = 0.01;
/// How far a limit may be passed by a design that has settled: the
/// multipliers hold it within a few percent, and the body is brought onto it.
const SETTLED_WITHIN: f64 = 1.05;
/// A design that uses less than this of every limit has material to spare: it
/// may stand still where the projection is flat, but it has not settled.
const SLACK: f64 = 0.95;
/// Unless next to nothing of the design space is left, by its share.
const NOTHING_LEFT: f64 = 1e-3;
/// How evenly thicker or thinner a round's design is made before its surface
/// grows: from the level ½ down to a tenth and up to four fifths. A tenth of
/// it moves the surface by about a seventh of a voxel, which gives a member a
/// few voxels thick about a tenth more.
const THICKNESS: Thickness = Thickness {
    start: 0.5,
    range: [0.2, 0.9],
    slope: 1.0,
    // Neither fallen apart nor far too strong: the surface grows from there,
    // from ½ if it may, as the filtered densities are the steepest there and
    // their level surface the smoothest.
    enough: [LOOSE, 0.2],
    apart: LOOSE,
};
/// How much lighter and heavier the body whose surface has grown is made evenly at
/// the most, by the logarithm of its volume (mitcad#7197): a pulled member gets as much
/// stronger as heavier. A step of the level says little there, as the growth's
/// steps can leave the densities flat beside the surface: one meant for a twentieth
/// more gave a fifth.
const HEAVIER: [f64; 2] = [-0.3, 0.7];
/// The halvings that find the level of a volume.
const HALVINGS: usize = 14;
/// What a body has over what is wanted, as the logarithm, when its members no
/// longer hang together.
const LOOSE: f64 = -1.2;

/// The surface stops growing when a body that holds and one that does not lie
/// within this of what is wanted, as the logarithm: the lightest lies between
/// the two, and at most [`BETWEEN`] bodies there are analysed.
const EITHER_SIDE: f64 = 0.22;
const BETWEEN: usize = 3;
/// How much more than wanted a body that holds has, as the logarithm, for a
/// lighter one to be worth an analysis.
const WORTH_ANALYSING: f64 = 0.02;
/// Two bodies whose volumes differ by less than this share are as light as
/// each other. Thin members give way all at once, so there need not be a body
/// just at its limits: when one this little lighter than the lightest that
/// holds does not hold, that one is this design's lightest.
const AS_LIGHT: f64 = 0.03;
/// Unless the one that holds has this much more than wanted, as the logarithm:
/// then the thinner one is an unlucky mesh's, and the search goes on.
const FAR_OVER: f64 = 0.095;
/// A load case whose loaded faces move by less than this share of the limit is
/// not looked after in a step.
const NEAR_THE_LIMIT: f64 = 0.7;
/// The bodies analysed in a search after which no further round begins once
/// one of them holds: meshing and analysing them takes nearly all of the
/// search's time.
const MOST_BODIES: usize = 24;

/// A body that was too weak: its design's variables, the logarithm of what it
/// has over what is wanted (below 0) and its volume.
struct Weak {
    x: Vec<f64>,
    has: f64,
    amount: f64,
}

/// Whether a body of the volume `light` has hardly less than one of `heavy`.
fn nearly_as_heavy(light: f64, heavy: f64) -> bool {
    light >= (1.0 - AS_LIGHT) * heavy
}

/// Whether nothing lighter is looked for than a body of the volume `heavy` that
/// has `has` (the logarithm of what it has over what is wanted), as one of
/// `light` is too weak.
fn as_light_as_it_gets(has: f64, heavy: f64, light: f64) -> bool {
    has < FAR_OVER && nearly_as_heavy(light, heavy)
}

/// A design's body at a level.
struct Body<T> {
    level: f64,
    result: TopologyResult,
    found: Result<Found, String>,
    /// How much of the stress it may have it uses at each voxel; none where it
    /// is not, or where its factor is not judged.
    uses: Vec<Option<f64>>,
    /// Per load case how the loaded node moves that moves the farthest.
    moved: Vec<Vec3>,
    kept: Option<T>,
}

/// An analysed design: how much its voxels use of each limit, its volume,
/// the derivatives of what is made least, and the figures for the history.
struct Analysed {
    used: [f64; 2],
    /// The material as a share of the most there may be.
    volume: f64,
    /// By the variables: the volume's with the limits' terms.
    slope: Vec<f64>,
    /// The displacement's constraint (≤ 0), the logarithm of how much of its
    /// limit is used, with its derivatives by the variables; none without one.
    moved: Option<(f64, Vec<f64>)>,
    /// Per load case the logarithm of its energy over that of the same volume at
    /// the allowed stress, with its derivatives by the variables; only while the
    /// members form.
    energies: Vec<(f64, Vec<f64>)>,
    /// Every corner's limit, for the multipliers.
    limits: Vec<Vec<[f64; 8]>>,
    compliance: f64,
    stress: f64,
    solver_iterations: usize,
}

/// The search's state from round to round.
struct Search<'a, 'b, T> {
    model: &'a VoxelModel,
    settings: &'a TopologySettings,
    control: &'a Control<'a>,
    observer: Option<&'a dyn Fn(&TopologySnapshot)>,
    checker: &'a mut ShapeChecker<'b, T>,
    wanted: Wanted,
    /// The stress of the wanted factor.
    allowed: f64,
    pipeline: design::Pipeline,
    /// The same with the filter of [`EARLY_RADIUS`].
    early: design::Pipeline,
    /// The filter's radius.
    member: f64,
    k0: hex::HexMatrix,
    corners: [stress::StressMatrix; 8],
    centre: stress::StressMatrix,
    kept: Vec<bool>,
    beside: Vec<bool>,
    /// The voxels of the design space, and the preserved ones among them.
    space: usize,
    solid: usize,
    x: Vec<f64>,
    displacements: Vec<Vec<f64>>,
    adjoints: [Vec<Vec<f64>>; 2],
    multipliers: Multipliers,
    /// The design iterations since the multipliers' last update.
    since_update: usize,
    /// The largest displacement over their P-norm, taken in halves.
    scale: Option<f64>,
    /// The bodies analysed so far.
    bodies: usize,
    /// Whether a body hardly lighter than the last round's does not hold.
    closed: bool,
    history: Vec<TopologyIteration>,
    /// The last design analysed: its densities and what its voxels use.
    density: Vec<f64>,
    used: [f64; 2],
}

impl<'a, 'b, T> Search<'a, 'b, T> {
    fn new(
        model: &'a VoxelModel,
        settings: &'a TopologySettings,
        wanted: Wanted,
        control: &'a Control<'a>,
        observer: Option<&'a dyn Fn(&TopologySnapshot)>,
        checker: &'a mut ShapeChecker<'b, T>,
    ) -> Result<Self, FeaError> {
        let strength = model.yield_strength.ok_or_else(|| {
            FeaError::Setup(
                "a minimum safety factor needs the material's yield strength".to_owned(),
            )
        })?;
        let grid = model.plan.grid;
        let mirrors: Vec<(usize, usize)> = (0..3)
            .filter_map(|d| model.plan.mirror[d].map(|m| (d, m)))
            .filter(|(d, _)| settings.symmetry.iter().any(|(a, _)| a == d))
            .collect();
        let member = settings.filter_radius.unwrap_or(1.5 * grid.size);
        let filtering = |radius: f64| {
            design::Pipeline::new(
                grid,
                model.roles.clone(),
                &mirrors,
                settings.extrusion,
                settings.milling,
                settings.overhang,
                radius,
                multigrid::thread_count(),
            )
        };
        let pipeline = filtering(member);
        let count = |wanted: Role| model.roles.iter().filter(|r| **r == wanted).count();
        if pipeline.variables() == 0 {
            return Err(FeaError::Setup(
                "the preserved regions and obstacles leave nothing of the design space to optimize"
                    .to_owned(),
            ));
        }
        let kept = stress::kept_nodes(&grid, &model.roles);
        let at_rest = || vec![vec![0.0; 3 * grid.node_count()]; model.forces.len()];
        Ok(Self {
            model,
            settings,
            control,
            observer,
            checker,
            wanted,
            allowed: strength / wanted.safety_factor,
            k0: hex::stiffness(grid.size, model.poisson),
            corners: stress::corner_stress_matrices(grid.size, model.poisson),
            centre: stress::centre_stress_matrix(grid.size, model.poisson),
            beside: local_limits::beside_kept(&grid, &model.roles, &kept),
            kept,
            space: count(Role::Solid) + count(Role::Design),
            solid: count(Role::Solid),
            multipliers: Multipliers::new(model.forces.len(), grid.cell_count()),
            since_update: 0,
            scale: None,
            bodies: 0,
            closed: false,
            x: vec![1.0; pipeline.variables()],
            pipeline,
            early: filtering(EARLY_RADIUS * member),
            member,
            displacements: at_rest(),
            adjoints: [at_rest(), at_rest()],
            history: Vec::new(),
            density: Vec::new(),
            used: [0.0; 2],
        })
    }

    /// Whether the members form at the projection's `beta`.
    fn forms(&self, beta: f64) -> bool {
        beta > 0.0 && beta <= EARLY_BETA * self.settings.beta_max
    }

    /// What the design of the variables goes through with the projection's
    /// `beta`: with the wider filter while the members form.
    fn filtering(&self, beta: f64) -> &design::Pipeline {
        if self.forms(beta) {
            &self.early
        } else {
            &self.pipeline
        }
    }

    /// Analyses the design of the variables with the projection's `beta`
    /// against `limits`, the share of what is wanted that the voxels may use;
    /// its load cases' energies too when `by_energy`.
    fn analyse(
        &mut self,
        beta: f64,
        limits: [f64; 2],
        by_energy: bool,
    ) -> Result<Analysed, FeaError> {
        let model = self.model;
        let control = self.control;
        let grid = &model.plan.grid;
        let threads = multigrid::thread_count();
        let (e0, e_min) = (model.youngs, VOID_MODULUS * model.youngs);
        let tolerance = self.settings.solver_tolerance;
        let densities = self.filtering(beta).forward(&self.x, beta);
        let physical = &densities.physical;
        let modulus: Vec<f64> = physical
            .iter()
            .zip(&model.roles)
            .map(|(&rho, role)| match role {
                Role::Void => e_min,
                _ => e_min + rho.clamp(0.0, 1.0).powf(PENALTY) * (e0 - e_min),
            })
            .collect();
        let hierarchy = multigrid::Hierarchy::new(
            grid,
            model.plan.halvings,
            &self.k0,
            &modulus,
            &model.supports,
            e0 * self.k0[0][0],
            control,
        )?;
        let mut works = Vec::with_capacity(model.forces.len());
        let mut solver_iterations = 0;
        for (f, u) in model.forces.iter().zip(self.displacements.iter_mut()) {
            let mut b = f.clone();
            model.supports.project(&mut b);
            solver_iterations += hierarchy.solve(&b, u, tolerance, 2000, control)?;
            works.push(multigrid::dot(&b, u));
        }
        let [for_stress, for_displacement] = &mut self.adjoints;
        let analysis = stress::Analysis {
            points: stress::Points {
                grid,
                roles: &model.roles,
                kept: &self.kept,
                stress: &self.corners,
                youngs: e0,
                threads,
            },
            k0: &self.k0,
            void_youngs: e_min,
            penalty: PENALTY,
            hierarchy: &hierarchy,
            supports: &model.supports,
            tolerance,
        };
        let stresses = local_limits::measure(
            &analysis,
            &Judged {
                beside: &self.beside,
                centre: &self.centre,
                allowed: self.allowed * limits[0],
            },
            &self.multipliers,
            physical,
            &self.displacements,
            for_stress,
            control,
        )?;
        let mut used = [stresses.used * limits[0], 0.0];
        // What is made least by the physical densities: the volume and the
        // limits' terms.
        let mut slope = stresses.d_physical;
        let mut moved = None;
        if let Some(limit) = self.wanted.max_displacement {
            control.check()?;
            let measured = displacement(&model.forces, &self.displacements);
            used[1] = measured.max / limit;
            // ln(largest / limit), the largest as the P-norm scaled to it.
            let norm = measured.norm.max(1e-300);
            let ratio = if measured.max > 0.0 {
                measured.max / norm
            } else {
                1.0
            };
            let scale = self.scale.map_or(ratio, |last| 0.5 * (ratio + last));
            self.scale = Some(scale);
            let mut by_density = vec![0.0; grid.cell_count()];
            for ((mut load, u), adjoint) in measured
                .loads
                .into_iter()
                .zip(&self.displacements)
                .zip(for_displacement.iter_mut())
            {
                model.supports.project(&mut load);
                hierarchy.solve(&load, adjoint, tolerance, 2000, control)?;
                let coupled = cell_couplings(grid, &self.k0, adjoint, u, &model.roles, threads);
                for ((slot, &rho), &coupled) in by_density.iter_mut().zip(physical).zip(&coupled) {
                    *slot -=
                        PENALTY * rho.clamp(0.0, 1.0).powf(PENALTY - 1.0) * (e0 - e_min) * coupled
                            / norm;
                }
            }
            let value = (scale * norm / (limit * limits[1])).ln();
            moved = Some((value, by_density));
        }
        let energies = if by_energy {
            self.energies(physical, &works, self.allowed * limits[0])
        } else {
            Vec::new()
        };
        let designed = self.designed();
        let mut volume = 0.0;
        for ((slot, &rho), role) in slope.iter_mut().zip(physical).zip(&model.roles) {
            if *role == Role::Design {
                volume += rho / designed;
                *slot += 1.0 / designed;
            }
        }
        let filtering = self.filtering(beta);
        let slope = filtering.backward(&densities, &slope);
        let by_variables = |(value, slope): (f64, Vec<f64>)| {
            let slope = filtering.backward(&densities, &slope);
            (value, slope)
        };
        let moved = moved.map(by_variables);
        let energies = energies.into_iter().map(by_variables).collect();
        self.density.clone_from(physical);
        self.used = used;
        Ok(Analysed {
            used,
            volume,
            slope,
            moved,
            energies,
            limits: stresses.limits,
            compliance: works.iter().sum(),
            stress: used[0] * self.allowed,
            solver_iterations,
        })
    }

    /// Per load case, whose forces do `works` along its displacements, the
    /// logarithm of that over what the volume of the physical densities would take
    /// up at the stress `allowed` everywhere (`V·σ²/E`), with its derivatives by
    /// the physical densities.
    fn energies(&self, physical: &[f64], works: &[f64], allowed: f64) -> Vec<(f64, Vec<f64>)> {
        let model = self.model;
        let grid = &model.plan.grid;
        let threads = multigrid::thread_count();
        let cell = grid.size.powi(3);
        let volume = cell
            * physical
                .iter()
                .zip(&model.roles)
                .filter(|(_, role)| **role != Role::Void)
                .map(|(rho, _)| rho)
                .sum::<f64>();
        let most = volume * allowed * allowed / model.youngs;
        let stiffer = (1.0 - VOID_MODULUS) * model.youngs;
        works
            .iter()
            .zip(&self.displacements)
            .map(|(&work, u)| {
                // Forces on what is held do no work and ask for nothing.
                if work <= 0.0 || most <= 0.0 {
                    return (-1.0, vec![0.0; physical.len()]);
                }
                let slope = cell_energies(grid, &self.k0, u, &model.roles, threads)
                    .into_iter()
                    .zip(physical)
                    .zip(&model.roles)
                    .map(|((energy, &rho), role)| {
                        if *role != Role::Design {
                            return 0.0;
                        }
                        let softer = PENALTY * rho.clamp(0.0, 1.0).powf(PENALTY - 1.0) * stiffer;
                        -softer * energy / work - cell / volume
                    })
                    .collect();
                ((work / most).ln(), slope)
            })
            .collect()
    }

    /// The voxels the optimisation may take away.
    fn designed(&self) -> f64 {
        (self.space - self.solid).max(1) as f64
    }

    /// The last design analysed as a result.
    fn result(&self, status: TopologyStatus) -> TopologyResult {
        let grid = self.model.plan.grid;
        TopologyResult {
            grid,
            roles: self.model.roles.clone(),
            density: self.density.clone(),
            history: self.history.clone(),
            status,
            update: UpdateMethod::Mma,
            penalty: PENALTY,
            design_volume: self.space as f64 * grid.size.powi(3),
            target: 0.0,
            verification: None,
            anchors: anchor_cells(self.model),
            stress_limit: Some(self.allowed),
            lightest: None,
        }
    }
}

impl<T> Search<'_, '_, T> {
    /// The body of the design of the variables cut at `level`, analysed.
    fn body(&mut self, level: f64, status: TopologyStatus) -> Result<Body<T>, FeaError> {
        self.density = self.pipeline.at_level(&self.x, level);
        self.bodies += 1;
        let result = self.result(status);
        let (found, uses, moved, kept) = match (self.checker)(&result) {
            Ok(body) => {
                let mut uses = uses_there(
                    &self.model.plan.grid,
                    &body.nodes,
                    &body.factors,
                    self.wanted.safety_factor,
                    f64::INFINITY,
                );
                for (cell, used) in uses.iter_mut().enumerate() {
                    if self.model.roles[cell] != Role::Design || self.beside[cell] {
                        *used = None;
                    }
                }
                (Ok(body.found), uses, body.moved, Some(body.kept))
            }
            Err(FeaError::Cancelled) => return Err(FeaError::Cancelled),
            Err(e) => (Err(e.to_string()), Vec::new(), Vec::new(), None),
        };
        Ok(Body {
            level,
            result,
            found,
            uses,
            moved,
            kept,
        })
    }

    /// The logarithm of what a body has over what is wanted, and its volume;
    /// none when it could not be analysed.
    fn has(&self, body: &Body<T>) -> Option<(f64, f64)> {
        let found = body.found.as_ref().ok()?;
        Some((self.wanted.margin(found).ln(), found.amount))
    }

    /// The lightest body that holds, else the one nearest to holding, of
    /// `body` and those its surface grows and shrinks to by its own stress
    /// ([`super::growth`]) and its displacement ([`super::stiffen`]); the
    /// variables become its.
    fn grown(&mut self, body: Body<T>, status: TopologyStatus) -> Result<Body<T>, FeaError> {
        let wanted = self.wanted;
        self.closed = false;
        let Some((mut had, mut amount)) = self.has(&body) else {
            return Ok(body);
        };
        let grid = self.model.plan.grid;
        let mut growth = Growth::new(&grid, self.member, AIM.ln());
        // The body the steps go back to: the last that held, or the one of those
        // that did not that was nearest to it. And the lightest that holds.
        let mut from = self.x.clone();
        let mut best_x = from.clone();
        // Of those that were too weak the one nearest to holding.
        let mut weak = (had < 0.0).then(|| Weak {
            x: from.clone(),
            has: had,
            amount,
        });
        let mut change = self.change(&mut growth, &body)?;
        let mut best = body;
        let mut fell = false;
        for _ in 0..growth::STEPS {
            if fell {
                for (x, from) in self.x.iter_mut().zip(&from) {
                    *x = 0.5 * (*x + from);
                }
            } else if !self.moved(&change) {
                break;
            }
            let body = self.body(best.level, status)?;
            let reached = self.has(&body);
            fell = growth.fell_apart(reached.map(|(has, _)| has), had);
            let mut done = false;
            if let Some((has, now)) = reached
                && !fell
            {
                if has >= had.min(0.0) {
                    from.clone_from(&self.x);
                    had = has;
                }
                if has < 0.0 && weak.as_ref().is_none_or(|weak| has >= weak.has) {
                    weak = Some(Weak {
                        x: self.x.clone(),
                        has,
                        amount: now,
                    });
                }
                // On the limits, and hardly lighter than the last.
                done = (0.0..=OVER.ln_1p()).contains(&has) && nearly_as_heavy(now, amount);
                amount = now;
                change = self.change(&mut growth, &body)?;
            }
            if better(&wanted, &body.found, &best.found) {
                best_x.clone_from(&self.x);
                best = body;
            }
            // With one on either side of the limits the lightest lies between.
            let on_either_side =
                weak.as_ref()
                    .zip(self.has(&best))
                    .is_some_and(|(weak, (held, heavy))| {
                        (OVER.ln_1p()..EITHER_SIDE).contains(&held)
                            && weak.has > -EITHER_SIDE
                            && heavy > weak.amount
                    });
            if done || on_either_side {
                break;
            }
        }
        if let Some(weak) = &mut weak {
            best = self.between(weak, &mut best_x, best, status)?;
            self.closed = self.has(&best).is_some_and(|(held, heavy)| {
                held >= 0.0 && heavy > weak.amount && as_light_as_it_gets(held, heavy, weak.amount)
            });
        }
        self.x = best_x;
        Ok(best)
    }

    /// The lightest body that holds of `held`, whose variables are `held_x`,
    /// and a few between it and `weak`, a lighter one that does not; both
    /// become the last on their side.
    fn between(
        &mut self,
        weak: &mut Weak,
        held_x: &mut Vec<f64>,
        mut held: Body<T>,
        status: TopologyStatus,
    ) -> Result<Body<T>, FeaError> {
        for _ in 0..BETWEEN {
            let Some((has, heavy)) = self.has(&held) else {
                break;
            };
            if has < WORTH_ANALYSING
                || heavy <= weak.amount
                || as_light_as_it_gets(has, heavy, weak.amount)
            {
                break;
            }
            let share = ((AIM.ln() - weak.has) / (has - weak.has)).clamp(0.15, 0.85);
            for ((x, weak), held) in self.x.iter_mut().zip(&weak.x).zip(held_x.iter()) {
                *x = weak + share * (held - weak);
            }
            let body = self.body(held.level, status)?;
            match self.has(&body) {
                Some((has, amount)) if has >= 0.0 => {
                    if amount >= heavy {
                        break;
                    }
                    held_x.clone_from(&self.x);
                    held = body;
                }
                reached => {
                    // One that fell apart: about the volume between the two.
                    let (has, amount) = reached.unwrap_or((
                        -growth::FELL_APART,
                        weak.amount + share * (heavy - weak.amount),
                    ));
                    weak.x.clone_from(&self.x);
                    weak.has = has.max(-growth::FELL_APART);
                    weak.amount = amount;
                }
            }
        }
        Ok(held)
    }

    /// The volume of the variables' shape cut at `level`.
    fn volume_at(&self, level: f64) -> f64 {
        let density = self.pipeline.at_level(&self.x, level);
        let space: Vec<bool> = self
            .model
            .roles
            .iter()
            .map(|role| *role != Role::Void)
            .collect();
        iso_surface_within(&self.model.plan.grid, &density, 0.5, 0, &space).volume()
    }

    /// The level at which the variables' shape has the volume `wanted`; the
    /// nearest of those a design may be cut at where none has.
    fn level_of(&self, wanted: f64) -> f64 {
        let [thinnest, thickest] = THICKNESS.range;
        let (mut heavy, mut light) = (1.0 - thickest, 1.0 - thinnest);
        for _ in 0..HALVINGS {
            let level = 0.5 * (heavy + light);
            if self.volume_at(level) > wanted {
                heavy = level;
            } else {
                light = level;
            }
        }
        0.5 * (heavy + light)
    }

    /// The members of the design with the filtered densities `filtered`.
    fn slender(&self, filtered: &[f64]) -> Slender<'_> {
        let grid = &self.model.plan.grid;
        Slender::new(grid, &self.model.roles, filtered, self.member / grid.size)
    }

    /// The variables of the same shape, full inside ([`design::Pipeline::refilled`])
    /// and its members straight ([`super::slender`]).
    fn straightened(&self) -> Vec<f64> {
        let full = self.pipeline.refilled(&self.x);
        let values: Vec<Option<f64>> = (0..self.model.roles.len())
            .map(|cell| Some(full[self.pipeline.variable_of(cell)?]))
            .collect();
        let filtered = self.pipeline.forward(&full, 0.0).filtered;
        let evened = self.slender(&filtered).evened(&values);
        let evened: Vec<f64> = evened.into_iter().map(Option::unwrap_or_default).collect();
        self.pipeline.means(&evened)
    }

    /// The design's body at the level at which it is nearest to its limits, of the
    /// variables straightened ([`Search::straightened`]); of the variables as they
    /// are when none of those bodies can be analysed.
    fn made_even(&mut self, status: TopologyStatus) -> Result<Checked<Body<T>>, FeaError> {
        let straight = self.straightened();
        let optimised = std::mem::replace(&mut self.x, straight);
        let even = self.levelled(status)?;
        if even.found.is_ok() {
            return Ok(even);
        }
        self.x = optimised;
        self.levelled(status)
    }

    /// The same of the variables as they are.
    fn levelled(&mut self, status: TopologyStatus) -> Result<Checked<Body<T>>, FeaError> {
        let wanted = self.wanted;
        onto_the_limits(&wanted, THICKNESS, None, &mut |thickness| {
            let body = self.body(1.0 - thickness, status)?;
            let found = body.found.clone();
            Ok((body, found))
        })
    }

    /// The filtered densities of the variables.
    fn filtered(&self) -> Vec<f64> {
        self.pipeline.forward(&self.x, 0.0).filtered
    }

    /// Each variable's value of the voxels', that of several voxels their
    /// largest.
    fn by_variable(&self, values: impl Iterator<Item = Option<f64>>) -> Vec<Option<f64>> {
        let mut by_variable: Vec<Option<f64>> = vec![None; self.x.len()];
        for (cell, value) in values.enumerate() {
            if let (Some(value), Some(variable)) = (value, self.pipeline.variable_of(cell)) {
                let slot = &mut by_variable[variable];
                *slot = Some(slot.map_or(value, |most: f64| most.max(value)));
            }
        }
        by_variable
    }

    /// By how much each variable changes for the next body after `body`, whose
    /// variables the search has: what its stress asks for, and the least more
    /// that keeps the displacement. None for one too far from the body.
    fn change(&self, growth: &mut Growth, body: &Body<T>) -> Result<Vec<Option<f64>>, FeaError> {
        let Ok(found) = &body.found else {
            return Ok(vec![None; self.x.len()]);
        };
        let has = self.wanted.used(found).map(|used| -used.ln());
        let filtered = self.filtered();
        let asked = growth.step(&body.uses, &filtered, has);
        // Along a member alike: a step at one place of a slender one would leave
        // a wave.
        let asked = self.slender(&filtered).evened(&asked);
        let asked = self.by_variable(asked.into_iter());
        let Some(limit) = self.wanted.max_displacement else {
            return Ok(asked);
        };
        let movements = self.movements(body, limit * growth.moves_by())?;
        if movements.is_empty() {
            return Ok(asked);
        }
        let about = |value: &f64| Some(growth::about_the_surface(*value));
        let about = self.by_variable(filtered.iter().map(about));
        let mut weight = Vec::with_capacity(asked.len());
        let mut least = Vec::with_capacity(asked.len());
        let mut most = Vec::with_capacity(asked.len());
        for ((asked, about), x) in asked.iter().zip(about).zip(&self.x) {
            let share = asked.and(about).unwrap_or(0.0);
            let asked = asked.unwrap_or(0.0).clamp(-x, 1.0 - x);
            weight.push(share);
            least.push(asked);
            most.push((growth::MOST_ADDED * share).min(1.0 - x).max(asked));
        }
        let step = stiffen::least_more(&least, &most, &weight, &movements);
        Ok(asked
            .iter()
            .zip(step)
            .map(|(asked, step)| asked.map(|_| step))
            .collect())
    }

    /// How the loaded faces of `body` move, over `limit`, and what each variable
    /// changes in it by the voxels: of every load case that comes near the
    /// limit; none when none does.
    fn movements(&self, body: &Body<T>, limit: f64) -> Result<Vec<Movement>, FeaError> {
        let model = self.model;
        let control = self.control;
        let near = |moved: &Vec3| v3::norm(*moved) > NEAR_THE_LIMIT * limit;
        if body.moved.len() != model.forces.len() || !body.moved.iter().any(near) {
            return Ok(Vec::new());
        }
        let grid = &model.plan.grid;
        let threads = multigrid::thread_count();
        let stiffer = (1.0 - VOID_MODULUS) * model.youngs;
        let tolerance = self.settings.solver_tolerance;
        let filled = self.pipeline.filled(&self.x, body.level);
        let modulus = self.as_stiff_as_full(&filled);
        let hierarchy = self.equations(&modulus)?;
        let mut movements = Vec::new();
        for ((moved, forces), start) in body
            .moved
            .iter()
            .zip(&model.forces)
            .zip(&self.displacements)
        {
            if !near(moved) {
                continue;
            }
            let mut b = forces.clone();
            model.supports.project(&mut b);
            let mut u = start.clone();
            hierarchy.solve(&b, &mut u, tolerance, 2000, control)?;
            let nodes = farthest(forces, &u);
            let mut slopes: [Vec<f64>; 3] = Default::default();
            for (axis, slope) in slopes.iter_mut().enumerate() {
                let mut load = vec![0.0; b.len()];
                for &(node, part) in &nodes {
                    load[3 * node + axis] = part;
                }
                model.supports.project(&mut load);
                let mut adjoint = vec![0.0; b.len()];
                hierarchy.solve(&load, &mut adjoint, tolerance, 2000, control)?;
                let by_voxel: Vec<f64> =
                    cell_couplings(grid, &self.k0, &adjoint, &u, &model.roles, threads)
                        .into_iter()
                        .map(|coupled| -stiffer * coupled / limit)
                        .collect();
                *slope = self
                    .pipeline
                    .backward_filled(&filled, body.level, &by_voxel);
            }
            movements.push(Movement {
                now: v3::scale(*moved, 1.0 / limit),
                slopes,
            });
        }
        Ok(movements)
    }

    /// The modulus of the voxels of `filled`, each as stiff as it is full.
    fn as_stiff_as_full(&self, filled: &design::Densities) -> Vec<f64> {
        let (e0, e_min) = (self.model.youngs, VOID_MODULUS * self.model.youngs);
        filled
            .physical
            .iter()
            .zip(&self.model.roles)
            .map(|(&rho, role)| match role {
                Role::Void => e_min,
                _ => e_min + rho.clamp(0.0, 1.0) * (e0 - e_min),
            })
            .collect()
    }

    /// The voxels' equations with the moduli `modulus`.
    fn equations<'m>(&'m self, modulus: &'m [f64]) -> Result<multigrid::Hierarchy<'m>, FeaError> {
        multigrid::Hierarchy::new(
            &self.model.plan.grid,
            self.model.plan.halvings,
            &self.k0,
            modulus,
            &self.model.supports,
            self.model.youngs * self.k0[0][0],
            self.control,
        )
    }

    /// Moves the variables by their `change`. Whether any may move.
    fn moved(&mut self, change: &[Option<f64>]) -> bool {
        for (x, change) in self.x.iter_mut().zip(change) {
            *x = (*x + change.unwrap_or(0.0)).clamp(0.0, 1.0);
        }
        change.iter().any(Option::is_some)
    }
}

impl<T> Candidates for Search<'_, '_, T> {
    type Design = (TopologyResult, Option<T>);

    fn optimise(
        &mut self,
        limits: [f64; 2],
        moved: Option<f64>,
        round: usize,
    ) -> Result<bool, FeaError> {
        let settings = self.settings;
        // A later round starts from a design that is nearly right.
        let (first_beta, iterations) = match moved {
            None => (1.0, settings.max_iterations),
            Some(_) => (
                (LATER_BETA * settings.beta_max).max(1.0),
                settings.max_iterations.div_ceil(2),
            ),
        };
        let largest = settings.beta_max;
        let mut beta = if settings.projection { first_beta } else { 0.0 };
        let steps = steps_per_beta(settings, beta, iterations);
        // A first round goes on with a design that has not settled: a later one
        // starts too steep to change its members, and with a body to analyse.
        let mut spare = if moved.is_none() { iterations } else { 0 };
        let most = iterations + spare;
        let voxels = self.designed();
        let constraints = usize::from(self.wanted.max_displacement.is_some());
        let mut method =
            mma::Mma::new(self.x.len(), constraints).with_convexity(OBJECTIVE / voxels);
        let mut since_beta = 0;
        // What each load case's energy may be while the members form, by the
        // first design's.
        let mut energy_limits: Option<Vec<f64>> = None;
        let first = self.history.len();
        for iteration in 0..most {
            self.control.check()?;
            let within = iteration as f64 / most as f64;
            self.control.report(
                Stage::Optimise,
                ((round - 1) as f64 + within) / MAX_ROUNDS as f64,
            );
            let last = iteration + 1 == most;
            if settings.projection && last {
                beta = largest;
            }
            let by_energy = moved.is_none() && self.forms(beta);
            let at = self.analyse(beta, limits, by_energy)?;
            // Each over its limit, as the logarithm.
            let energies: Vec<(f64, &[f64])> = {
                let limits = energy_limits
                    .get_or_insert_with(|| at.energies.iter().map(|at| halfway(at.0)).collect());
                let over = at.energies.iter().zip(limits.iter());
                over.map(|((value, slope), limit)| (value - limit, slope.as_slice()))
                    .collect()
            };
            let worst = (at.used[0] / limits[0]).max(at.used[1] / limits[1]);
            let at_largest = !settings.projection || beta >= largest;
            let move_limit = if beta > 0.0 {
                super::MOVE.min(MOVE_BY_BETA / beta)
            } else {
                super::MOVE
            };
            let slope: Vec<f64> = at.slope.iter().map(|v| OBJECTIVE * v).collect();
            let constraints: Vec<mma::Function> = at
                .moved
                .iter()
                .map(|(value, slope)| (*value, slope.as_slice()))
                .chain(energies.iter().copied())
                .map(|(value, gradient)| mma::Function { value, gradient })
                .collect();
            let next = method.update(
                &self.x,
                &mma::Function {
                    value: OBJECTIVE * at.volume,
                    gradient: &slope,
                },
                &constraints,
                move_limit,
            );
            let change = next
                .iter()
                .zip(&self.x)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f64::max);
            self.history.push(TopologyIteration {
                compliance: at.compliance,
                volume_fraction: (at.volume * voxels + self.solid as f64) / self.space as f64,
                change,
                beta,
                solver_iterations: at.solver_iterations,
                stress: at.stress,
            });
            if let Some(observer) = self.observer {
                observer(&TopologySnapshot {
                    grid: &self.model.plan.grid,
                    roles: &self.model.roles,
                    density: &self.density,
                    history: &self.history,
                    round,
                });
            }
            since_beta += 1;
            if at_largest
                && since_beta >= SETTLE_ITERATIONS
                && worst <= SETTLED_WITHIN
                && (worst >= SLACK || at.volume <= NOTHING_LEFT)
                && (change < settings.tolerance
                    || flat(&self.history[first..], since_beta, SETTLE_SPREAD))
            {
                // The design analysed is the one kept.
                return Ok(true);
            }
            self.since_update += 1;
            if self.since_update >= local_limits::EVERY {
                self.since_update = 0;
                self.multipliers.learn(&at.limits);
            }
            // The last design analysed is the one whose body is.
            if !last {
                self.x = next;
            }
            if !at_largest && since_beta >= steps {
                if since_beta > steps {
                    spare = spare.saturating_sub(1);
                }
                let worst = energies.iter().fold(worst, |most, at| most.max(at.0.exp()));
                if spare == 0 || formed(&self.history[first..], since_beta, worst) {
                    beta = (beta * 2.0).min(largest);
                    since_beta = 0;
                }
            }
        }
        Ok(false)
    }

    fn iterations(&self) -> usize {
        self.history.len()
    }

    fn used(&self) -> [f64; 2] {
        self.used
    }

    fn share(&self) -> f64 {
        let kept: f64 = self
            .density
            .iter()
            .zip(&self.model.roles)
            .filter(|(_, role)| **role != Role::Void)
            .map(|(rho, _)| rho)
            .sum();
        kept / self.space as f64
    }

    fn by_the_voxels(&self) -> Found {
        Found {
            amount: self.share() * self.space as f64 * self.model.plan.grid.size.powi(3),
            factor: self.wanted.safety_factor / self.used[0].max(1e-12),
            layer_factor: None,
            kept_factor: None,
            displacement: self.wanted.max_displacement.unwrap_or(0.0) * self.used[1],
        }
    }

    fn check(&mut self, settled: bool) -> Result<Checked<Self::Design>, FeaError> {
        let status = if settled {
            TopologyStatus::Converged
        } else {
            TopologyStatus::IterationLimit
        };
        let wanted = self.wanted;
        let even = self.made_even(status)?;
        let mut body = self.grown(even.design, status)?;
        let [least, most] = on_the_limits();
        if !self.closed
            && body.found.as_ref().is_ok_and(|found| {
                let has = wanted.margin(found).ln();
                !(least..=most).contains(&has)
            })
        {
            // What is still missing or too much, evenly, as far as the levels go.
            let volume = self.volume_at(body.level);
            let [lightest, heaviest] = THICKNESS
                .range
                .map(|thick| (self.volume_at(1.0 - thick) / volume).ln());
            let [least, most] = HEAVIER;
            let thickness = Thickness {
                start: 0.0,
                range: [least.max(lightest).min(0.0), most.min(heaviest).max(0.0)],
                slope: 1.0,
                enough: on_the_limits(),
                apart: LOOSE,
            };
            let found = body.found.clone();
            let known = Some((body, found));
            let even = onto_the_limits(&wanted, thickness, known, &mut |heavier: f64| {
                let level = self.level_of(volume * heavier.exp());
                let body = self.body(level, status)?;
                let found = body.found.clone();
                Ok((body, found))
            })?;
            body = even.design;
        }
        self.density.clone_from(&body.result.density);
        Ok(Checked {
            own: body.found.as_ref().ok().map(|found| wanted.used(found)),
            found: body.found,
            design: (body.result, body.kept),
        })
    }

    fn unchecked(&mut self) -> Self::Design {
        (self.result(TopologyStatus::Stopped), None)
    }

    fn enough_tried(&self) -> bool {
        self.closed || self.bodies >= MOST_BODIES
    }
}

/// The limit of a load case's energy while the members form, by the full design
/// space's, both as the logarithm of what the volume takes up at the allowed
/// stress: halfway between the two, so that there is always something to take
/// away and always enough left; a space that is over it already keeps what it has.
fn halfway(full: f64) -> f64 {
    (0.5 * full).max(full)
}

/// Whether a design's members have formed after `since_beta` iterations at the
/// current β, so that a steeper projection may keep them: no limit passed by more
/// than a settled design's is (`worst`, the most of one that is used), and the
/// volume hardly changing any more.
fn formed(history: &[TopologyIteration], since_beta: usize, worst: f64) -> bool {
    worst <= SETTLED_WITHIN && flat(history, since_beta, FORMED_SPREAD)
}

/// Whether the last [`SETTLE_ITERATIONS`] volumes, all at the current β, lie
/// within the share `spread` of the largest.
fn flat(history: &[TopologyIteration], since_beta: usize, spread: f64) -> bool {
    if since_beta < SETTLE_ITERATIONS || history.len() < SETTLE_ITERATIONS {
        return false;
    }
    let volumes = history[history.len() - SETTLE_ITERATIONS..]
        .iter()
        .map(|s| s.volume_fraction);
    let low = volumes.clone().fold(f64::INFINITY, f64::min);
    let high = volumes.fold(0.0, f64::max);
    high - low <= spread * high
}

/// The lightest shape of a voxel model that holds `wanted` (see the
/// module). `check` analyses the body of a design and says what it found;
/// what it gives besides is returned of the design that became the result
/// (none when the search was stopped before a body was analysed).
/// `observer` sees each iteration's design.
pub fn optimise_lightest<T>(
    model: &VoxelModel,
    settings: &TopologySettings,
    wanted: Wanted,
    control: &Control,
    observer: Option<&dyn Fn(&TopologySnapshot)>,
    check: &mut ShapeChecker<T>,
) -> Result<(TopologyResult, Option<T>), FeaError> {
    wanted.check().map_err(FeaError::Setup)?;
    super::check_settings(settings)?;
    let mut search = Search::new(model, settings, wanted, control, observer, check)?;
    let mut steering = Steering::default();
    let full_beta = if settings.projection {
        settings.beta_max
    } else {
        0.0
    };
    // The full design space: nothing lighter carries what it does not.
    search.analyse(full_beta, steering.limits(), false)?;
    if search.used.iter().any(|used| *used > 1.0) {
        let full = search.result(TopologyStatus::Converged);
        match (search.checker)(&full) {
            Ok(body) if wanted.held_by(&body.found) => {
                steering.start(search.used, wanted.used(&body.found));
            }
            Ok(body) => return Err(too_weak(&wanted, &body.found, false)),
            Err(FeaError::Cancelled) => return Err(FeaError::Cancelled),
            Err(_) => return Err(too_weak(&wanted, &search.by_the_voxels(), false)),
        }
    }
    let (found, (mut result, payload)) =
        lightest::search(&mut search, &wanted, steering, Vec::new(), None)?;
    control.report(Stage::Optimise, 1.0);
    if found.end == LightestEnd::Stopped {
        result.status = TopologyStatus::Stopped;
    }
    // The history of every round, also those after the one chosen.
    result.history = search.history;
    result.lightest = Some(found);
    Ok((result, payload))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{sequence, yielding_cantilever};
    use super::*;

    const LIMIT: f64 = 0.5;
    const LEVEL: f64 = 0.4;

    /// Runs `of` on the search for a cantilever's lightest shape, its variables
    /// at uneven values.
    fn searching(of: impl FnOnce(&mut Search<()>)) {
        let settings = TopologySettings {
            solver_tolerance: 1e-12,
            ..TopologySettings::default()
        };
        searching_with(settings, of);
    }

    fn searching_with(settings: TopologySettings, of: impl FnOnce(&mut Search<()>)) {
        let model = yielding_cantilever(1.0);
        let wanted = Wanted {
            safety_factor: 2.0,
            max_displacement: Some(LIMIT),
        };
        let control = Control::none();
        let mut check = |_: &TopologyResult| -> Result<AnalysedShape<()>, FeaError> {
            Err(FeaError::Setup("not asked".to_owned()))
        };
        let mut search =
            Search::new(&model, &settings, wanted, &control, None, &mut check).unwrap();
        search.x = sequence(search.x.len(), 0.21)
            .iter()
            .map(|v| 0.2 + 0.6 * v)
            .collect();
        of(&mut search);
    }

    fn body(search: &Search<()>, moved: Vec<Vec3>) -> Body<()> {
        Body {
            level: LEVEL,
            result: search.result(TopologyStatus::Converged),
            found: Err("not analysed".to_owned()),
            uses: Vec::new(),
            moved,
            kept: None,
        }
    }

    #[test]
    fn a_shape_is_cut_at_its_volume() {
        searching(|search| {
            // Less and less dense upwards: a level is a height.
            let grid = search.model.plan.grid;
            for cell in 0..grid.cell_count() {
                if let Some(variable) = search.pipeline.variable_of(cell) {
                    search.x[variable] = [1.0, 0.9, 0.1, 0.0][grid.cell_coords(cell)[1]];
                }
            }
            let half = search.volume_at(0.5);
            assert!(half > 0.0);
            // A lower level, a heavier shape.
            assert!(search.volume_at(0.45) > half);
            for share in [0.9, 1.0, 1.1] {
                let volume = search.volume_at(search.level_of(share * half));
                assert!(
                    (volume - share * half).abs() < 0.01 * half,
                    "{share}: {volume} of {half}"
                );
            }
            // Within the levels a design may be cut at.
            let [thinnest, thickest] = THICKNESS.range;
            assert!((search.level_of(1e9) - (1.0 - thickest)).abs() < 1e-3);
            assert!((search.level_of(-1.0) - (1.0 - thinnest)).abs() < 1e-3);
        });
    }

    #[test]
    fn a_design_that_comes_apart_where_it_is_cut_still_gets_a_body() {
        let model = yielding_cantilever(1.0);
        let settings = TopologySettings::default();
        let wanted = Wanted {
            safety_factor: 2.0,
            max_displacement: None,
        };
        let control = Control::none();
        let loaded = model.plan.grid.cell_index([11, 0, 0]);
        // A body that is on its limits, if it reaches from the wall to the load.
        let mut check = |result: &TopologyResult| {
            if result.load_path(0.5)[loaded] <= 0.5 {
                return Err(FeaError::Setup("nothing under the load".to_owned()));
            }
            Ok(AnalysedShape {
                found: Found {
                    amount: 1.0,
                    factor: 2.0 * AIM,
                    layer_factor: None,
                    kept_factor: None,
                    displacement: 0.0,
                },
                nodes: Vec::new(),
                factors: Vec::new(),
                moved: Vec::new(),
                kept: (),
            })
        };
        // Whole at a half it is filled; below it, it stays as it is, for a lower
        // level to join.
        for (value, after) in [(0.7, 1.0), (0.4, 0.4)] {
            let mut search =
                Search::new(&model, &settings, wanted, &control, None, &mut check).unwrap();
            search.x.fill(value);
            let checked = search.check(false).unwrap();
            assert!(checked.found.is_ok(), "{value}: {:?}", checked.found);
            assert_eq!(search.bodies == 1, value > 0.5, "{}", search.bodies);
            for x in &search.x {
                assert!((x - after).abs() < 1e-9, "{value}: {x}");
            }
        }
    }

    #[test]
    fn a_movements_slopes_match_differences() {
        searching(|search| {
            let moved = body(search, vec![[0.1, -0.4, 0.0]]);
            let movements = search.movements(&moved, LIMIT).unwrap();
            let [movement] = movements.as_slice() else {
                panic!("one load case");
            };
            assert!(v3::distance(movement.now, [0.2, -0.8, 0.0]) < 1e-12);
            let forces = search.model.forces[0].clone();
            let displaced = |search: &Search<()>| -> Vec<f64> {
                let mut b = forces.clone();
                search.model.supports.project(&mut b);
                let mut u = vec![0.0; b.len()];
                let filled = search.pipeline.filled(&search.x, LEVEL);
                let modulus = search.as_stiff_as_full(&filled);
                let hierarchy = search.equations(&modulus).unwrap();
                hierarchy
                    .solve(&b, &mut u, 1e-12, 2000, &Control::none())
                    .unwrap();
                u
            };
            let nodes = farthest(&forces, &displaced(search));
            let parts: f64 = nodes.iter().map(|(_, part)| part).sum();
            assert!((parts - 1.0).abs() < 1e-12);
            let mut at = |variable: usize, step: f64| -> Vec3 {
                search.x[variable] += step;
                let u = displaced(search);
                search.x[variable] -= step;
                std::array::from_fn(|axis| {
                    let along = |&(node, part): &(usize, f64)| part * u[3 * node + axis];
                    nodes.iter().map(along).sum::<f64>() / LIMIT
                })
            };
            let largest = movement
                .slopes
                .iter()
                .flatten()
                .fold(0.0f64, |most, slope| most.max(slope.abs()));
            assert!(largest > 0.0);
            for variable in [0, 7, 19, 33, 52, 70] {
                let step = 1e-3;
                let change = v3::sub(at(variable, step), at(variable, -step));
                for (axis, slopes) in movement.slopes.iter().enumerate() {
                    let numeric = change[axis] / (2.0 * step);
                    assert!(
                        (numeric - slopes[variable]).abs() < 1e-3 * largest,
                        "variable {variable} along {axis}: {} against {numeric}",
                        slopes[variable]
                    );
                }
            }
        });
    }

    #[test]
    fn the_members_form_under_a_wider_filter() {
        searching(|search| {
            let largest = search.settings.beta_max;
            assert_eq!(largest, 16.0);
            // One variable full: how many voxels it reaches.
            search.x.fill(0.0);
            let middle = search.x.len() / 2;
            search.x[middle] = 1.0;
            let reached = |beta: f64| -> usize {
                let densities = search.filtering(beta).forward(&search.x, beta);
                let designed = densities.filtered.iter().zip(&search.model.roles);
                designed
                    .filter(|(value, role)| **role == Role::Design && **value > 0.0)
                    .count()
            };
            let asked = reached(largest);
            assert!(asked > 1);
            assert!(reached(1.0) > asked && reached(1.0) == reached(2.0));
            for beta in [0.0, 4.0, 8.0] {
                assert_eq!(reached(beta), asked, "{beta}");
            }
        });
    }

    #[test]
    fn a_load_cases_energy_has_its_slopes_and_its_limit() {
        searching(|search| {
            let x = search.x.clone();
            let mut energy = |x: &[f64]| -> (f64, Vec<f64>) {
                search.x.copy_from_slice(x);
                let at = search.analyse(1.0, [1.0; 2], true).unwrap();
                let [energy] = <[_; 1]>::try_from(at.energies).expect("one load case");
                energy
            };
            let (_, slope) = energy(&x);
            let largest = slope
                .iter()
                .fold(0.0f64, |most, slope| most.max(slope.abs()));
            assert!(largest > 0.0);
            for variable in [0, 7, 19, 33, 52, 70] {
                let step = 1e-3;
                let mut at = |step: f64| {
                    let mut x = x.clone();
                    x[variable] += step;
                    energy(&x).0
                };
                let numeric = (at(step) - at(-step)) / (2.0 * step);
                assert!(
                    (numeric - slope[variable]).abs() < 1e-3 * largest,
                    "variable {variable}: {} against {numeric}",
                    slope[variable]
                );
            }
        });
        // A full space with a hundredth of the energy: a tenth, which a mean
        // stress of 0.32 of the allowed one has.
        assert!((halfway(0.01f64.ln()) - 0.1f64.ln()).abs() < 1e-12);
        // One that has too much as it is may keep it.
        assert_eq!(halfway(0.3), 0.3);
    }

    #[test]
    fn the_energies_hold_only_while_the_members_form() {
        searching(|search| {
            assert!(search.forms(1.0) && search.forms(2.0));
            assert!(!search.forms(0.0) && !search.forms(4.0) && !search.forms(16.0));
            let at = search.analyse(4.0, [1.0; 2], false).unwrap();
            assert!(at.energies.is_empty() && at.compliance > 0.0);
        });
    }

    #[test]
    fn a_steeper_projection_waits_until_the_members_have_formed() {
        // Its volume falling by the share `by` with every iteration.
        let falling = |by: f64| -> Vec<TopologyIteration> {
            (0..12)
                .map(|i| TopologyIteration {
                    compliance: 1.0,
                    volume_fraction: 0.4 * (1.0 - by).powi(i),
                    change: 0.2,
                    beta: 1.0,
                    solver_iterations: 1,
                    stress: 1.0,
                })
                .collect()
        };
        assert!(!formed(&falling(0.012), 12, 1.0));
        assert!(formed(&falling(0.0008), 12, 1.0));
        // Flat, but too short a time at this β, or over a limit.
        assert!(!formed(&falling(0.0), SETTLE_ITERATIONS - 1, 1.0));
        assert!(!formed(&falling(0.0), 12, 1.1));
        // Which is not yet settled at the largest β.
        assert!(!flat(&falling(0.0008), 12, SETTLE_SPREAD));
    }

    #[test]
    fn a_first_round_takes_as_many_iterations_again_at_the_most() {
        let settings = TopologySettings {
            max_iterations: 10,
            ..TopologySettings::default()
        };
        searching_with(settings, |search| {
            search.x.fill(1.0);
            // Too few to settle in: by their count β would grow after two.
            assert!(!search.optimise([1.0; 2], None, 1).unwrap());
            let betas: Vec<f64> = search.history.iter().map(|at| at.beta).collect();
            assert_eq!(betas.len(), 20);
            assert!(betas[..SETTLE_ITERATIONS].iter().all(|beta| *beta == 1.0));
            assert!(betas.is_sorted(), "{betas:?}");
            assert_eq!(betas[19], search.settings.beta_max);
            // A later round takes half as many and none again.
            assert!(!search.optimise([1.0; 2], Some(1.1), 2).unwrap());
            assert_eq!(search.history.len(), 25);
        });
    }
}
