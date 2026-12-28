// SPDX-License-Identifier: MIT
//! Heat conduction over time (mitcad#6152): `ρ c ∂T/∂t = ∇·(k ∇T) + q` on
//! the steady analysis' mesh, with its conditions and contacts
//! ([`crate::thermal`]), from a starting temperature to an end time.
//!
//! **In space** the conduction is the steady analysis' own (tet10, the same
//! matrices), so that a long run ends in the steady solution. The heat
//! capacity is lumped at the nodes in proportion to the consistent matrix'
//! diagonal (Hinton, Rock and Zienkiewicz, "A note on mass lumping and
//! related processes in the finite element method", Earthquake Engineering
//! and Structural Dynamics 4, 1976): every node's capacity is positive,
//! where the row sums of a quadratic tetrahedron give its corners negative
//! ones.
//!
//! **The heat of the fluxes and the generation** is another matter: a node
//! gets its share of it by the shape functions, not by its lumped capacity,
//! so an insulated body that heats evenly would stay up to `q h²/2k` too
//! cold at its elements' corners. The part of the warming they drive is
//! therefore solved beside the temperatures with the consistent capacity,
//! as a field `s` with no temperature held (`C s' + K s` and the losses of
//! convection and radiation by the degree `= f`), and `(C − C_lumped) s'`
//! goes into the temperatures' equations as a load. An even warming comes
//! out even, sudden temperatures keep the lumped capacity that holds them
//! in their range, and in a steady state `s'` is zero.
//!
//! **In time** the scheme is the two-stage, second-order, singly diagonally
//! implicit Runge–Kutta method with `γ = 1 − 1/√2` (Alexander, "Diagonally
//! implicit Runge–Kutta methods for stiff O.D.E.'s", SIAM Journal on
//! Numerical Analysis 14, 1977). It is L-stable: any step is stable, and
//! what is too fast for a step dies out in it. Both stages have the matrix
//! `C/(γ Δt) + K`, so a fixed step factorises once. The difference between
//! its result and the first-order one of its first stage estimates a step's
//! error, which the automatic step keeps below a fraction of the range of
//! temperatures by halving and doubling.
//!
//! **No temperature leaves the range** of the conditions and the start. A
//! step much shorter than the heat's way through an element otherwise
//! throws the nodes beside a sudden change past it, since the quadratic
//! element's conduction matrix has positive entries off its diagonal. A
//! node past the range is put on it and the heat it had too much of (or too
//! little) is given to the nearest nodes with room for it, no heat made or
//! lost (the repair of Shashkov and Wendroff, "The repair paradigm and
//! application to conservation laws", Journal of Computational Physics 198,
//! 2004, for heat conduction Liska and Shashkov, "Enforcing the discrete
//! maximum principle for linear finite element solutions of second-order
//! elliptic problems", Communications in Computational Physics 3, 2008). No
//! linear method of the second order keeps to the range at every step
//! (Bolley and Crouzeix, RAIRO Analyse numérique 12, 1978): a step so
//! *long* that a whole body would pass its surroundings has no room to
//! repair into and is taken with the backward Euler method, of the first
//! order, which keeps to it.
//!
//! Radiation is solved in each stage by Newton's method; its matrix is kept
//! while the iterations converge quickly.
//!
//! The heat put into the bodies adds up: the heat stored at the end, `Σ C
//! (T_end − T_start)`, is the sum of the conditions' heats over time up to
//! rounding ([`TransientResults::stored`], [`TransientResults::brought`]).
//! A place that jumps to a fixed temperature takes its nodes' heat from
//! that condition at once: that heat is in the sum, not in the power shown
//! after the jump, where a held place warms only as its table says.
//!
//! Units are [`crate::thermal`]'s; the heat capacity is per volume, in
//! mJ/(mm³·K) for millimetres, and times are in seconds.

use mitcad_vec3::Vec3;

use crate::control::{Control, Stage};
use crate::dynamics;
use crate::element;
use crate::error::FeaError;
use crate::mesh::Mesh;
use crate::outside::FacePoints;
use crate::probe::Location;
use crate::solver::{self, Method, Prepared, SolverSettings};
use crate::sparse::CsrMatrix;
use crate::thermal::{
    Checked, ConditionHeat, MAX_RADIATION_ITERATIONS, Numbering, RADIATION_TOLERANCE, ThermalKind,
    ThermalProblem, ThermalSolution, at_point, checked_when, conduction, fill_tied, first_guess,
    generation, numbering, recover_flux, scatter,
};

/// The stages' diagonal coefficient, `1 − 1/√2`.
const GAMMA: f64 = 1.0 - std::f64::consts::FRAC_1_SQRT_2;
/// The most kept times of a study; more steps are thinned.
pub const MAX_KEPT_TIMES: usize = 200;
/// The most temperatures kept over all times (160 MB of them), so that a
/// large mesh's results file stays bounded; at least [`MIN_KEPT_TIMES`].
pub const MAX_KEPT_VALUES: usize = 20_000_000;
/// The fewest kept times a large mesh is thinned to.
pub const MIN_KEPT_TIMES: usize = 10;
/// The most steps a fixed step may take to the end time.
pub const MAX_STEPS: f64 = 1e6;
/// The automatic step's error, as a fraction of the range of temperatures.
pub const STEP_TOLERANCE: f64 = 1e-3;
/// The least error the automatic step is held to, in degrees.
const LEAST_TOLERANCE: f64 = 0.005;
/// The automatic step is a power of two of the time between two changes of
/// the conditions; the shortest is this power.
const MAX_LEVEL: u32 = 40;
/// The longest automatic step is an eighth of that time.
const MIN_LEVEL: u32 = 3;
/// The first automatic step is at most this fraction of the end time.
const FIRST_STEP: f64 = 1.0 / 128.0;
/// Factorisations kept: a fixed step's own, and the backward Euler
/// method's where a step needs it.
const KEPT_FACTORS: usize = 2;
/// How far past the range rounding may leave a node, of the largest
/// temperature.
const RANGE_MARGIN: f64 = 1e-11;

/// A condition's factor over time: rows of time and factor, linear between
/// them, the first and the last one's held before and after. Two rows of
/// one time are a jump.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimeTable {
    /// The times (never falling) and their factors.
    pub rows: Vec<(f64, f64)>,
}

impl TimeTable {
    /// The factor on arriving at `time` (before a jump there).
    pub fn before(&self, time: f64) -> f64 {
        match self.rows.iter().position(|row| row.0 >= time) {
            None => self.rows.last().map_or(1.0, |row| row.1),
            Some(0) => self.rows[0].1,
            Some(i) => between(self.rows[i - 1], self.rows[i], time),
        }
    }

    /// The factor on leaving `time` (after a jump there).
    pub fn after(&self, time: f64) -> f64 {
        match self.rows.iter().rposition(|row| row.0 <= time) {
            None => self.rows.first().map_or(1.0, |row| row.1),
            Some(i) if i + 1 == self.rows.len() => self.rows[i].1,
            Some(i) => between(self.rows[i], self.rows[i + 1], time),
        }
    }

    /// The least and the largest factor (1 without rows).
    fn range(&self) -> (f64, f64) {
        if self.rows.is_empty() {
            return (1.0, 1.0);
        }
        self.rows
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), row| {
                (low.min(row.1), high.max(row.1))
            })
    }
}

/// The value at `time` on the line through two rows of different times.
fn between(a: (f64, f64), b: (f64, f64), time: f64) -> f64 {
    a.1 + (b.1 - a.1) * (time - a.0) / (b.0 - a.0)
}

/// How long and in which steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransientSettings {
    /// The end time.
    pub end: f64,
    /// A fixed time step; `None`: chosen by the error estimate. It is
    /// shortened to end each stretch between two changes of the conditions
    /// on a whole step.
    pub step: Option<f64>,
    /// The automatic step's error, as a fraction of the range of
    /// temperatures.
    pub tolerance: f64,
    /// The most times whose temperatures are kept.
    pub most_kept: usize,
}

impl Default for TransientSettings {
    fn default() -> Self {
        Self {
            end: 0.0,
            step: None,
            tolerance: STEP_TOLERANCE,
            most_kept: MAX_KEPT_TIMES,
        }
    }
}

/// A heat conduction over time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransientProblem {
    /// The mesh, the bodies, the conditions and the contacts, as the steady
    /// analysis takes them. Nothing need determine a body's temperature.
    pub thermal: ThermalProblem,
    /// Each material's heat capacity per volume, `ρ c`; `None` when its
    /// density or its specific heat is not given.
    pub capacity: Vec<Option<f64>>,
    /// Every node's temperature at the start.
    pub start: Vec<f64>,
    /// Each condition's factor over time; `None` (or none for the last
    /// ones): constant. It multiplies a heat flux, a heat generation, a
    /// convection's coefficient and an emissivity. A fixed temperature goes
    /// from the place's starting temperature (0) to the condition's (1),
    /// and the place is let go while the factor stays 0.
    pub tables: Vec<Option<TimeTable>>,
    /// How long and in which steps.
    pub settings: TransientSettings,
}

/// The highest or the lowest temperature of the whole time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extreme {
    /// The temperature.
    pub temperature: f64,
    /// When it occurs first.
    pub time: f64,
    /// The node it occurs at.
    pub node: usize,
}

/// The results over time: the temperatures at the kept times and what the
/// whole time says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransientResults {
    /// The kept times, the first 0 and the last the last one solved.
    pub times: Vec<f64>,
    /// Every node's temperature at each of them.
    pub temperature: Vec<Vec<f64>>,
    /// The power each condition carries into the bodies at each of them, in
    /// the problem's order (at 0: just after it).
    pub heat: Vec<Vec<f64>>,
    /// The end time asked for.
    pub end: f64,
    /// Whether the end was reached (not when cancelled on the way).
    pub completed: bool,
    /// Whether the step was chosen by the error estimate.
    pub automatic: bool,
    /// Steps solved.
    pub steps: usize,
    /// Steps of them taken with the first-order method, being too long for
    /// the second-order one to keep to the range.
    pub first_order_steps: usize,
    /// The largest error estimate of a step of a given length, as a fraction
    /// of the temperatures' range (0 for steps chosen by the estimate). A
    /// body warming as `1 − e^(−t/τ)` with steps of `z τ` has 0.04 at
    /// `z` = 0.5, where it is at most 0.4 % of the range off, 0.12 at 1
    /// (1.7 %) and 0.33 at 2 (6.7 %).
    pub step_error: f64,
    /// The shortest and the longest step.
    pub step_range: [f64; 2],
    /// Matrices factorised (or preconditioners made).
    pub factorisations: usize,
    /// The highest temperature of the whole time.
    pub highest: Extreme,
    /// The lowest temperature of the whole time.
    pub lowest: Extreme,
    /// The heat the bodies hold more at the last time than at the start.
    pub stored: f64,
    /// The heat each condition brought into the bodies over the time, in
    /// the problem's order.
    pub brought: Vec<ConditionHeat>,
    /// Each body's conductivity, for the heat flux at a time.
    pub conductivity: Vec<f64>,
}

impl TransientResults {
    /// The kept times on both sides of `time` and how far from the first to
    /// the second it is; times outside the solved ones are the first or the
    /// last.
    fn around(&self, time: f64) -> (usize, usize, f64) {
        let last = self.times.len().saturating_sub(1);
        match self.times.iter().position(|t| *t >= time) {
            None => (last, last, 0.0),
            Some(0) => (0, 0, 0.0),
            Some(i) => {
                let (a, b) = (self.times[i - 1], self.times[i]);
                (i - 1, i, (time - a) / (b - a))
            }
        }
    }

    fn mixed(&self, values: &[Vec<f64>], time: f64) -> Vec<f64> {
        let (a, b, part) = self.around(time);
        match (values.get(a), values.get(b)) {
            (Some(a), Some(b)) => a.iter().zip(b).map(|(x, y)| x + part * (y - x)).collect(),
            _ => Vec::new(),
        }
    }

    /// Every node's temperature at `time`, linear between the kept times.
    pub fn temperature_at(&self, time: f64) -> Vec<f64> {
        self.mixed(&self.temperature, time)
    }

    /// The solution at `time`: its temperatures, their heat flux and the
    /// conditions' heats, with the solver's figures of `last`, the solution
    /// these results are part of.
    pub fn solution_at(
        &self,
        mesh: &Mesh,
        last: &ThermalSolution,
        time: f64,
    ) -> Result<ThermalSolution, FeaError> {
        let temperature = self.temperature_at(time);
        let flux = recover_flux(mesh, &self.conductivity, &temperature, &Control::none())?;
        let heat = last
            .heat
            .iter()
            .zip(self.mixed(&self.heat, time))
            .map(|(condition, heat)| ConditionHeat {
                condition: condition.condition.clone(),
                heat,
            })
            .collect();
        Ok(ThermalSolution {
            temperature,
            flux,
            heat,
            iterations: last.iterations,
            solver_iterations: last.solver_iterations,
            method: last.method,
            dofs: last.dofs,
            memory: last.memory,
            device: last.device.clone(),
            gpu_full: last.gpu_full.clone(),
            transient: None,
        })
    }

    /// When each node's temperature first is `temperature`, whether it
    /// comes from below or from above; `None` where it never is in the time
    /// solved.
    pub fn time_to_reach(&self, temperature: f64) -> Vec<Option<f64>> {
        let nodes = self.temperature.first().map_or(0, Vec::len);
        (0..nodes)
            .map(|node| first_time(&self.times, |i| self.temperature[i][node], temperature))
            .collect()
    }

    /// The temperature of the element's own field at a located point, at
    /// each kept time.
    pub fn history(&self, mesh: &Mesh, location: Location) -> Vec<f64> {
        let shape = element::shape(location.natural);
        let nodes = &mesh.elements[location.element].nodes;
        self.temperature
            .iter()
            .map(|values| shape.iter().zip(nodes).map(|(n, k)| n * values[*k]).sum())
            .collect()
    }
}

/// When a curve of `times` first is `wanted`, linear between the times.
pub fn first_time(times: &[f64], value: impl Fn(usize) -> f64, wanted: f64) -> Option<f64> {
    if times.is_empty() {
        return None;
    }
    let mut before = value(0) - wanted;
    if before == 0.0 {
        return Some(times[0]);
    }
    for i in 1..times.len() {
        let now = value(i) - wanted;
        if now == 0.0 || (now > 0.0) != (before > 0.0) {
            let part = before / (before - now);
            return Some(times[i - 1] + part * (times[i] - times[i - 1]));
        }
        before = now;
    }
    None
}

/// Checks a study over time without solving it.
pub fn precheck_transient(problem: &TransientProblem) -> Result<(), FeaError> {
    checked_input(problem)?;
    for stretch in stretches(problem) {
        checked_stretch(problem, &stretch)?;
    }
    Ok(())
}

/// Checks the values that are the study over time's own.
fn checked_input(problem: &TransientProblem) -> Result<(), FeaError> {
    let refuse = |text: String| Err(FeaError::Setup(text));
    let settings = &problem.settings;
    if !(settings.end.is_finite() && settings.end > 0.0) {
        return refuse("the end time must be positive".to_string());
    }
    if let Some(step) = settings.step {
        if !(step.is_finite() && step > 0.0) {
            return refuse("the time step must be positive".to_string());
        }
        if settings.end / step > MAX_STEPS {
            return refuse("the time step is too short for the end time".to_string());
        }
    }
    let thermal = &problem.thermal;
    if problem.start.len() != thermal.mesh.nodes.len() {
        return refuse("the starting temperatures are of another mesh".to_string());
    }
    if problem
        .start
        .iter()
        .any(|t| !(t.is_finite() && *t > thermal.absolute_zero))
    {
        return refuse("the starting temperature must be above absolute zero".to_string());
    }
    for body in &thermal.bodies {
        let name = thermal
            .materials
            .get(body.material)
            .map_or("", |m| m.name.as_str());
        match problem.capacity.get(body.material).copied().flatten() {
            Some(c) if c.is_finite() && c > 0.0 => {}
            Some(_) => {
                return Err(FeaError::Material(format!(
                    "the density and the specific heat of {name} must be positive"
                )));
            }
            None => {
                return Err(FeaError::Material(format!(
                    "density or specific heat not given for {name}"
                )));
            }
        }
    }
    for (condition, table) in thermal.conditions.iter().zip(&problem.tables) {
        let Some(table) = table else {
            continue;
        };
        let name = &condition.name;
        if table.rows.is_empty() {
            return refuse(format!("the table over time of {name} has no rows"));
        }
        if table
            .rows
            .iter()
            .any(|(t, f)| !(t.is_finite() && *t >= 0.0 && f.is_finite() && *f >= 0.0))
        {
            return refuse(format!(
                "the times and factors of {name} must be numbers from 0 up"
            ));
        }
        if table.rows.windows(2).any(|pair| pair[1].0 < pair[0].0) {
            return refuse(format!("the times of {name} must rise"));
        }
        let most = table.range().1;
        if let ThermalKind::Radiation { emissivity, .. } = &condition.kind
            && emissivity * most > 1.0
        {
            return refuse(format!(
                "the emissivity of {name} with its factor must be at most 1"
            ));
        }
        if let ThermalKind::Temperature { temperature, .. } = &condition.kind {
            let coldest = problem.start.iter().copied().fold(f64::INFINITY, f64::min);
            let hottest = problem.start.iter().copied().fold(*temperature, f64::max);
            if coldest + most * (temperature - coldest) <= thermal.absolute_zero
                || hottest + most * (temperature - hottest) <= thermal.absolute_zero
            {
                return refuse(format!(
                    "the temperature of {name} with its factor must be above absolute zero"
                ));
            }
        }
    }
    Ok(())
}

/// A stretch of time in which every condition's factor is a line, and which
/// fixed temperatures hold their places in it.
struct Stretch {
    from: f64,
    to: f64,
    holds: Vec<bool>,
}

impl TransientProblem {
    fn table(&self, condition: usize) -> Option<&TimeTable> {
        self.tables.get(condition).and_then(Option::as_ref)
    }

    /// Each condition's factor on arriving at `time`.
    fn factors(&self, time: f64) -> Vec<f64> {
        (0..self.thermal.conditions.len())
            .map(|i| self.table(i).map_or(1.0, |table| table.before(time)))
            .collect()
    }
}

/// The time to the end cut where a table has a row.
fn stretches(problem: &TransientProblem) -> Vec<Stretch> {
    let end = problem.settings.end;
    let mut cuts: Vec<f64> = problem
        .tables
        .iter()
        .flatten()
        .flat_map(|table| table.rows.iter().map(|row| row.0))
        .filter(|t| *t > 0.0 && *t < end)
        .collect();
    cuts.sort_unstable_by(f64::total_cmp);
    cuts.dedup();
    cuts.push(end);
    let mut from = 0.0;
    cuts.into_iter()
        .map(|to| {
            let holds = (0..problem.thermal.conditions.len())
                .map(|i| {
                    problem
                        .table(i)
                        .is_none_or(|table| table.after(from) > 0.0 || table.before(to) > 0.0)
                })
                .collect();
            let stretch = Stretch { from, to, holds };
            from = to;
            stretch
        })
        .collect()
}

/// What a stretch's conditions hold and tie. Two that hold the same place
/// must agree in it.
fn checked_stretch(problem: &TransientProblem, stretch: &Stretch) -> Result<Checked, FeaError> {
    let thermal = &problem.thermal;
    let checked = checked_when(thermal, &|i| stretch.holds[i], false)?;
    let ends = |i: usize| {
        problem.table(i).map_or((1.0, 1.0), |table| {
            (table.after(stretch.from), table.before(stretch.to))
        })
    };
    for (i, condition) in thermal.conditions.iter().enumerate() {
        let ThermalKind::Temperature { selection, .. } = &condition.kind else {
            continue;
        };
        if !stretch.holds[i] {
            continue;
        }
        for node in selection.nodes(&thermal.mesh) {
            if let Some((_, other)) = checked.fixed[node]
                && other != i
                && ends(other) != ends(i)
            {
                return Err(FeaError::Setup(format!(
                    "{} and {} hold the same place at different temperatures",
                    thermal.conditions[other].name, condition.name
                )));
            }
        }
    }
    Ok(checked)
}

/// A boundary face of a convection or a radiation: its integration points'
/// shape functions and areas, outside the contacts.
struct Face {
    condition: usize,
    nodes: [usize; 6],
    points: FacePoints,
}

/// The system of the unknowns while the same places are held.
struct Unknowns {
    /// Tells its factorisations from another's.
    id: usize,
    checked: Checked,
    numbering: Numbering,
    /// The conduction and the contacts' part of the matrix.
    base: CsrMatrix,
    /// The heat capacity of each unknown, its tied nodes' share included.
    capacity: Vec<f64>,
    /// The consistent heat capacity, where a source drives the warming.
    consistent: Option<CsrMatrix>,
}

/// Which system a matrix is of.
#[derive(Clone, Copy, PartialEq)]
enum System {
    Temperatures,
    /// The warming the sources drive.
    Driven,
}

/// What a factorisation is of: the unknowns, the stage's step and the
/// factors of the conditions in the matrix.
#[derive(PartialEq)]
struct Key {
    system: System,
    unknowns: usize,
    step: u64,
    factors: Vec<u64>,
}

/// A stage solved: its temperatures, the warming the sources drove, and
/// each condition's power.
struct Solved {
    values: Vec<f64>,
    driven: Vec<f64>,
    /// With the heat a jump puts into the held nodes.
    power: Vec<f64>,
    /// At the stage's time, a held place warming as its table says.
    shown: Vec<f64>,
}

/// A step tried.
struct Trial {
    values: Vec<f64>,
    driven: Vec<f64>,
    /// The heat each condition brought in over the step.
    energy: Vec<f64>,
    /// Each condition's power at the step's first stage and at its end.
    first_power: Vec<f64>,
    power: Vec<f64>,
    /// The largest estimated error of an unknown.
    error: f64,
}

struct Run<'a> {
    problem: &'a TransientProblem,
    solver: &'a SolverSettings,
    control: Control<'a>,
    /// Each node's heat capacity.
    capacity: Vec<f64>,
    /// The conduction and the contacts' matrix over every node.
    conduct: CsrMatrix,
    /// The nodal heat of each heat flux and heat generation.
    sources: Vec<Vec<(usize, f64)>>,
    /// The consistent heat capacity over every node, where there are any.
    consistent: Option<CsrMatrix>,
    /// The temperature the driven warming's loss by radiation is of.
    radiating: f64,
    faces: Vec<Face>,
    /// The range no temperature leaves; infinite where heat is put in or
    /// taken out without a temperature.
    low: f64,
    high: f64,
    factors: Vec<(Key, Prepared)>,
    factorisations: usize,
    iterations: usize,
    solver_iterations: usize,
    memory: u64,
    method: Method,
    device: String,
    gpu_full: Option<String>,
}

fn flat(element: usize) -> FeaError {
    FeaError::InvalidMesh(format!("element {element} is flat"))
}

/// The tet10's lumped heat capacity: the element's, shared by the
/// consistent matrix' diagonal.
pub fn lumped_capacity(points: &[Vec3; 10], capacity: f64) -> Option<[f64; 10]> {
    let consistent = dynamics::mass(points, capacity)?;
    let mut lumped = [0.0; 10];
    for (a, value) in lumped.iter_mut().enumerate() {
        *value = consistent[a][a];
    }
    let total: f64 = consistent.iter().flatten().sum();
    let diagonal: f64 = lumped.iter().sum();
    Some(lumped.map(|value| value * total / diagonal))
}

impl<'a> Run<'a> {
    fn new(
        problem: &'a TransientProblem,
        solver: &'a SolverSettings,
        control: Control<'a>,
        checked: &Checked,
    ) -> Result<Self, FeaError> {
        let thermal = &problem.thermal;
        let mesh = &thermal.mesh;
        let mut rows: Vec<Vec<usize>> = vec![Vec::new(); mesh.nodes.len()];
        let mut couple = |nodes: &[usize]| {
            for &a in nodes {
                rows[a].extend_from_slice(nodes);
            }
        };
        for element in &mesh.elements {
            couple(&element.nodes);
        }
        for gap in &checked.gaps {
            couple(&gap.nodes);
        }
        for row in &mut rows {
            row.sort_unstable();
            row.dedup();
        }
        let mut conduct = CsrMatrix::from_pattern(rows);
        let driven = thermal.conditions.iter().any(|condition| {
            matches!(
                condition.kind,
                ThermalKind::HeatGeneration { .. } | ThermalKind::HeatFlux { .. }
            )
        });
        let mut consistent = driven.then(|| conduct.clone());
        let mut capacity = vec![0.0; mesh.nodes.len()];
        for (index, tet) in mesh.elements.iter().enumerate() {
            if index % 1024 == 0 {
                control.check()?;
            }
            let points = mesh.element_points(index);
            let k =
                conduction(&points, checked.conductivity[tet.body]).ok_or_else(|| flat(index))?;
            let material = thermal.bodies[tet.body].material;
            let rho_c = problem.capacity[material].unwrap_or(0.0);
            let c = lumped_capacity(&points, rho_c).ok_or_else(|| flat(index))?;
            for a in 0..10 {
                capacity[tet.nodes[a]] += c[a];
                for b in 0..10 {
                    conduct.add(tet.nodes[a], tet.nodes[b], k[a][b]);
                }
            }
            if let Some(consistent) = &mut consistent {
                let m = dynamics::mass(&points, rho_c).ok_or_else(|| flat(index))?;
                for a in 0..10 {
                    for b in 0..10 {
                        consistent.add(tet.nodes[a], tet.nodes[b], m[a][b]);
                    }
                }
            }
        }
        for gap in &checked.gaps {
            let k = gap.matrix();
            for a in 0..12 {
                for b in 0..12 {
                    conduct.add(gap.nodes[a], gap.nodes[b], k[12 * a + b]);
                }
            }
        }
        let mut sources = vec![Vec::new(); thermal.conditions.len()];
        let mut faces = Vec::new();
        for (index, condition) in thermal.conditions.iter().enumerate() {
            match &condition.kind {
                ThermalKind::Temperature { .. } => {}
                ThermalKind::HeatGeneration { bodies, power } => {
                    let mut heat = vec![0.0; mesh.nodes.len()];
                    for (element, tet) in mesh.elements.iter().enumerate() {
                        if bodies.contains(&tet.body) {
                            let f = generation(&mesh.element_points(element), *power)
                                .ok_or_else(|| flat(element))?;
                            for (node, value) in tet.nodes.iter().zip(f) {
                                heat[*node] += value;
                            }
                        }
                    }
                    sources[index] = given(&heat);
                }
                ThermalKind::HeatFlux { faces: tags, flux } => {
                    let mut heat = vec![0.0; mesh.nodes.len()];
                    for face in mesh.faces_tagged(tags) {
                        let nodes = mesh.face_nodes(face);
                        let x = nodes.map(|node| mesh.nodes[node]);
                        for point in element::surface_points(&x) {
                            for (node, n) in nodes.iter().zip(point.shape) {
                                heat[*node] += flux * n * point.area;
                            }
                        }
                    }
                    sources[index] = given(&heat);
                }
                ThermalKind::Convection { faces: tags, .. }
                | ThermalKind::Radiation { faces: tags, .. } => {
                    for face in mesh.faces_tagged(tags) {
                        let nodes = mesh.face_nodes(face);
                        let points = checked.outside.points(mesh, &nodes);
                        // Covered by a contact: nothing passes it.
                        if !points.is_empty() {
                            faces.push(Face {
                                condition: index,
                                nodes,
                                points,
                            });
                        }
                    }
                }
            }
        }
        let [low, high] = range(problem);
        Ok(Self {
            problem,
            solver,
            control,
            capacity,
            conduct,
            sources,
            consistent,
            radiating: first_guess(thermal, checked),
            faces,
            low,
            high,
            factors: Vec::new(),
            factorisations: 0,
            iterations: 0,
            solver_iterations: 0,
            memory: 0,
            method: Method::Direct,
            device: String::new(),
            gpu_full: None,
        })
    }

    /// The system of the unknowns `checked` leaves.
    fn unknowns(&self, id: usize, checked: Checked) -> Result<Unknowns, FeaError> {
        let mesh = &self.problem.thermal.mesh;
        let numbering = numbering(mesh, &checked);
        let count = numbering.owner.len();
        let mut base = numbering.pattern.clone();
        let mut consistent = self.consistent.is_some().then(|| base.clone());
        let mut unused = vec![0.0; count];
        for (index, tet) in mesh.elements.iter().enumerate() {
            if index % 1024 == 0 {
                self.control.check()?;
            }
            let points = mesh.element_points(index);
            let k =
                conduction(&points, checked.conductivity[tet.body]).ok_or_else(|| flat(index))?;
            let k: Vec<f64> = k.iter().flatten().copied().collect();
            scatter(
                &mut base,
                &mut unused,
                &numbering.equations,
                &checked,
                &tet.nodes,
                &k,
                &[0.0; 10],
            );
            if let Some(consistent) = &mut consistent {
                let material = self.problem.thermal.bodies[tet.body].material;
                let rho_c = self.problem.capacity[material].unwrap_or(0.0);
                let m = dynamics::mass(&points, rho_c).ok_or_else(|| flat(index))?;
                scatter(
                    consistent,
                    &mut unused,
                    &numbering.equations,
                    &checked,
                    &tet.nodes,
                    m.as_flattened(),
                    &[0.0; 10],
                );
            }
        }
        for gap in &checked.gaps {
            scatter(
                &mut base,
                &mut unused,
                &numbering.equations,
                &checked,
                &gap.nodes,
                &gap.matrix(),
                &[0.0; 12],
            );
        }
        let mut capacity = vec![0.0; count];
        for (node, c) in self.capacity.iter().enumerate() {
            for (master, weight) in checked.ties.expand(node) {
                if let Some(equation) = numbering.equations[master] {
                    capacity[equation] += weight * c;
                }
            }
        }
        Ok(Unknowns {
            id,
            checked,
            numbering,
            base,
            capacity,
            consistent,
        })
    }

    /// The heat entering a face's point at temperature `t`, per area, and
    /// how much less enters per degree more.
    fn entering(&self, condition: usize, factor: f64, t: f64) -> (f64, f64) {
        let thermal = &self.problem.thermal;
        match &thermal.conditions[condition].kind {
            ThermalKind::Convection {
                coefficient,
                ambient,
                ..
            } => {
                let h = factor * coefficient;
                (h * (ambient - t), h)
            }
            ThermalKind::Radiation {
                emissivity,
                ambient,
                ..
            } => {
                let c = factor * emissivity * thermal.stefan_boltzmann;
                let theta = (t - thermal.absolute_zero).max(0.0);
                let outside = ambient - thermal.absolute_zero;
                (
                    c * (outside.powi(4) - theta.powi(4)),
                    4.0 * c * theta.powi(3),
                )
            }
            _ => (0.0, 0.0),
        }
    }

    /// How much less heat enters the driven warming per degree more: the
    /// convection's own, a radiation's at the temperature the sources reach.
    fn losing(&self, condition: usize, factor: f64) -> f64 {
        self.entering(condition, factor, self.radiating).1
    }

    /// The warming the sources drive at the end of an implicit stage of
    /// `step` from `base`, and what the lumped capacity misses of its heat:
    /// `(C − C_lumped) s'` at every node. Empty without sources. A held
    /// node's stays as it is, so only its neighbors' rates reach it.
    fn driven(
        &mut self,
        unknowns: &Unknowns,
        factors: &[f64],
        step: f64,
        base: &[f64],
    ) -> Result<(Vec<f64>, Vec<f64>), FeaError> {
        if self.consistent.is_none() {
            return Ok((Vec::new(), Vec::new()));
        }
        let mut rest = vec![0.0; base.len()];
        self.conduct.mul(base, &mut rest);
        for (source, factor) in self.sources.iter().zip(factors) {
            for (node, heat) in source {
                rest[*node] -= factor * heat;
            }
        }
        for face in &self.faces {
            let slope = self.losing(face.condition, factors[face.condition]);
            for (shape, area) in &face.points {
                let heat = slope * at_point(shape, &face.nodes, base) * area;
                for (node, n) in face.nodes.iter().zip(shape) {
                    rest[*node] += heat * n;
                }
            }
        }
        let mut values = base.to_vec();
        let right = self.right(unknowns, &rest);
        if !right.is_empty() {
            let system = System::Driven;
            let x = self.solve(system, unknowns, factors, step, base, &right, false)?;
            for (node, change) in unknowns.numbering.owner.iter().zip(&x) {
                values[*node] += change;
            }
            fill_tied(&unknowns.checked.ties, &mut values);
        }
        let rate: Vec<f64> = values
            .iter()
            .zip(base)
            .map(|(s, b)| (s - b) / step)
            .collect();
        let mut missed = vec![0.0; base.len()];
        if let Some(consistent) = &self.consistent {
            consistent.mul(&rate, &mut missed);
        }
        for (node, value) in missed.iter_mut().enumerate() {
            *value -= self.capacity[node] * rate[node];
        }
        Ok((values, missed))
    }

    /// The heat missing at every node for its rate of change: `C (u −
    /// base)/step + K u` with what the lumped capacity `missed`, less what
    /// the conditions bring in. Zero at the unknowns of a solved stage; at a
    /// held place what holds it brings.
    fn residual(
        &self,
        factors: &[f64],
        u: &[f64],
        base: &[f64],
        step: f64,
        missed: &[f64],
    ) -> Vec<f64> {
        let mut rest = vec![0.0; u.len()];
        self.conduct.mul(u, &mut rest);
        for (node, value) in rest.iter_mut().enumerate() {
            *value += self.capacity[node] * (u[node] - base[node]) / step;
        }
        for (value, heat) in rest.iter_mut().zip(missed) {
            *value += heat;
        }
        for (source, factor) in self.sources.iter().zip(factors) {
            for (node, heat) in source {
                rest[*node] -= factor * heat;
            }
        }
        for face in &self.faces {
            for (shape, area) in &face.points {
                let t = at_point(shape, &face.nodes, u);
                let (heat, _) = self.entering(face.condition, factors[face.condition], t);
                for (node, n) in face.nodes.iter().zip(shape) {
                    rest[*node] -= heat * n * area;
                }
            }
        }
        rest
    }

    /// The unknowns' right-hand side that takes the heat missing at every
    /// node away.
    fn right(&self, unknowns: &Unknowns, rest: &[f64]) -> Vec<f64> {
        self.gathered(unknowns, rest)
            .iter()
            .zip(&unknowns.numbering.equations)
            .filter(|(_, equation)| equation.is_some())
            .map(|(value, _)| -value)
            .collect()
    }

    /// Solves the stage's matrix of `system` for `right`; the matrix is a
    /// kept one, or made at `u` (again when `renewed`).
    #[allow(clippy::too_many_arguments)]
    fn solve(
        &mut self,
        system: System,
        unknowns: &Unknowns,
        factors: &[f64],
        step: f64,
        u: &[f64],
        right: &[f64],
        renewed: bool,
    ) -> Result<Vec<f64>, FeaError> {
        let conditions = &self.problem.thermal.conditions;
        let key = Key {
            system,
            unknowns: unknowns.id,
            step: step.to_bits(),
            factors: factors
                .iter()
                .zip(conditions)
                .filter(|(_, condition)| {
                    matches!(
                        condition.kind,
                        ThermalKind::Convection { .. } | ThermalKind::Radiation { .. }
                    )
                })
                .map(|(factor, _)| factor.to_bits())
                .collect(),
        };
        let mut kept = self.factors.iter().position(|(other, _)| *other == key);
        if renewed && let Some(index) = kept.take() {
            self.factors.remove(index);
        }
        let index = match kept {
            Some(index) => index,
            None => {
                let matrix = match (system, &unknowns.consistent) {
                    (System::Driven, Some(consistent)) => {
                        self.driven_matrix(unknowns, consistent, factors, step)
                    }
                    _ => self.matrix(unknowns, factors, step, u),
                };
                // The room of the system's oldest one first, so that no more
                // than the kept ones of each are ever held.
                let own = |key: &Key| key.system == system;
                while self.factors.iter().filter(|(key, _)| own(key)).count() >= KEPT_FACTORS {
                    if let Some(oldest) = self.factors.iter().position(|(key, _)| own(key)) {
                        self.factors.remove(oldest);
                    }
                }
                let owner = &unknowns.numbering.owner;
                let prepared =
                    solver::prepare(matrix, self.solver, &self.control, &|n| (owner[n], 0))?;
                self.factorisations += 1;
                self.memory = self.memory.max(prepared.memory());
                self.method = prepared.method();
                prepared.device().clone_into(&mut self.device);
                self.gpu_full = prepared.gpu_full();
                self.factors.push((key, prepared));
                self.factors.len() - 1
            }
        };
        let (x, iterations) = self.factors[index].1.solve(right, &self.control)?;
        self.solver_iterations += iterations;
        Ok(x)
    }

    /// `C/step + K` with the convection and radiation at `u`.
    fn matrix(&self, unknowns: &Unknowns, factors: &[f64], step: f64, u: &[f64]) -> CsrMatrix {
        let equations = &unknowns.numbering.equations;
        let mut matrix = unknowns.base.clone();
        let mut unused = vec![0.0; matrix.n];
        for (node, c) in self.capacity.iter().enumerate() {
            scatter(
                &mut matrix,
                &mut unused,
                equations,
                &unknowns.checked,
                &[node],
                &[c / step],
                &[0.0],
            );
        }
        self.add_losses(unknowns, factors, &mut matrix, |face, shape| {
            let t = at_point(shape, &face.nodes, u);
            self.entering(face.condition, factors[face.condition], t).1
        });
        matrix
    }

    /// The same of the warming the sources drive: the consistent capacity,
    /// the losses by the degree.
    fn driven_matrix(
        &self,
        unknowns: &Unknowns,
        consistent: &CsrMatrix,
        factors: &[f64],
        step: f64,
    ) -> CsrMatrix {
        // Both have the unknowns' pattern.
        let mut matrix = unknowns.base.clone();
        for (value, c) in matrix.vals.iter_mut().zip(&consistent.vals) {
            *value += c / step;
        }
        self.add_losses(unknowns, factors, &mut matrix, |face, _| {
            self.losing(face.condition, factors[face.condition])
        });
        matrix
    }

    /// Adds what the convection and the radiation take off per degree, by
    /// their `slope` at a face's point.
    fn add_losses(
        &self,
        unknowns: &Unknowns,
        factors: &[f64],
        matrix: &mut CsrMatrix,
        slope: impl Fn(&Face, &[f64; 6]) -> f64,
    ) {
        let equations = &unknowns.numbering.equations;
        let mut unused = vec![0.0; matrix.n];
        for face in &self.faces {
            if factors[face.condition] == 0.0 {
                continue;
            }
            let mut k = [0.0; 36];
            for (shape, area) in &face.points {
                let slope = slope(face, shape);
                for i in 0..6 {
                    for j in 0..6 {
                        k[6 * i + j] += slope * shape[i] * shape[j] * area;
                    }
                }
            }
            scatter(
                matrix,
                &mut unused,
                equations,
                &unknowns.checked,
                &face.nodes,
                &k,
                &[0.0; 6],
            );
        }
    }

    /// The temperatures at `time` of an implicit stage of `step` from
    /// `base`, Newton's method started at `guess`; `driven` is the base of
    /// the warming the sources drive.
    fn stage(
        &mut self,
        unknowns: &Unknowns,
        time: f64,
        step: f64,
        base: &[f64],
        guess: &[f64],
        driven: &[f64],
    ) -> Result<Solved, FeaError> {
        let factors = self.problem.factors(time);
        let (driven, missed) = self.driven(unknowns, &factors, step, driven)?;
        let ties = &unknowns.checked.ties;
        let mut u = guess.to_vec();
        self.hold(unknowns, &factors, &mut u);
        fill_tied(ties, &mut u);
        let owner = &unknowns.numbering.owner;
        let radiates =
            self.problem
                .thermal
                .conditions
                .iter()
                .zip(&factors)
                .any(|(condition, factor)| {
                    *factor > 0.0 && matches!(condition.kind, ThermalKind::Radiation { .. })
                });
        let zero = self.problem.thermal.absolute_zero;
        let mut last = f64::INFINITY;
        let mut renewed = false;
        let mut iterations = 0;
        while !owner.is_empty() {
            iterations += 1;
            let rest = self.residual(&factors, &u, base, step, &missed);
            let right = self.right(unknowns, &rest);
            let system = System::Temperatures;
            let x = self.solve(system, unknowns, &factors, step, &u, &right, renewed)?;
            for (node, change) in owner.iter().zip(&x) {
                u[*node] += change;
            }
            fill_tied(ties, &mut u);
            if !radiates {
                break;
            }
            let change = x.iter().map(|v| v.abs()).fold(0.0, f64::max);
            let scale = u.iter().map(|t| (t - zero).abs()).fold(1.0, f64::max);
            if change <= RADIATION_TOLERANCE * scale {
                break;
            }
            if iterations >= MAX_RADIATION_ITERATIONS {
                return Err(FeaError::NotConverged {
                    iterations,
                    residual: change / scale,
                });
            }
            // A matrix that no longer converges quickly is made again.
            renewed = change > 0.1 * last;
            last = change;
        }
        self.iterations += iterations.max(1);
        let mut rest = self.residual(&factors, &u, base, step, &missed);
        let power = self.power(unknowns, &factors, &u, &rest);
        // The rate a held place really has at the end of the stage, linear
        // between the rows of its table.
        let solved: Vec<f64> = u.iter().zip(base).map(|(u, b)| (u - b) / step).collect();
        let mut rate = solved.clone();
        let mut before = u.clone();
        self.hold(
            unknowns,
            &self.problem.factors(time - 0.5 * step),
            &mut before,
        );
        for (node, fixed) in unknowns.checked.fixed.iter().enumerate() {
            if fixed.is_some() {
                rate[node] = (u[node] - before[node]) / (0.5 * step);
            }
        }
        fill_tied(ties, &mut rate);
        for (node, value) in rest.iter_mut().enumerate() {
            *value += self.capacity[node] * (rate[node] - solved[node]);
        }
        let shown = self.power(unknowns, &factors, &u, &rest);
        Ok(Solved {
            values: u,
            driven,
            power,
            shown,
        })
    }

    /// Puts the held nodes on their temperatures.
    fn hold(&self, unknowns: &Unknowns, factors: &[f64], u: &mut [f64]) {
        for (node, fixed) in unknowns.checked.fixed.iter().enumerate() {
            if let Some((temperature, condition)) = fixed {
                let start = self.problem.start[node];
                u[node] = start + factors[*condition] * (temperature - start);
            }
        }
    }

    /// Nodal heats with the tied nodes' given to their masters.
    fn gathered(&self, unknowns: &Unknowns, rest: &[f64]) -> Vec<f64> {
        let mut sums = vec![0.0; rest.len()];
        for (node, value) in rest.iter().enumerate() {
            for (master, weight) in unknowns.checked.ties.expand(node) {
                sums[master] += weight * value;
            }
        }
        sums
    }

    /// The power each condition brings in.
    fn power(&self, unknowns: &Unknowns, factors: &[f64], u: &[f64], rest: &[f64]) -> Vec<f64> {
        let mut power: Vec<f64> = self
            .sources
            .iter()
            .zip(factors)
            .map(|(source, factor)| factor * source.iter().map(|(_, heat)| heat).sum::<f64>())
            .collect();
        for face in &self.faces {
            for (shape, area) in &face.points {
                let t = at_point(shape, &face.nodes, u);
                power[face.condition] +=
                    area * self.entering(face.condition, factors[face.condition], t).0;
            }
        }
        for (value, fixed) in self
            .gathered(unknowns, rest)
            .iter()
            .zip(&unknowns.checked.fixed)
        {
            if let Some((_, condition)) = fixed {
                power[*condition] += value;
            }
        }
        power
    }

    /// A step of the second-order method in a stretch that goes on `until`:
    /// `time + step` can come out one rounding past it, where the factors
    /// are the next stretch's already.
    fn second_order(
        &mut self,
        unknowns: &Unknowns,
        time: f64,
        step: f64,
        until: f64,
        start: &[f64],
        driven: &[f64],
    ) -> Result<Trial, FeaError> {
        let g = GAMMA * step;
        let first = self.stage(unknowns, (time + g).min(until), g, start, start, driven)?;
        // The first stage's rate over the rest of the step.
        let onward = |start: &[f64], first: &[f64]| -> Vec<f64> {
            start
                .iter()
                .zip(first)
                .map(|(t, u)| t + (1.0 - GAMMA) / GAMMA * (u - t))
                .collect()
        };
        let base = onward(start, &first.values);
        let second = self.stage(
            unknowns,
            (time + step).min(until),
            g,
            &base,
            &first.values,
            &onward(driven, &first.driven),
        )?;
        let error = unknowns
            .numbering
            .owner
            .iter()
            .map(|&node| {
                let rate = second.values[node] - base[node];
                (rate - (first.values[node] - start[node])).abs()
            })
            .fold(0.0, f64::max);
        let energy = first
            .power
            .iter()
            .zip(&second.power)
            .map(|(a, b)| step * ((1.0 - GAMMA) * a + GAMMA * b))
            .collect();
        Ok(Trial {
            values: second.values,
            driven: second.driven,
            energy,
            first_power: first.shown,
            power: second.shown,
            error,
        })
    }

    /// A step of the backward Euler method in a stretch that goes on
    /// `until`.
    fn first_order(
        &mut self,
        unknowns: &Unknowns,
        time: f64,
        step: f64,
        until: f64,
        start: &[f64],
        driven: &[f64],
    ) -> Result<Trial, FeaError> {
        let end = self.stage(
            unknowns,
            (time + step).min(until),
            step,
            start,
            start,
            driven,
        )?;
        Ok(Trial {
            values: end.values,
            driven: end.driven,
            energy: end.power.iter().map(|p| step * p).collect(),
            first_power: end.shown.clone(),
            power: end.shown,
            error: 0.0,
        })
    }

    /// Moves the heat of the unknowns past the range to the nearest ones
    /// with room; `false` when a body has no room for it.
    fn keep_in_range(&self, unknowns: &Unknowns, values: &mut [f64]) -> bool {
        let owner = &unknowns.numbering.owner;
        let limits = [(1.0, self.high), (-1.0, -self.low)];
        let margin = |limit: f64| RANGE_MARGIN * (1.0 + limit.abs());
        let past = |values: &[f64]| {
            values.iter().any(|t| {
                limits
                    .iter()
                    .any(|(side, limit)| limit.is_finite() && side * t > limit + margin(*limit))
            })
        };
        if !past(values) {
            return true;
        }
        let capacity = &unknowns.capacity;
        let pattern = &unknowns.numbering.pattern;
        let mut seen = vec![usize::MAX; owner.len()];
        for (side, limit) in limits {
            if !limit.is_finite() {
                continue;
            }
            let mut x: Vec<f64> = owner.iter().map(|&node| side * values[node]).collect();
            seen.fill(usize::MAX);
            for equation in 0..x.len() {
                if x[equation] <= limit + margin(limit) || capacity[equation] <= 0.0 {
                    continue;
                }
                let excess = capacity[equation] * (x[equation] - limit);
                // Ring by ring outward until the nodes have the room.
                let mut ring = vec![equation];
                let mut near = Vec::new();
                let mut room = 0.0;
                seen[equation] = equation;
                while room < excess {
                    let mut next = Vec::new();
                    for &a in &ring {
                        for &b in pattern.row_cols(a) {
                            if seen[b] != equation {
                                seen[b] = equation;
                                next.push(b);
                                if capacity[b] > 0.0 && x[b] < limit {
                                    near.push(b);
                                    room += capacity[b] * (limit - x[b]);
                                }
                            }
                        }
                    }
                    if next.is_empty() {
                        return false;
                    }
                    ring = next;
                }
                x[equation] = limit;
                let part = excess / room;
                for b in near {
                    x[b] += part * (limit - x[b]);
                }
            }
            for (node, value) in owner.iter().zip(&x) {
                values[*node] = side * value;
            }
        }
        fill_tied(&unknowns.checked.ties, values);
        self.settle_ties(unknowns, values);
        true
    }

    /// A tied node follows its masters by weights of both signs, so it can
    /// pass the range with all of them inside it: they are drawn towards
    /// their common temperature, their heat kept, until it is inside.
    fn settle_ties(&self, unknowns: &Unknowns, values: &mut [f64]) {
        let ties = &unknowns.checked.ties;
        if !ties.any() {
            return;
        }
        let equations = &unknowns.numbering.equations;
        for _ in 0..20 {
            let mut settled = true;
            for node in 0..values.len() {
                if !ties.is_tied(node) {
                    continue;
                }
                let value: f64 = ties.expand(node).map(|(m, w)| w * values[m]).sum();
                let limit = value.clamp(self.low, self.high);
                if (value - limit).abs() <= RANGE_MARGIN * (1.0 + limit.abs()) {
                    continue;
                }
                let free: Vec<(usize, f64, f64)> = ties
                    .expand(node)
                    .filter_map(|(m, w)| {
                        let equation = equations[m]?;
                        Some((m, w, unknowns.capacity[equation].max(0.0)))
                    })
                    .collect();
                let heat: f64 = free.iter().map(|(_, _, c)| c).sum();
                if heat <= 0.0 {
                    continue;
                }
                let mean = free.iter().map(|(m, _, c)| c * values[*m]).sum::<f64>() / heat;
                let spread: f64 = free.iter().map(|(m, w, _)| w * (values[*m] - mean)).sum();
                // The part of the spread that keeps the node on the limit.
                let part = (limit - (value - spread)) / spread;
                if !(0.0..1.0).contains(&part) {
                    continue;
                }
                for (m, _, _) in &free {
                    values[*m] = mean + part * (values[*m] - mean);
                }
                settled = false;
            }
            fill_tied(ties, values);
            if settled {
                return;
            }
        }
    }

    /// The shortest step worth taking: the time the heat needs through the
    /// distance of two nodes of the smallest element. The mesh shows
    /// nothing faster.
    fn shortest_step(&self, conductivity: &[f64]) -> f64 {
        let thermal = &self.problem.thermal;
        let mesh = &thermal.mesh;
        mesh.elements
            .iter()
            .enumerate()
            .map(|(index, tet)| {
                let distance = element::volume(&mesh.element_points(index)).cbrt();
                let material = thermal.bodies[tet.body].material;
                let rho_c = self.problem.capacity[material].unwrap_or(0.0);
                distance * distance * rho_c / (4.0 * conductivity[tet.body])
            })
            .fold(f64::INFINITY, f64::min)
    }
}

/// The nodes that get heat, with it.
fn given(heat: &[f64]) -> Vec<(usize, f64)> {
    heat.iter()
        .copied()
        .enumerate()
        .filter(|(_, value)| *value != 0.0)
        .collect()
}

/// The range of temperatures the start and the conditions span, infinite on
/// a side a heat flux or a heat generation drives.
fn range(problem: &TransientProblem) -> [f64; 2] {
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    let mut take = |t: f64| {
        low = low.min(t);
        high = high.max(t);
    };
    for t in &problem.start {
        take(*t);
    }
    let (mut heated, mut cooled) = (false, false);
    for (index, condition) in problem.thermal.conditions.iter().enumerate() {
        let (least, most) = problem.table(index).map_or((1.0, 1.0), TimeTable::range);
        if most == 0.0 {
            continue; // off the whole time
        }
        match &condition.kind {
            ThermalKind::Temperature {
                selection,
                temperature,
            } => {
                for node in selection.nodes(&problem.thermal.mesh) {
                    let start = problem.start[node];
                    take(start + least * (temperature - start));
                    take(start + most * (temperature - start));
                }
            }
            ThermalKind::Convection { ambient, .. } | ThermalKind::Radiation { ambient, .. } => {
                take(*ambient);
            }
            ThermalKind::HeatFlux { flux: heat, .. }
            | ThermalKind::HeatGeneration { power: heat, .. } => {
                heated |= *heat > 0.0;
                cooled |= *heat < 0.0;
            }
        }
    }
    [
        if cooled { f64::NEG_INFINITY } else { low },
        if heated { f64::INFINITY } else { high },
    ]
}

/// The times kept: every step at first; past the most, every second one of
/// them goes. The first and the last stay, and the ends of the stretches
/// while they are few.
struct Keeper {
    most: usize,
    stride: usize,
    /// Each kept time's step number, and whether it stays when thinned.
    marks: Vec<(usize, bool)>,
    times: Vec<f64>,
    temperature: Vec<Vec<f64>>,
    heat: Vec<Vec<f64>>,
}

impl Keeper {
    fn new(most: usize) -> Self {
        Self {
            most: most.max(2),
            stride: 1,
            marks: Vec::new(),
            times: Vec::new(),
            temperature: Vec::new(),
            heat: Vec::new(),
        }
    }

    fn push(&mut self, step: usize, stays: bool, time: f64, temperature: &[f64], heat: &[f64]) {
        let stays = stays && 4 * self.marks.iter().filter(|mark| mark.1).count() <= self.most;
        if !step.is_multiple_of(self.stride) && !stays {
            return;
        }
        while self.times.len() >= self.most {
            self.stride *= 2;
            let keep: Vec<bool> = self
                .marks
                .iter()
                .map(|(step, stays)| *stays || step % self.stride == 0)
                .collect();
            retain(&mut self.marks, &keep);
            retain(&mut self.times, &keep);
            retain(&mut self.temperature, &keep);
            retain(&mut self.heat, &keep);
        }
        if !step.is_multiple_of(self.stride) && !stays {
            return;
        }
        self.marks.push((step, stays));
        self.times.push(time);
        self.temperature.push(temperature.to_vec());
        self.heat.push(heat.to_vec());
    }

    /// Ends with the last time solved, kept or not.
    fn finish(&mut self, step: usize, time: f64, temperature: &[f64], heat: &[f64]) {
        if self.marks.last().is_none_or(|mark| mark.0 != step) {
            self.marks.push((step, true));
            self.times.push(time);
            self.temperature.push(temperature.to_vec());
            self.heat.push(heat.to_vec());
        }
    }
}

fn retain<T>(items: &mut Vec<T>, keep: &[bool]) {
    let mut index = 0;
    items.retain(|_| {
        index += 1;
        keep[index - 1]
    });
}

/// How far the solve has come.
struct Progress {
    time: f64,
    values: Vec<f64>,
    /// The warming the sources drove, empty without any.
    driven: Vec<f64>,
    power: Vec<f64>,
    steps: usize,
    first_order_steps: usize,
    step_error: f64,
    step_range: [f64; 2],
    brought: Vec<f64>,
    highest: Extreme,
    lowest: Extreme,
    keeper: Keeper,
}

impl Progress {
    fn new(problem: &TransientProblem, most: usize, driven: usize) -> Self {
        let mut progress = Self {
            time: 0.0,
            values: problem.start.clone(),
            driven: vec![0.0; driven],
            power: Vec::new(),
            steps: 0,
            first_order_steps: 0,
            step_error: 0.0,
            step_range: [f64::INFINITY, 0.0],
            brought: vec![0.0; problem.thermal.conditions.len()],
            highest: Extreme {
                temperature: f64::NEG_INFINITY,
                ..Extreme::default()
            },
            lowest: Extreme {
                temperature: f64::INFINITY,
                ..Extreme::default()
            },
            keeper: Keeper::new(most),
        };
        progress.note();
        progress
    }

    /// The extremes with the values there are now.
    fn note(&mut self) {
        for (node, &temperature) in self.values.iter().enumerate() {
            let here = Extreme {
                temperature,
                time: self.time,
                node,
            };
            if temperature > self.highest.temperature {
                self.highest = here;
            }
            if temperature < self.lowest.temperature {
                self.lowest = here;
            }
        }
    }

    fn accept(&mut self, trial: Trial, time: f64, step: f64, ends: bool) {
        if self.steps == 0 {
            self.keeper
                .push(0, true, 0.0, &self.values, &trial.first_power);
        }
        self.steps += 1;
        self.time = time;
        self.step_range[0] = self.step_range[0].min(step);
        self.step_range[1] = self.step_range[1].max(step);
        for (sum, energy) in self.brought.iter_mut().zip(&trial.energy) {
            *sum += energy;
        }
        self.values = trial.values;
        self.driven = trial.driven;
        self.power = trial.power;
        self.note();
        self.keeper
            .push(self.steps, ends, time, &self.values, &self.power);
    }
}

/// Solves a study over time. A cancelled one gives the steps solved so far
/// ([`TransientResults::completed`] is then false), or
/// [`FeaError::Cancelled`] before the first.
pub fn solve_transient(
    problem: &TransientProblem,
    solver: &SolverSettings,
    control: &Control,
) -> Result<ThermalSolution, FeaError> {
    let thermal = &problem.thermal;
    let mesh = &thermal.mesh;
    let settings = &problem.settings;
    control.report(Stage::Check, 0.0);
    checked_input(problem)?;
    let stretches = stretches(problem);
    // Every stretch is checked before the first is solved; one that holds
    // other places than the one before it has unknowns of its own.
    let first = checked_stretch(problem, &stretches[0])?;
    let mut changes = vec![None];
    for pair in stretches.windows(2) {
        control.check()?;
        let checked = checked_stretch(problem, &pair[1])?;
        changes.push((pair[1].holds != pair[0].holds).then_some(checked));
    }
    control.report(Stage::Check, 1.0);
    let conductivity = first.conductivity.clone();
    let mut run = Run::new(problem, solver, control.quiet(), &first)?;
    let shortest = run.shortest_step(&conductivity);
    let mut unknowns = run.unknowns(0, first)?;
    let most = settings
        .most_kept
        .min((MAX_KEPT_VALUES / mesh.nodes.len().max(1)).max(MIN_KEPT_TIMES));
    let driven = run.consistent.as_ref().map_or(0, |c| c.n);
    let mut progress = Progress::new(problem, most, driven);
    let mut dofs = unknowns.numbering.owner.len();
    let mut longest = settings.end * FIRST_STEP;
    let mut completed = true;
    for (index, (stretch, change)) in stretches.iter().zip(changes).enumerate() {
        let renewed = match change {
            Some(checked) => run.unknowns(index, checked).map(|next| unknowns = next),
            None => Ok(()),
        };
        dofs = dofs.max(unknowns.numbering.owner.len());
        let solved = renewed.and_then(|()| match settings.step {
            Some(step) => fixed_steps(&mut run, &unknowns, stretch, step, &mut progress, control),
            None => automatic_steps(
                &mut run,
                &unknowns,
                stretch,
                shortest,
                &mut longest,
                &mut progress,
                control,
            ),
        });
        match solved {
            Ok(()) => {}
            Err(FeaError::Cancelled) if progress.steps > 0 => {
                completed = false;
                break;
            }
            Err(error) => return Err(error),
        }
    }
    control.report(Stage::Recovery, 0.0);
    let Progress {
        time,
        values,
        driven,
        power,
        steps,
        first_order_steps,
        step_error,
        step_range,
        brought,
        highest,
        lowest,
        mut keeper,
    } = progress;
    keeper.finish(steps, time, &values, &power);
    let mut stored: f64 = run
        .capacity
        .iter()
        .zip(values.iter().zip(&problem.start))
        .map(|(c, (now, start))| c * (now - start))
        .sum();
    if let Some(consistent) = &run.consistent {
        // The heat the lumped capacity missed.
        let mut heat = vec![0.0; driven.len()];
        consistent.mul(&driven, &mut heat);
        let lumped = run.capacity.iter().zip(&driven).map(|(c, s)| c * s);
        stored += heat.iter().sum::<f64>() - lumped.sum::<f64>();
    }
    let named = |heat: &[f64]| -> Vec<ConditionHeat> {
        thermal
            .conditions
            .iter()
            .zip(heat)
            .map(|(condition, heat)| ConditionHeat {
                condition: condition.name.clone(),
                heat: *heat,
            })
            .collect()
    };
    // The steps solved are given also after a cancel, so nothing here stops
    // for it.
    let flux = recover_flux(mesh, &conductivity, &values, &Control::none())?;
    control.report(Stage::Recovery, 1.0);
    Ok(ThermalSolution {
        temperature: values,
        flux,
        heat: named(&power),
        iterations: run.iterations,
        solver_iterations: run.solver_iterations,
        method: run.method,
        dofs,
        memory: run.memory,
        device: run.device.clone(),
        gpu_full: run.gpu_full.clone(),
        transient: Some(TransientResults {
            times: keeper.times,
            temperature: keeper.temperature,
            heat: keeper.heat,
            end: settings.end,
            completed,
            automatic: settings.step.is_none(),
            steps,
            first_order_steps,
            step_error,
            step_range,
            factorisations: run.factorisations,
            highest,
            lowest,
            stored,
            brought: named(&brought),
            conductivity,
        }),
    })
}

/// A stretch in equal steps no longer than `step`.
fn fixed_steps(
    run: &mut Run<'_>,
    unknowns: &Unknowns,
    stretch: &Stretch,
    step: f64,
    progress: &mut Progress,
    control: &Control,
) -> Result<(), FeaError> {
    let span = stretch.to - stretch.from;
    let count = (span / step - 1e-9).ceil().max(1.0) as usize;
    let step = span / count as f64;
    for i in 0..count {
        control.check()?;
        let time = progress.time;
        let Progress { values, driven, .. } = &*progress;
        let mut trial = run.second_order(unknowns, time, step, stretch.to, values, driven)?;
        let tolerance = run.problem.settings.tolerance;
        let error = tolerance * trial.error / run.allowed(&trial.values);
        progress.step_error = progress.step_error.max(error);
        if !run.keep_in_range(unknowns, &mut trial.values) {
            trial = first_order_step(run, unknowns, time, step, stretch.to, progress)?;
        }
        let ends = i + 1 == count;
        let time = if ends {
            stretch.to
        } else {
            stretch.from + span * (i + 1) as f64 / count as f64
        };
        progress.accept(trial, time, step, ends);
        control.report(Stage::Solve, time / run.problem.settings.end);
    }
    Ok(())
}

/// The step taken with the backward Euler method, in a stretch that goes on
/// `until`.
fn first_order_step(
    run: &mut Run<'_>,
    unknowns: &Unknowns,
    time: f64,
    step: f64,
    until: f64,
    progress: &mut Progress,
) -> Result<Trial, FeaError> {
    let Progress { values, driven, .. } = &*progress;
    let mut trial = run.first_order(unknowns, time, step, until, values, driven)?;
    run.keep_in_range(unknowns, &mut trial.values);
    progress.first_order_steps += 1;
    Ok(trial)
}

/// A stretch in steps of the error estimate's choice: the stretch halved as
/// many times as it takes. A step twice as long starts only where it ends
/// on a whole one, so the last ends with the stretch and the factorisation
/// changes seldom. No step is shorter than half of `shortest`, whatever the
/// estimate says; `longest` is the longest first step tried and gives the
/// next stretch's.
fn automatic_steps(
    run: &mut Run<'_>,
    unknowns: &Unknowns,
    stretch: &Stretch,
    shortest: f64,
    longest: &mut f64,
    progress: &mut Progress,
    control: &Control,
) -> Result<(), FeaError> {
    let span = stretch.to - stretch.from;
    let whole = 1_u64 << MAX_LEVEL;
    let level_of = |step: f64| -> u32 {
        let halvings = (span / step).log2().ceil();
        // A saturating cast: a step longer than the stretch halves nothing.
        (halvings.max(0.0) as u32).clamp(MIN_LEVEL, MAX_LEVEL)
    };
    let finest = level_of(shortest);
    let mut level = level_of(*longest).min(finest);
    let mut at = 0_u64;
    while at < whole {
        control.check()?;
        let size = whole >> level;
        let step = span * (size as f64 / whole as f64);
        let time = progress.time;
        let Progress { values, driven, .. } = &*progress;
        let mut trial = run.second_order(unknowns, time, step, stretch.to, values, driven)?;
        let error = trial.error / run.allowed(&trial.values);
        // How much longer the step could be: the estimate goes as its
        // square.
        let grows = 0.9 / error.max(1e-12).sqrt();
        if error > 1.0 && level < finest {
            let halvings = (1.0 / grows).log2().ceil().max(1.0) as u32;
            level = (level + halvings).min(finest);
            continue;
        }
        if !run.keep_in_range(unknowns, &mut trial.values) {
            if level < finest {
                level += 1;
                continue;
            }
            trial = first_order_step(run, unknowns, time, step, stretch.to, progress)?;
        }
        at += size;
        let time = if at == whole {
            stretch.to
        } else {
            stretch.from + span * (at as f64 / whole as f64)
        };
        progress.accept(trial, time, step, at == whole);
        control.report(Stage::Solve, time / run.problem.settings.end);
        *longest = step;
        if grows >= 2.0 && level > MIN_LEVEL && at.is_multiple_of(2 * size) {
            level -= 1;
        }
    }
    Ok(())
}

impl Run<'_> {
    /// The error a step may have: a fraction of the range of the
    /// temperatures the conditions, the start and `values` span.
    fn allowed(&self, values: &[f64]) -> f64 {
        let mut low = self.low;
        let mut high = self.high;
        if !(low.is_finite() && high.is_finite()) {
            let all = values.iter().chain(&self.problem.start);
            let (least, most) = all.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), t| {
                (a.min(*t), b.max(*t))
            });
            low = if low.is_finite() {
                low.min(least)
            } else {
                least
            };
            high = if high.is_finite() {
                high.max(most)
            } else {
                most
            };
        }
        (self.problem.settings.tolerance * (high - low)).max(LEAST_TOLERANCE)
    }
}
