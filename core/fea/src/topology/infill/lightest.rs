// SPDX-License-Identifier: MIT
//! The lightest print (mitcad#6645): for each wall loop count the least
//! infill with which both safety factors, the material's and the layer
//! adhesion's, hold in every load case, and when given the loaded faces'
//! displacement; then the count whose whole part is the lightest, its shell
//! included.
//!
//! - **Between the lowest and the highest infill:** a print of the lowest
//!   infill everywhere that holds is the count's lightest; when the highest
//!   does not hold, nothing of that count does. Between them the lightest
//!   infill of one density is found by a few analyses, the logarithms of the
//!   density and of the factor taken as a line between the nearest two
//!   (regula falsi, halved where one end stays). It is the design the zones
//!   start from, what they are compared with, and the result when no zones
//!   are lighter.
//! - **The zones:** the least infill volume whose strengths and displacement
//!   stay under their limits ([`crate::topology::lightest`]). At every
//!   voxel's corners, the shell's too, the study's own formulas
//!   ([`crate::printed`]) say how much of the strength is used: the
//!   material's `m σ_vM / (σ_t h)`, the level section's `m √(σ_n² + 3 τ²) /
//!   (σ_t a)` and the layer adhesion's `m √((⟨σ_n⟩₊ / (σ_t,z a))² + (τ /
//!   (τ_z a))²)`, with `m` the voxel's stiffness beside the solid's, `h` its
//!   strength and `a` its strength across the layers, all three with their
//!   slopes by the infill's density. Their P-norm is the constraint, its
//!   derivatives by one adjoint solve per load case, as the stress
//!   constraint's ([`crate::topology::stress`]).
//! - **Fitted to the print, place by place:** the voxels are wrong by another
//!   ratio at every place: at a clamped edge they show nearly twice the
//!   print's stress, between its ends about the same, and where the infill is
//!   thin under a skin less. One ratio for the whole part would let one place
//!   be loaded too far or leave plastic at another. So after each analysis
//!   every voxel's use of its strength is multiplied by the print's own there
//!   over the voxel's ([`Count::fit`]), the way Le, Norato, Bruns, Ha and
//!   Tortorelli (2010) scale their regions' measures to the largest stress,
//!   here to the analysis that decides.
//! - **The levels keep the strength:** the levels' densities are those that
//!   add the least mass when every voxel takes the level at or above what it
//!   needs, found exactly by dynamic programming (R. Bellman, "On the
//!   approximation of curves by line segments using dynamic programming",
//!   Comm. ACM 4, 1961: one dimension cut into pieces of least cost). A
//!   piece of a level smaller than the smallest member grows into its
//!   neighbours instead of being left out.
//! - **The print decides:** the zones, as their smoothed surfaces make them,
//!   are analysed as printed on the study's mesh, which fits the voxels
//!   anew. Then all their densities are raised or lowered by one factor and
//!   the print analysed again until it is on its limits
//!   ([`crate::topology::lightest::onto_the_limits`]): the zones keep their
//!   shapes, so its factors change evenly. The rounds tighten and loosen the
//!   voxels' limits by what the zones had before that.

use super::{
    InfillProgress, InfillResults, InfillSettings, InfillTrial, InfillZone, OUTSIDE, Part,
    Prepared, PrintToCheck, SHELL, Shell, TrialOutcome, UniformInfill, ZonePlaces, no_interior,
    smallest_piece, surfaces_of, triangles_of,
};
use crate::control::{Control, Stage};
use crate::error::FeaError;
use crate::mesh::Mesh;
use crate::printed::{
    INFILL_FLOOR, InfillLaw, PrintLayout, PrintedBody, SAFETY_CAP, blended, infill_layer_slope,
    infill_layer_strength, infill_ratio, infill_slope, infill_strength, infill_strength_slope,
};
use crate::setup::StaticProblem;
use crate::topology::design::Pipeline;
use crate::topology::grid::{Role, VoxelGrid};
use crate::topology::lightest::{
    self, Candidates, Checked, Descent, Found, Lightest, LightestEnd, MAX_ROUNDS, Reached, Round,
    SETTLED_WITHIN, Steering, Thickness, Wanted, displacement, on_the_limits, onto_the_limits,
    too_weak, uses_there,
};
use crate::topology::stress::{self, NEGLIGIBLE, NORM_EXPONENT};
use crate::topology::{VOID_MODULUS, cell_couplings, for_cells, multigrid};

/// A print's analysis.
pub struct AnalysedPrint<T> {
    /// What it found; its mass is worked out here.
    pub found: Found,
    /// The lowest safety factor of each node of the part's mesh over the load
    /// cases ([`crate::printed::PrintedResults::lowest_by_node`]).
    pub factors: Vec<f64>,
    /// What the caller keeps of the print that becomes the result.
    pub kept: T,
}

/// Analyses a print.
pub type PrintAnalyser<'a, T> = dyn FnMut(&PrintToCheck) -> Result<AnalysedPrint<T>, FeaError> + 'a;

/// What the search for the lightest print found besides its zones.
#[derive(Clone, Debug, PartialEq)]
pub struct LightestPrint {
    /// The rounds of the chosen wall loop count; the first is the lightest
    /// infill of one density, without design iterations.
    pub search: Lightest,
    /// The study's own print.
    pub own: UniformInfill,
}

/// A search for the lightest print under way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightestProgress {
    /// The round; 0 while the prints of one density are analysed.
    pub round: usize,
    /// The whole part's mass, g, and the lowest safety factor of the last
    /// design, by its voxels in a round.
    pub mass: f64,
    pub factor: f64,
}

/// The first move limit of the densities, and a later round's after a large
/// and a small change of the limits, in shares of the range from the lowest
/// to the highest infill.
const MOVE: f64 = 0.2;
const LARGE_CHANGE: f64 = 1.1;
const AFTER_A_LARGE_CHANGE: f64 = 0.1;
const AFTER_A_SMALL_CHANGE: f64 = 0.05;
/// The change of a density, as a share of that range, at which the design is
/// done.
const DONE: f64 = 0.01;
/// The iterations over which a settled mass is judged, and how little it
/// varies then.
const SETTLE_ITERATIONS: usize = 10;
const SETTLE_SPREAD: f64 = 1e-3;
/// The most analyses of the search for the lightest infill of one density,
/// and when it is found: the factor this little over the wanted, or the
/// density known within this much.
const EVEN_CHECKS: usize = 10;
const EVEN_FACTOR: f64 = 1.01;
const EVEN_DENSITY: f64 = 0.002;
/// The steps the levels' densities are chosen from, and how far a density
/// may be over its level.
const LEVEL_STEP: f64 = 0.002;
const LEVEL_SLACK: f64 = 1e-4;
/// The most the print's use of its strength at a place may be over or under
/// its voxel's: a ratio further off is of a place that carries nothing.
const LARGEST_RATIO: f64 = 3.0;
/// How the logarithm of what a print has over what is wanted grows with that
/// of its zones' densities, about: its shell's part does not grow.
const BY_DENSITY: f64 = 1.0;
/// A share this near 1 is a whole voxel.
const WHOLE: f64 = 1.0 - 1e-9;

/// A print of one wall loop count.
struct Print<T> {
    level: Vec<u8>,
    density: Vec<f64>,
    zones: Vec<InfillZone>,
    /// The infill's volume in its zones, in voxels.
    volume: f64,
    compliance: f64,
    /// What its analysis left, and each node's lowest safety factor in it.
    analysis: Option<T>,
    factors: Vec<f64>,
}

/// A voxel's stiffness and strengths beside the solid's, with their slopes
/// by the infill's density.
#[derive(Clone, Copy, Debug, Default)]
struct Strength {
    stiffness: f64,
    d_stiffness: f64,
    material: f64,
    d_material: f64,
    /// Across the layers; 0 for a voxel wholly in a top or bottom skin,
    /// whose neighbours decide.
    layers: f64,
    d_layers: f64,
}

impl Strength {
    /// Of a voxel covered by the shell by `fraction` and by its walls by
    /// `walls`, the rest infill of density `rho` (as
    /// [`crate::printed::zoned_materials`] an element).
    fn new(law: InfillLaw, fraction: f64, walls: f64, rho: f64) -> Self {
        let across = infill_layer_strength(law, rho);
        let holds = if across <= 1.001 * INFILL_FLOOR {
            fraction
        } else {
            walls
        };
        let rest = 1.0 - fraction;
        let in_a_skin = fraction >= WHOLE && walls < WHOLE;
        Self {
            stiffness: blended(fraction, infill_ratio(law, rho)),
            d_stiffness: rest * infill_slope(law, rho),
            material: blended(fraction, infill_strength(law, rho)),
            d_material: rest * infill_strength_slope(law, rho),
            layers: if in_a_skin {
                0.0
            } else {
                blended(holds, across)
            },
            // A voxel wholly in the shell has no infill to make denser.
            d_layers: if in_a_skin || fraction >= WHOLE {
                0.0
            } else {
                (1.0 - holds) * infill_layer_slope(law, rho)
            },
        }
    }
}

/// The strengths of the printed plastic with the layers' direction.
#[derive(Clone, Copy, Debug)]
struct Limits {
    tensile: f64,
    tensile_z: f64,
    shear_z: f64,
    build: [f64; 3],
}

/// The ways a voxel may break: the material, a level section of it and the
/// adhesion of its layers.
const WAYS: usize = 3;

impl Limits {
    /// The stress on a level section, by [`crate::printed`]'s frame: across
    /// the layers, and the square of the whole.
    fn on_layer(&self, s: &[f64; 6]) -> ([f64; 3], f64, f64) {
        let b = self.build;
        let t = [
            s[0] * b[0] + s[3] * b[1] + s[5] * b[2],
            s[3] * b[0] + s[1] * b[1] + s[4] * b[2],
            s[5] * b[0] + s[4] * b[1] + s[2] * b[2],
        ];
        let normal = t[0] * b[0] + t[1] * b[1] + t[2] * b[2];
        (t, normal, t[0] * t[0] + t[1] * t[1] + t[2] * t[2])
    }

    /// How much of its strength each way uses, for the solid's stress `s` at
    /// a point of a voxel: 1 breaks.
    fn used(&self, s: &[f64; 6], at: &Strength) -> [f64; WAYS] {
        let material =
            at.stiffness * stress::von_mises(s).0 / (self.tensile * at.material.max(INFILL_FLOOR));
        if at.layers <= 0.0 {
            return [material, 0.0, 0.0];
        }
        let (_, normal, whole) = self.on_layer(s);
        let shear = (whole - normal * normal).max(0.0);
        let section = if at.layers < at.material {
            at.stiffness * (normal * normal + 3.0 * shear).sqrt() / (self.tensile * at.layers)
        } else {
            // In solid plastic there is no weaker section.
            0.0
        };
        let tension = normal.max(0.0) / self.tensile_z;
        let layer = at.stiffness
            * (tension * tension + shear / (self.shear_z * self.shear_z)).sqrt()
            / at.layers;
        [material, section, layer]
    }

    /// The derivatives of [`Limits::used`]'s way `way`, whose value is
    /// `value`, by the solid's stress and by the infill's density.
    fn slopes(&self, s: &[f64; 6], at: &Strength, way: usize, value: f64) -> ([f64; 6], f64) {
        let strength = if way == 0 {
            (at.material.max(INFILL_FLOOR), at.d_material)
        } else {
            (at.layers, at.d_layers)
        };
        let by_density = value * (at.d_stiffness / at.stiffness - strength.1 / strength.0);
        if way == 0 {
            let factor = at.stiffness / (self.tensile * strength.0);
            return (stress::von_mises(s).1.map(|g| g * factor), by_density);
        }
        let b = self.build;
        let (t, normal, _) = self.on_layer(s);
        // The normal stress's derivatives, and the whole's square's.
        let of_normal = [
            b[0] * b[0],
            b[1] * b[1],
            b[2] * b[2],
            2.0 * b[0] * b[1],
            2.0 * b[1] * b[2],
            2.0 * b[2] * b[0],
        ];
        let of_whole = [
            2.0 * t[0] * b[0],
            2.0 * t[1] * b[1],
            2.0 * t[2] * b[2],
            2.0 * (t[0] * b[1] + t[1] * b[0]),
            2.0 * (t[1] * b[2] + t[2] * b[1]),
            2.0 * (t[2] * b[0] + t[0] * b[2]),
        ];
        // The value is `factor √q`; q's derivatives to the normal stress and
        // to the whole's square.
        let (factor, by_normal, by_whole) = if way == 1 {
            // q = 3 |t|² − 2 σ_n².
            (
                at.stiffness / (self.tensile * strength.0),
                -4.0 * normal,
                3.0,
            )
        } else {
            // q = ⟨σ_n⟩₊² / σ_t,z² + (|t|² − σ_n²) / τ_z².
            let z = self.tensile_z * self.tensile_z;
            let shear = self.shear_z * self.shear_z;
            (
                at.stiffness / strength.0,
                2.0 * normal.max(0.0) / z - 2.0 * normal / shear,
                1.0 / shear,
            )
        };
        let root = (value / factor).max(1e-300);
        let scale = factor / (2.0 * root);
        (
            std::array::from_fn(|i| scale * (by_normal * of_normal[i] + by_whole * of_whole[i])),
            by_density,
        )
    }
}

/// What every wall loop count of a search shares.
#[derive(Clone, Copy)]
struct Shared<'a> {
    prepared: &'a Prepared,
    mesh: &'a Mesh,
    settings: &'a InfillSettings,
    wanted: Wanted,
    limits: Limits,
    control: &'a Control<'a>,
    observer: &'a dyn Fn(&InfillProgress),
    /// The counts of the range.
    counts: usize,
}

/// One wall loop count's search.
struct Count<'a, 'b, T> {
    shared: Shared<'a>,
    analyser: &'a mut PrintAnalyser<'b, T>,
    /// The counts tried before it.
    done: usize,
    layout: PrintLayout,
    shell: Shell,
    /// The voxels with some infill, and the share of each that is infill.
    cells: Vec<usize>,
    share: Vec<f64>,
    corners: [stress::StressMatrix; 8],
    pipeline: Pipeline,
    x: Vec<f64>,
    descent: Descent,
    displacements: Vec<Vec<f64>>,
    adjoints: [Vec<Vec<f64>>; 2],
    /// The last design analysed: each voxel's density and what the voxels
    /// use of each limit.
    density: Vec<f64>,
    used: [f64; 2],
    /// How much of its strength each voxel uses in that design, by its own
    /// stresses, and what that is multiplied by ([`Count::fit`]).
    uses: Vec<f64>,
    ratios: Vec<f64>,
    /// The mean infill of the last print kept of a round.
    printed: f64,
    /// The voxels' levels of the last print with zones that was analysed, and
    /// where its zones are ([`Count::as_printed`]).
    places: Option<(Vec<u8>, ZonePlaces)>,
    /// The whole part's mass per design iteration, g.
    history: Vec<f64>,
}

/// How a wall loop count ended.
enum CountEnd<T> {
    /// Not even the highest infill holds.
    TooWeak(Found),
    Held(Box<HeldCount<T>>),
}

/// What a wall loop count that holds found.
struct HeldCount<T> {
    lightest: Lightest,
    print: Print<T>,
    /// The lightest print of one density.
    even: UniformInfill,
    history: Vec<f64>,
}

/// A print of one density everywhere: the density, the print and what its
/// analysis found.
type EvenPrint<T> = (f64, Print<T>, Found);

impl<'a, 'b, T> Count<'a, 'b, T> {
    fn new(
        shared: Shared<'a>,
        analyser: &'a mut PrintAnalyser<'b, T>,
        done: usize,
        layout: PrintLayout,
        shell: Shell,
    ) -> Self {
        let part = &shared.prepared.part;
        let grid = part.grid;
        let count = grid.cell_count();
        let roles: Vec<Role> = (0..count)
            .map(|cell| {
                if shell.infill(part, cell) {
                    Role::Design
                } else {
                    Role::Void
                }
            })
            .collect();
        let cells: Vec<usize> = (0..count).filter(|&c| roles[c] == Role::Design).collect();
        let share: Vec<f64> = (0..count)
            .map(|cell| {
                if roles[cell] == Role::Design {
                    1.0 - shell.fraction[cell]
                } else {
                    0.0
                }
            })
            .collect();
        let pipeline = Pipeline::new(
            grid,
            roles,
            &[],
            None,
            None,
            None,
            shared.prepared.radius,
            multigrid::thread_count(),
        );
        Self {
            shared,
            analyser,
            done,
            layout,
            corners: stress::corner_stress_matrices(grid.size, part.poisson),
            x: vec![1.0; pipeline.variables()],
            descent: Descent::new(pipeline.variables(), cells.len(), &shared.wanted),
            pipeline,
            displacements: part.at_rest(),
            adjoints: [part.at_rest(), part.at_rest()],
            density: vec![shared.settings.cap; count],
            used: [0.0; 2],
            uses: vec![0.0; count],
            ratios: vec![1.0; count],
            printed: 0.0,
            places: None,
            history: Vec::new(),
            shell,
            cells,
            share,
        }
    }

    fn part(&self) -> &'a Part {
        &self.shared.prepared.part
    }

    /// The whole part's mass with so much infill (in voxels), g.
    fn mass(&self, volume: f64) -> f64 {
        (self.shell.solid + volume) * self.part().voxel_mass
    }

    /// The infill's volume with each voxel's density, in voxels.
    fn volume(&self, density: &[f64]) -> f64 {
        self.share.iter().zip(density).map(|(w, rho)| w * rho).sum()
    }

    fn progress(&self, round: usize, mass: f64, factor: f64) {
        (self.shared.observer)(&InfillProgress {
            wall_loops: self.layout.wall_loops,
            done: self.done,
            counts: self.shared.counts,
            history: self.history.clone(),
            lightest: Some(LightestProgress {
                round,
                mass,
                factor,
            }),
        });
    }

    /// Fits the voxels to the print's analysis: each one's ratio of the
    /// print's use of its strength there (`factors`: the nodes' safety
    /// factors) to the voxel's own in the last design. `first`: the first
    /// time; later the mean, by the logarithm, of the new ratio and the last,
    /// so that the rounds do not swing about it.
    fn fit(&mut self, factors: &[f64], first: bool) {
        let part = self.part();
        let there = uses_there(
            &part.grid,
            &self.shared.mesh.nodes,
            factors,
            self.shared.wanted.safety_factor,
            SAFETY_CAP,
        );
        let ratios = ratios_of(&part.grid, &part.roles, &there, &self.uses);
        for (ratio, new) in self.ratios.iter_mut().zip(ratios) {
            *ratio = if first { new } else { (*ratio * new).sqrt() };
        }
        self.used[0] = self
            .uses
            .iter()
            .zip(&self.ratios)
            .map(|(own, ratio)| own * ratio)
            .fold(0.0, f64::max);
    }

    /// Analyses the design of the variables on the voxels; its mass and its
    /// limits' use are kept.
    fn analyse(&mut self) -> Result<Reached, FeaError> {
        let part = self.part();
        let Shared {
            prepared,
            settings,
            wanted,
            limits,
            control,
            ..
        } = self.shared;
        let law = prepared.law;
        let grid = &part.grid;
        let count = grid.cell_count();
        let threads = multigrid::thread_count();
        let range = settings.cap - settings.floor;
        let densities = self.pipeline.forward(&self.x, 0.0);
        let density: Vec<f64> = densities
            .physical
            .iter()
            .map(|z| settings.floor + range * z.clamp(0.0, 1.0))
            .collect();
        let strength: Vec<Strength> = (0..count)
            .map(|cell| match part.roles[cell] {
                Role::Void => Strength::default(),
                _ => Strength::new(
                    law,
                    self.shell.fraction[cell],
                    self.shell.walls[cell],
                    density[cell],
                ),
            })
            .collect();
        let least = VOID_MODULUS * part.youngs;
        let modulus: Vec<f64> = strength
            .iter()
            .map(|s| least + s.stiffness.clamp(0.0, 1.0) * (part.youngs - least))
            .collect();
        let hierarchy = multigrid::Hierarchy::new(
            grid,
            part.halvings,
            &part.k0,
            &modulus,
            &part.supports,
            part.youngs * part.k0[0][0],
            control,
        )?;
        let tolerance = settings.solver_tolerance;
        for (f, u) in part.forces.iter().zip(self.displacements.iter_mut()) {
            let mut b = f.clone();
            part.supports.project(&mut b);
            hierarchy.solve(&b, u, tolerance, 2000, control)?;
        }
        // How much of its strength each voxel's corners use, each way.
        let corners = &self.corners;
        let ratios = &self.ratios;
        let solid = |cell: usize, u: &[f64]| {
            let (nodes, ue) = stress::gather(grid, u, cell);
            let stresses: [[f64; 6]; 8] = std::array::from_fn(|a| {
                stress::stress_of(&corners[a], &ue).map(|v| v * part.youngs)
            });
            (nodes, stresses)
        };
        let uses: Vec<Vec<[[f64; WAYS]; 8]>> = self
            .displacements
            .iter()
            .map(|u| {
                for_cells(count, threads, [[0.0; WAYS]; 8], &|cell| {
                    if part.roles[cell] == Role::Void {
                        return [[0.0; WAYS]; 8];
                    }
                    let (_, stresses) = solid(cell, u);
                    stresses.map(|s| {
                        limits
                            .used(&s, &strength[cell])
                            .map(|used| used * ratios[cell])
                    })
                })
            })
            .collect();
        control.check()?;
        let values = || uses.iter().flatten().flatten().flatten().copied();
        let max = values().fold(0.0, f64::max).max(1e-300);
        let p = NORM_EXPONENT;
        let norm = max
            * values()
                .map(|v| (v / max).powf(p))
                .sum::<f64>()
                .powf(1.0 / p);
        // The factor wanted is how many times the strength may be used.
        let factor = wanted.safety_factor;
        let mut own_uses = vec![0.0f64; count];
        for case in &uses {
            for ((own, used), ratio) in own_uses.iter_mut().zip(case).zip(ratios) {
                let most = used.iter().flatten().copied().fold(0.0, f64::max);
                *own = own.max(factor * most / ratio);
            }
        }
        let mut by_density = vec![0.0; count];
        // −λᵀ ∂K/∂ρ u of an adjoint solution λ.
        let implicit = |slope: &mut [f64], adjoint: &[f64], u: &[f64]| {
            let coupled = cell_couplings(grid, &part.k0, adjoint, u, &part.roles, threads);
            for ((slot, s), coupled) in slope.iter_mut().zip(&strength).zip(coupled) {
                *slot -= s.d_stiffness * (part.youngs - least) * coupled;
            }
        };
        let [for_strength, for_displacement] = &mut self.adjoints;
        for ((case, u), adjoint) in uses
            .iter()
            .zip(&self.displacements)
            .zip(for_strength.iter_mut())
        {
            let mut load = vec![0.0; u.len()];
            for (cell, used) in case.iter().enumerate() {
                if used.iter().flatten().all(|v| *v < NEGLIGIBLE * norm) {
                    continue;
                }
                let (nodes, stresses) = solid(cell, u);
                let ratio = ratios[cell];
                for (a, ways) in used.iter().enumerate() {
                    let mut gradient = [0.0; 6];
                    for (way, &value) in ways.iter().enumerate() {
                        if value < NEGLIGIBLE * norm {
                            continue;
                        }
                        // ∂norm/∂value.
                        let weight = ratio * (value / norm).powf(p - 1.0);
                        let (by_stress, own) =
                            limits.slopes(&stresses[a], &strength[cell], way, value / ratio);
                        by_density[cell] += weight * own;
                        for (sum, g) in gradient.iter_mut().zip(by_stress) {
                            *sum += weight * g;
                        }
                    }
                    for (b, &node) in nodes.iter().enumerate() {
                        for c in 0..3 {
                            let along: f64 = (0..6)
                                .map(|row| corners[a][row][3 * b + c] * gradient[row])
                                .sum();
                            load[3 * node + c] += part.youngs * along;
                        }
                    }
                }
            }
            part.supports.project(&mut load);
            hierarchy.solve(&load, adjoint, tolerance, 2000, control)?;
            implicit(&mut by_density, adjoint, u);
        }
        let to_variables = |by_density: Vec<f64>, scale: f64| {
            let by_physical: Vec<f64> = by_density.iter().map(|v| v * range * scale).collect();
            self.pipeline.backward(&densities, &by_physical)
        };
        let mut used = [factor * max, 0.0];
        let mut norms = [factor * norm, 0.0];
        let mut slopes = [to_variables(by_density, factor), Vec::new()];
        if let Some(limit) = wanted.max_displacement {
            control.check()?;
            let measured = displacement(&part.forces, &self.displacements);
            let mut by_density = vec![0.0; count];
            for ((mut load, u), adjoint) in measured
                .loads
                .into_iter()
                .zip(&self.displacements)
                .zip(for_displacement.iter_mut())
            {
                part.supports.project(&mut load);
                hierarchy.solve(&load, adjoint, tolerance, 2000, control)?;
                implicit(&mut by_density, adjoint, u);
            }
            used[1] = measured.max / limit;
            norms[1] = measured.norm / limit;
            slopes[1] = to_variables(by_density, 1.0 / limit);
        }
        let interior = self.shell.interior;
        let shares: Vec<f64> = self.share.iter().map(|w| w / interior).collect();
        let volume = shares
            .iter()
            .zip(&densities.physical)
            .map(|(w, z)| w * z)
            .sum();
        let volume_slope = self.pipeline.backward(&densities, &shares);
        self.density = density;
        self.uses = own_uses;
        self.used = used;
        Ok(Reached {
            used,
            norms,
            slopes,
            volume,
            volume_slope,
        })
    }

    /// The print of the voxels' levels `levels` (by [`Count::cells`]) of the
    /// densities `densities`, without its analysis.
    fn print(&mut self, levels: &[u8], densities: &[f64]) -> Result<Print<T>, FeaError> {
        let part = self.part();
        let mut held = vec![0.0; densities.len()];
        for (&k, &cell) in levels.iter().zip(&self.cells) {
            held[usize::from(k)] += self.share[cell];
        }
        // The zones that hold something, from the lowest.
        let mut number = vec![0u8; densities.len()];
        let mut zones = Vec::new();
        for (k, &volume) in held.iter().enumerate() {
            number[k] = zones.len() as u8;
            if volume > 0.0 {
                zones.push(InfillZone {
                    density: densities[k],
                    share: volume / self.shell.interior,
                });
            }
        }
        let mut level: Vec<u8> = part
            .roles
            .iter()
            .map(|role| if *role == Role::Void { OUTSIDE } else { SHELL })
            .collect();
        let mut zoned = vec![0.0; level.len()];
        for (&k, &cell) in levels.iter().zip(&self.cells) {
            level[cell] = number[usize::from(k)];
            zoned[cell] = densities[usize::from(k)];
        }
        let relative = self.shell.relative(self.shared.prepared.law, &zoned);
        let (compliance, _) = part.solve(
            &relative,
            &mut self.displacements,
            self.shared.settings.solver_tolerance,
            self.shared.control,
        )?;
        let density = (0..level.len())
            .map(|cell| {
                if level[cell] < SHELL {
                    self.density[cell]
                } else {
                    0.0
                }
            })
            .collect();
        Ok(Print {
            volume: self.volume(&zoned),
            level,
            density,
            zones,
            compliance,
            analysis: None,
            factors: Vec::new(),
        })
    }

    /// Analyses a print as it is printed: with its zones' surfaces. The zones
    /// of the print before, only denser or less dense, are where they were
    /// (mitcad#7781).
    fn as_printed(&mut self, print: &mut Print<T>) -> Result<Found, FeaError> {
        let zones = &print.zones;
        let field = if zones.len() > 1 {
            let kept = self.places.take().filter(|(of, _)| *of == print.level);
            let (level, places) = match kept {
                Some(kept) => kept,
                None => {
                    // The lowest zone is the whole part: what no other holds.
                    let surfaces: Vec<_> =
                        surfaces_of(&self.part().grid, &print.level, zones.len())
                            .iter()
                            .skip(1)
                            .map(triangles_of)
                            .collect();
                    let places = ZonePlaces::new(self.shared.mesh, surfaces.iter())?;
                    (print.level.clone(), places)
                }
            };
            let densities: Vec<f64> = zones.iter().map(|zone| zone.density).collect();
            let field = places.field(&densities);
            self.places = Some((level, places));
            Some(field)
        } else {
            None
        };
        self.shared.control.check()?;
        let mut layout = self.layout.clone();
        layout.infill_density = print.volume / self.shell.interior;
        let AnalysedPrint {
            mut found,
            factors,
            kept,
        } = (self.analyser)(&PrintToCheck {
            layout: &layout,
            field: field.as_ref(),
            leading: false,
        })?;
        found.amount = self.mass(print.volume);
        print.analysis = Some(kept);
        print.factors = factors;
        Ok(found)
    }

    /// The print of one density everywhere, analysed.
    fn even(&mut self, density: f64) -> Result<(Print<T>, Found), FeaError> {
        self.shared.control.check()?;
        self.density.fill(density);
        let levels = vec![0; self.cells.len()];
        let mut print = self.print(&levels, &[density])?;
        let found = self.as_printed(&mut print)?;
        self.progress(0, found.amount, found.lowest());
        Ok((print, found))
    }

    /// The lightest print of one density between `low`, which does not
    /// hold, and `high`, which does; whether it was stopped before it was
    /// found.
    fn lightest_even(
        &mut self,
        mut low: (f64, f64),
        mut high: EvenPrint<T>,
    ) -> Result<(EvenPrint<T>, bool), FeaError> {
        let wanted = self.shared.wanted;
        // Which end moved last, and how many times on end.
        let mut run = (false, 0);
        for _ in 0..EVEN_CHECKS {
            let margin = wanted.margin(&high.2);
            if margin <= EVEN_FACTOR || high.0 - low.0 <= EVEN_DENSITY {
                break;
            }
            let (below, above) = (low.1.max(1e-6).ln(), margin.ln());
            let goal = (0.5 * (1.0 + EVEN_FACTOR)).ln();
            let share = if run.1 >= 2 {
                0.5
            } else {
                ((goal - below) / (above - below)).clamp(0.05, 0.95)
            };
            let density = (low.0.ln() + share * (high.0 / low.0).ln()).exp();
            // To a tenth of a percent, as the levels.
            let density = ((density * 1000.0).ceil() / 1000.0)
                .clamp(low.0 + 0.5 * EVEN_DENSITY, high.0 - 0.5 * EVEN_DENSITY);
            let (print, found) = match self.even(density) {
                Ok(tried) => tried,
                Err(FeaError::Cancelled) => return Ok((high, true)),
                Err(e) => return Err(e),
            };
            let held = wanted.held_by(&found);
            run = if run.0 == held {
                (held, run.1 + 1)
            } else {
                (held, 1)
            };
            if held {
                high = (density, print, found);
            } else {
                low = (density, wanted.margin(&found));
            }
        }
        Ok((high, false))
    }

    /// The count's lightest print.
    fn run(mut self) -> Result<CountEnd<T>, FeaError> {
        let Shared {
            wanted, settings, ..
        } = self.shared;
        let even_round = |density: f64, found: &Found| Round {
            iterations: 0,
            settled: true,
            share: density,
            found: Ok(*found),
        };
        let wall_loops = self.layout.wall_loops;
        let uniform = |density: f64, print: &Print<T>, found: &Found| UniformInfill {
            wall_loops,
            density,
            mass: found.amount,
            compliance: print.compliance,
            material_safety: Some(found.factor),
            layer_safety: found.layer_factor,
        };
        let without_zones = |end, density: f64, print: Print<T>, found: Found| {
            CountEnd::Held(Box::new(HeldCount {
                lightest: Lightest {
                    wanted,
                    rounds: vec![even_round(density, &found)],
                    chosen: Some(0),
                    end,
                    buckling: Vec::new(),
                },
                even: uniform(density, &print, &found),
                print,
                history: Vec::new(),
            }))
        };
        let (print, found) = self.even(settings.floor)?;
        if wanted.held_by(&found) {
            // The least there is only with the fewest walls; with more the
            // walls are what holds.
            let end = if wall_loops == settings.wall_loops[0] {
                LightestEnd::Least
            } else {
                LightestEnd::Found
            };
            return Ok(without_zones(end, settings.floor, print, found));
        }
        let low = (settings.floor, wanted.margin(&found));
        let (print, found) = self.even(settings.cap)?;
        if !wanted.held_by(&found) {
            return Ok(CountEnd::TooWeak(found));
        }
        let ((density, print, found), stopped) =
            self.lightest_even(low, (settings.cap, print, found))?;
        if stopped {
            return Ok(without_zones(LightestEnd::Stopped, density, print, found));
        }
        let even = uniform(density, &print, &found);
        let start = (density - settings.floor) / (settings.cap - settings.floor);
        self.x.fill(start.clamp(0.0, 1.0));
        match self.analyse() {
            Ok(_) => {}
            Err(FeaError::Cancelled) => {
                return Ok(without_zones(LightestEnd::Stopped, density, print, found));
            }
            Err(e) => return Err(e),
        }
        // How the voxels' strengths and the print's own go together.
        self.fit(&print.factors, true);
        let mut steering = Steering::fitted();
        steering.start(self.used, wanted.used(&found));
        let rounds = vec![even_round(density, &found)];
        let (lightest, print) =
            lightest::search(&mut self, &wanted, steering, rounds, Some((0, print)))?;
        Ok(CountEnd::Held(Box::new(HeldCount {
            lightest,
            print,
            even,
            history: self.history,
        })))
    }
}

impl<T> Candidates for Count<'_, '_, T> {
    type Design = Print<T>;

    fn optimise(
        &mut self,
        limits: [f64; 2],
        moved: Option<f64>,
        round: usize,
    ) -> Result<bool, FeaError> {
        let settings = self.shared.settings;
        let iterations = match moved {
            None => settings.max_iterations,
            Some(_) => settings.max_iterations.div_ceil(2),
        };
        self.descent.restart(match moved {
            None => MOVE,
            Some(moved) if moved > LARGE_CHANGE => AFTER_A_LARGE_CHANGE,
            Some(_) => AFTER_A_SMALL_CHANGE,
        });
        let first = self.history.len();
        for iteration in 0..iterations {
            self.shared.control.check()?;
            let within = (round - 1) as f64 + iteration as f64 / iterations as f64;
            self.shared.control.report(
                Stage::Optimise,
                (self.done as f64 + within / MAX_ROUNDS as f64) / self.shared.counts as f64,
            );
            let at = self.analyse()?;
            self.history.push(self.mass(self.volume(&self.density)));
            let found = self.by_the_voxels();
            self.progress(round, found.amount, found.factor);
            let next = self.descent.next(&self.x, &at, limits, None);
            let change = next
                .iter()
                .zip(&self.x)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f64::max);
            if self.descent.worst(at.used, limits) <= SETTLED_WITHIN
                && (change <= DONE || flat(&self.history[first..]))
            {
                // The design analysed is the one kept.
                return Ok(true);
            }
            self.x = next;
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
        self.printed
    }

    fn by_the_voxels(&self) -> Found {
        let wanted = self.shared.wanted;
        Found {
            amount: self.mass(self.volume(&self.density)),
            factor: wanted.safety_factor / self.used[0].max(1e-12),
            layer_factor: None,
            kept_factor: None,
            displacement: wanted.max_displacement.unwrap_or(0.0) * self.used[1],
        }
    }

    fn check(&mut self, _settled: bool) -> Result<Checked<Print<T>>, FeaError> {
        let Shared {
            settings, wanted, ..
        } = self.shared;
        let needed: Vec<(f64, f64)> = self
            .cells
            .iter()
            .map(|&cell| (self.density[cell], self.share[cell]))
            .collect();
        let densities = strong_levels(&needed, [settings.floor, settings.cap], settings.levels);
        let mut levels: Vec<u8> = needed
            .iter()
            .map(|(rho, _)| level_at_or_above(&densities, *rho))
            .collect();
        let grid = &self.part().grid;
        grow_small_pieces(
            grid,
            &self.cells,
            &mut levels,
            densities.len(),
            smallest_piece(self.shared.prepared.member, grid.size),
        );
        // The zones' densities by the logarithm of the factor they are raised
        // by, as far as the infill allowed lets them.
        let (least, most) = (densities[0], densities[densities.len() - 1]);
        let thickness = Thickness {
            start: 0.0,
            range: [
                (settings.floor / most).ln().min(0.0),
                (settings.cap / least).ln().max(0.0),
            ],
            slope: BY_DENSITY,
            enough: on_the_limits(),
            apart: f64::NEG_INFINITY,
        };
        let checked = onto_the_limits(&wanted, thickness, None, &mut |raised| {
            let (levels, densities) = if raised == 0.0 {
                (levels.clone(), densities.clone())
            } else {
                raised_levels(&levels, &densities, raised, [settings.floor, settings.cap])
            };
            let mut print = self.print(&levels, &densities)?;
            match self.as_printed(&mut print) {
                Ok(found) => {
                    // The voxels are those of the zones as they were found.
                    if raised == 0.0 {
                        self.fit(&print.factors, false);
                    }
                    Ok((print, Ok(found)))
                }
                Err(FeaError::Cancelled) => Err(FeaError::Cancelled),
                Err(e) => Ok((print, Err(e.to_string()))),
            }
        })?;
        self.printed = checked.design.volume / self.shell.interior;
        Ok(checked)
    }

    fn unchecked(&mut self) -> Print<T> {
        Print {
            level: Vec::new(),
            density: Vec::new(),
            zones: Vec::new(),
            volume: 0.0,
            compliance: 0.0,
            analysis: None,
            factors: Vec::new(),
        }
    }
}

/// Each voxel's ratio of the print's use of its strength (`there`) to its own
/// (`own`), at most [`LARGEST_RATIO`] either way; where the print's is not
/// known, the nearest voxel's by steps across faces.
fn ratios_of(grid: &VoxelGrid, roles: &[Role], there: &[Option<f64>], own: &[f64]) -> Vec<f64> {
    let mut ratios = vec![f64::NAN; own.len()];
    let mut queue: Vec<usize> = Vec::with_capacity(own.len());
    for (cell, used) in there.iter().enumerate() {
        if let Some(used) = used
            && roles[cell] != Role::Void
            && own[cell] > 0.0
        {
            ratios[cell] = (used / own[cell]).clamp(1.0 / LARGEST_RATIO, LARGEST_RATIO);
            queue.push(cell);
        }
    }
    let mut next = 0;
    while next < queue.len() {
        let cell = queue[next];
        next += 1;
        for other in super::neighbours(grid, cell) {
            if ratios[other].is_nan() {
                ratios[other] = ratios[cell];
                queue.push(other);
            }
        }
    }
    // Nothing is known of the print anywhere.
    for ratio in &mut ratios {
        if ratio.is_nan() {
            *ratio = 1.0;
        }
    }
    ratios
}

/// Whether the last [`SETTLE_ITERATIONS`] masses lie within
/// [`SETTLE_SPREAD`] of the largest.
fn flat(history: &[f64]) -> bool {
    if history.len() < SETTLE_ITERATIONS {
        return false;
    }
    let last = &history[history.len() - SETTLE_ITERATIONS..];
    let low = last.iter().copied().fold(f64::INFINITY, f64::min);
    let high = last.iter().copied().fold(0.0, f64::max);
    high - low <= SETTLE_SPREAD * high
}

/// At most `count` densities, ascending, of which every voxel takes the one
/// at or above what it needs (`needed`: a voxel's density and its share of
/// infill) with the least mass added: the last is what the densest voxel
/// needs, the others cut the voxels in between where it costs the least.
fn strong_levels(needed: &[(f64, f64)], [floor, cap]: [f64; 2], count: usize) -> Vec<f64> {
    let most = needed.iter().map(|v| v.0).fold(floor, f64::max);
    let bins = ((most - LEVEL_SLACK - floor) / LEVEL_STEP).ceil().max(0.0) as usize;
    let top = |bin: usize| (floor + bin as f64 * LEVEL_STEP).min(cap.max(floor));
    // Each bin holds the densities over the one before it.
    let mut weight = vec![0.0; bins + 1];
    for &(rho, share) in needed {
        let bin = ((rho - LEVEL_SLACK - floor) / LEVEL_STEP).ceil().max(0.0) as usize;
        weight[bin.min(bins)] += share;
    }
    let mut below = vec![0.0; bins + 2];
    for (bin, w) in weight.iter().enumerate() {
        below[bin + 1] = below[bin] + w;
    }
    // The mass of the bins from `from` to `to` all at the last one's top; the
    // least mass of the first bins in one level more than before.
    let piece = |from: usize, to: usize| (below[to + 1] - below[from]) * top(to);
    let levels = count.clamp(1, bins + 1);
    let mut least: Vec<f64> = (0..=bins).map(|to| piece(0, to)).collect();
    let mut cuts: Vec<Vec<usize>> = vec![vec![0; bins + 1]];
    for _ in 1..levels {
        let mut next = least.clone();
        let mut cut = vec![usize::MAX; bins + 1];
        for to in 1..=bins {
            for from in 1..=to {
                let mass = least[from - 1] + piece(from, to);
                if mass < next[to] - 1e-12 {
                    next[to] = mass;
                    cut[to] = from;
                }
            }
        }
        least = next;
        cuts.push(cut);
    }
    let mut out = Vec::with_capacity(levels);
    let mut to = bins;
    for (level, cut) in cuts.iter().enumerate().rev() {
        let from = cut[to];
        // This level saves nothing over one fewer.
        if from == usize::MAX {
            continue;
        }
        // To a tenth of a percent, as the levels are printed.
        out.push((top(to) * 1000.0).round() / 1000.0);
        if level == 0 || from == 0 {
            break;
        }
        to = from - 1;
    }
    out.reverse();
    out
}

/// The zones of `levels` with every one of their ascending `densities` raised
/// by the factor whose logarithm is `raised`, within the infill allowed and to
/// a tenth of a percent: the voxels' levels and the densities, of which those
/// that have become the same are one.
fn raised_levels(
    levels: &[u8],
    densities: &[f64],
    raised: f64,
    [floor, cap]: [f64; 2],
) -> (Vec<u8>, Vec<f64>) {
    let mut out: Vec<f64> = Vec::with_capacity(densities.len());
    let mut number = vec![0u8; densities.len()];
    for (slot, density) in number.iter_mut().zip(densities) {
        let density = ((density * raised.exp() * 1000.0).round() / 1000.0).clamp(floor, cap);
        if out.last().is_none_or(|last| density > *last) {
            out.push(density);
        }
        *slot = (out.len() - 1) as u8;
    }
    let levels = levels.iter().map(|&k| number[usize::from(k)]).collect();
    (levels, out)
}

/// The first of the ascending `densities` that is at or above `rho`.
fn level_at_or_above(densities: &[f64], rho: f64) -> u8 {
    densities
        .iter()
        .position(|d| rho <= d + 2.0 * LEVEL_SLACK)
        .unwrap_or(densities.len().saturating_sub(1)) as u8
}

/// Grows every piece of a level and those above it with fewer than `least`
/// voxels into the voxels around it, which take its level: a zone that small
/// is not printed, and what needs it would be left weaker.
fn grow_small_pieces(
    grid: &VoxelGrid,
    cells: &[usize],
    levels: &mut [u8],
    count: usize,
    least: usize,
) {
    let mut position = vec![u32::MAX; grid.cell_count()];
    for (i, &cell) in cells.iter().enumerate() {
        position[cell] = i as u32;
    }
    for k in (1..count).rev() {
        let mut seen = vec![false; cells.len()];
        for start in 0..cells.len() {
            if seen[start] || usize::from(levels[start]) < k {
                continue;
            }
            seen[start] = true;
            let mut piece = vec![start];
            let mut joined = false;
            let mut next = 0;
            // The voxels of the level, then the ones around them in the order
            // of their distance, each with what it touches.
            let mut around: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
            loop {
                while next < piece.len() {
                    for other in super::neighbours(grid, cells[piece[next]]) {
                        let i = position[other] as usize;
                        if i >= cells.len() {
                            continue;
                        }
                        if usize::from(levels[i]) < k {
                            around.push_back(i);
                        } else if !seen[i] {
                            seen[i] = true;
                            piece.push(i);
                        } else if piece.len() < least && !piece.contains(&i) {
                            // Grown up to a piece looked at before.
                            joined = true;
                        }
                    }
                    next += 1;
                }
                if joined || piece.len() >= least {
                    break;
                }
                let Some(i) = around.pop_front() else {
                    break;
                };
                if usize::from(levels[i]) < k {
                    levels[i] = k as u8;
                    seen[i] = true;
                    piece.push(i);
                }
            }
        }
    }
}

/// The lightest print of `problem`'s one body printed as `layout` in the
/// material `body` that holds what `settings.lightest` wants (see the
/// module). `analyser` analyses each print; what it gives besides is
/// returned of the print that became the result. `observer` sees each
/// analysed print and each design iteration. Stopped once a print holds, the
/// lightest so far is the result.
pub fn optimise_lightest_infill<T>(
    problem: &StaticProblem,
    layout: &PrintLayout,
    body: &PrintedBody,
    settings: &InfillSettings,
    control: &Control,
    analyser: &mut PrintAnalyser<T>,
    observer: &dyn Fn(&InfillProgress),
) -> Result<(InfillResults, T), FeaError> {
    let wanted = settings
        .lightest
        .ok_or_else(|| FeaError::Setup("no safety factor is wanted".to_owned()))?;
    let prepared = Prepared::new(problem, layout, body, settings, control)?;
    let part = &prepared.part;
    let length = layout.build.iter().map(|v| v * v).sum::<f64>().sqrt();
    let [from, to] = settings.wall_loops;
    let counts = (to - from + 1) as usize;
    let shared = Shared {
        prepared: &prepared,
        mesh: &problem.mesh,
        settings,
        wanted,
        limits: Limits {
            tensile: body.tensile,
            tensile_z: body.tensile_z,
            shear_z: body.shear_z,
            build: layout.build.map(|v| v / length),
        },
        control,
        observer,
        counts,
    };
    let mass = |volume: f64| volume * part.voxel_mass;

    // The study's own print, which the result is compared with.
    let shell = prepared.shell_of(layout, layout.wall_loops);
    let volume = shell.solid + layout.infill_density * shell.interior;
    let found = analyser(&PrintToCheck {
        layout,
        field: None,
        leading: false,
    })?
    .found;
    let mut displacements = part.at_rest();
    let even = vec![layout.infill_density; part.grid.cell_count()];
    let (compliance, _) = part.solve(
        &shell.relative(prepared.law, &even),
        &mut displacements,
        settings.solver_tolerance,
        control,
    )?;
    let own = UniformInfill {
        wall_loops: layout.wall_loops,
        density: layout.infill_density,
        mass: mass(volume),
        compliance,
        material_safety: Some(found.factor),
        layer_safety: found.layer_factor,
    };

    let mut trials: Vec<InfillTrial> = Vec::with_capacity(counts);
    let mut best: Option<(usize, Lightest, Print<T>, Vec<f64>)> = None;
    let mut uniform: Option<UniformInfill> = None;
    // The nearest to holding of those that do not.
    let mut nearest: Option<Found> = None;
    let mut stopped = false;
    for (done, wall_loops) in (from..=to).enumerate() {
        let shell = prepared.shell_of(layout, wall_loops);
        let mut trial = InfillTrial {
            wall_loops,
            outcome: TrialOutcome::Solved,
            mean: 0.0,
            mass: mass(shell.solid),
            compliance: 0.0,
            iterations: 0,
            material_safety: None,
            layer_safety: None,
        };
        if shell.interior <= 0.0 {
            trial.outcome = TrialOutcome::NoInterior;
            trials.push(trial);
            continue;
        }
        let solid = shell.solid;
        let interior = shell.interior;
        let least = mass(solid + settings.floor * interior);
        if let Some((index, ..)) = &best
            && least >= trials[*index].mass * (1.0 - 1e-9)
        {
            trial.outcome = TrialOutcome::NotLighter;
            trial.mass = least;
            trials.push(trial);
            continue;
        }
        let mut print = layout.clone();
        print.wall_loops = wall_loops;
        let ended = match Count::new(shared, &mut *analyser, done, print, shell).run() {
            Ok(ended) => ended,
            // Stopped: the counts tried so far are the search.
            Err(FeaError::Cancelled) if best.is_some() => {
                stopped = true;
                break;
            }
            Err(e) => return Err(e),
        };
        let HeldCount {
            lightest,
            print,
            even,
            history,
        } = match ended {
            CountEnd::TooWeak(found) => {
                trial.outcome = TrialOutcome::TooWeak;
                trial.mean = settings.cap;
                trial.mass = found.amount;
                trial.material_safety = Some(found.factor);
                trial.layer_safety = found.layer_factor;
                trials.push(trial);
                if nearest
                    .as_ref()
                    .is_none_or(|n| wanted.margin(&found) > wanted.margin(n))
                {
                    nearest = Some(found);
                }
                continue;
            }
            CountEnd::Held(held) => *held,
        };
        trial.mean = print.volume / interior;
        trial.mass = mass(solid + print.volume);
        trial.compliance = print.compliance;
        trial.iterations = history.len();
        if let Some(found) = lightest.found() {
            trial.material_safety = Some(found.factor);
            trial.layer_safety = found.layer_factor;
        }
        if uniform.as_ref().is_none_or(|u| even.mass < u.mass) {
            uniform = Some(even);
        }
        stopped = lightest.end == LightestEnd::Stopped;
        trials.push(trial);
        let index = trials.len() - 1;
        if best
            .as_ref()
            .is_none_or(|(i, ..)| trials[index].mass < trials[*i].mass)
        {
            best = Some((index, lightest, print, history));
        }
        if stopped {
            break;
        }
    }
    let (Some((index, mut search, print, history)), Some(uniform)) = (best, uniform) else {
        return Err(match nearest {
            Some(found) => too_weak(&wanted, &found, true),
            None => FeaError::Setup(no_interior()),
        });
    };
    if stopped {
        search.end = LightestEnd::Stopped;
    }
    control.report(Stage::Optimise, 1.0);
    let analysis = print.analysis.ok_or(FeaError::Cancelled)?;
    Ok((
        InfillResults {
            grid: part.grid,
            level: print.level,
            density: print.density,
            zones: print.zones,
            wall_loops: trials[index].wall_loops,
            budget: uniform.mass,
            trials,
            uniform,
            member_size: prepared.member,
            filter_radius: prepared.radius,
            history,
            stopped,
            lightest: Some(LightestPrint { search, own }),
        },
        analysis,
    ))
}

#[cfg(test)]
mod tests {
    use mitcad_vec3::Vec3;

    use super::*;
    use crate::printed::GYROID;

    fn limits() -> Limits {
        let b = [0.6, 0.0, 0.8];
        Limits {
            tensile: 50.0,
            tensile_z: 30.0,
            shear_z: 18.0,
            build: b,
        }
    }

    #[test]
    fn zones_are_raised_together_within_the_infill_allowed() {
        let levels = [0, 1, 2, 1];
        let densities = [0.1, 0.2, 0.4];
        let (same, raised) = raised_levels(&levels, &densities, 1.5f64.ln(), [0.1, 0.7]);
        assert_eq!(same, levels);
        assert_eq!(raised, [0.15, 0.3, 0.6]);
        // Those that meet at an end are one zone.
        let (merged, lowered) = raised_levels(&levels, &densities, 0.5f64.ln(), [0.1, 0.7]);
        assert_eq!((merged, lowered), (vec![0, 0, 1, 0], vec![0.1, 0.2]));
        let (merged, dense) = raised_levels(&levels, &densities, 4f64.ln(), [0.1, 0.7]);
        assert_eq!((merged, dense), (vec![0, 1, 1, 1], vec![0.4, 0.7]));
    }

    /// The three ways are the study's own factors turned over.
    #[test]
    fn what_a_voxel_uses_is_one_over_the_studys_factors() {
        use crate::printed::{layer_safety, material_safety, section_safety};
        let limits = limits();
        let s = [12.0, -3.0, 7.0, 2.0, -4.0, 1.5];
        let at = Strength::new(GYROID, 0.3, 0.2, 0.4);
        // The voxel's own stress is the solid's times its stiffness.
        let tensor = crate::tensor::SymTensor(s.map(|v| v * at.stiffness));
        let [material, section, layer] = limits.used(&s, &at);
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9 * b, "{a} {b}");
        near(1.0 / material, material_safety(&tensor, 50.0, at.material));
        near(
            1.0 / section,
            section_safety(&tensor, limits.build, 50.0, at.layers),
        );
        near(
            1.0 / layer,
            layer_safety(&tensor, limits.build, 30.0, 18.0, at.layers),
        );
        // A voxel wholly in a skin: its material only.
        let skin = Strength::new(GYROID, 1.0, 0.2, 0.4);
        assert_eq!(limits.used(&s, &skin)[1..], [0.0, 0.0]);
    }

    #[test]
    fn the_slopes_of_the_ways_match_differences() {
        let limits = limits();
        let s = [12.0, -3.0, 7.0, 2.0, -4.0, 1.5];
        let of = |rho: f64| Strength::new(GYROID, 0.3, 0.2, rho);
        let rho = 0.45;
        let at = of(rho);
        let used = limits.used(&s, &at);
        for way in 0..WAYS {
            let (by_stress, by_density) = limits.slopes(&s, &at, way, used[way]);
            for i in 0..6 {
                let (mut up, mut down) = (s, s);
                up[i] += 1e-5;
                down[i] -= 1e-5;
                let numeric = (limits.used(&up, &at)[way] - limits.used(&down, &at)[way]) / 2e-5;
                assert!(
                    (numeric - by_stress[i]).abs() < 1e-7,
                    "{way} {i}: {numeric} {}",
                    by_stress[i]
                );
            }
            let step = 1e-6;
            let numeric = (limits.used(&s, &of(rho + step))[way]
                - limits.used(&s, &of(rho - step))[way])
                / (2.0 * step);
            assert!(
                (numeric - by_density).abs() < 1e-5 * numeric.abs().max(1.0),
                "{way}: {numeric} {by_density}"
            );
        }
    }

    /// Voxels of 2 mm along a bar whose mesh has a node every 4 mm: a node
    /// speaks for the voxels it lies in or near, the others take the nearest
    /// one's ratio, and one that carries nothing says nothing.
    #[test]
    fn the_voxels_are_fitted_to_the_print_place_by_place() {
        let grid = VoxelGrid {
            origin: [0.0; 3],
            size: 2.0,
            cells: [8, 1, 1],
        };
        let nodes: Vec<Vec3> = [1.0, 5.0, 9.0, 13.0].map(|x| [x, 1.0, 1.0]).to_vec();
        let there = uses_there(&grid, &nodes, &[1.0, 4.0, SAFETY_CAP, 0.1], 2.0, SAFETY_CAP);
        assert_eq!(
            there,
            [
                Some(2.0),
                None,
                Some(0.5),
                None,
                None,
                None,
                Some(20.0),
                None
            ]
        );
        // On a face between two voxels it speaks for both.
        let face = uses_there(&grid, &[[4.0, 0.0, 2.0]], &[2.0], 2.0, SAFETY_CAP);
        assert_eq!(face[..4], [None, Some(1.0), Some(1.0), None]);
        let roles = [Role::Design; 8];
        let ratios = ratios_of(&grid, &roles, &there, &[1.0; 8]);
        assert_eq!(
            [ratios[0], ratios[2], ratios[6], ratios[7]],
            [2.0, 0.5, LARGEST_RATIO, LARGEST_RATIO]
        );
        assert!(ratios.iter().all(|r| [2.0, 0.5, LARGEST_RATIO].contains(r)));
        // Nothing known: the voxels as they are.
        assert_eq!(ratios_of(&grid, &roles, &[None; 8], &[1.0; 8]), [1.0; 8]);
    }

    /// Three groups need 10, 30 and 60 %: three levels fit them, two take
    /// the cheaper of the two ways to join, and none is under what it needs.
    #[test]
    fn the_levels_are_never_under_what_a_place_needs() {
        let mut needed = vec![(0.10, 1.0); 100];
        needed.extend(vec![(0.30, 1.0); 40]);
        needed.extend(vec![(0.60, 1.0); 10]);
        assert_eq!(
            strong_levels(&needed, [0.1, 0.7], 3),
            vec![0.10, 0.30, 0.60]
        );
        // 40 voxels up by 30 % add 12; 100 voxels up by 20 % add 20.
        assert_eq!(strong_levels(&needed, [0.1, 0.7], 2), vec![0.10, 0.60]);
        assert_eq!(strong_levels(&needed, [0.1, 0.7], 1), vec![0.60]);
        // More levels than there are densities: only those needed.
        assert_eq!(strong_levels(&needed, [0.1, 0.7], 5).len(), 3);
        let spread: Vec<(f64, f64)> = (0..200).map(|i| (0.1 + 0.003 * i as f64, 1.0)).collect();
        let levels = strong_levels(&spread, [0.1, 0.7], 4);
        assert_eq!(levels.len(), 4);
        for (rho, _) in &spread {
            let level = levels[usize::from(level_at_or_above(&levels, *rho))];
            assert!(level > rho - 3e-4 && level <= 0.7 + 1e-9, "{rho}: {level}");
        }
        assert_eq!(strong_levels(&[(0.1, 1.0)], [0.1, 0.7], 3), vec![0.1]);
    }

    #[test]
    fn small_pieces_grow_instead_of_being_left_out() {
        let grid = VoxelGrid {
            origin: [0.0; 3],
            size: 1.0,
            cells: [12, 1, 1],
        };
        let cells: Vec<usize> = (0..12).collect();
        let mut levels = [0, 0, 0, 2, 0, 0, 0, 0, 0, 1, 1, 1];
        grow_small_pieces(&grid, &cells, &mut levels, 3, 3);
        // The voxel of level 2 with its neighbours; what is large enough
        // stays, and nothing falls.
        assert_eq!(levels.iter().filter(|k| **k == 2).count(), 3);
        assert_eq!(levels[2..5], [2, 2, 2]);
        assert_eq!(levels[9..], [1, 1, 1]);
        // No room to grow in: it takes all there is.
        let mut alone = [1u8, 0];
        grow_small_pieces(&grid, &[0, 1], &mut alone, 2, 8);
        assert_eq!(alone, [1, 1]);
    }
}
