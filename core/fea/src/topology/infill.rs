// SPDX-License-Identifier: MIT
//! A printed part's infill and wall loops optimised for its loads
//! (mitcad#6068): where the infill is denser and where less is enough, for
//! the same mass, on the topology optimisation's voxel grid.
//!
//! The method and its default values follow the filaSim theory manual (CNC
//! Kitchen, `docs/theory-manual.md` of github.com/CNCKitchen/filaSim, read
//! for its method and formulas only; filaSim's code is AGPL-3.0 and none of
//! it is used here), its sections named below:
//!
//! - **Objective** (§10.3): the compliance `fᵀu`, summed over the load
//!   cases, least for a target mean density of the interior infill (a mass
//!   budget); no safety factor target.
//! - **Variables** (§4.3, §10.3): each interior voxel's relative density
//!   between a floor of 0.10 and a cap of 0.70, its stiffness the
//!   Gibson–Ashby law's `c ρⁿ`, at most the bound of an isotropic infill
//!   ([`crate::printed::infill_ratio`]), without
//!   an artificial penalty (§4.6: graded infill is printable as it is). The
//!   shell stays solid; a voxel the shell covers by the fraction `f` has
//!   the stiffness `f + (1 − f) c ρⁿ` (§4.4). The solid is isotropic with
//!   the material's modulus in the layers' plane, as the manual's is (§4.1).
//! - **Filter** (§10.3, §10.4): the linear conic density filter of radius
//!   `clamp(d / (2h), 1.6, 8)` voxels, `d` the smallest member (by default
//!   twice the line width), `h` the voxel; over the interior voxels only.
//! - **Update** (§10.3): optimality criteria, `x √(−∂c/∂x / (λ ∂V/∂x))`,
//!   `λ` by bisection on the volume (O. Sigmund, "A 99 line topology
//!   optimization code written in Matlab", Struct. Multidisc. Optim. 21,
//!   2001, the paper the manual names, §3). The manual gives no move limit
//!   and no end: Sigmund's 0.2 and his change of at most 0.01 are used. It
//!   asks for damping of oscillation without saying how: each variable's
//!   move limit shrinks by 0.7 where its last two changes have opposite
//!   signs and grows by 1.2 (to 0.2 again) where they agree, the factors
//!   the method of moving asymptotes moves its asymptotes by (K. Svanberg,
//!   Int. J. Numer. Meth. Engng. 24, 1987; [`super::mma`]). As the
//!   topology optimisation, it is also done when the compliance has settled.
//! - **Levels** (§10.3): the continuous field in 3 levels by default: the
//!   lowest at the floor, the upper ones the centres of a k-means of the
//!   interior's relative stiffnesses weighted by strain energy (S. P.
//!   Lloyd, IEEE Trans. Inf. Theory 28, 1982). They are assigned under the
//!   mass budget by a Lagrange multiplier found by bisection (H. Everett,
//!   Operations Research 11, 1963), a voxel's compliance at another
//!   stiffness taken as inversely proportional to it, its force kept (the
//!   reciprocal approximation of C. Fleury and V. Braibant, Int. J. Numer.
//!   Meth. Engng. 23, 1986). A piece of a level smaller than a ball of the
//!   smallest member's diameter (and than eight voxels) goes to the level
//!   below: the manual cleans small regions up without a size (§10.3), and
//!   §10.4 says that members below that size drop out.
//! - **Zones** (§10.3): each level's indicator blurred over seven voxels,
//!   marching tetrahedra, three smoothing stages, nested from low to high
//!   density ([`InfillResults::zone_surfaces`]).
//!
//! **The wall loops** are MitCad's own search around it (the manual has
//! none): the budget is the whole part's mass, its shell included, with the
//! study's print values and the target density. Each wall count of the
//! range is tried: its shell stays solid and the infill is optimised with
//! the mass that is left, and the stiffest result is taken. A count whose
//! shell weighs more than the budget with the infill at the floor, or
//! leaves no interior, is left out.
//!
//! The lightest print that holds a wanted safety factor is another search on
//! the same voxels, [`lightest`] (mitcad#6645).

pub mod lightest;

use mitcad_vec3::Vec3;

use self::lightest::{LightestPrint, LightestProgress};
use super::design::Pipeline;
use super::grid::{self, Role, VoxelGrid};
use super::iso::{self, IsoSurface};
use super::lightest::Wanted;
use super::{DEFAULT_VOXELS, MAX_VOXELS, VOID_MODULUS, cell_energies, hex, multigrid};
use crate::control::{Control, Stage};
use crate::error::FeaError;
use crate::mesh::Mesh;
use crate::printed::{
    InfillLaw, PrintLayout, PrintedBody, ShellBands, Thicknesses, blended, infill_density_of,
    infill_law, infill_ratio, infill_slope,
};
use crate::setup::{LoadKind, StaticProblem, SupportKind};

/// The lowest infill density (manual §10.3: the printability floor).
pub const DEFAULT_FLOOR: f64 = 0.10;
/// The highest infill density (manual §10.3).
pub const DEFAULT_CAP: f64 = 0.70;
/// The levels the density is quantised to (manual §10.3).
pub const DEFAULT_LEVELS: usize = 3;
/// The fewest and most levels.
pub const LEVELS: std::ops::RangeInclusive<usize> = 2..=5;
/// The smallest member as line widths (manual §10.4).
pub const MEMBER_LINES: f64 = 2.0;
/// The filter's radius in voxels (manual §10.4).
const RADIUS: (f64, f64) = (1.6, 8.0);
/// The most design iterations (manual §10.3: about 30 to 100 solves).
pub const DEFAULT_ITERATIONS: usize = 100;
/// The most wall counts one search tries.
pub const MAX_COUNTS: u32 = 20;

/// The move limit (Sigmund 2001, §3).
const MOVE: f64 = 0.2;
/// The change of a density at which the design is done (Sigmund 2001, §3).
const DONE: f64 = 0.01;
/// How an oscillating variable's move limit shrinks and a steady one's
/// grows (Svanberg 1987).
const MOVE_IN: f64 = 0.7;
const MOVE_OUT: f64 = 1.2;
/// The iterations over which a settled compliance is judged, and how
/// little it varies then (as the topology optimisation's).
const SETTLE_ITERATIONS: usize = 10;
const SETTLE_SPREAD: f64 = 1e-3;
/// A voxel covered by the shell by more than this is shell.
const SHELL_ABOVE: f64 = 1.0 - 1e-6;
/// The relative residual while the layout still forms (manual §10.3:
/// inexact inner solves, tightening as it settles), and below which change.
const LOOSE_TOLERANCE: f64 = 1e-4;
const LOOSE_ABOVE: f64 = 0.05;

/// An infill optimisation's set-up besides its problem and its print.
#[derive(Clone, Debug, PartialEq)]
pub struct InfillSettings {
    /// The mean density of the interior infill with the print's own wall
    /// loops (0 to 1): it and the shell are the mass budget.
    pub target: f64,
    pub levels: usize,
    pub floor: f64,
    pub cap: f64,
    /// The smallest member, mm; none: twice the line width.
    pub member_size: Option<f64>,
    /// The first and last wall loops tried.
    pub wall_loops: [u32; 2],
    /// The voxels' side; none: the box divided into about
    /// [`DEFAULT_VOXELS`] voxels.
    pub voxel_size: Option<f64>,
    pub max_iterations: usize,
    /// The relative residual each analysis is solved to at last.
    pub solver_tolerance: f64,
    pub memory_limit: u64,
    /// The lightest print that holds this instead of the stiffest one of
    /// the target's mass ([`lightest`], mitcad#6645).
    pub lightest: Option<Wanted>,
}

impl InfillSettings {
    /// The defaults for a print: its own infill density as the target, its
    /// own wall loops to twice them.
    pub fn of(layout: &PrintLayout) -> Self {
        Self {
            target: layout.infill_density,
            levels: DEFAULT_LEVELS,
            floor: DEFAULT_FLOOR,
            cap: DEFAULT_CAP,
            member_size: None,
            wall_loops: [layout.wall_loops, layout.wall_loops.saturating_mul(2)],
            voxel_size: None,
            max_iterations: DEFAULT_ITERATIONS,
            solver_tolerance: 1e-6,
            memory_limit: 1 << 30,
            lightest: None,
        }
    }

    /// Why the settings make no optimisation, in words.
    pub fn check(&self) -> Result<(), String> {
        let percent = |v: f64| (v * 1000.0).round() / 10.0;
        if !(self.floor.is_finite() && self.floor > 0.0 && self.cap <= 1.0 && self.floor < self.cap)
        {
            return Err(
                "the lowest infill density must be above 0 and below the highest, which is at most 100 %"
                    .to_owned(),
            );
        }
        if let Some(wanted) = &self.lightest {
            wanted.check()?;
        } else if !(self.target >= self.floor && self.target <= self.cap) {
            return Err(format!(
                "the target infill {} % must be from the lowest density {} % to the highest {} %",
                percent(self.target),
                percent(self.floor),
                percent(self.cap)
            ));
        }
        if !LEVELS.contains(&self.levels) {
            return Err("the infill takes 2 to 5 levels".to_owned());
        }
        let positive = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
        if !positive(self.member_size) {
            return Err("the minimum member size must be positive".to_owned());
        }
        if !positive(self.voxel_size) {
            return Err("the voxel size must be positive".to_owned());
        }
        let [from, to] = self.wall_loops;
        if from > to {
            return Err("the wall loops to try must go from fewer to more".to_owned());
        }
        if to - from >= MAX_COUNTS {
            return Err(format!(
                "the search tries at most {MAX_COUNTS} wall loop counts"
            ));
        }
        if self.max_iterations == 0 {
            return Err("the optimization needs at least one iteration".to_owned());
        }
        Ok(())
    }
}

/// How a wall count of the search ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrialOutcome {
    /// Optimised.
    Solved,
    /// Its shell leaves no interior.
    NoInterior,
    /// Its shell weighs more than the budget with the infill at the floor.
    TooHeavy,
    /// The lightest print is looked for: not even the highest infill holds
    /// (mitcad#6645).
    TooWeak,
    /// The lightest print is looked for: with the infill at the floor it
    /// weighs no less than another count's that holds.
    NotLighter,
}

/// A wall count of the search.
#[derive(Clone, Debug, PartialEq)]
pub struct InfillTrial {
    pub wall_loops: u32,
    pub outcome: TrialOutcome,
    /// The interior's mean density in its zones (0 when left out).
    pub mean: f64,
    /// The whole part's mass, g; left out for its weight: its least; too
    /// weak: its most.
    pub mass: f64,
    /// The compliance with the zones, N·mm (0 when left out).
    pub compliance: f64,
    /// The design iterations taken.
    pub iterations: usize,
    /// The lowest safety factors of the analysis of the part as printed.
    pub material_safety: Option<f64>,
    pub layer_safety: Option<f64>,
}

/// The print the zones are compared with: the same mass with the study's
/// own wall loops and one infill density; for the lightest print the
/// lightest of one infill density that holds (mitcad#6645).
#[derive(Clone, Debug, PartialEq)]
pub struct UniformInfill {
    pub wall_loops: u32,
    pub density: f64,
    pub mass: f64,
    pub compliance: f64,
    pub material_safety: Option<f64>,
    pub layer_safety: Option<f64>,
}

/// A zone: its infill density and its share of the interior's volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InfillZone {
    pub density: f64,
    pub share: f64,
}

/// A voxel outside the part, in [`InfillResults::level`].
pub const OUTSIDE: u8 = 255;
/// A voxel of the shell.
pub const SHELL: u8 = 254;

/// What the optimisation found.
#[derive(Clone, Debug, PartialEq)]
pub struct InfillResults {
    pub grid: VoxelGrid,
    /// Each voxel's zone (an index into `zones`), [`SHELL`] or [`OUTSIDE`].
    pub level: Vec<u8>,
    /// Each interior voxel's density before the levels (0 elsewhere).
    pub density: Vec<f64>,
    /// From the lowest density to the highest.
    pub zones: Vec<InfillZone>,
    /// The wall loops chosen.
    pub wall_loops: u32,
    /// Every count of the range, in order.
    pub trials: Vec<InfillTrial>,
    pub uniform: UniformInfill,
    /// The mass budget, g; for the lightest print the uniform infill's mass.
    pub budget: f64,
    /// The smallest member and the filter's radius used, mm.
    pub member_size: f64,
    pub filter_radius: f64,
    /// The chosen count's compliance per design iteration; for the lightest
    /// print the whole part's mass, g.
    pub history: Vec<f64>,
    /// Whether the user stopped the search before its last count.
    pub stopped: bool,
    /// What the search for the lightest print found besides (mitcad#6645).
    pub lightest: Option<LightestPrint>,
}

/// A search under way, for its progress.
#[derive(Clone, Debug, PartialEq)]
pub struct InfillProgress {
    /// The wall loops being tried.
    pub wall_loops: u32,
    /// The counts tried before it, and the counts of the range.
    pub done: usize,
    pub counts: usize,
    /// Its compliance per design iteration so far (the lightest print's:
    /// its mass, g).
    pub history: Vec<f64>,
    /// Where the search for the lightest print is.
    pub lightest: Option<LightestProgress>,
}

/// The infill density anywhere in a part, on voxels.
#[derive(Clone, Debug, PartialEq)]
pub struct InfillField {
    pub grid: VoxelGrid,
    pub density: Vec<f64>,
}

impl InfillField {
    /// The density at a point; outside the grid the nearest voxel's.
    pub fn at(&self, p: Vec3) -> f64 {
        self.density[self.grid.cell_index(self.grid.cell_of(p))]
    }

    /// The density of nested zones given as closed surfaces, each over the
    /// ones before it, `base` where none is, about `mesh`: on
    /// [`FIELD_VOXELS`] voxels, several times finer than an optimisation's.
    pub fn of_zones(
        mesh: &Mesh,
        zones: &[(f64, grid::Surface)],
        base: f64,
    ) -> Result<Self, FeaError> {
        let places = ZonePlaces::new(mesh, zones.iter().map(|(_, surface)| surface))?;
        let densities: Vec<f64> = std::iter::once(base)
            .chain(zones.iter().map(|(density, _)| *density))
            .collect();
        Ok(places.field(&densities))
    }
}

/// Which of a design's nested zones is where, on the voxels of an
/// [`InfillField`]: what the prints of the same zones in other densities
/// share (mitcad#7781).
struct ZonePlaces {
    grid: VoxelGrid,
    /// Per voxel 0 where no surface is, else the number, from 1, of the last
    /// one that holds it.
    zone: Vec<u32>,
}

impl ZonePlaces {
    /// Of the zones with the closed `surfaces`, each over the ones before it,
    /// about `mesh`.
    fn new<'s>(
        mesh: &Mesh,
        surfaces: impl Iterator<Item = &'s grid::Surface>,
    ) -> Result<Self, FeaError> {
        let (low, high) = bounds(mesh)?;
        let size = voxel_size(low, high, FIELD_VOXELS);
        let grid = grid::plan(low, high, size, &[])?.grid;
        let mut zone = vec![0; grid.cell_count()];
        for (number, surface) in (1..).zip(surfaces) {
            for (last, inside) in zone.iter_mut().zip(grid::inside(&grid, surface)) {
                if inside {
                    *last = number;
                }
            }
        }
        Ok(Self { grid, zone })
    }

    /// The infill with the `densities` where no surface is and in each zone.
    fn field(&self, densities: &[f64]) -> InfillField {
        InfillField {
            grid: self.grid,
            density: self.zone.iter().map(|&k| densities[k as usize]).collect(),
        }
    }
}

/// The voxels the zones of a design are read on.
const FIELD_VOXELS: usize = 1_000_000;

/// A print to check with the part's own analysis: the design's safety
/// factors, material and layer adhesion.
pub struct PrintToCheck<'a> {
    pub layout: &'a PrintLayout,
    /// The infill by place; none: the layout's density.
    pub field: Option<&'a InfillField>,
    /// Whether it is the stiffest of the counts so far.
    pub leading: bool,
}

/// Analyses a print: the lowest material and layer safety factors.
pub type Checker<'a> = dyn FnMut(&PrintToCheck) -> Result<(f64, f64), FeaError> + 'a;

fn bounds(mesh: &Mesh) -> Result<(Vec3, Vec3), FeaError> {
    if mesh.nodes.is_empty() {
        return Err(FeaError::Setup("the part has no mesh".to_owned()));
    }
    let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &mesh.nodes {
        for d in 0..3 {
            low[d] = low[d].min(p[d]);
            high[d] = high[d].max(p[d]);
        }
    }
    Ok((low, high))
}

/// The side of about `count` voxels of the box.
fn voxel_size(low: Vec3, high: Vec3, count: usize) -> f64 {
    let extent = [0, 1, 2].map(|d| (high[d] - low[d]).max(0.0));
    let longest = extent.iter().copied().fold(0.0, f64::max);
    let volume: f64 = extent.iter().map(|e| e.max(longest * 1e-3)).product();
    (volume / count as f64).cbrt()
}

/// The part on its voxels: what every analysis of the search shares.
struct Part {
    grid: VoxelGrid,
    halvings: [usize; 3],
    /// [`Role::Design`] in the part, [`Role::Void`] outside it.
    roles: Vec<Role>,
    forces: Vec<Vec<f64>>,
    supports: multigrid::NodeSupports,
    k0: hex::HexMatrix,
    youngs: f64,
    poisson: f64,
    /// The mass of a full voxel, g: the mesh's volume over the voxels'.
    voxel_mass: f64,
}

impl Part {
    /// Solves the part with each voxel's modulus relative to the solid's:
    /// the compliance over the load cases and each voxel's `uᵀ K₀ u`.
    fn solve(
        &self,
        relative: &[f64],
        displacements: &mut [Vec<f64>],
        tolerance: f64,
        control: &Control,
    ) -> Result<(f64, Vec<f64>), FeaError> {
        let least = VOID_MODULUS * self.youngs;
        let modulus: Vec<f64> = relative
            .iter()
            .zip(&self.roles)
            .map(|(&r, role)| match role {
                Role::Void => least,
                _ => least + r.clamp(0.0, 1.0) * (self.youngs - least),
            })
            .collect();
        let hierarchy = multigrid::Hierarchy::new(
            &self.grid,
            self.halvings,
            &self.k0,
            &modulus,
            &self.supports,
            self.youngs * self.k0[0][0],
            control,
        )?;
        let threads = multigrid::thread_count();
        let mut compliance = 0.0;
        let mut energy = vec![0.0; self.grid.cell_count()];
        for (f, u) in self.forces.iter().zip(displacements.iter_mut()) {
            let mut b = f.clone();
            self.supports.project(&mut b);
            hierarchy.solve(&b, u, tolerance, 2000, control)?;
            compliance += multigrid::dot(&b, u);
            let case = cell_energies(&self.grid, &self.k0, u, &self.roles, threads);
            for (sum, add) in energy.iter_mut().zip(case) {
                *sum += add;
            }
        }
        Ok((compliance, energy))
    }

    fn at_rest(&self) -> Vec<Vec<f64>> {
        vec![vec![0.0; 3 * self.grid.node_count()]; self.forces.len()]
    }
}

/// A shell on the part's voxels: each one's covered fraction, the shell's
/// volume and the interior's, in voxels.
struct Shell {
    fraction: Vec<f64>,
    /// The share of it that is walls, which a force across the layers
    /// passes beside the infill.
    walls: Vec<f64>,
    solid: f64,
    interior: f64,
}

impl Shell {
    fn new(part: &Part, bands: &ShellBands, thickness: Thicknesses) -> Self {
        let grid = &part.grid;
        let one = |cell: usize| match part.roles[cell] {
            Role::Void => (0.0, 0.0),
            _ => {
                let shell = bands.cube_shell(
                    grid.cell_centre(grid.cell_coords(cell)),
                    grid.size,
                    thickness,
                );
                if shell.whole > SHELL_ABOVE {
                    (1.0, shell.wall)
                } else {
                    (shell.whole, shell.wall)
                }
            }
        };
        let count = grid.cell_count();
        let mut shares = vec![(0.0, 0.0); count];
        let per = count.div_ceil(multigrid::thread_count().max(1)).max(1);
        std::thread::scope(|scope| {
            for (t, chunk) in shares.chunks_mut(per).enumerate() {
                let one = &one;
                scope.spawn(move || {
                    for (i, value) in chunk.iter_mut().enumerate() {
                        *value = one(t * per + i);
                    }
                });
            }
        });
        let (fraction, walls): (Vec<f64>, Vec<f64>) = shares.into_iter().unzip();
        let solid: f64 = fraction.iter().sum();
        let interior = interior_of(&part.roles, &fraction);
        Self {
            fraction,
            walls,
            solid,
            interior,
        }
    }

    /// Whether voxel `cell` holds some infill.
    fn infill(&self, part: &Part, cell: usize) -> bool {
        part.roles[cell] != Role::Void && self.fraction[cell] < 1.0
    }

    /// Each voxel's relative stiffness with the infill densities `density`
    /// (manual §4.3, §4.4).
    fn relative(&self, law: InfillLaw, density: &[f64]) -> Vec<f64> {
        self.fraction
            .iter()
            .zip(density)
            .map(|(&f, &rho)| blended(f, infill_ratio(law, rho)))
            .collect()
    }
}

/// The interior's volume, in voxels: what the shell leaves of each of the
/// part's voxels, added up in their order. A zone's volume is the same sum
/// over its own voxels, so no zone is more than the whole, not by a rounding
/// either; the voxels less the shell's sum would not promise that.
fn interior_of(roles: &[Role], fraction: &[f64]) -> f64 {
    roles
        .iter()
        .zip(fraction)
        .filter(|(role, _)| **role != Role::Void)
        .map(|(_, f)| 1.0 - f)
        .sum()
}

/// An interior voxel of a continuous design, for its level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InteriorVoxel {
    /// Its covered fraction of the shell.
    pub fraction: f64,
    pub density: f64,
    /// `uᵀ K₀ u`, the energy of the solid at its displacements.
    pub energy: f64,
}

/// The levels' densities, ascending: the floor, and the centres of a
/// k-means of the voxels' relative infill stiffnesses weighted by the
/// strain energy of their infill (manual §10.3), as densities to a tenth
/// of a percent. Voxels at the floor are the lowest level's own and pull no
/// centre. Fewer levels when centres fall together.
pub fn level_densities(
    law: InfillLaw,
    [floor, cap]: [f64; 2],
    levels: usize,
    voxels: &[InteriorVoxel],
) -> Vec<f64> {
    let tenth = |rho: f64| (rho * 1000.0).round() / 1000.0;
    let near_floor = floor + 0.01 * (cap - floor);
    let mut values: Vec<(f64, f64)> = voxels
        .iter()
        .filter(|v| v.density > near_floor)
        .map(|v| {
            let s = infill_ratio(law, v.density);
            (s, (1.0 - v.fraction) * s * v.energy)
        })
        .filter(|(_, w)| *w > 0.0)
        .collect();
    let mut out = vec![floor];
    if values.is_empty() {
        return out;
    }
    values.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let (low, high) = (values[0].0, values[values.len() - 1].0);
    let count = levels.saturating_sub(1).max(1);
    let mut centres: Vec<f64> = (0..count)
        .map(|k| low + (high - low) * (k as f64 + 0.5) / count as f64)
        .collect();
    // Lloyd's iterations: on a line each centre's values are an interval.
    for _ in 0..100 {
        let mut sums = vec![(0.0, 0.0); count];
        let mut k = 0;
        for &(s, w) in &values {
            while k + 1 < count && (s - centres[k]).abs() > (centres[k + 1] - s).abs() {
                k += 1;
            }
            sums[k].0 += w * s;
            sums[k].1 += w;
        }
        let mut moved = 0.0f64;
        for (centre, (sum, weight)) in centres.iter_mut().zip(&sums) {
            if *weight > 0.0 {
                let mean = sum / weight;
                moved = moved.max((mean - *centre).abs());
                *centre = mean;
            }
        }
        if moved <= 1e-9 * high {
            break;
        }
    }
    for s in centres {
        // The law turned round.
        let rho = tenth(infill_density_of(law, s).clamp(floor, cap));
        if out.last().is_some_and(|last| rho > last + 5e-4) {
            out.push(rho);
        }
    }
    out
}

/// Each voxel's level (an index into `densities`), at most `most` of it,
/// so that the infill's volume `Σ (1 − f) ρ` is at most `budget` and the
/// compliance least: a voxel whose modulus changes from `E` to `E'` with
/// its force kept adds `E² e / E'`, `e` its [`InteriorVoxel::energy`]; the
/// sum of these and of `λ` times the volume is least voxel by voxel, `λ`
/// by bisection. What the last step of `λ` leaves of the budget goes to
/// the voxels it moves, the most loaded first.
pub fn assign_levels(
    law: InfillLaw,
    densities: &[f64],
    voxels: &[InteriorVoxel],
    most: &[u8],
    budget: f64,
) -> Vec<u8> {
    let ratio: Vec<f64> = densities.iter().map(|&d| infill_ratio(law, d)).collect();
    let cost: Vec<f64> = voxels
        .iter()
        .map(|v| blended(v.fraction, infill_ratio(law, v.density)).powi(2) * v.energy)
        .collect();
    let volume = |levels: &[u8]| -> f64 {
        levels
            .iter()
            .zip(voxels)
            .map(|(&k, v)| (1.0 - v.fraction) * densities[usize::from(k)])
            .sum()
    };
    let choose = |lambda: f64| -> Vec<u8> {
        voxels
            .iter()
            .zip(&cost)
            .zip(most)
            .map(|((v, &a), &most)| {
                let mut best = (0u8, f64::INFINITY);
                for (k, (&rho, &s)) in densities.iter().zip(&ratio).enumerate() {
                    if k > usize::from(most) {
                        break;
                    }
                    let total = a / blended(v.fraction, s) + lambda * (1.0 - v.fraction) * rho;
                    if total < best.1 {
                        best = (k as u8, total);
                    }
                }
                best.0
            })
            .collect()
    };
    let slack = budget * (1.0 + 1e-12);
    let heavy = choose(0.0);
    if volume(&heavy) <= slack {
        return heavy;
    }
    // λ in proportion to the largest gain per volume there is.
    let top = voxels
        .iter()
        .zip(&cost)
        .map(|(v, a)| a / (blended(v.fraction, ratio[0]) * (1.0 - v.fraction).max(1e-9)))
        .fold(0.0, f64::max)
        .max(1e-300)
        / densities
            .windows(2)
            .map(|p| p[1] - p[0])
            .fold(1.0, f64::min);
    let (mut low, mut high) = (top * 1e-15, top * 10.0);
    for _ in 0..100 {
        if high / low < 1.0 + 1e-9 {
            break;
        }
        let middle = (low * high).sqrt();
        if volume(&choose(middle)) > slack {
            low = middle;
        } else {
            high = middle;
        }
    }
    let mut out = choose(high);
    let above = choose(low);
    let mut filled = volume(&out);
    let mut moving: Vec<usize> = (0..out.len()).filter(|&i| above[i] > out[i]).collect();
    moving.sort_by(|&a, &b| cost[b].total_cmp(&cost[a]).then(a.cmp(&b)));
    for i in moving {
        let step = (1.0 - voxels[i].fraction)
            * (densities[usize::from(above[i])] - densities[usize::from(out[i])]);
        if filled + step <= slack {
            filled += step;
            out[i] = above[i];
        }
    }
    out
}

/// The voxels of level `k` and higher in pieces of fewer than `least`
/// voxels joined by their faces, for each `k`: each one's level cut to the
/// one below in `most`. Whether there were any.
fn limit_small_pieces(
    grid: &VoxelGrid,
    cells: &[usize],
    levels: &[u8],
    count: usize,
    least: usize,
    most: &mut [u8],
) -> bool {
    let mut position = vec![u32::MAX; grid.cell_count()];
    for (i, &cell) in cells.iter().enumerate() {
        position[cell] = i as u32;
    }
    let mut found = false;
    for k in 1..count {
        let mut seen = vec![false; cells.len()];
        for start in 0..cells.len() {
            if seen[start] || usize::from(levels[start]) < k {
                continue;
            }
            seen[start] = true;
            let mut piece = vec![start];
            let mut next = 0;
            while next < piece.len() {
                for other in neighbours(grid, cells[piece[next]]) {
                    let i = position[other] as usize;
                    if i < cells.len() && !seen[i] && usize::from(levels[i]) >= k {
                        seen[i] = true;
                        piece.push(i);
                    }
                }
                next += 1;
            }
            if piece.len() < least {
                found = true;
                for i in piece {
                    most[i] = most[i].min(k as u8 - 1);
                }
            }
        }
    }
    found
}

/// The voxels sharing a face with `cell`.
fn neighbours(grid: &VoxelGrid, cell: usize) -> impl Iterator<Item = usize> + '_ {
    let ijk = grid.cell_coords(cell);
    (0..6).filter_map(move |side| {
        let (d, up) = (side / 2, side % 2 == 1);
        let mut other = ijk;
        if up {
            other[d] += 1;
            (other[d] < grid.cells[d]).then(|| grid.cell_index(other))
        } else {
            other[d] = other[d].checked_sub(1)?;
            Some(grid.cell_index(other))
        }
    })
}

/// The design of one wall count.
struct Design {
    level: Vec<u8>,
    density: Vec<f64>,
    zones: Vec<InfillZone>,
    /// The infill's volume in its zones, in voxels.
    volume: f64,
    compliance: f64,
    history: Vec<f64>,
}

/// What every count's optimisation shares.
struct Search<'a> {
    part: &'a Part,
    law: InfillLaw,
    settings: &'a InfillSettings,
    member: f64,
    radius: f64,
}

impl Search<'_> {
    /// Optimises the infill inside `shell` for the infill volume `volume`
    /// (in voxels); `step` sees the compliances after each iteration.
    fn optimise(
        &self,
        shell: &Shell,
        volume: f64,
        displacements: &mut [Vec<f64>],
        control: &Control,
        step: &mut dyn FnMut(&[f64]),
    ) -> Result<Design, FeaError> {
        let Self {
            part,
            law,
            settings,
            ..
        } = *self;
        let grid = part.grid;
        let count = grid.cell_count();
        let [floor, cap] = [settings.floor, settings.cap];
        // The filter and the volume over the interior only: a shell voxel
        // is no density to be averaged with.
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
        let pipeline = Pipeline::new(
            grid,
            roles,
            &[],
            None,
            None,
            None,
            self.radius,
            multigrid::thread_count(),
        );
        let share: Vec<f64> = (0..count)
            .map(|cell| {
                if shell.infill(part, cell) {
                    1.0 - shell.fraction[cell]
                } else {
                    0.0
                }
            })
            .collect();
        let start = (volume / shell.interior).clamp(floor, cap);
        let mut x = vec![start; pipeline.variables()];
        let mut limits = vec![MOVE; x.len()];
        let mut last_step = vec![0.0; x.len()];
        let mut history: Vec<f64> = Vec::new();
        let mut change = f64::INFINITY;
        let mut physical = pipeline.forward(&x, 0.0);
        let mut energy;
        loop {
            control.check()?;
            let relative = shell.relative(law, &physical.physical);
            let tolerance = if change > LOOSE_ABOVE {
                LOOSE_TOLERANCE.max(settings.solver_tolerance)
            } else {
                settings.solver_tolerance
            };
            let (compliance, cell_energy) =
                part.solve(&relative, displacements, tolerance, control)?;
            energy = cell_energy;
            history.push(compliance);
            step(&history);
            if history.len() >= settings.max_iterations || change <= DONE || settled(&history) {
                break;
            }
            // ∂c/∂ρ = −(1 − f) r'(ρ) E₀ uᵀ K₀ u, r the infill's stiffness
            // beside the solid's.
            let slope: Vec<f64> = physical
                .physical
                .iter()
                .zip(&share)
                .zip(&energy)
                .map(|((&rho, &w), &e)| {
                    if w <= 0.0 {
                        return 0.0;
                    }
                    -w * infill_slope(law, rho) * part.youngs * e
                })
                .collect();
            let dc = pipeline.backward(&physical, &slope);
            let dv = pipeline.backward(&physical, &share);
            let new = update(&x, &dc, &dv, &limits, volume, [floor, cap]);
            change = 0.0;
            for i in 0..x.len() {
                let moved = new[i] - x[i];
                change = f64::max(change, moved.abs());
                let turn = moved * last_step[i];
                if turn < 0.0 {
                    limits[i] *= MOVE_IN;
                } else if turn > 0.0 {
                    limits[i] = (limits[i] * MOVE_OUT).min(MOVE);
                }
                last_step[i] = moved;
            }
            x = new;
            physical = pipeline.forward(&x, 0.0);
        }
        self.levels(
            shell,
            volume,
            &cells,
            physical.physical,
            &energy,
            history,
            displacements,
            control,
        )
    }

    /// The continuous design in levels under the infill volume `volume`.
    #[allow(clippy::too_many_arguments)]
    fn levels(
        &self,
        shell: &Shell,
        volume: f64,
        cells: &[usize],
        density: Vec<f64>,
        energy: &[f64],
        history: Vec<f64>,
        displacements: &mut [Vec<f64>],
        control: &Control,
    ) -> Result<Design, FeaError> {
        let Self {
            part,
            law,
            settings,
            ..
        } = *self;
        let grid = &part.grid;
        let voxels: Vec<InteriorVoxel> = cells
            .iter()
            .map(|&cell| InteriorVoxel {
                fraction: shell.fraction[cell],
                density: density[cell],
                energy: energy[cell],
            })
            .collect();
        let densities = level_densities(
            law,
            [settings.floor, settings.cap],
            settings.levels,
            &voxels,
        );
        let least = smallest_piece(self.member, grid.size);
        let mut most = vec![(densities.len() - 1) as u8; voxels.len()];
        let mut levels = assign_levels(law, &densities, &voxels, &most, volume);
        for _ in 0..8 {
            if !limit_small_pieces(grid, cells, &levels, densities.len(), least, &mut most) {
                break;
            }
            levels = assign_levels(law, &densities, &voxels, &most, volume);
        }
        // What the last assignment made small again goes down for good.
        while limit_small_pieces(grid, cells, &levels, densities.len(), least, &mut most) {
            for (level, &most) in levels.iter_mut().zip(&most) {
                *level = (*level).min(most);
            }
        }
        // The zones that hold something, from the lowest.
        let mut held = vec![0.0; densities.len()];
        for (&k, v) in levels.iter().zip(&voxels) {
            held[usize::from(k)] += 1.0 - v.fraction;
        }
        let mut number = vec![0u8; densities.len()];
        let mut zones = Vec::new();
        for (k, &volume) in held.iter().enumerate() {
            number[k] = zones.len() as u8;
            if volume > 0.0 {
                zones.push(InfillZone {
                    density: densities[k],
                    share: volume / shell.interior,
                });
            }
        }
        let mut level = vec![OUTSIDE; grid.cell_count()];
        for (value, role) in level.iter_mut().zip(&part.roles) {
            if *role != Role::Void {
                *value = SHELL;
            }
        }
        let mut zoned = vec![0.0; grid.cell_count()];
        for (&cell, &k) in cells.iter().zip(&levels) {
            level[cell] = number[usize::from(k)];
            zoned[cell] = densities[usize::from(k)];
        }
        let volume = zones.iter().map(|z| z.density * z.share).sum::<f64>() * shell.interior;
        let relative = shell.relative(law, &zoned);
        let (compliance, _) =
            part.solve(&relative, displacements, settings.solver_tolerance, control)?;
        Ok(Design {
            level,
            density,
            zones,
            volume,
            compliance,
            history,
        })
    }
}

/// The smallest piece of a level, in voxels of side `size`: a ball of the
/// smallest member's diameter, and no less than the eight voxels a zone's
/// surface keeps ([`iso`]).
fn smallest_piece(member: f64, size: f64) -> usize {
    let ball = std::f64::consts::PI / 6.0 * (member / size).powi(3);
    (ball.ceil() as usize).max(8)
}

/// Whether the last [`SETTLE_ITERATIONS`] compliances lie within
/// [`SETTLE_SPREAD`] of the largest.
fn settled(history: &[f64]) -> bool {
    if history.len() < SETTLE_ITERATIONS {
        return false;
    }
    let last = &history[history.len() - SETTLE_ITERATIONS..];
    let low = last.iter().copied().fold(f64::INFINITY, f64::min);
    let high = last.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    high - low <= SETTLE_SPREAD * high
}

/// The optimality criteria update (Sigmund 2001, §3): each variable times
/// `√(−∂c/∂x / (λ ∂V/∂x))` within its move limit and `[floor, cap]`, `λ` by
/// bisection on its logarithm so that the volume, `Σ x ∂V/∂x` (the filter
/// is linear), is `volume`.
fn update(
    x: &[f64],
    dc: &[f64],
    dv: &[f64],
    limits: &[f64],
    volume: f64,
    [floor, cap]: [f64; 2],
) -> Vec<f64> {
    let gain: Vec<f64> = dc
        .iter()
        .zip(dv)
        .map(|(&c, &v)| if v > 0.0 { (-c).max(0.0) / v } else { 0.0 })
        .collect();
    let scale = gain.iter().copied().fold(0.0, f64::max).max(1e-300);
    let at = |lambda: f64| -> Vec<f64> {
        (0..x.len())
            .map(|i| {
                (x[i] * (gain[i] / scale / lambda).sqrt())
                    .clamp((x[i] - limits[i]).max(floor), (x[i] + limits[i]).min(cap))
            })
            .collect()
    };
    let (mut low, mut high) = (1e-12_f64, 1e12_f64);
    for _ in 0..200 {
        if high / low < 1.0 + 1e-9 {
            break;
        }
        let middle = (low * high).sqrt();
        let filled: f64 = at(middle).iter().zip(dv).map(|(x, v)| x * v).sum();
        if filled > volume {
            low = middle;
        } else {
            high = middle;
        }
    }
    at(high)
}

/// Checks the problem of an infill optimisation and puts it on voxels.
fn part_of(
    problem: &StaticProblem,
    body: &PrintedBody,
    settings: &InfillSettings,
) -> Result<Part, FeaError> {
    for load in &problem.loads {
        if matches!(load.kind, LoadKind::Gravity { .. }) {
            return Err(FeaError::Setup(format!(
                "load {}: gravity is not taken by an infill optimization, as the part's weight changes with its infill",
                load.name
            )));
        }
        // The same for the mass that turns (mitcad#6074).
        if matches!(load.kind, LoadKind::Rotation { .. }) {
            return Err(FeaError::Setup(format!(
                "load {}: rotation is not taken by an infill optimization, as the part's weight changes with its infill",
                load.name
            )));
        }
        // mitcad#6151: only gravity and rotation would pull it.
        if matches!(load.kind, LoadKind::PointMass { .. }) {
            return Err(FeaError::Setup(format!(
                "load {}: a point mass is not taken by an infill optimization, which takes no gravity and no rotation",
                load.name
            )));
        }
    }
    for support in &problem.supports {
        if matches!(support.kind, SupportKind::Elastic { .. }) {
            return Err(FeaError::Setup(format!(
                "support {}: an elastic support is not taken by an infill optimization; hold the faces instead",
                support.name
            )));
        }
        if let SupportKind::Displacement { values, .. } = &support.kind
            && values.iter().flatten().any(|v| *v != 0.0)
        {
            return Err(FeaError::Setup(format!(
                "support {}: an infill optimization's supports hold, they do not move: its displacements must be 0",
                support.name
            )));
        }
    }
    crate::analysis::precheck(problem)?;
    let mesh = &problem.mesh;
    let (low, high) = bounds(mesh)?;
    let size = settings
        .voxel_size
        .unwrap_or_else(|| voxel_size(low, high, DEFAULT_VOXELS));
    let plan = grid::plan(low, high, size, &[])?;
    let grid = plan.grid;
    let count = grid.cell_count();
    if count > MAX_VOXELS {
        return Err(FeaError::Setup(format!(
            "the grid would have {count} voxels, more than {MAX_VOXELS}: take larger voxels"
        )));
    }
    let needed = multigrid::memory(&grid, plan.halvings, problem.load_cases.len().max(1));
    if needed > settings.memory_limit {
        return Err(FeaError::TooLarge {
            dofs: grid.node_count() * 3,
            needed,
            limit: settings.memory_limit,
        });
    }
    let mut roles = vec![Role::Void; count];
    for surface in grid::body_surfaces(mesh, problem.bodies.len()) {
        for (role, inside) in roles.iter_mut().zip(grid::inside(&grid, &surface)) {
            if inside {
                *role = Role::Design;
            }
        }
    }
    let cells = roles.iter().filter(|r| **r == Role::Design).count();
    if cells == 0 {
        return Err(FeaError::Setup(format!(
            "no voxel of {} lies in the part: take smaller voxels",
            super::fmt_length(size)
        )));
    }
    let (forces, supports) = super::carried(problem, &grid, &roles)?;
    let volume: f64 = (0..mesh.elements.len())
        .map(|e| crate::element::volume(&mesh.element_points(e)))
        .sum();
    Ok(Part {
        k0: hex::stiffness(size, body.solid.poisson),
        youngs: body.solid.modulus,
        poisson: body.solid.poisson,
        // mm³ · g/cm³ = 1e-3 g.
        voxel_mass: volume * body.density * 1e-3 / cells as f64,
        grid,
        halvings: plan.halvings,
        roles,
        forces,
        supports,
    })
}

/// A part ready to be optimised: on its voxels, with what every wall loop
/// count shares.
struct Prepared {
    part: Part,
    law: InfillLaw,
    /// The smallest member and the filter's radius, mm.
    member: f64,
    radius: f64,
    bands: ShellBands,
}

impl Prepared {
    fn new(
        problem: &StaticProblem,
        layout: &PrintLayout,
        body: &PrintedBody,
        settings: &InfillSettings,
        control: &Control,
    ) -> Result<Self, FeaError> {
        let setup = |text: String| FeaError::Setup(text);
        control.report(Stage::Check, 0.0);
        layout.check().map_err(setup)?;
        settings.check().map_err(setup)?;
        body.solid.check().map_err(setup)?;
        if problem.bodies.len() != 1 {
            return Err(FeaError::Setup(
                "an infill optimization takes a study of one body".to_owned(),
            ));
        }
        let part = part_of(problem, body, settings)?;
        let (law, _) = infill_law(&layout.infill_pattern);
        let h = part.grid.size;
        let member = settings
            .member_size
            .unwrap_or(MEMBER_LINES * layout.line_width);
        Ok(Self {
            part,
            law,
            member,
            // Manual §10.4.
            radius: (member / (2.0 * h)).clamp(RADIUS.0, RADIUS.1) * h,
            bands: ShellBands::new(&problem.mesh, layout.build, layout.thicknesses()),
        })
    }

    /// The shell of the print `layout` with so many wall loops.
    fn shell_of(&self, layout: &PrintLayout, wall_loops: u32) -> Shell {
        let mut print = layout.clone();
        print.wall_loops = wall_loops;
        Shell::new(&self.part, &self.bands, print.thicknesses())
    }
}

/// Optimises the wall loops and the infill of `problem`'s one body printed
/// as `layout` in the material `body` (see the module). `checker` analyses
/// each count's print and the uniform one's for their safety factors;
/// `observer` sees each design iteration. Stopped after the first count,
/// the best count so far is the result.
pub fn optimise_infill(
    problem: &StaticProblem,
    layout: &PrintLayout,
    body: &PrintedBody,
    settings: &InfillSettings,
    control: &Control,
    checker: &mut Checker,
    observer: &dyn Fn(&InfillProgress),
) -> Result<InfillResults, FeaError> {
    let prepared = Prepared::new(problem, layout, body, settings, control)?;
    let Prepared {
        part,
        law,
        member,
        radius,
        ..
    } = &prepared;
    let (law, member, radius) = (*law, *member, *radius);
    let search = Search {
        part,
        law,
        settings,
        member,
        radius,
    };
    let shell_of = |wall_loops: u32| prepared.shell_of(layout, wall_loops);
    // The budget: the study's own shell and the target density inside it.
    let own = shell_of(layout.wall_loops);
    if own.interior <= 0.0 {
        return Err(FeaError::Setup(no_interior()));
    }
    let budget = own.solid + settings.target * own.interior;
    let mass = |volume: f64| volume * part.voxel_mass;

    // The uniform infill of the same mass.
    let mut displacements = part.at_rest();
    let even = vec![settings.target; part.grid.cell_count()];
    let (compliance, _) = part.solve(
        &own.relative(law, &even),
        &mut displacements,
        settings.solver_tolerance,
        control,
    )?;
    let mut uniform_layout = layout.clone();
    uniform_layout.infill_density = settings.target;
    let (material, layer) = checker(&PrintToCheck {
        layout: &uniform_layout,
        field: None,
        leading: false,
    })?;
    let uniform = UniformInfill {
        wall_loops: layout.wall_loops,
        density: settings.target,
        mass: mass(budget),
        compliance,
        material_safety: Some(material),
        layer_safety: Some(layer),
    };

    let [from, to] = settings.wall_loops;
    let counts = (to - from + 1) as usize;
    let mut trials: Vec<InfillTrial> = Vec::with_capacity(counts);
    let mut best: Option<(usize, Design)> = None;
    let mut stopped = false;
    for (done, wall_loops) in (from..=to).enumerate() {
        let shell = shell_of(wall_loops);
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
        let least = shell.solid + settings.floor * shell.interior;
        if least > budget * (1.0 + 1e-9) {
            trial.outcome = TrialOutcome::TooHeavy;
            trial.mass = mass(least);
            trials.push(trial);
            continue;
        }
        // What the shell leaves of the budget; no more than the cap holds.
        let volume = (budget - shell.solid).min(settings.cap * shell.interior);
        let mut step = |history: &[f64]| {
            let within = history.len() as f64 / settings.max_iterations as f64;
            control.report(
                Stage::Optimise,
                (done as f64 + within.min(1.0)) / counts as f64,
            );
            observer(&InfillProgress {
                wall_loops,
                done,
                counts,
                history: history.to_vec(),
                lightest: None,
            });
        };
        let tried = search
            .optimise(&shell, volume, &mut displacements, control, &mut step)
            .and_then(|design| {
                let leading = best
                    .as_ref()
                    .is_none_or(|(_, b)| design.compliance < b.compliance);
                let mut print = layout.clone();
                print.wall_loops = wall_loops;
                print.infill_density = design.volume / shell.interior;
                let field = field_of(&part.grid, &design.level, &|cell| {
                    design.zones[usize::from(design.level[cell])].density
                });
                let checked = checker(&PrintToCheck {
                    layout: &print,
                    field: Some(&field),
                    leading,
                })?;
                Ok((design, leading, checked))
            });
        let (design, leading, (material, layer)) = match tried {
            Ok(tried) => tried,
            // Stopped: the counts tried so far are the search.
            Err(FeaError::Cancelled) if best.is_some() => {
                stopped = true;
                break;
            }
            Err(e) => return Err(e),
        };
        trial.mean = design.volume / shell.interior;
        trial.mass = mass(shell.solid + design.volume);
        trial.compliance = design.compliance;
        trial.iterations = design.history.len();
        trial.material_safety = Some(material);
        trial.layer_safety = Some(layer);
        trials.push(trial);
        if leading {
            best = Some((trials.len() - 1, design));
        }
    }
    let Some((index, design)) = best else {
        return Err(FeaError::Setup(
            if trials.iter().all(|t| t.outcome == TrialOutcome::NoInterior) {
                no_interior()
            } else {
                "every wall loop count tried weighs more than the budget with the infill at its lowest density: try fewer wall loops or a higher target infill"
                    .to_owned()
            },
        ));
    };
    control.report(Stage::Optimise, 1.0);
    Ok(InfillResults {
        grid: part.grid,
        level: design.level,
        density: design.density,
        zones: design.zones,
        wall_loops: trials[index].wall_loops,
        trials,
        uniform,
        budget: mass(budget),
        member_size: member,
        filter_radius: radius,
        history: design.history,
        stopped,
        lightest: None,
    })
}

fn no_interior() -> String {
    "the walls and the top and bottom layers fill the whole part: no interior is left for infill"
        .to_owned()
}

/// The density at every voxel of `grid`: an interior voxel's own by
/// `value`, elsewhere (the shell, outside) the nearest interior voxel's by
/// steps across faces.
fn field_of(grid: &VoxelGrid, level: &[u8], value: &dyn Fn(usize) -> f64) -> InfillField {
    let source = nearest_interior(grid, level);
    InfillField {
        grid: *grid,
        density: source
            .iter()
            .map(|&cell| {
                if cell == u32::MAX {
                    0.0
                } else {
                    value(cell as usize)
                }
            })
            .collect(),
    }
}

/// Each voxel's nearest interior voxel by steps across faces.
fn nearest_interior(grid: &VoxelGrid, level: &[u8]) -> Vec<u32> {
    let mut source = vec![u32::MAX; level.len()];
    let mut queue: Vec<usize> = Vec::with_capacity(level.len());
    for (cell, &k) in level.iter().enumerate() {
        if k < SHELL {
            source[cell] = cell as u32;
            queue.push(cell);
        }
    }
    let mut next = 0;
    while next < queue.len() {
        let cell = queue[next];
        next += 1;
        for other in neighbours(grid, cell) {
            if source[other] == u32::MAX {
                source[other] = source[cell];
                queue.push(other);
            }
        }
    }
    source
}

/// The empty voxels around a zone's grid.
const MARGIN: usize = 3;
/// The smoothing's stages (manual §10.3 names them without their steps):
/// Taubin steps before, Laplacian steps, Taubin steps after (its two), and
/// how far a Laplacian step may take a point from where the first stage
/// left it, in voxels (its 0.6).
const SMOOTH_FIRST: usize = 3;
const SMOOTH_FLAT: usize = 20;
const SMOOTH_LAST: usize = 2;
const SMOOTH_REACH: f64 = 0.6;

impl InfillResults {
    /// The compliance of the zoned part.
    pub fn compliance(&self) -> f64 {
        self.chosen().map_or(0.0, |t| t.compliance)
    }

    /// The wall count chosen.
    pub fn chosen(&self) -> Option<&InfillTrial> {
        self.trials
            .iter()
            .find(|t| t.wall_loops == self.wall_loops && t.outcome == TrialOutcome::Solved)
    }

    /// How much stiffer the zoned part is than the uniform infill of the
    /// same mass: 0.15 is 15 % stiffer.
    pub fn stiffness_gain(&self) -> f64 {
        let compliance = self.compliance();
        if compliance > 0.0 {
            self.uniform.compliance / compliance - 1.0
        } else {
            0.0
        }
    }

    /// The zones' density anywhere in the part.
    pub fn zone_field(&self) -> InfillField {
        field_of(&self.grid, &self.level, &|cell| {
            self.zones[usize::from(self.level[cell])].density
        })
    }

    /// The density before the levels anywhere in the part.
    pub fn density_field(&self) -> InfillField {
        field_of(&self.grid, &self.level, &|cell| self.density[cell])
    }

    /// Each zone's closed surface, nested: a zone's holds every zone denser
    /// than it (manual §10.3: overlapping modifiers from low to high
    /// density, so that no gap is left between two zones). A zone reaches
    /// through the shell beside it to a voxel outside the part (the
    /// manual's slight dilation, where the part's own wall bounds the
    /// infill): the lowest zone holds the whole part. Its indicator is
    /// blurred over a voxel and its six neighbours, its surface by marching
    /// tetrahedra smoothed in three stages: Taubin's, a Laplacian held
    /// within 0.6 voxels, Taubin's again. The Laplacian rounds a zone a few
    /// voxels wide all over: one of four voxels encloses about half its
    /// voxels' volume. A zone's share is that of its voxels.
    pub fn zone_surfaces(&self) -> Vec<IsoSurface> {
        surfaces_of(&self.grid, &self.level, self.zones.len())
    }

    /// The mean density of the zones, by their shares.
    pub fn mean_density(&self) -> f64 {
        self.zones.iter().map(|z| z.density * z.share).sum()
    }
}

/// The surfaces of the `count` zones of the voxels' levels `level`
/// ([`InfillResults::zone_surfaces`]).
fn surfaces_of(grid: &VoxelGrid, level: &[u8], count: usize) -> Vec<IsoSurface> {
    let h = grid.size;
    let wide = VoxelGrid {
        origin: grid.origin.map(|v| v - MARGIN as f64 * h),
        size: h,
        cells: grid.cells.map(|c| c + 2 * MARGIN),
    };
    let source = nearest_interior(grid, level);
    // Each voxel's zone: the part's, and one voxel around it.
    let mut zone = vec![u8::MAX; wide.cell_count()];
    let mut part = Vec::new();
    for (cell, &k) in level.iter().enumerate() {
        if k == OUTSIDE || source[cell] == u32::MAX {
            continue;
        }
        let at = wide.cell_index(grid.cell_coords(cell).map(|c| c + MARGIN));
        zone[at] = level[source[cell] as usize];
        part.push(at);
    }
    for at in part {
        let k = zone[at];
        for other in neighbours(&wide, at) {
            if zone[other] == u8::MAX {
                zone[other] = k;
            }
        }
    }
    (0..count)
        .map(|k| {
            let inside = |cell: usize| {
                f64::from(u8::from(
                    zone[cell] != u8::MAX && usize::from(zone[cell]) >= k,
                ))
            };
            let blurred: Vec<f64> = (0..wide.cell_count())
                .map(|cell| {
                    let around: f64 = neighbours(&wide, cell).map(inside).sum();
                    (inside(cell) + around) / 7.0
                })
                .collect();
            let mut surface = iso::iso_surface(&wide, &blurred, 0.5, SMOOTH_FIRST);
            iso::flatten(&mut surface, SMOOTH_FLAT, SMOOTH_REACH * h);
            iso::taubin(&mut surface, SMOOTH_LAST);
            surface
        })
        .collect()
}

/// The triangles of a surface with their corners' places.
pub fn triangles_of(surface: &IsoSurface) -> grid::Surface {
    surface
        .triangles
        .iter()
        .map(|t| t.map(|i| surface.points[i as usize]))
        .collect()
}

#[cfg(test)]
#[path = "infill_tests.rs"]
mod tests;
