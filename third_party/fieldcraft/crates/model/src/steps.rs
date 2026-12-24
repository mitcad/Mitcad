//! Analysis steps and the step × load/boundary-condition table.
//!
//! Steps run in order. Each step lists the boundary conditions and loads active in it, by name;
//! nothing carries over from one step to the next unless it is listed again, so the table a user
//! sees is the whole truth (no propagation, no hidden modified or inactive states). The state
//! before the first step is the unloaded, unconstrained model; a boundary condition active in
//! every step can be written at model level by formats that have one.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::fluid_regions::MAX_FV_PROBES;
use crate::fluid_zones::curve_value;
use crate::{Error, Friction, Model, Result, check_name, context, finite, nonnegative, positive, require};

/// Most steps in a model.
pub const MAX_STEPS: usize = 1000;

/// Most modes a frequency step extracts.
pub const MAX_MODES: u32 = 100_000;

/// The highest frequency a frequency or cavity step may name: below f64::MAX^¼ / (2π) (about
/// 1.8e76 Hz), so (2π f)² stays below the square root of the largest f64, and k₀² = (2π f / c₀)²
/// further still; a shift of that size times a matrix entry of the same range is finite.
pub const MAX_HZ: f64 = 1e76;

/// Most time increments an explicit dynamic step may ask for.
pub const MAX_INCREMENTS: u64 = 1_000_000_000;

/// Most field frames an explicit dynamic step writes (end time over output interval).
pub const MAX_FRAMES: f64 = 10_000.0;

/// Most history samples an explicit dynamic step records (end time over history interval).
pub const MAX_HISTORY_SAMPLES: f64 = 1_000_000.0; // unit-factors: a count of samples

/// Most initial velocities or rigid walls an explicit dynamic step lists.
pub const MAX_STEP_ITEMS: usize = 10_000;

/// Most time steps a fluid step asks for (the solver caps a run lower by default).
pub const MAX_FLUID_STEPS: u64 = 1_000_000_000;

/// Most output frames a fluid step writes.
pub const MAX_FLUID_FRAMES: u32 = 1000;

fn one_point() -> u32 {
    1
}

/// The most frequencies a driven step's sweep takes: each is a factorization of the model.
pub const MAX_DRIVEN_POINTS: u32 = 10_000;

fn second_order() -> u8 {
    2
}

fn default_frames() -> u32 {
    10
}

/// A finite-volume flow step (`Procedure::FluidFv`): the fluid region `domain` from rest (or its initial velocity)
/// to `end_time` (s). Left out, the time step is the largest stable one, the start-up ramp nine acoustic periods of
/// the region and the force-coefficient reference derived from the region.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FluidFv {
    pub domain: String,
    pub end_time: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_step: Option<f64>,
    /// Fields kept, evenly from `frames_from` (default 0) to the end.
    #[serde(default = "default_frames")]
    pub frames: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames_from: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramp: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<ForceReference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub probes: Vec<[f64; 3]>,
    /// The saved vorticity contour range: its symmetric bound, ±this multiple of U/D (the reference's speed over its
    /// length), so it follows unit and size changes. None is the automatic range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vorticity_range: Option<f64>,
}

/// What force coefficients are taken against: C = F / (½ ρ U² L D).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForceReference {
    pub speed: f64,
    pub length: f64,
    pub depth: f64,
}

impl FluidFv {
    pub fn validate(&self) -> Result<()> {
        positive("end time", self.end_time)?;
        if let Some(dt) = self.time_step {
            positive("time step", dt)?;
        }
        if let Some(r) = self.ramp {
            positive("the start-up ramp", r)?;
        }
        if !(1..=MAX_FLUID_FRAMES).contains(&self.frames) {
            return Err(Error::Invalid(format!("a finite-volume step writes 1 to {MAX_FLUID_FRAMES} frames, got {}", self.frames)));
        }
        if let Some(t) = self.frames_from {
            let from = nonnegative("the first frame time", t)?;
            if from >= self.end_time {
                return Err(Error::Invalid(format!("the first frame time {from} must be before the end time {}", self.end_time)));
            }
        }
        if let Some(r) = self.reference {
            positive("the reference speed", r.speed)?;
            positive("the reference length", r.length)?;
            positive("the reference depth", r.depth)?;
        }
        if self.probes.len() > MAX_FV_PROBES {
            return Err(Error::Limit(format!("a finite-volume step samples at most {MAX_FV_PROBES} probes, got {}", self.probes.len())));
        }
        for p in &self.probes {
            for c in p {
                finite("a probe coordinate", *c)?;
            }
        }
        if let Some(v) = self.vorticity_range {
            positive("the saved vorticity range", v)?;
        }
        Ok(())
    }
}

/// What a step solves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Procedure {
    /// Linear static equilibrium under the active loads and boundary conditions.
    Static {},
    /// Natural frequencies and mode shapes: the lowest `modes` modes, optionally only those
    /// between `min_hz` and `max_hz` (cycles per time unit of the unit system).
    Frequency {
        modes: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_hz: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_hz: Option<f64>,
    },
    /// Linear buckling: the load factors λ at which the step's loads (and prescribed motions),
    /// applied as a linear preload, make K + λ K_σ singular, and their mode shapes; the lowest
    /// `modes` positive ones, or those nearest above `shift` when one is given.
    Buckle {
        modes: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shift: Option<f64>,
    },
    /// Transient dynamics by explicit time integration up to `end_time`.
    ExplicitDynamic(ExplicitDynamic),
    /// Linear transient dynamics by implicit time integration (Newmark's average acceleration,
    /// or the HHT-α method) in constant increments up to `end_time` ([`ImplicitDynamic`]).
    ImplicitDynamic(ImplicitDynamic),
    /// Time-dependent incompressible flow in a fluid domain, from rest (or the domain's initial
    /// velocity) to `end_time`, or for `steps` time steps of `time_step` (exactly one of the two
    /// lengths). The solver picks the time step when `time_step` is left out. `frames` velocity
    /// and pressure fields are written, evenly spaced, after the initial one; forces on every
    /// wall are recorded throughout. `collision` picks the lattice Boltzmann collision operator
    /// ([`Collision`], two relaxation times by default); `magic` is the two-relaxation-time
    /// parameter Λ (default 3/16, which puts bounce-back walls exactly halfway between cells);
    /// `sigma` is the hybrid recursive regularised collision's σ ([`HrrSigma`], 0.99 by default,
    /// used only with `collision: "hrr"`). With `steady`, the run stops on its own once the flow stops changing ([`Steady`]); its
    /// length is then the most it may run. `turbulence` adds a subgrid eddy viscosity
    /// ([`Turbulence`]; none by default). `walls` is how the links into obstacles bounce back
    /// ([`WallTreatment`], halfway by default). `inlet_ramp` raises the velocity faces from the initial field over that time
    /// (none by default). `trace_bulk_one` relaxes the hybrid collision's density mode at the bulk rate 1
    /// (off by default; `collision: "hrr"` only).
    Fluid {
        domain: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end_time: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        steps: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        time_step: Option<f64>,
        #[serde(default = "default_frames")]
        frames: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        magic: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sigma: Option<HrrSigma>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        collision: Option<Collision>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turbulence: Option<Turbulence>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        steady: Option<Steady>,
        #[serde(default, skip_serializing_if = "WallTreatment::is_halfway")]
        walls: WallTreatment,
        /// The time over which every velocity face of the domain rises from the initial field to its velocity, as
        /// ½ (1 − cos(π t / T)); none: the faces hold their velocities from the first step.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        inlet_ramp: Option<f64>,
        /// The hybrid collision's trace relaxation (`collision: "hrr"` only; off by default): the non-equilibrium density mode relaxed
        /// at the bulk rate ω_b = 1 in every cell. See docs/manual/fluid/collision.md, "Trace relaxation".
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        trace_bulk_one: bool,
    },
    /// Heat conduction: the steady temperature field, or its history over time when `transient`
    /// is given. Temperature boundary conditions and heat loads (flux, convection, sources)
    /// act; mechanical ones are ignored.
    HeatTransfer {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transient: Option<Transient>,
    },
    /// The resonant modes of an electromagnetic cavity: the lowest `modes` frequencies at which
    /// curl (1/μᵣ) curl E = k₀² εᵣ E has a field that vanishes tangentially on the perfect
    /// conductors (k₀ = 2π f / c₀), optionally only those between `min_hz` and `max_hz`, on
    /// Nédélec edge elements of `order` 1 or 2 (docs/rfc/0001-electromagnetics.md §3.3). The
    /// elements are tetrahedra; every material in use has electromagnetic properties.
    Cavity {
        modes: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_hz: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_hz: Option<f64>,
        #[serde(default = "second_order")]
        order: u8,
    },
    /// The electromagnetic response to the modes its waveguide ports send in, or to its sources
    /// (dipole and plane wave loads): at `points` frequencies spaced evenly from `start_hz` to
    /// `stop_hz`, the field with curl (1/μᵣ) curl E − k₀² εᵣ E = −jωμ₀ J inside, on Nédélec edge
    /// elements of `order` 1 or 2. With ports, each is driven in turn with the others matched,
    /// and the step gives their S-matrix (docs/rfc/0001-phase3-driven.md); with sources, the
    /// field radiates or scatters into open space through absorbing boundaries and matched layers
    /// (docs/rfc/0001-phase4-open.md). The elements are tetrahedra; every material in use has
    /// electromagnetic properties.
    Driven {
        start_hz: f64,
        stop_hz: f64,
        #[serde(default = "one_point")]
        points: u32,
        #[serde(default = "second_order")]
        order: u8,
    },
    /// Steady heat conduction and the static equilibrium of the thermal strains it causes,
    /// together: every boundary condition and load of the step acts.
    CoupledTemperatureDisplacement {},
    /// Static equilibrium followed in load increments with Newton–Raphson iterations: large
    /// displacements, rotations and strains (`nonlinear_geometry`), hyperelastic and plastic
    /// materials and follower pressure. Loads and prescribed displacements are the step's load
    /// factor times their values: a ramp from 0 to 1, or the step's load path.
    NonlinearStatic(NonlinearStatic),
    /// The steady-state response to loads that vary harmonically in time, at each frequency of a
    /// sweep ([`Harmonic`]), solved directly: (K(1 + iη) + iω(αM + βK + C) − ω²M) U = F.
    Harmonic(Harmonic),
    /// Linear 2D magnetostatics of a machine or actuator cross-section: nodal \(A_z\) on plane
    /// elements, coil current density and piecewise-constant magnetization, \(\mathbf{B}=\nabla\times\mathbf{A}\),
    /// force and torque by Maxwell stress (docs/rfc/0004-magnetostatics.md). Every material in use
    /// has electromagnetic properties; the far field is a prescribed magnetic potential.
    Magnetostatic {},
    /// A finite-volume flow step of a fluid region ([`FluidFv`]): velocity, pressure and wall forces, always.
    FluidFv(FluidFv),
}

/// Most frequencies a harmonic step's sweep takes: each is a factorization of the model.
pub const MAX_HARMONIC_POINTS: u32 = 10_000;

/// Most loads a harmonic step gives a phase of their own.
pub const MAX_PHASES: usize = 1000;

/// How the frequencies of a harmonic sweep are spaced from its start to its stop.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spacing {
    /// Evenly in frequency (the default).
    #[default]
    Linear,
    /// Evenly in the logarithm of the frequency: a constant ratio from one to the next.
    Log,
}

impl Spacing {
    pub fn is_linear(&self) -> bool {
        *self == Spacing::Linear
    }
}

/// The phase of one load of a harmonic step: the load acts as F cos(ωt + φ), φ in radians (the
/// model's angle unit); a load without one acts at phase 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadPhase {
    pub load: String,
    pub phase: f64,
}

/// A steady-state harmonic step: every load of the step acts as F cos(ωt + φ) (φ its phase, 0
/// unless `phases` gives one) at each of `points` frequencies from `start_hz` to `stop_hz`
/// (cycles per time unit), spaced by `spacing`; the response u(t) = Re(U e^{iωt}) is found at
/// each, with the step's damping and the model's dashpots. The boundary conditions hold their
/// degrees of freedom at zero (a prescribed motion, base excitation, is not supported yet).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Harmonic {
    pub start_hz: f64,
    pub stop_hz: f64,
    #[serde(default = "one_point")]
    pub points: u32,
    #[serde(default, skip_serializing_if = "Spacing::is_linear")]
    pub spacing: Spacing,
    #[serde(default, skip_serializing_if = "Damping::is_undamped")]
    pub damping: Damping,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<LoadPhase>,
}

impl Harmonic {
    /// An undamped sweep of `points` frequencies, evenly spaced, with every load at phase 0.
    pub fn new(start_hz: f64, stop_hz: f64, points: u32) -> Harmonic {
        Harmonic { start_hz, stop_hz, points, spacing: Spacing::Linear, damping: Damping::default(), phases: Vec::new() }
    }

    pub fn validate(&self) -> Result<()> {
        for f in [self.start_hz, self.stop_hz] {
            if !(finite("frequency", f)? > 0.0 && f <= MAX_HZ) {
                return Err(Error::Invalid(format!("a harmonic step's frequencies are above 0 and at most {MAX_HZ:e} Hz, got {f}")));
            }
        }
        if !(1..=MAX_HARMONIC_POINTS).contains(&self.points) {
            return Err(Error::Invalid(format!("a harmonic step takes 1 to {MAX_HARMONIC_POINTS} frequencies, got {}", self.points)));
        }
        let (start, stop, points) = (self.start_hz, self.stop_hz, self.points);
        if start > stop {
            return Err(Error::Invalid(format!("the frequency sweep {start}..{stop} is reversed: its start is above its stop")));
        }
        if points == 1 && start < stop {
            return Err(Error::Invalid(format!("the frequency sweep {start}..{stop} needs at least 2 points, got 1")));
        }
        if points > 1 && start == stop {
            return Err(Error::Invalid(format!("the frequency sweep {start}..{stop} is one frequency: give it 1 point, not {points}")));
        }
        self.damping.validate()?;
        if self.phases.len() > MAX_PHASES {
            return Err(Error::Limit(format!("a harmonic step gives at most {MAX_PHASES} loads a phase, got {}", self.phases.len())));
        }
        for (i, p) in self.phases.iter().enumerate() {
            finite("phase", p.phase).map_err(|e| context("the phase of load", &p.load, e))?;
            if self.phases.iter().take(i).any(|q| q.load == p.load) {
                return Err(Error::Invalid(format!("load `{}` is given a phase twice", p.load)));
            }
        }
        Ok(())
    }

    /// The sweep's frequencies (cycles per time unit), from the start to the stop (the stop
    /// exactly), evenly spaced or, with [`Spacing::Log`], in a constant ratio.
    pub fn frequencies(&self) -> Vec<f64> {
        let n = self.points.max(1);
        let last = f64::from(n - 1);
        let linear = |k| self.start_hz + (self.stop_hz - self.start_hz) * (f64::from(k) / last);
        match self.spacing {
            Spacing::Linear => (0..n)
                .map(|k| {
                    if k == 0 {
                        self.start_hz
                    } else if k + 1 == n {
                        self.stop_hz
                    } else {
                        linear(k)
                    }
                })
                .collect(),
            Spacing::Log => {
                let (lo, hi) = (libm::log(self.start_hz), libm::log(self.stop_hz));
                (0..n)
                    .map(|k| {
                        if k == 0 {
                            self.start_hz
                        } else if k + 1 == n {
                            self.stop_hz
                        } else {
                            libm::exp(lo + (hi - lo) * (f64::from(k) / last))
                        }
                    })
                    .collect()
            }
        }
    }

    /// The phase of load `name` in radians (0 when the step gives it none).
    pub fn phase(&self, name: &str) -> f64 {
        self.phases.iter().find(|p| p.load == name).map_or(0.0, |p| p.phase)
    }
}

/// The collision operator of a lattice Boltzmann fluid step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Collision {
    /// Two relaxation times: the symmetric and antisymmetric parts of each pair of opposite
    /// populations relax separately (the default).
    #[default]
    Trt,
    /// Recursive regularised: before relaxing, the non-equilibrium part is rebuilt from the
    /// momentum flux alone (and the third-order moments it implies), which removes the
    /// non-hydrodynamic modes that make the two-relaxation-time scheme unstable as τ approaches ½.
    Regularized,
    /// Multiple relaxation times: the populations' 19 orthogonal moments each relax at their own
    /// rate (d'Humières et al. 2002, with Malaspinas and Sagaut's rates for large-eddy
    /// simulation).
    Mrt,
    /// Hybrid recursive regularised (Jacob, Malaspinas and Sagaut 2018): the recursive
    /// regularised collision with its non-equilibrium momentum flux blended, with the weight
    /// σ ([`HrrSigma`]), with the flux the strain rate of finite differences of the velocity
    /// gives; 1 − σ adds a small hyperviscosity that damps the shortest waves.
    Hrr,
}

impl Collision {
    /// `trt`, `regularized`, `mrt` or `hrr`, as written in the model.
    pub fn name(self) -> &'static str {
        match self {
            Collision::Trt => "trt",
            Collision::Regularized => "regularized",
            Collision::Mrt => "mrt",
            Collision::Hrr => "hrr",
        }
    }

    /// Whether the collision rebuilds the populations from their moments (`regularized` and
    /// `hrr`): open boundaries and stability limits treat the two alike.
    pub fn is_regularized(self) -> bool {
        matches!(self, Collision::Regularized | Collision::Hrr)
    }
}

/// How a lattice Boltzmann fluid step bounces its populations back at the obstacles' walls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallTreatment {
    /// Every wall halfway between a fluid cell and a solid one: a curved obstacle is a staircase
    /// of cell faces (the default).
    #[default]
    Halfway,
    /// Each link into an obstacle bounces back where the obstacle's surface crosses it, by
    /// Bouzidi, Firdaouss and Lallemand's linear interpolation (Phys. Fluids 13:3452, 2001):
    /// curved walls second order in position. The box's own walls stay halfway (they lie
    /// halfway), and heat keeps its halfway walls.
    Interpolated,
    /// [`WallTreatment::Interpolated`] with the quadratic form of the same scheme: the
    /// characteristic is read from three nodes in line (the quadratic interpolation of Bouzidi et al. 2001,
    /// checked here against continuity at q = ½ and a parabola) where the flow has them, from two elsewhere. The measured
    /// flow rates of a channel turned against the grid are in
    /// `docs/manual/fluid/boundary-conditions.md`. Walls at rest only: a
    /// link on a moving wall keeps the linear form.
    InterpolatedQuadratic,
}

impl WallTreatment {
    /// `halfway`, `interpolated` or `interpolated_quadratic`, as written in the model.
    pub fn name(self) -> &'static str {
        match self {
            WallTreatment::Halfway => "halfway",
            WallTreatment::Interpolated => "interpolated",
            WallTreatment::InterpolatedQuadratic => "interpolated_quadratic",
        }
    }

    /// Whether links into obstacles bounce back where the surface crosses them, in either form.
    pub fn is_interpolated(self) -> bool {
        matches!(self, WallTreatment::Interpolated | WallTreatment::InterpolatedQuadratic)
    }

    pub fn is_halfway(&self) -> bool {
        *self == WallTreatment::Halfway
    }
}

/// The hybrid recursive regularised collision's σ when none is given.
pub const DEFAULT_HRR_SIGMA: f64 = 0.99;

/// The weight σ of the hybrid recursive regularised collision ([`Collision::Hrr`]): the share
/// of the populations' own non-equilibrium flux in the rebuilt one, the rest coming from the
/// finite-difference strain rate. Written as a number (above 0, at most 1) or as `"dynamic"`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HrrSigma {
    /// A fixed σ, above 0 and at most 1 (1 is the recursive regularised collision).
    Value(f64),
    /// σ per cell and step from the local eddy viscosity of the step's subgrid model
    /// ([`Turbulence`], which the solver requires with it), so that the blend's hyperviscous
    /// dissipation equals the model's (Jacob et al. 2018, eqs. 48–50).
    Dynamic,
}

impl HrrSigma {
    /// The word written for [`HrrSigma::Dynamic`].
    pub const DYNAMIC: &'static str = "dynamic";

    /// The fixed σ of `sigma`: its value, or [`DEFAULT_HRR_SIGMA`] when it is not given or
    /// dynamic.
    pub fn fixed(sigma: Option<HrrSigma>) -> f64 {
        match sigma {
            Some(HrrSigma::Value(v)) => v,
            _ => DEFAULT_HRR_SIGMA,
        }
    }

    /// Checks a fixed σ: finite, above 0, at most 1.
    pub fn validate(self) -> Result<()> {
        match self {
            HrrSigma::Dynamic => Ok(()),
            HrrSigma::Value(0.0) => Err(Error::Invalid(
                "the hybrid collision's σ (`sigma`) cannot be 0: σ = 0 would drop the populations' stress entirely, and its hyperviscosity (1 − σ)/σ diverges"
                    .into(),
            )),
            HrrSigma::Value(s) if s.is_finite() && s > 0.0 && s <= 1.0 => Ok(()),
            HrrSigma::Value(s) => Err(Error::Invalid(format!("the hybrid collision's σ (`sigma`) must be above 0 and at most 1, got {s}"))),
        }
    }
}

impl Serialize for HrrSigma {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match *self {
            HrrSigma::Value(v) => s.serialize_f64(v),
            HrrSigma::Dynamic => s.serialize_str(Self::DYNAMIC),
        }
    }
}

impl<'de> Deserialize<'de> for HrrSigma {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Value(f64),
            Word(String),
        }
        match Repr::deserialize(d)? {
            Repr::Value(v) => Ok(HrrSigma::Value(v)),
            Repr::Word(w) if w == Self::DYNAMIC => Ok(HrrSigma::Dynamic),
            Repr::Word(w) => {
                Err(serde::de::Error::custom(format!("`sigma` is a number or \"dynamic\", got \"{}\"", w.chars().take(32).collect::<String>())))
            }
        }
    }
}

/// A fluid step's turbulence model. Unknown fields are refused (a `van_driest` given to
/// Vreman's model, which has none, is an error rather than silently ignored).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Turbulence {
    /// Smagorinsky's subgrid eddy viscosity ν_t = (C Δx)² |S|, with `constant` C (0.1 to 0.2 is
    /// usual; 0.17 is Lilly's for isotropic turbulence) and |S| = √(2 S:S) the local strain
    /// rate. With heat, the turbulent diffusivity α_t = ν_t / Pr_t adds to the fluid's, with
    /// `prandtl` the turbulent Prandtl number Pr_t (0.85 to 0.9 is usual; default 0.9).
    /// `van_driest` damps the length scale near walls, C Δx (1 − exp(−y⁺/A⁺)), with A⁺ its
    /// value (26 is Van Driest's); none by default. `wall_model` gives the fluid cells next to
    /// no-slip walls the wall stress of a law of the wall ([`WallModel`]), for grids whose first
    /// cell lies above the viscous sublayer; none by default.
    Smagorinsky {
        constant: f64,
        #[serde(default = "default_turbulent_prandtl")]
        prandtl: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        van_driest: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wall_model: Option<WallModel>,
    },
    /// Vreman's subgrid eddy viscosity (A. W. Vreman, Phys. Fluids 16:3670, 2004,
    /// doi:10.1063/1.1785131): ν_t = c √(B_β / α:α) from the velocity gradient α, with
    /// c = 2.5 C_s² and `constant` the Smagorinsky-equivalent C_s (0.17 gives Vreman's c = 0.07;
    /// Jacob et al. 2018 use 0.18). It vanishes wherever the gradient has rank one, as in laminar
    /// shear and at a no-slip wall, so it needs no wall damping. `prandtl` and `wall_model` as for
    /// Smagorinsky's model.
    Vreman {
        constant: f64,
        #[serde(default = "default_turbulent_prandtl")]
        prandtl: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wall_model: Option<WallModel>,
    },
    /// The Spalart–Allmaras one-equation model (P. R. Spalart, S. R. Allmaras, La Recherche
    /// Aérospatiale 1994(1):5–21), in the negative form of Allmaras, Johnson and Spalart (ICCFD7,
    /// 2012): a Reynolds-averaged eddy viscosity ν_t = ν̃ f_v1 from a transported ν̃. It replaces
    /// a subgrid model, never adds to one. `inflow_ratio` is ν̃/ν at inflows and in the initial
    /// field (3 by default, as NASA's Turbulence Modeling Resource recommends).
    /// `prandtl` and `wall_model` as for Smagorinsky's model.
    SpalartAllmaras {
        #[serde(default = "default_turbulent_prandtl")]
        prandtl: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wall_model: Option<WallModel>,
        #[serde(default = "default_sa_inflow_ratio")]
        inflow_ratio: f64,
    },
}

impl Turbulence {
    /// `smagorinsky`, `vreman` or `spalart_allmaras`, as written in the model.
    pub fn name(self) -> &'static str {
        match self {
            Turbulence::Smagorinsky { .. } => "smagorinsky",
            Turbulence::Vreman { .. } => "vreman",
            Turbulence::SpalartAllmaras { .. } => "spalart_allmaras",
        }
    }

    /// A subgrid model's constant (Smagorinsky's C, or Vreman's Smagorinsky-equivalent C_s);
    /// none for the Spalart–Allmaras model.
    pub fn constant(self) -> Option<f64> {
        match self {
            Turbulence::Smagorinsky { constant, .. } | Turbulence::Vreman { constant, .. } => Some(constant),
            Turbulence::SpalartAllmaras { .. } => None,
        }
    }

    /// The turbulent Prandtl number of the heat diffusivity ν_t / Pr_t.
    pub fn prandtl(self) -> f64 {
        match self {
            Turbulence::Smagorinsky { prandtl, .. } | Turbulence::Vreman { prandtl, .. } | Turbulence::SpalartAllmaras { prandtl, .. } => prandtl,
        }
    }

    /// Van Driest's damping constant A⁺ (Smagorinsky's model only).
    pub fn van_driest(self) -> Option<f64> {
        match self {
            Turbulence::Smagorinsky { van_driest, .. } => van_driest,
            Turbulence::Vreman { .. } | Turbulence::SpalartAllmaras { .. } => None,
        }
    }

    /// The wall model of the fluid cells next to no-slip walls.
    pub fn wall_model(self) -> Option<WallModel> {
        match self {
            Turbulence::Smagorinsky { wall_model, .. } | Turbulence::Vreman { wall_model, .. } | Turbulence::SpalartAllmaras { wall_model, .. } => {
                wall_model
            }
        }
    }
}

/// A wall model of a large-eddy simulation: the wall stress of a fluid cell next to a no-slip
/// wall from its velocity parallel to the wall and its distance from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallModel {
    /// Malaspinas and Sagaut's lattice Boltzmann wall model with Musker's profile of the
    /// boundary layer (the viscous sublayer, the buffer layer and the log law in one formula).
    Musker,
    /// Han, Ooka and Kikumoto's wall-function bounce, on-node, as their eq. 14 states it: the
    /// outermost cell layer at a plane no-slip box face at rest is the wall (boundary nodes, the
    /// wall plane through their centres); instead of colliding, each bounces its populations
    /// back and sends into the fluid the specular images of its incoming diagonals, less the
    /// stress Spalding's law (κ 0.41, B 5.5) gives at the interior node one cell above it
    /// (M. Han, R. Ooka, H. Kikumoto, *A wall function approach in lattice Boltzmann method:
    /// algorithm and validation using turbulent channel flow*, Fluid Dyn. Res. 53:045506, 2021,
    /// doi:10.1088/1873-7005/ac1782).
    SpaldingBounce,
    /// Han, Ooka and Kikumoto's on-node wall ([`WallModel::SpaldingBounce`]) with the wall law of
    /// the Spalart–Allmaras model itself in place of Spalding's: the stress is the one of the mean
    /// velocity the model produces in a layer of constant total stress, u⁺(y⁺) = ∫ dy⁺ / (1 + κ y⁺
    /// f_v1(κ y⁺)) with the model's κ 0.41 and c_v1 7.1, and the first interior node's ν̃ is
    /// κ u_τ y, the model's exact solution there (P. R. Spalart, S. R. Allmaras, *A one-equation
    /// turbulence model for aerodynamic flows*, AIAA-92-0439, 1992, eqs. 7–9 and the section "Near-wall
    /// region, finite Reynolds number"; La Recherche Aérospatiale 1994(1):5–21). Only
    /// with `spalart_allmaras` turbulence; where it runs is `spalding_bounce`'s.
    SpalartAllmarasBounce,
    /// [`WallModel::SpaldingBounce`]'s wall with Spalding's law read at the node four cells from the wall instead
    /// of the first, and Malaspinas and Sagaut's mixing-length eddy viscosity (J. Comput. Phys. 275:25–40, 2014,
    /// eqs. 57–58, κ 0.384, A⁺ 26) in place of the subgrid model on the three rows below it. Reading the law
    /// away from the first cells follows Kawai & Larsson (Phys. Fluids 24:015105, 2012, §III.B), who ask
    /// for a sample away from the wall's first cells (§III) and a matching height of about 0.1δ (§III.B). Four cells
    /// is our choice for the first; it satisfies the second only from about 40 cells per δ (0.25δ, 0.167δ and 0.125δ
    /// at 16, 24 and 32).
    SpaldingBounceMatched,
    /// Our halfway variant of a wall-function bounce, not Han, Ooka and Kikumoto's scheme: a
    /// plane no-slip box face at rest lies halfway along the links and reflects its populations
    /// specularly (no drag of its own), and after streaming each wall cell gives the face the
    /// stress Spalding's law takes from its own velocity at half a cell, exactly, taken off its
    /// two inward diagonal populations per tangential axis. The idea of carrying the stress on
    /// those diagonals is from M. Han, R. Ooka, H. Kikumoto, *A wall function approach in
    /// lattice Boltzmann method: algorithm and validation using turbulent channel flow*, Fluid
    /// Dyn. Res. 53:045506, 2021 (doi:10.1088/1873-7005/ac1782), whose own scheme is on-node.
    SpaldingBounceHalfway,
}

impl WallModel {
    /// Whether it is Han, Ooka and Kikumoto's on-node wall (with either law).
    pub fn is_on_node(self) -> bool {
        matches!(self, WallModel::SpaldingBounce | WallModel::SpaldingBounceMatched | WallModel::SpalartAllmarasBounce)
    }
}

fn default_turbulent_prandtl() -> f64 {
    0.9
}

fn default_sa_inflow_ratio() -> f64 {
    3.0
}

/// Most quantities a steady-state rule monitors besides the residual.
pub const MAX_FLOW_MONITORS: usize = 100;

/// Most faces one monitored quantity sums over.
pub const MAX_MONITOR_FACES: usize = 1000;

/// The relative change per window below which a flow is steady, when none is given.
const STEADY_TOLERANCE: f64 = 1e-3; // unit-factors: a relative change

fn default_steady_tolerance() -> f64 {
    STEADY_TOLERANCE
}

/// The stop rule of a fluid step run to steady state.
///
/// The run samples its monitored quantities 8 times per `window` of flow time: the velocity
/// field (and the temperature field when the flow carries heat) and every quantity of
/// `monitors`. `tolerance` is the relative change per window: the spread (largest minus smallest
/// sample) of each quantity over the window, relative to the largest magnitude it has had. The
/// run stops as steady after two consecutive full windows, ending at or after `min_time`, with
/// every relative change below `tolerance`; when `divergence` is given, a relative change above
/// it after `min_time` stops the run as diverged. Otherwise it runs the step's full length.
///
/// A turbulent flow never stops fluctuating, so its fields never settle within a tolerance. With
/// `averaging`, each quantity's running mean from `averaging.start` on is what must settle
/// instead: its spread over a window, relative to the largest mean it has had, below `tolerance`
/// for two consecutive windows that both begin at or after the start. The report then gives each
/// quantity's mean, its fluctuation (the root mean square about the mean) and its extremes over
/// the averaging period.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Steady {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub monitors: Vec<FlowMonitor>,
    #[serde(default = "default_steady_tolerance")]
    pub tolerance: f64,
    /// Flow time the change is measured over (default: a twentieth of the step's length).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_time: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub divergence: Option<f64>,
    /// Stop on running means instead of the instantaneous values (a turbulent flow).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub averaging: Option<Averaging>,
}

/// How a statistically steady run averages ([`Steady::averaging`]).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Averaging {
    /// Flow time discarded as start-up before the running means begin.
    pub start: f64,
}

impl Steady {
    pub fn validate(&self) -> Result<()> {
        if !(self.tolerance > 0.0 && self.tolerance < 1.0) {
            return Err(Error::Invalid(format!("the steady-state tolerance is a relative change above 0 and below 1, got {}", self.tolerance)));
        }
        if let Some(w) = self.window {
            positive("steady-state window", w)?;
        }
        if let Some(t) = self.min_time
            && !(t >= 0.0 && t.is_finite())
        {
            return Err(Error::Invalid(format!("the steady-state minimum time is not negative, got {t}")));
        }
        if let Some(d) = self.divergence
            && !(d > self.tolerance && d.is_finite())
        {
            return Err(Error::Invalid(format!("the divergence limit is a relative change above the tolerance, got {d}")));
        }
        if let Some(a) = self.averaging
            && !(a.start >= 0.0 && a.start.is_finite())
        {
            return Err(Error::Invalid(format!("the averaging start is a flow time, not negative, got {}", a.start)));
        }
        if self.monitors.len() > MAX_FLOW_MONITORS {
            return Err(Error::Invalid(format!("a steady-state rule monitors at most {MAX_FLOW_MONITORS} quantities, got {}", self.monitors.len())));
        }
        for m in &self.monitors {
            if let FlowMonitor::Force { faces } | FlowMonitor::Heat { faces } = m
                && !(1..=MAX_MONITOR_FACES).contains(&faces.len())
            {
                return Err(Error::Invalid(format!("a monitored force or heat sums 1 to {MAX_MONITOR_FACES} faces, got {}", faces.len())));
            }
        }
        Ok(())
    }
}

/// A quantity a steady-state rule monitors besides the residual.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum FlowMonitor {
    /// The mass flow out through a box face.
    MassFlow { face: crate::BoxFace },
    /// The total force of the fluid on walls (box faces or obstacle faces).
    Force { faces: Vec<crate::FluidBoundary> },
    /// The total heat the fluid gives walls.
    Heat { faces: Vec<crate::FluidBoundary> },
    /// The mean temperature of the fluid.
    MeanTemperature {},
}

impl FlowMonitor {
    /// A short label for reports: `mass_flow x_max`, `force x_min, Body1/F3`, `mean_temperature`.
    pub fn label(&self) -> String {
        let faces = |faces: &[crate::FluidBoundary]| {
            faces
                .iter()
                .map(|f| match f {
                    crate::FluidBoundary::Box(b) => b.name().to_string(),
                    crate::FluidBoundary::Surface(r) => format!("{}/{}", r.body, r.entity.name().unwrap_or_default()),
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self {
            FlowMonitor::MassFlow { face } => format!("mass_flow {}", face.name()),
            FlowMonitor::Force { faces: f } => format!("force {}", faces(f)),
            FlowMonitor::Heat { faces: f } => format!("heat {}", faces(f)),
            FlowMonitor::MeanTemperature {} => "mean_temperature".into(),
        }
    }
}

/// Most load increments a nonlinear static step may take.
pub const MAX_NONLINEAR_INCREMENTS: u32 = 100_000;

/// Most Newton iterations a nonlinear static step may take in one increment.
pub const MAX_NONLINEAR_ITERATIONS: u32 = 1000;

/// The settings of a nonlinear static step.
///
/// The step's load factor λ runs from 0 to 1: every load is λ times its value and every
/// prescribed displacement λ times its value (a linear ramp). Increments are fractions of the
/// step: the first is `initial_increment`; an increment that converges quickly lets the next
/// grow (up to `max_increment`), one that diverges, fails to converge in `max_iterations` or
/// inverts an element is retried with a quarter of its size, and the step fails, naming the
/// load factor and the reason, when an increment would fall below `min_increment` or the step
/// has taken `max_increments` increments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NonlinearStatic {
    /// Large displacements, rotations and strains (total Lagrangian elements, follower
    /// pressure); `false` keeps the kinematics of small displacements (only the materials are
    /// nonlinear).
    pub nonlinear_geometry: bool,
    /// The first increment, as a fraction of the step.
    pub initial_increment: f64,
    /// The smallest increment a cutback may reach.
    pub min_increment: f64,
    /// The largest increment.
    pub max_increment: f64,
    /// Cap on the increments (cutbacks included).
    pub max_increments: u32,
    /// Cap on the Newton iterations of one increment.
    pub max_iterations: u32,
    /// Convergence tolerances.
    pub tolerances: Tolerances,
    /// A line search along each Newton correction (off by default: full Newton steps converge
    /// best for elastic large-rotation problems; a search helps where the material softens).
    pub line_search: bool,
    /// The load factor against the step fraction: piecewise linear through these
    /// `[fraction, factor]` points, from `[0, 0]` to fraction 1 (`None`: the linear ramp, the
    /// factor equal to the fraction). Loads and prescribed displacements are the factor times
    /// their values, so a path that comes down unloads and one that turns negative reverses
    /// them (cyclic loading). Increments end at every point of the path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_path: Option<Vec<[f64; 2]>>,
    /// Load paths of single loads, by load name: each named load of the step is its own
    /// factor times its value, piecewise linear through its `[fraction, factor]` points like
    /// `load_path`, while the other loads and the prescribed displacements ramp from 0 to 1. A
    /// load held while another one grows (a preload, then a service load) is one step: the
    /// held load's path rises to 1 and stays, the other's waits at 0 and then rises.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub load_paths: BTreeMap<String, Vec<[f64; 2]>>,
    /// A geometric imperfection: the mode shape of a buckling step, scaled, added to the node
    /// coordinates before this step is solved (the step and its results are on that geometry).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imperfection: Option<Imperfection>,
    /// Arc-length (Riks–Crisfield) control: the load factor becomes an unknown, so the step can
    /// follow its equilibrium path through limit points (snap-through, snap-back). The first
    /// increment's load factor change is `initial_increment`; the increment sizes become arc
    /// lengths in proportion. `None`: load control.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arc_length: Option<ArcLength>,
    /// An earlier nonlinear static step to continue from: starts from its final displacements,
    /// stresses, material history and contact state instead of the undeformed, stress-free model.
    /// `None` starts undeformed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub continues_from: Option<String>,
}

/// The constraint of an arc-length step.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArcConstraint {
    /// ‖Δu‖ = Δl (Crisfield's cylindrical arc).
    #[default]
    Cylindrical,
    /// ‖Δu‖² + Δλ² ‖u_f‖² = Δl², u_f the first increment's tangent displacement of the unit
    /// load (the spherical arc, scaled to displacement units).
    Spherical,
}

/// When an arc-length step ends: at `max_load_factor` (default 1), when the displacement of
/// `node` along `direction` (1, 2, 3) reaches `displacement` in magnitude, or at the step's
/// increment cap, whichever comes first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ArcLength {
    pub constraint: ArcConstraint,
    pub max_load_factor: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub displacement_limit: Option<DisplacementLimit>,
}

impl Default for ArcLength {
    fn default() -> ArcLength {
        ArcLength { constraint: ArcConstraint::Cylindrical, max_load_factor: 1.0, displacement_limit: None }
    }
}

/// A displacement that ends an arc-length step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplacementLimit {
    pub node: u32,
    pub direction: u8,
    pub displacement: f64,
}

/// Mode `mode` (from 1) of buckling step `step`, scaled so its largest component is `scale`
/// (a length), as an initial imperfection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Imperfection {
    pub step: String,
    pub mode: u32,
    pub scale: f64,
}

/// Most points of a nonlinear step's load path.
pub const MAX_LOAD_PATH_POINTS: usize = 1000;

/// Most loads with their own load path in one nonlinear step.
pub const MAX_LOAD_PATHS: usize = 100;

/// Load fractions this close to each other (relatively, or absolutely near 0) are the same.
const SAME_FRACTION: f64 = 1e-12; // unit-factors: a load fraction

/// When an increment's Newton iterations have converged: all three hold.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tolerances {
    /// The largest residual force over the largest force (applied, internal or reaction) the
    /// step has seen, and the largest residual moment over the moment scale (the largest moment,
    /// at least that force times the model's size).
    pub force: f64,
    /// The largest translation of the correction over the largest translation of the increment,
    /// and its largest rotation over the largest rotation of the increment (at least that
    /// translation over the model's size).
    pub displacement: f64,
    /// The work of the last correction against the residual over that of the first.
    pub energy: f64,
}

impl Default for Tolerances {
    fn default() -> Tolerances {
        Tolerances { force: 1e-6, displacement: 1e-5, energy: 1e-10 } // unit-factors: relative tolerances
    }
}

impl Default for NonlinearStatic {
    fn default() -> NonlinearStatic {
        NonlinearStatic {
            nonlinear_geometry: true,
            initial_increment: 0.1,
            min_increment: 1e-5,
            max_increment: 1.0,
            max_increments: 100,
            max_iterations: 16,
            tolerances: Tolerances::default(),
            line_search: false,
            load_path: None,
            load_paths: BTreeMap::new(),
            imperfection: None,
            arc_length: None,
            continues_from: None,
        }
    }
}

impl NonlinearStatic {
    pub fn validate(&self) -> Result<()> {
        let fraction = |what: &str, v: f64| {
            if v > 0.0 && v <= 1.0 { Ok(v) } else { Err(Error::Invalid(format!("the {what} is a fraction of the step in (0, 1], got {v}"))) }
        };
        if let Some(arc) = &self.arc_length {
            if !(arc.max_load_factor.is_finite() && arc.max_load_factor > 0.0) {
                return Err(Error::Invalid(format!("an arc-length step's maximum load factor is a positive number, got {}", arc.max_load_factor)));
            }
            if let Some(l) = &arc.displacement_limit {
                if !(1..=3).contains(&l.direction) {
                    return Err(Error::Invalid(format!("a displacement limit's direction is 1, 2 or 3, got {}", l.direction)));
                }
                if !(l.displacement.is_finite() && l.displacement != 0.0) {
                    return Err(Error::Invalid(format!("a displacement limit is a nonzero number, got {}", l.displacement)));
                }
            }
            if self.load_path.is_some() || !self.load_paths.is_empty() {
                return Err(Error::Invalid("an arc-length step finds its own load factor; it takes no load path".into()));
            }
        }
        if let Some(imp) = &self.imperfection {
            if self.continues_from.is_some() {
                return Err(Error::Invalid(
                    "a continued nonlinear static step keeps the geometry of the step it continues from; it cannot also apply an imperfection".into(),
                ));
            }
            if !(1..=MAX_MODES).contains(&imp.mode) {
                return Err(Error::Invalid(format!("an imperfection takes mode 1 to {MAX_MODES}, got {}", imp.mode)));
            }
            finite("imperfection scale", imp.scale)?;
        }
        let initial = fraction("initial increment", self.initial_increment)?;
        let min = fraction("minimum increment", self.min_increment)?;
        let max = fraction("maximum increment", self.max_increment)?;
        if !(min <= initial && initial <= max) {
            return Err(Error::Invalid(format!("the increments must satisfy minimum ≤ initial ≤ maximum, got {min}, {initial} and {max}")));
        }
        if !(1..=MAX_NONLINEAR_INCREMENTS).contains(&self.max_increments) {
            return Err(Error::Invalid(format!("a nonlinear step takes 1 to {MAX_NONLINEAR_INCREMENTS} increments, got {}", self.max_increments)));
        }
        if !(1..=MAX_NONLINEAR_ITERATIONS).contains(&self.max_iterations) {
            return Err(Error::Invalid(format!(
                "a nonlinear step takes 1 to {MAX_NONLINEAR_ITERATIONS} iterations per increment, got {}",
                self.max_iterations
            )));
        }
        let t = self.tolerances;
        for (what, v) in [("force", t.force), ("displacement", t.displacement), ("energy", t.energy)] {
            if !(v > 0.0 && v < 1.0) {
                return Err(Error::Invalid(format!("the {what} tolerance is in (0, 1), got {v}")));
            }
        }
        if let Some(path) = &self.load_path {
            validate_load_path(path)?;
            // What a continued step removes (loads, temperatures, supports) fades with the load
            // factor, so a factor that falls or stops short would bring it back.
            if self.continues_from.is_some() && !(path.windows(2).all(|w| w[1][1] >= w[0][1]) && path.last().map(|p| p[1]) == Some(1.0)) {
                return Err(Error::Invalid(
                    "a continued step's load path rises from 0 to 1: the loads, temperatures and supports it removes fade with the load factor, so a path that falls or stops short brings them back (give the loads that cycle their own `load_paths`)".into(),
                ));
            }
        }
        if self.load_paths.len() > MAX_LOAD_PATHS {
            return Err(Error::Limit(format!("a step gives at most {MAX_LOAD_PATHS} loads their own load path, got {}", self.load_paths.len())));
        }
        if self.load_path.is_some() && !self.load_paths.is_empty() {
            return Err(Error::Invalid(
                "a step takes either one load path for everything or load paths of single loads, not both (give every load its own path)".into(),
            ));
        }
        for (name, path) in &self.load_paths {
            validate_load_path(path).map_err(|e| context("the load path of load", name, e))?;
        }
        Ok(())
    }

    /// The load factor at step fraction `t` (in [0, 1]).
    pub fn load_factor(&self, t: f64) -> f64 {
        self.load_path.as_deref().map_or(t, |path| curve_value(path, t))
    }

    /// The first point of the load paths after fraction `t` (1 without a path), where an
    /// increment from `t` must end.
    pub fn next_turn(&self, t: f64) -> f64 {
        self.load_path
            .iter()
            .chain(self.load_paths.values())
            .flatten()
            .map(|p| p[0])
            .filter(|f| *f > t * (1.0 + SAME_FRACTION) + SAME_FRACTION)
            .fold(1.0, f64::min)
    }
}

/// A load path: 2 to [`MAX_LOAD_PATH_POINTS`] finite points with increasing fractions, from
/// `[0, 0]` to fraction 1.
fn validate_load_path(path: &[[f64; 2]]) -> Result<()> {
    if !(2..=MAX_LOAD_PATH_POINTS).contains(&path.len()) {
        return Err(Error::Invalid(format!("a load path has 2 to {MAX_LOAD_PATH_POINTS} points, got {}", path.len())));
    }
    if path.first() != Some(&[0.0, 0.0]) || path.last().map(|p| p[0]) != Some(1.0) {
        return Err(Error::Invalid("a load path starts at [0, 0] (the unloaded start of the step) and ends at fraction 1".into()));
    }
    if path.iter().flatten().any(|v| !v.is_finite()) {
        return Err(Error::Invalid("the points of a load path must be finite".into()));
    }
    if path.windows(2).any(|w| w.get(1).map(|b| b[0]) <= w.first().map(|a| a[0])) {
        return Err(Error::Invalid("the fractions of a load path must increase".into()));
    }
    Ok(())
}

/// Most time increments of a transient heat transfer step.
pub const MAX_HEAT_INCREMENTS: f64 = 100_000.0;

/// An increment count this close above a whole number is that number: what is left of dividing
/// the end time by the increment.
const INCREMENT_ROUND_OFF: f64 = 1e-9; // unit-factors: a fraction of an increment

/// Time integration of a transient heat transfer step: the generalized trapezoidal (θ) method
/// with fixed increments, from a uniform initial temperature.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transient {
    pub end_time: f64,
    pub increment: f64,
    /// 1 is backward Euler (the default), ½ Crank–Nicolson; θ ≥ ½ is unconditionally stable.
    #[serde(default = "default_theta")]
    pub theta: f64,
    /// The uniform temperature at the start (kelvin; 0 °C when left out).
    #[serde(default = "default_initial_temperature")]
    pub initial_temperature: f64,
}

fn default_theta() -> f64 {
    1.0
}

fn default_initial_temperature() -> f64 {
    crate::units::CELSIUS_ZERO
}

impl Transient {
    /// Backward Euler from 0.
    pub fn new(end_time: f64, increment: f64) -> Transient {
        Transient { end_time, increment, theta: default_theta(), initial_temperature: default_initial_temperature() }
    }

    /// The number of increments (the last one may be shorter).
    pub fn increments(&self) -> usize {
        (self.end_time / self.increment - INCREMENT_ROUND_OFF).ceil().max(1.0) as usize
    }

    pub fn validate(&self) -> Result<()> {
        let end = positive("end time", self.end_time)?;
        let dt = positive("time increment", self.increment)?;
        if end / dt > MAX_HEAT_INCREMENTS {
            return Err(Error::Invalid(format!("a transient heat step takes at most {MAX_HEAT_INCREMENTS} increments, got {}", end / dt)));
        }
        if !(0.5..=1.0).contains(&self.theta) {
            return Err(Error::Invalid(format!("θ is in [0.5, 1] (unconditionally stable), got {}", self.theta)));
        }
        finite("initial temperature", self.initial_temperature)?;
        Ok(())
    }
}

/// The settings of an explicit dynamic step.
///
/// Loads act in full from the start of the step; a displacement boundary condition with a value
/// is reached at constant velocity over the step (value / `end_time`), a zero value holds the
/// node. A load or displacement that follows an amplitude ([`crate::amplitudes`]) is instead
/// a(t) times its value at time t. The step starts from the undeformed model at rest, apart from `initial_velocities`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExplicitDynamic {
    /// Duration of the step (time units of the unit system).
    pub end_time: f64,
    /// Fraction of the stable time increment taken (0 < scale ≤ 1).
    #[serde(default = "default_dt_scale")]
    pub dt_scale: f64,
    /// Cap on the time increments; the run stops early (and says so) when it is reached.
    #[serde(default = "default_max_increments")]
    pub max_increments: u64,
    /// Time between field frames (displacement, velocity, stress); by default a twentieth of the
    /// step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_interval: Option<f64>,
    /// Time between history samples (energies, momentum, constraint forces and the histories of
    /// `history_nodes`); by default a thousandth of the step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_interval: Option<f64>,
    /// A set whose nodes' displacement and velocity are recorded as histories.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_nodes: Option<String>,
    /// Velocities of the nodes of sets at the start of the step (a node in several sets takes
    /// the last one listed).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub initial_velocities: Vec<InitialVelocity>,
    /// Fixed rigid planes the nodes of sets cannot pass through, with Coulomb friction.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rigid_walls: Vec<RigidWall>,
    /// Hourglass control of one-point hexahedra.
    #[serde(default)]
    pub hourglass: Hourglass,
    /// Artificial bulk viscosity.
    #[serde(default)]
    pub bulk_viscosity: BulkViscosity,
    /// Large deformation (updated Lagrangian: gradients of the current configuration, stress
    /// updated in rate form with an objective stress rate); `false` keeps the gradients of the
    /// undeformed mesh (small displacements and rotations).
    #[serde(default = "yes")]
    pub nonlinear_geometry: bool,
    /// The objective stress rate of large deformation.
    #[serde(default)]
    pub stress_rate: StressRate,
    /// Opt-in mass scaling: the elements whose stable increment is below a target get the
    /// density that brings them to it (the added mass is reported).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass_scaling: Option<MassScaling>,
}

/// Mass scaling to a target time increment: every element (of `set`, or of the whole model) whose
/// stable increment, times the step's scale, is below `target_increment` has its density raised
/// by (target / increment)², which brings it to the target. It changes the dynamics: the added
/// mass is reported, per section, with its share of the kinetic energy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MassScaling {
    pub target_increment: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<String>,
}

fn yes() -> bool {
    true
}

/// The objective stress rate a large-deformation stress update uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StressRate {
    /// Jaumann (co-rotational with the spin), integrated with the Hughes–Winget rotation.
    #[default]
    Jaumann,
    /// Green–Naghdi (co-rotational with the rotation of the polar decomposition), integrated as
    /// Flanagan and Taylor do.
    GreenNaghdi,
}

fn default_dt_scale() -> f64 {
    0.9
}

fn default_max_increments() -> u64 {
    10_000_000
}

impl ExplicitDynamic {
    /// A step of `end_time` with every other setting at its default.
    pub fn new(end_time: f64) -> ExplicitDynamic {
        ExplicitDynamic {
            end_time,
            dt_scale: default_dt_scale(),
            max_increments: default_max_increments(),
            output_interval: None,
            history_interval: None,
            history_nodes: None,
            initial_velocities: Vec::new(),
            rigid_walls: Vec::new(),
            hourglass: Hourglass::default(),
            bulk_viscosity: BulkViscosity::default(),
            nonlinear_geometry: true,
            stress_rate: StressRate::default(),
            mass_scaling: None,
        }
    }

    /// The time between field frames.
    pub fn output_interval(&self) -> f64 {
        self.output_interval.unwrap_or(self.end_time / 20.0)
    }

    /// The time between history samples.
    pub fn history_interval(&self) -> f64 {
        self.history_interval.unwrap_or(self.end_time / DEFAULT_HISTORY_SAMPLES)
    }

    /// The sets the step refers to.
    pub fn sets(&self) -> impl Iterator<Item = &str> {
        self.history_nodes
            .iter()
            .map(String::as_str)
            .chain(self.initial_velocities.iter().map(|v| v.set.as_str()))
            .chain(self.rigid_walls.iter().map(|w| w.set.as_str()))
            .chain(self.mass_scaling.iter().filter_map(|m| m.set.as_deref()))
    }

    pub fn validate(&self) -> Result<()> {
        let end = positive("end time", self.end_time)?;
        if !(self.dt_scale > 0.0 && self.dt_scale <= 1.0) {
            return Err(Error::Invalid(format!("the time increment scale is in (0, 1], got {}", self.dt_scale)));
        }
        if !(1..=MAX_INCREMENTS).contains(&self.max_increments) {
            return Err(Error::Invalid(format!("an explicit step takes 1 to {MAX_INCREMENTS} increments, got {}", self.max_increments)));
        }
        for (what, interval, most) in
            [("output interval", self.output_interval, MAX_FRAMES), ("history interval", self.history_interval, MAX_HISTORY_SAMPLES)]
        {
            if let Some(i) = interval {
                positive(what, i)?;
                if end / i > most {
                    return Err(Error::Invalid(format!("the {what} {i} gives more than {most} samples over the step")));
                }
            }
        }
        if self.initial_velocities.len() > MAX_STEP_ITEMS || self.rigid_walls.len() > MAX_STEP_ITEMS {
            return Err(Error::Limit(format!("a step lists at most {MAX_STEP_ITEMS} initial velocities and rigid walls")));
        }
        for v in &self.initial_velocities {
            for c in v.velocity {
                finite("initial velocity", c)?;
            }
        }
        for w in &self.rigid_walls {
            for c in w.point.iter().chain(&w.normal) {
                finite("rigid wall", *c)?;
            }
            if !(w.normal.iter().map(|c| c * c).sum::<f64>() > 0.0) {
                return Err(Error::Invalid("a rigid wall's normal must not be zero".into()));
            }
            w.friction.validate().map_err(|e| Error::Invalid(format!("rigid wall on set `{}`: {e}", w.set)))?;
        }
        if let Some(m) = &self.mass_scaling {
            positive("mass scaling target increment", m.target_increment)?;
            if m.target_increment > end {
                return Err(Error::Invalid(format!("the mass scaling target increment {} is longer than the step", m.target_increment)));
            }
        }
        self.hourglass.validate()?;
        self.bulk_viscosity.validate()
    }
}

/// Most time increments an implicit dynamic step takes: each is a solve with the factored
/// matrix and a product with the stiffness and the damping.
pub const MAX_IMPLICIT_INCREMENTS: u64 = 1_000_000;

/// The most numerically dissipative HHT-α parameter: α ∈ [−1/3, 0] keeps the method
/// unconditionally stable and second-order accurate (Hilber, Hughes & Taylor 1977).
pub const MIN_HHT_ALPHA: f64 = -1.0 / 3.0;

/// Upper bound on Rayleigh and structural damping coefficients ([`Damping`]): keeps `C = αM + βK`
/// and `ωC` (`ω ≤ 2π·10⁷⁶`) far below `√f64::MAX ≈ 1.3e154` across realistic matrix scales and unit
/// changes, while remaining twenty orders of magnitude above any physical damping ratio.
pub const MAX_DAMPING: f64 = 1e30;

/// The damping of a step that has any, besides the model's dashpots (assembled by
/// `Discrete::add_damping` in the solver): Rayleigh damping C = αM + βK (α per time unit, β a time)
/// and structural (hysteretic) damping η, which makes the stiffness K(1 + iη). A mode of angular
/// frequency ω_r is damped by ζ_r = α/(2ω_r) + βω_r/2, and by the loss factor η as by ζ_r = η/2 at
/// its resonance (Craig & Kurdila, *Fundamentals of Structural Dynamics*, 2nd ed., Wiley 2006,
/// §3.4 and §11.2). All zero by default: undamped. The harmonic step takes all three; a step in
/// the time domain takes α and β alone ([`Damping::validate_viscous`], [`Damping::rayleigh`]):
/// a loss factor has no meaning without a frequency.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Damping {
    /// Mass-proportional Rayleigh coefficient α (per time unit).
    pub alpha: f64,
    /// Stiffness-proportional Rayleigh coefficient β (a time).
    pub beta: f64,
    /// Structural loss factor η.
    pub structural: f64,
}

impl Damping {
    /// Rayleigh damping C = αM + βK alone, no structural loss.
    pub fn rayleigh(alpha: f64, beta: f64) -> Damping {
        Damping { alpha, beta, structural: 0.0 }
    }

    pub fn is_undamped(&self) -> bool {
        self.alpha == 0.0 && self.beta == 0.0 && self.structural == 0.0
    }

    pub fn validate(&self) -> Result<()> {
        for (what, v) in [("Rayleigh α", self.alpha), ("Rayleigh β", self.beta), ("structural loss factor", self.structural)] {
            if !(0.0..=MAX_DAMPING).contains(&v) {
                return Err(Error::Invalid(format!("the {what} is a number from 0 to {MAX_DAMPING:e}, got {v}")));
            }
        }
        Ok(())
    }

    /// [`Self::validate`] for a step in the time domain, which has no structural loss factor: a
    /// nonzero `structural` is refused, naming the harmonic step as the one that takes it.
    pub fn validate_viscous(&self) -> Result<()> {
        self.validate()?;
        if self.structural != 0.0 {
            return Err(Error::Invalid(format!(
                "the structural loss factor {} acts on a frequency response only (a harmonic step); a step in the time domain takes the Rayleigh α and β",
                self.structural
            )));
        }
        Ok(())
    }
}

fn no_hht(alpha: &f64) -> bool {
    *alpha == 0.0
}

/// The settings of an implicit dynamic step: M ü + C u̇ + K u = F integrated from the undeformed
/// model (at rest, apart from `initial_velocities`) to `end_time` in constant increments by the
/// HHT-α method (Hilber, Hughes & Taylor 1977) with `hht_alpha` α ∈ [−1/3, 0], β = (1 − α)²/4 and
/// γ = ½ − α; α = 0 is Newmark's average acceleration (β = ¼, γ = ½), which neither damps nor
/// amplifies any mode. The step is linear: small displacements, elastic materials, C the step's
/// Rayleigh `damping` plus the model's dashpots.
///
/// The step's loads act in full from the start (a step load, constant from t = 0⁺); the boundary
/// conditions hold their degrees of freedom at zero (a prescribed motion is not supported yet).
/// The increment taken is `end_time` / n with n = ⌈`end_time` / `increment`⌉, so the step ends
/// exactly at `end_time`. Field frames are written every `output_interval` (a twentieth of the step
/// by default) and history samples every `history_interval` (a thousandth by default), each
/// rounded to a whole number of increments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImplicitDynamic {
    /// Duration of the step (time units of the unit system).
    pub end_time: f64,
    /// The time increment asked for (constant over the step).
    pub increment: f64,
    /// The HHT-α parameter, from −1/3 to 0 (0, Newmark's average acceleration, by default):
    /// below 0 the method damps the modes the increment does not resolve.
    #[serde(default, skip_serializing_if = "no_hht")]
    pub hht_alpha: f64,
    /// Rayleigh damping besides the model's dashpots; undamped by default (a structural loss
    /// factor is refused in the time domain).
    #[serde(default, skip_serializing_if = "Damping::is_undamped")]
    pub damping: Damping,
    /// Time between field frames (displacement, velocity, stress); by default a twentieth of the
    /// step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_interval: Option<f64>,
    /// Time between history samples (energies, momentum, constraint forces and the histories of
    /// `history_nodes`); by default a thousandth of the step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_interval: Option<f64>,
    /// A set whose nodes' displacement and velocity are recorded as histories.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_nodes: Option<String>,
    /// Velocities of the nodes of sets at the start of the step (a node in several sets takes
    /// the last one listed).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub initial_velocities: Vec<InitialVelocity>,
}

impl ImplicitDynamic {
    /// A step of `end_time` in increments of `increment`, undamped, by the average acceleration
    /// method, from rest.
    pub fn new(end_time: f64, increment: f64) -> ImplicitDynamic {
        ImplicitDynamic {
            end_time,
            increment,
            hht_alpha: 0.0,
            damping: Damping::default(),
            output_interval: None,
            history_interval: None,
            history_nodes: None,
            initial_velocities: Vec::new(),
        }
    }

    /// The number of increments: ⌈`end_time` / `increment`⌉ (what is left of the division
    /// within round-off is not one more).
    pub fn increments(&self) -> u64 {
        (self.end_time / self.increment - INCREMENT_ROUND_OFF).ceil().max(1.0) as u64
    }

    /// The increment taken: `end_time` over [`Self::increments`], at most `increment`.
    pub fn time_increment(&self) -> f64 {
        self.end_time / self.increments() as f64
    }

    /// Newmark's β and γ of the HHT-α method: β = (1 − α)²/4, γ = ½ − α.
    pub fn newmark(&self) -> (f64, f64) {
        let a = self.hht_alpha;
        ((1.0 - a) * (1.0 - a) / 4.0, 0.5 - a)
    }

    /// The increments between field frames: the output interval in whole increments, at least 1.
    pub fn output_stride(&self) -> u64 {
        self.stride(self.output_interval.unwrap_or(self.end_time / 20.0))
    }

    /// The increments between history samples, at least 1.
    pub fn history_stride(&self) -> u64 {
        self.stride(self.history_interval.unwrap_or(self.end_time / DEFAULT_HISTORY_SAMPLES))
    }

    fn stride(&self, interval: f64) -> u64 {
        let k = (interval / self.time_increment()).round();
        if k.is_finite() && k >= 1.0 { (k as u64).min(self.increments()) } else { 1 }
    }

    /// The sets the step refers to.
    pub fn sets(&self) -> impl Iterator<Item = &str> {
        self.history_nodes.iter().map(String::as_str).chain(self.initial_velocities.iter().map(|v| v.set.as_str()))
    }

    pub fn validate(&self) -> Result<()> {
        let end = positive("end time", self.end_time)?;
        let dt = positive("time increment", self.increment)?;
        if !(end / dt <= MAX_IMPLICIT_INCREMENTS as f64) {
            return Err(Error::Invalid(format!("an implicit dynamic step takes at most {MAX_IMPLICIT_INCREMENTS} increments, got {}", end / dt)));
        }
        if !(MIN_HHT_ALPHA..=0.0).contains(&self.hht_alpha) {
            return Err(Error::Invalid(format!("the HHT-α parameter is in [−1/3, 0] (unconditionally stable), got {}", self.hht_alpha)));
        }
        self.damping.validate_viscous()?;
        for (what, interval, most) in
            [("output interval", self.output_interval, MAX_FRAMES), ("history interval", self.history_interval, MAX_HISTORY_SAMPLES)]
        {
            if let Some(i) = interval {
                positive(what, i)?;
                if end / i > most {
                    return Err(Error::Invalid(format!("the {what} {i} gives more than {most} samples over the step")));
                }
            }
        }
        if self.initial_velocities.len() > MAX_STEP_ITEMS {
            return Err(Error::Limit(format!("a step lists at most {MAX_STEP_ITEMS} initial velocities")));
        }
        for v in &self.initial_velocities {
            for c in v.velocity {
                finite("initial velocity", c)?;
            }
        }
        Ok(())
    }
}

/// A velocity given to the nodes of a set at the start of an explicit step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialVelocity {
    pub set: String,
    pub velocity: [f64; 3],
}

/// A fixed rigid plane through `point`. Its `normal` points to the side the nodes of `set` stay
/// on; nodes sliding on it feel `friction` (frictionless by default).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RigidWall {
    pub set: String,
    pub point: [f64; 3],
    pub normal: [f64; 3],
    #[serde(default, skip_serializing_if = "Friction::is_frictionless")]
    pub friction: Friction,
}

/// How one-point hexahedra resist their hourglass (zero-energy) modes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HourglassKind {
    /// Forces proportional to the hourglass velocities.
    #[default]
    Viscous,
    /// Forces proportional to the hourglass displacements.
    Stiffness,
}

/// Hourglass control: the kind and a dimensionless coefficient.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hourglass {
    #[serde(rename = "type", default)]
    pub kind: HourglassKind,
    #[serde(default = "default_hourglass_coefficient")]
    pub coefficient: f64,
}

/// Largest hourglass coefficient.
pub const MAX_HOURGLASS_COEFFICIENT: f64 = 0.25;

/// History samples of an explicit dynamic step when no interval is given.
const DEFAULT_HISTORY_SAMPLES: f64 = 1000.0; // unit-factors: a count of samples

fn default_hourglass_coefficient() -> f64 {
    0.1
}

impl Default for Hourglass {
    fn default() -> Hourglass {
        Hourglass { kind: HourglassKind::Viscous, coefficient: default_hourglass_coefficient() }
    }
}

impl Hourglass {
    pub fn validate(&self) -> Result<()> {
        if !(0.0..=MAX_HOURGLASS_COEFFICIENT).contains(&self.coefficient) {
            return Err(Error::Invalid(format!("the hourglass coefficient is in 0..={MAX_HOURGLASS_COEFFICIENT}, got {}", self.coefficient)));
        }
        Ok(())
    }
}

/// Artificial bulk viscosity in compression: a pressure `ρ L (quadratic L ε̇ᵥ² − linear c ε̇ᵥ)`
/// for a volumetric strain rate ε̇ᵥ < 0, element size L and wave speed c.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BulkViscosity {
    #[serde(default = "default_linear_viscosity")]
    pub linear: f64,
    #[serde(default = "default_quadratic_viscosity")]
    pub quadratic: f64,
}

/// Largest bulk viscosity coefficient.
pub const MAX_BULK_VISCOSITY: f64 = 10.0;

fn default_linear_viscosity() -> f64 {
    0.06
}

fn default_quadratic_viscosity() -> f64 {
    1.5
}

impl Default for BulkViscosity {
    fn default() -> BulkViscosity {
        BulkViscosity { linear: default_linear_viscosity(), quadratic: default_quadratic_viscosity() }
    }
}

impl BulkViscosity {
    pub fn validate(&self) -> Result<()> {
        for (what, v) in [("linear", self.linear), ("quadratic", self.quadratic)] {
            if !(0.0..=MAX_BULK_VISCOSITY).contains(&v) {
                return Err(Error::Invalid(format!("the {what} bulk viscosity coefficient is in 0..={MAX_BULK_VISCOSITY}, got {v}")));
            }
        }
        Ok(())
    }
}

impl Procedure {
    /// The procedure's type, as the model file names it.
    pub fn name(&self) -> &'static str {
        match self {
            Procedure::Static {} => "static",
            Procedure::Frequency { .. } => "frequency",
            Procedure::Buckle { .. } => "buckle",
            Procedure::ExplicitDynamic(_) => "explicit_dynamic",
            Procedure::ImplicitDynamic(_) => "implicit_dynamic",
            Procedure::HeatTransfer { .. } => "heat_transfer",
            Procedure::CoupledTemperatureDisplacement {} => "coupled_temperature_displacement",
            Procedure::Fluid { .. } => "fluid",
            Procedure::NonlinearStatic(_) => "nonlinear_static",
            Procedure::Cavity { .. } => "cavity",
            Procedure::Driven { .. } => "driven",
            Procedure::Harmonic(_) => "harmonic",
            Procedure::Magnetostatic {} => "magnetostatic",
            Procedure::FluidFv(_) => "fluid_fv",
        }
    }

    /// The fluid domain a fluid step solves in.
    pub fn fluid_domain(&self) -> Option<&str> {
        match self {
            Procedure::Fluid { domain, .. } => Some(domain),
            _ => None,
        }
    }

    /// The fluid region a finite-volume step solves in.
    pub fn fluid_region(&self) -> Option<&str> {
        match self {
            Procedure::FluidFv(f) => Some(&f.domain),
            _ => None,
        }
    }

    /// Whether the procedure solves a fluid, on a lattice domain or a finite-volume region.
    pub fn is_fluid(&self) -> bool {
        self.fluid_domain().is_some() || self.fluid_region().is_some()
    }

    /// Whether the procedure solves for the motion of the solids (not pure heat transfer or
    /// fluid flow).
    pub fn is_structural(&self) -> bool {
        !matches!(
            self,
            Procedure::HeatTransfer { .. }
                | Procedure::Fluid { .. }
                | Procedure::FluidFv(_)
                | Procedure::Cavity { .. }
                | Procedure::Driven { .. }
                | Procedure::Magnetostatic {}
        )
    }

    /// Whether the procedure solves for the electric field (cavity, driven) or the magnetic
    /// vector potential (magnetostatic).
    pub fn is_electromagnetic(&self) -> bool {
        matches!(self, Procedure::Cavity { .. } | Procedure::Driven { .. } | Procedure::Magnetostatic {})
    }

    /// Whether the procedure solves 2D magnetostatics (\(A_z\)).
    pub fn is_magnetostatic(&self) -> bool {
        matches!(self, Procedure::Magnetostatic {})
    }

    /// Whether the procedure solves for temperatures.
    pub fn is_thermal(&self) -> bool {
        matches!(self, Procedure::HeatTransfer { .. } | Procedure::CoupledTemperatureDisplacement {})
    }

    /// Whether the procedure is transient dynamics (it needs mass; a free body is legitimate).
    pub fn is_dynamic(&self) -> bool {
        matches!(self, Procedure::ExplicitDynamic(_) | Procedure::ImplicitDynamic(_))
    }

    /// The sets the procedure's own settings refer to.
    pub fn sets(&self) -> impl Iterator<Item = &str> {
        let explicit = match self {
            Procedure::ExplicitDynamic(e) => Some(e),
            _ => None,
        };
        let implicit = match self {
            Procedure::ImplicitDynamic(i) => Some(i),
            _ => None,
        };
        explicit.into_iter().flat_map(ExplicitDynamic::sets).chain(implicit.into_iter().flat_map(ImplicitDynamic::sets))
    }

    pub fn validate(&self) -> Result<()> {
        if let Procedure::ImplicitDynamic(i) = self {
            return i.validate();
        }
        if let Procedure::ExplicitDynamic(e) = self {
            return e.validate();
        }
        if let Procedure::NonlinearStatic(n) = self {
            return n.validate();
        }
        if let Procedure::Harmonic(h) = self {
            return h.validate();
        }
        if let Procedure::FluidFv(f) = self {
            return f.validate();
        }
        if let Procedure::Fluid { end_time, steps, time_step, frames, magic, sigma, ref steady, inlet_ramp, .. } = *self {
            if let Some(st) = steady {
                st.validate()?;
            }
            match (end_time, steps) {
                (Some(t), None) => {
                    crate::positive("end time", t)?;
                }
                (None, Some(n)) if (1..=MAX_FLUID_STEPS).contains(&n) => {}
                (None, Some(n)) => return Err(Error::Invalid(format!("a fluid step runs 1 to {MAX_FLUID_STEPS} time steps, got {n}"))),
                _ => return Err(Error::Invalid("a fluid step needs exactly one of `end_time` and `steps`".into())),
            }
            if let Some(dt) = time_step {
                crate::positive("time step", dt)?;
            }
            if let Some(t) = inlet_ramp {
                crate::positive("the inlet ramp time", t)?;
            }
            if !(1..=MAX_FLUID_FRAMES).contains(&frames) {
                return Err(Error::Invalid(format!("a fluid step writes 1 to {MAX_FLUID_FRAMES} frames, got {frames}")));
            }
            if let Some(m) = magic
                && !(m > 0.0 && m <= 1.0)
            {
                return Err(Error::Invalid(format!("the two-relaxation-time parameter Λ must be above 0 and at most 1, got {m}")));
            }
            if let Some(s) = sigma {
                s.validate()?;
            }
        }
        if let Procedure::HeatTransfer { transient: Some(t) } = self {
            return t.validate();
        }
        if let Procedure::Buckle { modes, shift } = *self {
            if !(1..=MAX_MODES).contains(&modes) {
                return Err(Error::Invalid(format!("a buckling step extracts 1 to {MAX_MODES} modes, got {modes}")));
            }
            if let Some(s) = shift {
                finite("buckling shift", s)?;
            }
        }
        if let Procedure::Driven { start_hz, stop_hz, points, .. } = *self {
            for f in [start_hz, stop_hz] {
                if !(finite("frequency", f)? > 0.0 && f <= MAX_HZ) {
                    return Err(Error::Invalid(format!("a driven step's frequencies are above 0 and at most {MAX_HZ:e} Hz, got {f}")));
                }
            }
            if !(1..=MAX_DRIVEN_POINTS).contains(&points) {
                return Err(Error::Invalid(format!("a driven step takes 1 to {MAX_DRIVEN_POINTS} frequencies, got {points}")));
            }
            if start_hz > stop_hz || (points > 1 && start_hz == stop_hz) {
                return Err(Error::Invalid(format!("the frequency sweep {start_hz}..{stop_hz} with {points} points is empty or reversed")));
            }
        }
        if let Procedure::Cavity { order, .. } | Procedure::Driven { order, .. } = *self
            && !(1..=2).contains(&order)
        {
            return Err(Error::Invalid(format!("edge elements are of order 1 or 2, got {order}")));
        }
        if let Procedure::Frequency { modes, min_hz, max_hz } | Procedure::Cavity { modes, min_hz, max_hz, .. } = *self {
            if !(1..=MAX_MODES).contains(&modes) {
                return Err(Error::Invalid(format!("a {} step extracts 1 to {MAX_MODES} modes, got {modes}", self.name())));
            }
            for f in [min_hz, max_hz].into_iter().flatten() {
                if finite("frequency", f)? < 0.0 {
                    return Err(Error::Invalid(format!("frequencies are not negative, got {f}")));
                }
                if f > MAX_HZ {
                    return Err(Error::Invalid(format!("frequencies are at most {MAX_HZ:e} Hz, got {f}")));
                }
            }
            if let (Some(lo), Some(hi)) = (min_hz, max_hz)
                && lo >= hi
            {
                return Err(Error::Invalid(format!("the frequency range {lo}..{hi} is empty")));
            }
        }
        Ok(())
    }

    /// The output a step of this procedure requests unless told otherwise.
    pub fn default_output(&self) -> BTreeSet<OutputVariable> {
        match self {
            Procedure::Static {} | Procedure::NonlinearStatic(_) => OutputVariable::ALL.into_iter().collect(),
            Procedure::Frequency { .. } | Procedure::Buckle { .. } | Procedure::Harmonic(_) => [OutputVariable::Displacement].into_iter().collect(),
            Procedure::ExplicitDynamic(_) => [OutputVariable::Displacement, OutputVariable::Stress].into_iter().collect(),
            // Velocity, pressure and wall forces, always.
            Procedure::Fluid { .. } | Procedure::FluidFv(_) => BTreeSet::new(),
            Procedure::HeatTransfer { .. } => [OutputVariable::Temperature, OutputVariable::HeatFlux].into_iter().collect(),
            // As an explicit step's: the motion and the element stresses of each frame.
            Procedure::ImplicitDynamic(_) => [OutputVariable::Displacement, OutputVariable::Stress].into_iter().collect(),
            Procedure::Cavity { .. } | Procedure::Driven { .. } => [OutputVariable::ElectricField].into_iter().collect(),
            Procedure::Magnetostatic {} => [OutputVariable::MagneticPotential, OutputVariable::MagneticField].into_iter().collect(),
            Procedure::CoupledTemperatureDisplacement {} => {
                OutputVariable::ALL.into_iter().chain([OutputVariable::Temperature, OutputVariable::HeatFlux]).collect()
            }
        }
    }
}

/// A result a step writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputVariable {
    /// Nodal displacements (mode shapes in a frequency step).
    Displacement,
    /// Reaction forces at constrained nodes.
    ReactionForce,
    Stress,
    Strain,
    /// Nodal temperatures (heat transfer).
    Temperature,
    /// Heat flux at the integration points (heat transfer).
    HeatFlux,
    /// The electric field of each mode (electromagnetic steps).
    ElectricField,
    /// Nodal magnetic vector potential \(A_z\) (magnetostatic steps).
    MagneticPotential,
    /// Magnetic field \(\mathbf{B}\) at the nodes and integration points (magnetostatic steps).
    MagneticField,
}

impl OutputVariable {
    /// The structural variables.
    pub const ALL: [OutputVariable; 4] =
        [OutputVariable::Displacement, OutputVariable::ReactionForce, OutputVariable::Stress, OutputVariable::Strain];

    /// The name commands and files use for it.
    pub fn name(self) -> &'static str {
        match self {
            OutputVariable::Displacement => "displacement",
            OutputVariable::ReactionForce => "reaction_force",
            OutputVariable::Stress => "stress",
            OutputVariable::Strain => "strain",
            OutputVariable::Temperature => "temperature",
            OutputVariable::HeatFlux => "heat_flux",
            OutputVariable::ElectricField => "electric_field",
            OutputVariable::MagneticPotential => "magnetic_potential",
            OutputVariable::MagneticField => "magnetic_field",
        }
    }

    /// Whether a step of `procedure` computes it.
    pub fn computed_by(self, procedure: &Procedure) -> bool {
        match self {
            OutputVariable::Temperature | OutputVariable::HeatFlux => procedure.is_thermal(),
            OutputVariable::ElectricField => procedure.is_electromagnetic(),
            // A harmonic step keeps the complex displacements only.
            OutputVariable::ReactionForce | OutputVariable::Stress | OutputVariable::Strain if matches!(procedure, Procedure::Harmonic(_)) => false,
            OutputVariable::MagneticPotential | OutputVariable::MagneticField => procedure.is_magnetostatic(),
            _ => procedure.is_structural(),
        }
    }

    /// Whether the variable is a temperature result (else a structural one).
    pub fn is_thermal(self) -> bool {
        matches!(self, OutputVariable::Temperature | OutputVariable::HeatFlux)
    }
}

/// An analysis step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub name: String,
    pub procedure: Procedure,
    pub output: BTreeSet<OutputVariable>,
    /// Boundary conditions active in this step.
    #[serde(default)]
    pub boundary_conditions: BTreeSet<String>,
    /// Loads active in this step.
    #[serde(default)]
    pub loads: BTreeSet<String>,
}

impl Step {
    /// A step with the procedure's default output and nothing active.
    pub fn new(name: impl Into<String>, procedure: Procedure) -> Step {
        Step { name: name.into(), output: procedure.default_output(), procedure, boundary_conditions: BTreeSet::new(), loads: BTreeSet::new() }
    }

    /// Change the procedure. Moving between a structural and a fluid procedure starts from the
    /// new procedure's default output and, for a fluid step, nothing active (a fluid step takes
    /// its conditions from its domain); between structural procedures the output and table stay.
    pub fn set_procedure(&mut self, procedure: Procedure) {
        if procedure.is_fluid() != self.procedure.is_fluid() {
            self.output = procedure.default_output();
            if procedure.is_fluid() {
                self.boundary_conditions.clear();
                self.loads.clear();
            }
        }
        self.procedure = procedure;
    }
}

/// What solving one step reads from a [`Model`] ([`Model::step_inputs`]), borrowed: two models
/// whose step inputs serialize the same give the step the same result.
#[derive(Debug, Serialize)]
pub struct StepInputs<'a> {
    nodes: &'a BTreeMap<u32, crate::Node>,
    elements: &'a BTreeMap<u32, crate::Element>,
    classification: &'a crate::Classification,
    sets: BTreeMap<&'a str, &'a crate::Set>,
    materials: &'a BTreeMap<String, crate::Material>,
    sections: &'a BTreeMap<String, crate::Section>,
    reference_points: &'a BTreeMap<String, crate::ReferencePoint>,
    couplings: &'a BTreeMap<String, crate::Coupling>,
    contacts: &'a BTreeMap<String, crate::Contact>,
    ties: &'a BTreeMap<String, crate::Tie>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    bonds: &'a BTreeMap<String, crate::Bond>,
    masses: &'a BTreeMap<String, crate::PointMass>,
    springs: &'a BTreeMap<String, crate::Spring>,
    connectors: &'a BTreeMap<String, crate::Connector>,
    boundary_conditions: BTreeMap<&'a str, &'a crate::BoundaryCondition>,
    loads: BTreeMap<&'a str, &'a crate::Load>,
    /// The amplitude each active load follows, by load name.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    load_amplitudes: BTreeMap<&'a str, &'a crate::Amplitude>,
    /// The amplitude each active boundary condition follows, by condition name.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    boundary_condition_amplitudes: BTreeMap<&'a str, &'a crate::Amplitude>,
    /// The gravity loads of the whole model, listed only when a hydrostatic pressure of the step
    /// takes its gravity or up direction from them (`model_gravity`), whatever steps they are in.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    model_gravity: BTreeMap<&'a str, [f64; 3]>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    initial_fields: &'a BTreeMap<String, crate::InitialField>,
    fluid_domains: &'a BTreeMap<String, crate::FluidDomain>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    fluid_regions: &'a BTreeMap<String, crate::FluidRegion>,
    /// The step as solved: without its display settings (a saved contour range), which change no result.
    step: std::borrow::Cow<'a, Step>,
    /// The buckling step whose mode perturbs the geometry, when `step` names one as its
    /// `imperfection`.
    #[serde(skip_serializing_if = "Option::is_none")]
    imperfection: Option<Box<StepOwn<'a>>>,
    /// What each earlier step of a `continues_from` chain reads of its own, nearest first. The
    /// model-wide inputs above are written once, not per link.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    continues_from: Vec<StepOwn<'a>>,
}

/// What one step reads that is its own: the sets, boundary conditions and loads it uses.
#[derive(Debug, Serialize)]
struct StepOwn<'a> {
    sets: BTreeMap<&'a str, &'a crate::Set>,
    boundary_conditions: BTreeMap<&'a str, &'a crate::BoundaryCondition>,
    loads: BTreeMap<&'a str, &'a crate::Load>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    load_amplitudes: BTreeMap<&'a str, &'a crate::Amplitude>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    boundary_condition_amplitudes: BTreeMap<&'a str, &'a crate::Amplitude>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    model_gravity: BTreeMap<&'a str, [f64; 3]>,
    step: &'a Step,
    /// The buckling step whose mode perturbs the geometry, when `step` names one as its
    /// `imperfection`: the step's result follows its inputs too.
    #[serde(skip_serializing_if = "Option::is_none")]
    imperfection: Option<Box<StepOwn<'a>>>,
}

/// What a step that takes no initial fields reads of them.
static NO_FIELDS: BTreeMap<String, crate::InitialField> = BTreeMap::new();

impl Step {
    /// The step as its solve reads it: display settings (a finite-volume step's saved vorticity range) cleared, so changing
    /// them leaves its result current.
    fn as_solved(&self) -> std::borrow::Cow<'_, Step> {
        match &self.procedure {
            Procedure::FluidFv(f) if f.vorticity_range.is_some() => {
                let mut step = self.clone();
                if let Procedure::FluidFv(f) = &mut step.procedure {
                    f.vorticity_range = None;
                }
                std::borrow::Cow::Owned(step)
            }
            _ => std::borrow::Cow::Borrowed(self),
        }
    }
}

impl Model {
    /// What solving step `name` reads: the mesh, the materials, sections, interactions and every
    /// definition that acts in all steps, the step itself and the boundary conditions, loads and
    /// sets it uses. Other steps and what only they use are left out (steps are solved each on
    /// its own), and so are the meshing inputs (datums, partitions, seeds: the mesh they made is
    /// in). `None` when there is no such step.
    pub fn step_inputs(&self, name: &str) -> Option<StepInputs<'_>> {
        let step = self.step(name)?;
        let own = self.step_own(step);
        let mut continues_from = Vec::new();
        let mut cursor = step;
        while let Procedure::NonlinearStatic(n) = &cursor.procedure
            && let Some(pred) = &n.continues_from
            && continues_from.len() < self.steps.len()
        {
            cursor = self.step(pred)?;
            continues_from.push(self.step_own(cursor));
        }
        Some(StepInputs {
            nodes: &self.nodes,
            elements: &self.elements,
            classification: &self.classification,
            sets: own.sets,
            materials: &self.materials,
            sections: &self.sections,
            reference_points: &self.reference_points,
            couplings: &self.couplings,
            contacts: &self.contacts,
            ties: &self.ties,
            bonds: &self.bonds,
            masses: &self.masses,
            springs: &self.springs,
            connectors: &self.connectors,
            boundary_conditions: own.boundary_conditions,
            loads: own.loads,
            load_amplitudes: own.load_amplitudes,
            boundary_condition_amplitudes: own.boundary_condition_amplitudes,
            model_gravity: own.model_gravity,
            initial_fields: if crate::initial::acts_in(&step.procedure) { &self.initial_fields } else { &NO_FIELDS },
            fluid_domains: &self.fluid_domains,
            fluid_regions: &self.fluid_regions,
            step: step.as_solved(),
            imperfection: own.imperfection,
            continues_from,
        })
    }

    fn step_own<'a>(&'a self, step: &'a Step) -> StepOwn<'a> {
        let reads_model_gravity = self
            .loads
            .iter()
            .filter(|(n, _)| step.loads.contains(*n))
            .any(|(_, l)| matches!(l, crate::Load::HydrostaticPressure { gravity, up, .. } if gravity.is_none() || up.is_none()));
        StepOwn {
            sets: self.sets.iter().filter(|(n, _)| self.step_uses_set(step, n)).map(|(n, s)| (n.as_str(), s)).collect(),
            boundary_conditions: self
                .boundary_conditions
                .iter()
                .filter(|(n, _)| step.boundary_conditions.contains(*n))
                .map(|(n, b)| (n.as_str(), b))
                .collect(),
            loads: self.loads.iter().filter(|(n, _)| step.loads.contains(*n)).map(|(n, l)| (n.as_str(), l)).collect(),
            load_amplitudes: step.loads.iter().filter_map(|l| self.amplitude_of_load(l).map(|a| (l.as_str(), a))).collect(),
            boundary_condition_amplitudes: step
                .boundary_conditions
                .iter()
                .filter_map(|b| self.amplitude_of_boundary_condition(b).map(|a| (b.as_str(), a)))
                .collect(),
            model_gravity: if reads_model_gravity {
                self.loads
                    .iter()
                    .filter_map(|(n, l)| match l {
                        crate::Load::Gravity { acceleration, .. } => Some((n.as_str(), *acceleration)),
                        _ => None,
                    })
                    .collect()
            } else {
                BTreeMap::new()
            },
            step,
            imperfection: match &step.procedure {
                Procedure::NonlinearStatic(n) => n
                    .imperfection
                    .as_ref()
                    .and_then(|i| self.step(&i.step))
                    .filter(|b| matches!(b.procedure, Procedure::Buckle { .. }))
                    .map(|b| Box::new(self.step_own(b))),
                _ => None,
            },
        }
    }

    /// The steps in analysis order.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    pub fn step(&self, name: &str) -> Option<&Step> {
        self.steps.iter().find(|s| s.name == name)
    }

    /// The step named `name`, or the only step whose procedure is `wanted` when no name is
    /// given; it must be such a step (`what` names the kind in messages, e.g. "static").
    pub fn select_step(&self, name: Option<&str>, wanted: fn(&Procedure) -> bool, what: &str) -> Result<&Step> {
        let step = match name {
            Some(n) => self.step(n).ok_or_else(|| Error::Invalid(format!("step `{n}` does not exist")))?,
            None => {
                let matching: Vec<&Step> = self.steps.iter().filter(|s| wanted(&s.procedure)).collect();
                match matching.as_slice() {
                    [one] => *one,
                    [] => return Err(Error::Invalid(format!("the model has no {what} step"))),
                    many => {
                        let names: Vec<&str> = many.iter().map(|s| s.name.as_str()).collect();
                        return Err(Error::Invalid(format!("name the step: the model has {what} steps {}", names.join(", "))));
                    }
                }
            }
        };
        if !wanted(&step.procedure) {
            return Err(Error::Invalid(format!("step `{}` is a {} step, not a {what} one", step.name, step.procedure.name())));
        }
        Ok(step)
    }

    fn step_index(&self, name: &str) -> Result<usize> {
        self.steps.iter().position(|s| s.name == name).ok_or_else(|| Error::NotFound(format!("step `{name}`")))
    }

    fn step_mut(&mut self, name: &str) -> Result<&mut Step> {
        self.steps.iter_mut().find(|s| s.name == name).ok_or_else(|| Error::NotFound(format!("step `{name}`")))
    }

    fn check_step(&self, step: &Step, at: usize) -> Result<()> {
        step.procedure.validate().map_err(|e| context("step", &step.name, e))?;
        for set in step.procedure.sets() {
            require(&self.sets, "set", set).map_err(|e| context("step", &step.name, e))?;
        }
        // A fluid step takes its conditions from its domain or region and always writes its flow fields.
        let no_conditions = |what: &str| -> Result<()> {
            if step.boundary_conditions.is_empty() && step.loads.is_empty() && step.output.is_empty() {
                return Ok(());
            }
            Err(context(
                "step",
                &step.name,
                Error::Invalid(format!(
                    "a fluid step takes its conditions from its {what} and always writes velocity, pressure and wall forces: list no boundary conditions, loads or output"
                )),
            ))
        };
        if let Some(domain) = step.procedure.fluid_domain() {
            require(&self.fluid_domains, "fluid domain", domain).map_err(|e| context("step", &step.name, e))?;
            no_conditions("fluid domain")?;
        }
        if let Some(region) = step.procedure.fluid_region() {
            require(&self.fluid_regions, "fluid region", region).map_err(|e| context("step", &step.name, e))?;
            no_conditions("fluid region")?;
        }
        for b in &step.boundary_conditions {
            require(&self.boundary_conditions, "boundary condition", b).map_err(|e| context("step", &step.name, e))?;
        }
        for l in &step.loads {
            require(&self.loads, "load", l).map_err(|e| context("step", &step.name, e))?;
        }
        if let Procedure::NonlinearStatic(n) = &step.procedure {
            if let Some(name) = n.load_paths.keys().find(|l| !step.loads.contains(*l)) {
                return Err(context("step", &step.name, Error::Invalid(format!("load `{name}` has a load path but the step does not list it"))));
            }
            if let Some(pred_name) = &n.continues_from {
                if pred_name == &step.name {
                    return Err(context("step", &step.name, Error::Invalid("cannot continue from itself".into())));
                }
                let pred_idx = self.step_index(pred_name).map_err(|e| context("step", &step.name, e))?;
                if pred_idx >= at {
                    return Err(context("step", &step.name, Error::Invalid(format!("continues from `{pred_name}`, which does not come before it"))));
                }
                let pred = self.steps.get(pred_idx).ok_or_else(|| Error::NotFound(format!("step `{pred_name}`")))?;
                let Procedure::NonlinearStatic(pn) = &pred.procedure else {
                    return Err(context(
                        "step",
                        &step.name,
                        Error::Invalid(format!(
                            "continues from `{pred_name}`, which is a {} step, not a nonlinear_static one",
                            pred.procedure.name()
                        )),
                    ));
                };
                if pn.nonlinear_geometry != n.nonlinear_geometry {
                    return Err(context(
                        "step",
                        &step.name,
                        Error::Invalid(format!(
                            "continues from `{pred_name}`, so both must agree on `nonlinear_geometry` ({} vs {})",
                            pn.nonlinear_geometry, n.nonlinear_geometry
                        )),
                    ));
                }
                if let Some(name) = n.load_paths.keys().find(|l| pred.loads.contains(*l)) {
                    return Err(context(
                        "step",
                        &step.name,
                        Error::Invalid(format!(
                            "continues from `{pred_name}` where load `{name}` is already active; `load_paths` only applies to loads starting in this step"
                        )),
                    ));
                }
            }
        }
        if let Procedure::Harmonic(h) = &step.procedure
            && let Some(p) = h.phases.iter().find(|p| !step.loads.contains(&p.load))
        {
            return Err(context("step", &step.name, Error::Invalid(format!("load `{}` has a phase but the step does not list it", p.load))));
        }
        Ok(())
    }

    /// Add a step at the end, or just before the step named `before`.
    pub fn add_step(&mut self, step: Step, before: Option<&str>) -> Result<()> {
        check_name("step", &step.name)?;
        if self.step(&step.name).is_some() {
            return Err(Error::Invalid(format!("step `{}` already exists", step.name)));
        }
        if self.steps.len() >= MAX_STEPS {
            return Err(Error::Limit(format!("a model holds at most {MAX_STEPS} steps")));
        }
        let at = match before {
            Some(b) => self.step_index(b)?,
            None => self.steps.len(),
        };
        self.check_step(&step, at)?;
        self.steps.insert(at, step);
        Ok(())
    }

    /// Replace a step's definition (procedure, output and table entries), keeping its place.
    pub fn replace_step(&mut self, step: Step) -> Result<()> {
        let at = self.step_index(&step.name)?;
        self.check_step(&step, at)?;
        for later in self.steps.iter().skip(at + 1) {
            if let Procedure::NonlinearStatic(ln) = &later.procedure
                && ln.continues_from.as_deref() == Some(step.name.as_str())
            {
                let Procedure::NonlinearStatic(n) = &step.procedure else {
                    return Err(context(
                        "step",
                        &later.name,
                        Error::Invalid(format!("continues from `{}`, so `{}` must remain a nonlinear_static step", step.name, step.name)),
                    ));
                };
                if n.nonlinear_geometry != ln.nonlinear_geometry {
                    return Err(context(
                        "step",
                        &later.name,
                        Error::Invalid(format!(
                            "continues from `{}`, so both must agree on `nonlinear_geometry` ({} vs {})",
                            step.name, n.nonlinear_geometry, ln.nonlinear_geometry
                        )),
                    ));
                }
                if let Some(load) = ln.load_paths.keys().find(|l| step.loads.contains(*l)) {
                    return Err(context(
                        "step",
                        &later.name,
                        Error::Invalid(format!(
                            "continues from `{}` where load `{load}` would be active; `load_paths` only applies to loads starting in `{}`",
                            step.name, later.name
                        )),
                    ));
                }
            }
        }
        let name = step.name.clone();
        *self.step_mut(&name)? = step;
        Ok(())
    }

    pub fn remove_step(&mut self, name: &str) -> Result<()> {
        let i = self.step_index(name)?;
        let referrers: Vec<String> = self
            .steps
            .iter()
            .filter_map(|s| {
                if let Procedure::NonlinearStatic(n) = &s.procedure
                    && (n.continues_from.as_deref() == Some(name) || n.imperfection.as_ref().is_some_and(|imp| imp.step == name))
                {
                    Some(format!("step `{}`", s.name))
                } else {
                    None
                }
            })
            .collect();
        crate::not_in_use("step", name, referrers)?;
        self.steps.remove(i);
        Ok(())
    }

    /// Make a boundary condition active or inactive in a step.
    pub fn set_boundary_condition_active(&mut self, step: &str, name: &str, active: bool) -> Result<()> {
        require(&self.boundary_conditions, "boundary condition", name)?;
        switch(&mut self.step_mut(step)?.boundary_conditions, name, active);
        Ok(())
    }

    /// Make a load active or inactive in a step.
    pub fn set_load_active(&mut self, step: &str, name: &str, active: bool) -> Result<()> {
        require(&self.loads, "load", name)?;
        if active {
            for later in &self.steps {
                if let Procedure::NonlinearStatic(ln) = &later.procedure
                    && ln.continues_from.as_deref() == Some(step)
                    && ln.load_paths.contains_key(name)
                {
                    return Err(context(
                        "step",
                        &later.name,
                        Error::Invalid(format!(
                            "continues from `{step}` where load `{name}` would be active; `load_paths` only applies to loads starting in `{}`",
                            later.name
                        )),
                    ));
                }
            }
        }
        let step = self.step_mut(step)?;
        switch(&mut step.loads, name, active);
        // A load the step no longer lists takes its own load path with it.
        if !active && let Procedure::NonlinearStatic(n) = &mut step.procedure {
            n.load_paths.remove(name);
        }
        // And its phase.
        if !active && let Procedure::Harmonic(h) = &mut step.procedure {
            h.phases.retain(|p| p.load != name);
        }
        Ok(())
    }
}

fn switch(active: &mut BTreeSet<String>, name: &str, on: bool) {
    if on {
        active.insert(name.to_string());
    } else {
        active.remove(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BoundaryCondition, Set, Target};

    #[test]
    fn a_frequency_range_is_bounded() {
        let cavity = |min_hz, max_hz| Procedure::Cavity { modes: 3, min_hz, max_hz, order: 1 };
        let frequency = |min_hz, max_hz| Procedure::Frequency { modes: 3, min_hz, max_hz };
        for p in [cavity(Some(1e9), Some(MAX_HZ)), frequency(None, Some(MAX_HZ))] {
            assert!(p.validate().is_ok(), "{p:?}");
        }
        // 6.4e161 Hz makes k₀² overflow.
        for p in [cavity(Some(6.4e161), None), cavity(None, Some(2.0 * MAX_HZ)), frequency(Some(1e300), None)] {
            assert!(matches!(p.validate(), Err(Error::Invalid(_))), "{p:?}");
        }
    }

    #[test]
    fn a_driven_sweep_is_bounded() {
        let driven = |start_hz, stop_hz, points, order| Procedure::Driven { start_hz, stop_hz, points, order };
        for p in [driven(1e9, 1e9, 1, 1), driven(1e9, 2e9, 11, 2), driven(1e9, MAX_HZ, MAX_DRIVEN_POINTS, 2)] {
            assert!(p.validate().is_ok(), "{p:?}");
        }
        for p in [
            driven(0.0, 1e9, 3, 2),
            driven(-1.0, 1e9, 3, 2),
            driven(1e9, f64::NAN, 3, 2),
            driven(1e9, 2.0 * MAX_HZ, 3, 2),
            driven(2e9, 1e9, 3, 2),
            driven(1e9, 1e9, 3, 2),
            driven(1e9, 2e9, 0, 2),
            driven(1e9, 2e9, MAX_DRIVEN_POINTS + 1, 2),
            driven(1e9, 2e9, 3, 3),
        ] {
            assert!(matches!(p.validate(), Err(Error::Invalid(_))), "{p:?}");
        }
        assert!(driven(1e9, 2e9, 3, 2).is_electromagnetic() && !driven(1e9, 2e9, 3, 2).is_structural());
    }

    #[test]
    fn a_waveguide_port_is_a_numbered_set_of_faces() {
        let port = |target: Target, port| BoundaryCondition::WaveguidePort { target, port };
        assert!(port(Target::Set("in".into()), 1).validate().is_ok());
        assert!(port(Target::Set("in".into()), crate::MAX_PORTS).validate().is_ok());
        for bad in
            [port(Target::Set("in".into()), 0), port(Target::Set("in".into()), crate::MAX_PORTS + 1), port(Target::ReferencePoint("RP".into()), 1)]
        {
            assert!(bad.validate().is_err(), "{bad:?}");
        }
        assert!(port(Target::Set("in".into()), 1).is_electromagnetic());
    }

    #[test]
    fn open_boundaries_and_sources_validate() {
        let set = || Target::Set("out".into());
        assert!(BoundaryCondition::Absorbing { target: set() }.validate().is_ok());
        assert!(BoundaryCondition::Absorbing { target: Target::ReferencePoint("RP".into()) }.validate().is_err());
        let layer = |reflection| BoundaryCondition::MatchedLayer { target: set(), reflection };
        assert!(layer(1e-6).validate().is_ok() && layer(1e-6).is_electromagnetic() && layer(1e-6).dofs().list().is_empty());
        for r in [0.0, 1.0, -1e-6, f64::NAN, f64::INFINITY] {
            assert!(layer(r).validate().is_err(), "{r}");
        }
        assert!(BoundaryCondition::MatchedLayer { target: Target::ReferencePoint("RP".into()), reflection: 1e-6 }.validate().is_err());

        let dipole = |point, moment| crate::Load::Dipole { point, moment };
        assert!(dipole([0.0; 3], [0.0, 0.0, 1e-3]).validate().is_ok() && dipole([0.0; 3], [0.0, 0.0, 1e-3]).is_electromagnetic());
        for (p, m) in [([0.0; 3], [0.0; 3]), ([f64::NAN, 0.0, 0.0], [1.0, 0.0, 0.0]), ([0.0; 3], [f64::INFINITY, 0.0, 0.0])] {
            assert!(dipole(p, m).validate().is_err(), "{p:?} {m:?}");
        }
        let wave = |direction, field| crate::Load::PlaneWave { direction, field };
        assert!(wave([0.0, 0.0, -2.0], [1.0, 0.0, 0.0]).validate().is_ok());
        assert!(wave([1.0, 1.0, 0.0], [1e300, -1e300, 0.0]).validate().is_ok(), "no square overflows");
        assert!(wave([1.0, 0.0, 0.0], [0.0, 1e200, 0.0]).validate().is_ok(), "across");
        for (d, e) in [
            ([0.0; 3], [1.0, 0.0, 0.0]),
            ([0.0, 0.0, 1.0], [0.0; 3]),
            ([0.0, 0.0, 1.0], [1.0, 0.0, 1e-3]),
            ([1.0, 0.0, 0.0], [1e-200, 1e200, 0.0]),
            ([0.0, 0.0, f64::NAN], [1.0, 0.0, 0.0]),
        ] {
            assert!(wave(d, e).validate().is_err(), "{d:?} {e:?}");
        }
        assert_eq!(wave([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]).kind(), "plane_wave");
    }

    #[test]
    fn an_inlet_ramp_is_a_positive_finite_time() {
        let fluid = |inlet_ramp| Procedure::Fluid {
            domain: "Flow".into(),
            end_time: Some(1.0),
            steps: None,
            time_step: None,
            frames: 1,
            magic: None,
            sigma: None,
            collision: None,
            turbulence: None,
            steady: None,
            walls: WallTreatment::Halfway,
            inlet_ramp,
            trace_bulk_one: false,
        };
        assert!(fluid(None).validate().is_ok());
        assert!(fluid(Some(2.0)).validate().is_ok());
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(fluid(Some(bad)).validate().is_err(), "the inlet ramp {bad} was accepted");
        }
    }

    #[test]
    fn steps_keep_order_and_an_explicit_table() {
        let mut m = Model::default();
        m.add_set("base", Set { nodes: vec![1], ..Set::default() }).unwrap();
        m.add_boundary_condition("fix", BoundaryCondition::Fixed { target: Target::Set("base".into()) }).unwrap();
        m.add_step(Step::new("Load", Procedure::Static {}), None).unwrap();
        m.add_step(Step::new("Modes", Procedure::Frequency { modes: 10, min_hz: None, max_hz: None }), Some("Load")).unwrap();
        assert_eq!(m.steps().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Modes", "Load"]);
        assert!(m.add_step(Step::new("Load", Procedure::Static {}), None).is_err());
        assert!(m.add_step(Step::new("X", Procedure::Static {}), Some("Nope")).is_err());
        assert!(m.add_step(Step::new("Y", Procedure::Frequency { modes: 0, min_hz: None, max_hz: None }), None).is_err());
        assert!(m.add_step(Step::new("Y", Procedure::Frequency { modes: 5, min_hz: Some(10.0), max_hz: Some(1.0) }), None).is_err());
        assert!(serde_json::from_value::<Procedure>(serde_json::json!({"type": "static", "modes": 3})).is_err(), "typos are errors");

        m.set_boundary_condition_active("Load", "fix", true).unwrap();
        assert!(m.step("Load").unwrap().boundary_conditions.contains("fix"));
        assert!(m.step("Modes").unwrap().boundary_conditions.is_empty(), "no propagation");
        assert!(m.set_boundary_condition_active("Load", "nope", true).is_err());
        assert!(m.set_load_active("Load", "fix", true).is_err(), "loads and boundary conditions are separate");

        // Nothing still referred to can be deleted: the set by the boundary condition, the
        // boundary condition by the step that lists it.
        assert!(matches!(m.remove_set("base"), Err(Error::InUse(_))));
        assert!(m.remove_boundary_condition("fix").unwrap_err().to_string().contains("step `Load`"));
        m.set_boundary_condition_active("Load", "fix", false).unwrap();
        m.remove_boundary_condition("fix").unwrap();
        m.remove_set("base").unwrap();
        m.remove_step("Modes").unwrap();
        assert_eq!(m.steps().len(), 1);
    }

    #[test]
    fn explicit_steps_validate_and_hold_their_sets() {
        let mut m = Model::default();
        m.add_set("front", Set { nodes: vec![1], ..Set::default() }).unwrap();
        let json = serde_json::json!({
            "type": "explicit_dynamic", "end_time": 1e-3, "history_nodes": "front",
            "initial_velocities": [{"set": "front", "velocity": [-10, 0, 0]}],
            "rigid_walls": [{"set": "front", "point": [0, 0, 0], "normal": [1, 0, 0], "friction": {"static": 0.2}}],
            "hourglass": {"type": "stiffness"}
        });
        let p: Procedure = serde_json::from_value(json).unwrap();
        let Procedure::ExplicitDynamic(e) = &p else { panic!("{p:?}") };
        assert_eq!((e.dt_scale, e.hourglass.kind, e.hourglass.coefficient), (0.9, HourglassKind::Stiffness, 0.1));
        assert_eq!(e.bulk_viscosity, BulkViscosity { linear: 0.06, quadratic: 1.5 });
        assert!((e.output_interval() - 5e-5).abs() < 1e-18 && (e.history_interval() - 1e-6).abs() < 1e-18);
        let back: Procedure = serde_json::from_value(serde_json::to_value(&p).unwrap()).unwrap();
        assert_eq!(back, p);
        m.add_step(Step::new("Impact", p.clone()), None).unwrap();
        assert!(matches!(m.remove_set("front"), Err(Error::InUse(_))), "the step refers to the set");
        assert!(m.add_step(Step::new("Impact", p), None).is_err(), "names stay unique");
        let missing = serde_json::json!({"type": "explicit_dynamic", "end_time": 1.0, "history_nodes": "nope"});
        assert!(m.add_step(Step::new("Bad", serde_json::from_value(missing).unwrap()), None).is_err());

        let base = ExplicitDynamic::new(1.0);
        let bad = [
            ExplicitDynamic { end_time: 0.0, ..base.clone() },
            ExplicitDynamic { end_time: f64::NAN, ..base.clone() },
            ExplicitDynamic { dt_scale: 1.5, ..base.clone() },
            ExplicitDynamic { dt_scale: 0.0, ..base.clone() },
            ExplicitDynamic { max_increments: 0, ..base.clone() },
            ExplicitDynamic { output_interval: Some(1e-9), ..base.clone() },
            ExplicitDynamic { history_interval: Some(-1.0), ..base.clone() },
            ExplicitDynamic {
                rigid_walls: vec![RigidWall { set: "front".into(), point: [0.0; 3], normal: [0.0; 3], friction: Friction::NONE }],
                ..base.clone()
            },
            ExplicitDynamic {
                rigid_walls: vec![RigidWall { set: "front".into(), point: [0.0; 3], normal: [1.0, 0.0, 0.0], friction: Friction::coulomb(f64::NAN) }],
                ..base.clone()
            },
            ExplicitDynamic {
                initial_velocities: vec![InitialVelocity { set: "front".into(), velocity: [f64::INFINITY, 0.0, 0.0] }],
                ..base.clone()
            },
            ExplicitDynamic { hourglass: Hourglass { kind: HourglassKind::Viscous, coefficient: 2.0 }, ..base.clone() },
            ExplicitDynamic { bulk_viscosity: BulkViscosity { linear: -1.0, quadratic: 1.0 }, ..base.clone() },
            ExplicitDynamic { mass_scaling: Some(MassScaling { target_increment: 0.0, set: None }), ..base.clone() },
            ExplicitDynamic { mass_scaling: Some(MassScaling { target_increment: f64::NAN, set: None }), ..base.clone() },
            ExplicitDynamic { mass_scaling: Some(MassScaling { target_increment: 2.0, set: None }), ..base.clone() },
        ];
        for b in bad {
            assert!(Procedure::ExplicitDynamic(b.clone()).validate().is_err(), "{b:?}");
        }
        assert!(serde_json::from_value::<Procedure>(serde_json::json!({"type": "explicit_dynamic", "end_time": 1, "dt": 2})).is_err());
    }

    #[test]
    fn nonlinear_static_steps_validate_their_controls() {
        let p: Procedure = serde_json::from_value(serde_json::json!({"type": "nonlinear_static"})).unwrap();
        assert_eq!(p, Procedure::NonlinearStatic(NonlinearStatic::default()));
        assert_eq!(p.name(), "nonlinear_static");
        assert!(p.validate().is_ok() && p.is_structural() && !p.is_dynamic());
        assert_eq!(p.default_output(), Procedure::Static {}.default_output());
        let p: Procedure = serde_json::from_value(serde_json::json!({
            "type": "nonlinear_static", "nonlinear_geometry": false, "initial_increment": 0.5, "min_increment": 0.01,
            "max_increments": 20, "max_iterations": 8, "tolerances": {"force": 1e-4}, "line_search": true
        }))
        .unwrap();
        let Procedure::NonlinearStatic(n) = &p else { panic!("{p:?}") };
        assert_eq!((n.nonlinear_geometry, n.max_increment, n.tolerances.force, n.tolerances.energy), (false, 1.0, 1e-4, 1e-10));
        let back: Procedure = serde_json::from_value(serde_json::to_value(&p).unwrap()).unwrap();
        assert_eq!(back, p);
        let base = NonlinearStatic::default();
        let bad = [
            NonlinearStatic { initial_increment: 0.0, ..base.clone() },
            NonlinearStatic { initial_increment: f64::NAN, ..base.clone() },
            NonlinearStatic { initial_increment: 2.0, max_increment: 2.0, ..base.clone() },
            NonlinearStatic { min_increment: 0.5, initial_increment: 0.1, ..base.clone() },
            NonlinearStatic { max_increment: 0.05, ..base.clone() },
            NonlinearStatic { max_increments: 0, ..base.clone() },
            NonlinearStatic { max_increments: MAX_NONLINEAR_INCREMENTS + 1, ..base.clone() },
            NonlinearStatic { max_iterations: 0, ..base.clone() },
            NonlinearStatic { max_iterations: u32::MAX, ..base.clone() },
            NonlinearStatic { tolerances: Tolerances { force: 0.0, ..Tolerances::default() }, ..base.clone() },
            NonlinearStatic { tolerances: Tolerances { energy: f64::INFINITY, ..Tolerances::default() }, ..base.clone() },
            NonlinearStatic { tolerances: Tolerances { displacement: 1.0, ..Tolerances::default() }, ..base.clone() },
        ];
        for b in bad {
            assert!(Procedure::NonlinearStatic(b.clone()).validate().is_err(), "{b:?}");
        }
        assert!(serde_json::from_value::<Procedure>(serde_json::json!({"type": "nonlinear_static", "nlgeom": true})).is_err());
        // A load path: up, down through zero, back to zero.
        let cyclic = NonlinearStatic { load_path: Some(vec![[0.0, 0.0], [0.25, 1.0], [0.75, -1.0], [1.0, 0.0]]), ..base.clone() };
        assert!(Procedure::NonlinearStatic(cyclic.clone()).validate().is_ok());
        for (t, f) in [(0.0, 0.0), (0.125, 0.5), (0.25, 1.0), (0.5, 0.0), (0.75, -1.0), (0.875, -0.5), (1.0, 0.0)] {
            assert!((cyclic.load_factor(t) - f).abs() < 1e-15, "{t}: {}", cyclic.load_factor(t));
        }
        assert_eq!((cyclic.next_turn(0.0), cyclic.next_turn(0.25), cyclic.next_turn(0.3), cyclic.next_turn(0.75)), (0.25, 0.75, 0.75, 1.0));
        assert_eq!((base.load_factor(0.3), base.next_turn(0.3)), (0.3, 1.0));
        for path in [
            vec![[0.0, 0.0]],
            vec![[0.0, 0.5], [1.0, 1.0]],
            vec![[0.0, 0.0], [0.9, 1.0]],
            vec![[0.0, 0.0], [0.5, 1.0], [0.5, 2.0], [1.0, 0.0]],
            vec![[0.0, 0.0], [0.5, f64::NAN], [1.0, 0.0]],
            vec![[0.0, 0.0]; MAX_LOAD_PATH_POINTS + 1],
        ] {
            assert!(Procedure::NonlinearStatic(NonlinearStatic { load_path: Some(path.clone()), ..base.clone() }).validate().is_err(), "{path:?}");
            let single = NonlinearStatic { load_paths: BTreeMap::from([("q".to_string(), path.clone())]), ..base.clone() };
            assert!(Procedure::NonlinearStatic(single).validate().is_err(), "{path:?}");
        }
    }

    /// Load paths of single loads: a held preload and a shear that waits for it; increments end
    /// at every load's points.
    #[test]
    fn load_paths_of_single_loads() {
        let held = vec![[0.0, 0.0], [0.4, 1.0], [1.0, 1.0]];
        let later = vec![[0.0, 0.0], [0.4, 0.0], [0.7, 0.5], [1.0, 1.0]];
        let n = NonlinearStatic {
            load_paths: BTreeMap::from([("p".to_string(), held.clone()), ("q".to_string(), later.clone())]),
            ..NonlinearStatic::default()
        };
        assert!(Procedure::NonlinearStatic(n.clone()).validate().is_ok());
        for (t, p, q) in [(0.0, 0.0, 0.0), (0.2, 0.5, 0.0), (0.4, 1.0, 0.0), (0.85, 1.0, 0.75), (1.0, 1.0, 1.0)] {
            let got = (curve_value(&held, t), curve_value(&later, t));
            assert!((got.0 - p).abs() < 1e-15 && (got.1 - q).abs() < 1e-15, "{t}: {got:?}");
        }
        assert_eq!((n.next_turn(0.0), n.next_turn(0.4), n.next_turn(0.5), n.next_turn(0.7)), (0.4, 0.7, 0.7, 1.0));
        // Not with one path for the whole step, nor with arc-length control, nor too many.
        let both = NonlinearStatic { load_path: Some(held.clone()), ..n.clone() };
        let arc = NonlinearStatic { arc_length: Some(ArcLength::default()), ..n.clone() };
        let many = NonlinearStatic { load_paths: (0..=MAX_LOAD_PATHS).map(|i| (format!("l{i}"), held.clone())).collect(), ..n.clone() };
        for bad in [both, arc, many] {
            assert!(Procedure::NonlinearStatic(bad).validate().is_err());
        }
        // The JSON form, and its absence when no load has a path.
        let json = serde_json::to_value(Procedure::NonlinearStatic(n.clone())).unwrap();
        assert_eq!(json["load_paths"]["q"][2], serde_json::json!([0.7, 0.5]));
        let plain = serde_json::to_value(Procedure::NonlinearStatic(NonlinearStatic::default())).unwrap();
        assert!(plain.get("load_paths").is_none());
    }

    /// A hydrostatic pressure without `gravity` or `up` reads the model's gravity loads, in the
    /// step or not: changing one changes the step's inputs (so a solved result is stale), and
    /// only then.
    #[test]
    fn step_inputs_hold_the_gravity_a_hydrostatic_pressure_reads() {
        let hydrostatic = |gravity, up| crate::Load::HydrostaticPressure { set: "s".into(), density: 1000.0, level: 1.0, gravity, up };
        let inputs = |m: &Model| serde_json::to_string(&m.step_inputs("Static").unwrap()).unwrap();
        let g = |a: [f64; 3]| crate::Load::Gravity { acceleration: a, set: None };
        // Whether changing the gravity `g`, which no step lists, changes the inputs of "Static".
        let changes = |water: Option<crate::Load>| {
            let mut m = Model::default();
            m.add_set("s", Set { nodes: vec![1], ..Set::default() }).unwrap();
            m.add_load("g", g([0.0, 0.0, -9.81])).unwrap();
            let mut step = Step::new("Static", Procedure::Static {});
            if let Some(w) = water {
                m.add_load("water", w).unwrap();
                step.loads.insert("water".into());
            }
            m.add_step(step, None).unwrap();
            let before = inputs(&m);
            m.replace_load("g", g([0.0, -9.81, 0.0])).unwrap();
            before != inputs(&m)
        };
        assert!(changes(Some(hydrostatic(None, None))), "gravity and up from the model");
        assert!(changes(Some(hydrostatic(Some(9.81), None))), "up from the model");
        assert!(changes(Some(hydrostatic(None, Some([0.0, 0.0, 1.0])))), "gravity from the model");
        assert!(!changes(Some(hydrostatic(Some(9.81), Some([0.0, 0.0, 1.0])))), "both given");
        assert!(!changes(None), "no hydrostatic pressure");
        // Without the case, the serialized inputs name no model gravity.
        let mut m = Model::default();
        m.add_step(Step::new("Static", Procedure::Static {}), None).unwrap();
        assert!(!inputs(&m).contains("model_gravity"));
    }

    /// A load path names a load of its step; switching the load off drops its path.
    #[test]
    fn load_paths_name_loads_of_their_step() {
        let mut m = Model::default();
        m.add_set("s", Set { nodes: vec![1], ..Set::default() }).unwrap();
        m.add_load("q", crate::Load::Pressure { set: "s".into(), magnitude: 1.0 }).unwrap();
        let path = vec![[0.0, 0.0], [1.0, 1.0]];
        let n = NonlinearStatic { load_paths: BTreeMap::from([("q".to_string(), path)]), ..NonlinearStatic::default() };
        assert!(m.add_step(Step::new("Bad", Procedure::NonlinearStatic(n.clone())), None).is_err());
        let mut step = Step::new("Go", Procedure::NonlinearStatic(n));
        step.loads.insert("q".into());
        m.add_step(step, None).unwrap();
        m.set_load_active("Go", "q", false).unwrap();
        let Some(Procedure::NonlinearStatic(n)) = m.step("Go").map(|s| &s.procedure) else { panic!("step") };
        assert!(n.load_paths.is_empty());
    }

    #[test]
    fn heat_transfer_procedures() {
        let steady: Procedure = serde_json::from_value(serde_json::json!({"type": "heat_transfer"})).unwrap();
        assert_eq!(steady, Procedure::HeatTransfer { transient: None });
        assert!(steady.is_thermal() && steady.validate().is_ok());
        assert_eq!(steady.default_output(), [OutputVariable::Temperature, OutputVariable::HeatFlux].into_iter().collect());
        let t: Procedure =
            serde_json::from_value(serde_json::json!({"type": "heat_transfer", "transient": {"end_time": 10, "increment": 0.3}})).unwrap();
        let Procedure::HeatTransfer { transient: Some(tr) } = t else { panic!() };
        // From 0 °C by default.
        assert_eq!((tr.theta, tr.initial_temperature, tr.increments()), (1.0, 273.15, 34));
        assert_eq!(Transient::new(1.0, 0.25).increments(), 4);
        for bad in [
            Transient { theta: 0.4, ..Transient::new(1.0, 0.1) },
            Transient { theta: f64::NAN, ..Transient::new(1.0, 0.1) },
            Transient::new(1.0, 0.0),
            Transient::new(-1.0, 0.1),
            Transient::new(1e300, 1e-300),
            Transient { initial_temperature: f64::INFINITY, ..Transient::new(1.0, 0.1) },
        ] {
            assert!(Procedure::HeatTransfer { transient: Some(bad) }.validate().is_err(), "{bad:?}");
        }
        let coupled: Procedure = serde_json::from_value(serde_json::json!({"type": "coupled_temperature_displacement"})).unwrap();
        assert!(coupled.is_thermal() && coupled.default_output().contains(&OutputVariable::Stress));
        assert_eq!(coupled.name(), "coupled_temperature_displacement");
    }

    /// A harmonic sweep is bounded, ordered and damped by non-negative numbers; its defaults are
    /// one point, even spacing and no damping, and it writes displacements.
    #[test]
    fn a_harmonic_sweep_is_bounded() {
        let p: Procedure = serde_json::from_value(serde_json::json!({"type": "harmonic", "start_hz": 10, "stop_hz": 10})).unwrap();
        assert_eq!(p, Procedure::Harmonic(Harmonic::new(10.0, 10.0, 1)));
        assert_eq!(p.name(), "harmonic");
        assert!(p.validate().is_ok() && p.is_structural() && !p.is_thermal() && !p.is_electromagnetic() && !p.is_dynamic());
        assert_eq!(p.default_output(), [OutputVariable::Displacement].into_iter().collect());
        // It keeps displacements only: asking for anything else warns (check).
        let computed: Vec<bool> = OutputVariable::ALL.iter().map(|v| v.computed_by(&p)).collect();
        assert_eq!(computed, [true, false, false, false]);
        // Written without its defaults, read back the same.
        let written = serde_json::to_value(&p).unwrap();
        assert_eq!(written, serde_json::json!({"type": "harmonic", "start_hz": 10.0, "stop_hz": 10.0, "points": 1}));
        let full = serde_json::json!({
            "type": "harmonic", "start_hz": 1, "stop_hz": 100, "points": 3, "spacing": "log",
            "damping": {"alpha": 0.5, "beta": 1e-4, "structural": 0.02}, "phases": [{"load": "push", "phase": 1.5}]
        });
        let p: Procedure = serde_json::from_value(full).unwrap();
        let Procedure::Harmonic(h) = &p else { panic!("{p:?}") };
        assert_eq!(serde_json::from_value::<Procedure>(serde_json::to_value(&p).unwrap()).unwrap(), p);
        assert_eq!((h.phase("push"), h.phase("other")), (1.5, 0.0));
        assert!(serde_json::from_value::<Procedure>(serde_json::json!({"type": "harmonic", "start_hz": 1, "stop_hz": 2, "dt": 1})).is_err());
        assert!(
            serde_json::from_value::<Procedure>(serde_json::json!({"type": "harmonic", "start_hz": 1, "stop_hz": 2, "damping": {"zeta": 1}}))
                .is_err()
        );

        let sweep = |start_hz, stop_hz, points| Harmonic::new(start_hz, stop_hz, points);
        for h in [sweep(1.0, 1.0, 1), sweep(1.0, 2.0, 2), sweep(1e-3, MAX_HZ, MAX_HARMONIC_POINTS)] {
            assert!(h.validate().is_ok(), "{h:?}");
        }
        let damped = |alpha, beta, structural| Harmonic { damping: Damping { alpha, beta, structural }, ..sweep(1.0, 2.0, 2) };
        let phased = |phases: &[(&str, f64)]| Harmonic {
            phases: phases.iter().map(|(load, phase)| LoadPhase { load: load.to_string(), phase: *phase }).collect(),
            ..sweep(1.0, 2.0, 2)
        };
        for h in [
            sweep(0.0, 1.0, 2),
            sweep(-1.0, 1.0, 2),
            sweep(f64::NAN, 1.0, 2),
            sweep(1.0, f64::INFINITY, 2),
            sweep(1.0, 2.0 * MAX_HZ, 2),
            // Reversed, one point over a range, several points at one frequency.
            sweep(2.0, 1.0, 2),
            sweep(1.0, 2.0, 1),
            sweep(1.0, 1.0, 2),
            sweep(1.0, 2.0, 0),
            sweep(1.0, 2.0, MAX_HARMONIC_POINTS + 1),
            damped(-1.0, 0.0, 0.0),
            damped(0.0, -1e-9, 0.0),
            damped(0.0, 0.0, f64::NAN),
            damped(0.0, 0.0, 2.0 * MAX_DAMPING),
            phased(&[("push", f64::INFINITY)]),
            phased(&[("push", 0.5), ("push", 1.0)]),
        ] {
            assert!(Procedure::Harmonic(h.clone()).validate().is_err(), "{h:?}");
        }
    }

    /// The one damping type serves the frequency and the time domain: Rayleigh α and β alone for a
    /// step without a frequency, the same bounds, a loss factor refused there by name.
    #[test]
    fn damping_serves_the_harmonic_and_the_time_domain() {
        assert_eq!(Damping::rayleigh(2.0, 1e-6), Damping { alpha: 2.0, beta: 1e-6, structural: 0.0 });
        assert!(Damping::default().is_undamped() && !Damping::rayleigh(0.0, 1e-6).is_undamped());
        for ok in [Damping::default(), Damping::rayleigh(2.0, 1e-6), Damping::rayleigh(MAX_DAMPING, 0.0)] {
            assert!(ok.validate_viscous().is_ok() && ok.validate().is_ok(), "{ok:?}");
        }
        let loss = Damping { structural: 0.02, ..Damping::rayleigh(1.0, 0.0) };
        assert!(loss.validate().is_ok());
        let e = loss.validate_viscous().unwrap_err().to_string();
        assert!(e.contains("structural loss factor 0.02") && e.contains("harmonic"), "{e}");
        for bad in [Damping::rayleigh(-1.0, 0.0), Damping::rayleigh(0.0, f64::NAN), Damping::rayleigh(2.0 * MAX_DAMPING, 0.0)] {
            assert!(bad.validate_viscous().is_err() && bad.validate().is_err(), "{bad:?}");
        }
    }
    /// The sweep's frequencies: evenly spaced, or in a constant ratio, ending on the stop exactly.
    #[test]
    fn harmonic_frequencies_are_spaced_from_start_to_stop() {
        assert_eq!(Harmonic::new(10.0, 30.0, 5).frequencies(), [10.0, 15.0, 20.0, 25.0, 30.0]);
        assert_eq!(Harmonic::new(7.0, 7.0, 1).frequencies(), [7.0]);
        // 1, 10, 100, 1000 Hz: a ratio of 10 from one to the next.
        let log = Harmonic { spacing: Spacing::Log, ..Harmonic::new(1.0, 1000.0, 4) }.frequencies();
        for (f, want) in log.iter().zip([1.0, 10.0, 100.0, 1000.0]) {
            assert!((f - want).abs() <= 1e-12 * want, "{log:?}");
        }
        assert_eq!(log.last(), Some(&1000.0));
        // Wide logarithmic span where stop_hz / start_hz would overflow f64::MAX must stay finite.
        let wide = Harmonic { spacing: Spacing::Log, ..Harmonic::new(1e-250, 1e76, 3) }.frequencies();
        assert_eq!(wide[0], 1e-250);
        assert_eq!(wide[2], 1e76);
        assert!(wide[1].is_finite() && (wide[1] / 1e-87 - 1.0).abs() < 1e-12, "{wide:?}");
    }

    /// A phase names a load of its step; switching the load off drops its phase.
    #[test]
    fn phases_name_loads_of_their_step() {
        let mut m = Model::default();
        m.add_set("s", Set { nodes: vec![1], ..Set::default() }).unwrap();
        m.add_load("q", crate::Load::Pressure { set: "s".into(), magnitude: 1.0 }).unwrap();
        let h = Harmonic { phases: vec![LoadPhase { load: "q".into(), phase: 0.25 }], ..Harmonic::new(1.0, 2.0, 2) };
        let e = m.add_step(Step::new("Bad", Procedure::Harmonic(h.clone())), None).unwrap_err().to_string();
        assert!(e.contains("load `q` has a phase but the step does not list it"), "{e}");
        let mut step = Step::new("Shake", Procedure::Harmonic(h));
        step.loads.insert("q".into());
        m.add_step(step, None).unwrap();
        // A renamed load keeps its phase.
        m.rename(crate::rename::Kind::Load, "q", "push").unwrap();
        let Some(Procedure::Harmonic(h)) = m.step("Shake").map(|s| &s.procedure) else { panic!("step") };
        assert_eq!(h.phases, [LoadPhase { load: "push".into(), phase: 0.25 }]);
        m.set_load_active("Shake", "push", false).unwrap();
        let Some(Procedure::Harmonic(h)) = m.step("Shake").map(|s| &s.procedure) else { panic!("step") };
        assert!(h.phases.is_empty());
    }

    /// An implicit dynamic step: its defaults (average acceleration, undamped, a twentieth of
    /// the step between frames), its increments, Newmark's β and γ of its HHT-α, and every bound.
    #[test]
    fn implicit_dynamic_procedures() {
        let p: Procedure = serde_json::from_value(serde_json::json!({"type": "implicit_dynamic", "end_time": 1, "increment": 0.01})).unwrap();
        assert_eq!(p, Procedure::ImplicitDynamic(ImplicitDynamic::new(1.0, 0.01)));
        assert_eq!(p.name(), "implicit_dynamic");
        assert!(p.validate().is_ok() && p.is_dynamic() && p.is_structural() && !p.is_thermal() && !p.is_electromagnetic());
        assert_eq!(p.default_output(), [OutputVariable::Displacement, OutputVariable::Stress].into_iter().collect());
        // Written without its defaults, read back the same.
        assert_eq!(serde_json::to_value(&p).unwrap(), serde_json::json!({"type": "implicit_dynamic", "end_time": 1.0, "increment": 0.01}));
        let full = serde_json::json!({
            "type": "implicit_dynamic", "end_time": 2, "increment": 0.1, "hht_alpha": -0.1, "damping": {"alpha": 0.5, "beta": 1e-4},
            "output_interval": 0.4, "history_interval": 0.2, "history_nodes": "tip", "initial_velocities": [{"set": "all", "velocity": [1, 0, 0]}]
        });
        let p: Procedure = serde_json::from_value(full).unwrap();
        assert_eq!(serde_json::from_value::<Procedure>(serde_json::to_value(&p).unwrap()).unwrap(), p);
        assert_eq!(p.sets().collect::<Vec<_>>(), ["tip", "all"]);
        let Procedure::ImplicitDynamic(d) = &p else { panic!("{p:?}") };
        // HHT-α: β = (1 − α)²/4 = 0.3025, γ = ½ − α = 0.6; α = 0 is β = ¼, γ = ½.
        let (beta, gamma) = d.newmark();
        assert!((beta - 0.3025).abs() < 1e-15 && (gamma - 0.6).abs() < 1e-15, "{beta} {gamma}");
        assert_eq!(ImplicitDynamic::new(1.0, 0.1).newmark(), (0.25, 0.5));
        // 20 increments of 0.1; frames every 4, history every 2.
        assert_eq!((d.increments(), d.output_stride(), d.history_stride()), (20, 4, 2));
        for bad in [json_step(serde_json::json!({"dt": 1})), json_step(serde_json::json!({"damping": {"zeta": 0.1}}))] {
            assert!(serde_json::from_value::<Procedure>(bad).is_err());
        }
        // ⌈1 / 0.3⌉ = 4 increments of 0.25; round-off left of a division is not one more.
        let d = ImplicitDynamic::new(1.0, 0.3);
        assert_eq!((d.increments(), d.time_increment()), (4, 0.25));
        assert_eq!(ImplicitDynamic::new(0.3, 0.1).increments(), 3);
        // A twentieth of the step between frames by default, a thousandth between history
        // samples (here less than an increment: every increment), never more than the step.
        let d = ImplicitDynamic::new(1.0, 0.01);
        assert_eq!((d.output_stride(), d.history_stride()), (5, 1));
        let d = ImplicitDynamic { output_interval: Some(0.024), history_interval: Some(5.0), ..ImplicitDynamic::new(1.0, 0.01) };
        assert_eq!((d.output_stride(), d.history_stride()), (2, 100));

        let base = ImplicitDynamic::new(1.0, 0.01);
        for bad in [
            ImplicitDynamic::new(-1.0, 0.01),
            ImplicitDynamic::new(1.0, 0.0),
            ImplicitDynamic::new(f64::INFINITY, 0.01),
            ImplicitDynamic::new(1e300, 1e-300),
            ImplicitDynamic::new(2.0, 1e-6),
            ImplicitDynamic { hht_alpha: 0.1, ..base.clone() },
            ImplicitDynamic { hht_alpha: -0.34, ..base.clone() },
            ImplicitDynamic { hht_alpha: f64::NAN, ..base.clone() },
            ImplicitDynamic { damping: Damping::rayleigh(-1.0, 0.0), ..base.clone() },
            ImplicitDynamic { damping: Damping::rayleigh(0.0, f64::NAN), ..base.clone() },
            ImplicitDynamic { damping: Damping::rayleigh(f64::INFINITY, 0.0), ..base.clone() },
            ImplicitDynamic { damping: Damping { structural: 0.02, ..Damping::rayleigh(1.0, 0.0) }, ..base.clone() },
            ImplicitDynamic { output_interval: Some(1e-300), ..base.clone() },
            ImplicitDynamic { history_interval: Some(-1.0), ..base.clone() },
            ImplicitDynamic { initial_velocities: vec![InitialVelocity { set: "s".into(), velocity: [f64::NAN, 0.0, 0.0] }], ..base.clone() },
        ] {
            assert!(Procedure::ImplicitDynamic(bad.clone()).validate().is_err(), "{bad:?}");
        }
        // The bounds themselves are taken.
        for good in [
            ImplicitDynamic { hht_alpha: MIN_HHT_ALPHA, ..base.clone() },
            ImplicitDynamic { damping: Damping::rayleigh(MAX_DAMPING, 0.0), ..base.clone() },
            ImplicitDynamic::new(1.0, 1.0 / MAX_IMPLICIT_INCREMENTS as f64),
        ] {
            assert!(good.validate().is_ok(), "{good:?}");
        }
    }

    /// An implicit dynamic step's JSON with `extra` fields added.
    fn json_step(extra: serde_json::Value) -> serde_json::Value {
        let mut v = serde_json::json!({"type": "implicit_dynamic", "end_time": 1, "increment": 0.1});
        if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
            o.extend(e.clone());
        }
        v
    }

    #[test]
    fn continued_nonlinear_steps_validate_order_geometry_rename_and_inputs() {
        let mut m = Model::default();
        m.add_set("s", Set { nodes: vec![1], ..Set::default() }).unwrap();
        m.add_load("p", crate::Load::Pressure { set: "s".into(), magnitude: 1.0 }).unwrap();
        m.add_load("q", crate::Load::Pressure { set: "s".into(), magnitude: 2.0 }).unwrap();
        m.add_step(Step::new("Lin", Procedure::Static {}), None).unwrap();
        let mut s1 = Step::new("Preload", Procedure::NonlinearStatic(NonlinearStatic { nonlinear_geometry: false, ..NonlinearStatic::default() }));
        s1.loads.insert("p".into());
        m.add_step(s1, None).unwrap();
        let cont = |from: &str| NonlinearStatic { nonlinear_geometry: false, continues_from: Some(from.into()), ..NonlinearStatic::default() };
        // Invalid targets: self, missing, non-nonlinear_static, later step, mismatched geometry, imperfection, scheduled preload.
        assert!(m.add_step(Step::new("SelfRef", Procedure::NonlinearStatic(cont("SelfRef"))), None).is_err());
        assert!(m.add_step(Step::new("Missing", Procedure::NonlinearStatic(cont("Nope"))), None).is_err());
        assert!(m.add_step(Step::new("FromLin", Procedure::NonlinearStatic(cont("Lin"))), None).is_err());
        assert!(m.add_step(Step::new("Before", Procedure::NonlinearStatic(cont("Preload"))), Some("Preload")).is_err());
        let mismatch = NonlinearStatic { nonlinear_geometry: true, continues_from: Some("Preload".into()), ..NonlinearStatic::default() };
        assert!(m.add_step(Step::new("Mismatch", Procedure::NonlinearStatic(mismatch)), None).is_err());
        let with_imp = NonlinearStatic { imperfection: Some(Imperfection { step: "Lin".into(), mode: 1, scale: 0.1 }), ..cont("Preload") };
        assert!(m.add_step(Step::new("Imp", Procedure::NonlinearStatic(with_imp)), None).is_err());
        let mut sched = Step::new(
            "Sched",
            Procedure::NonlinearStatic(NonlinearStatic {
                load_paths: BTreeMap::from([("p".to_string(), vec![[0.0, 0.0], [1.0, 1.0]])]),
                ..cont("Preload")
            }),
        );
        sched.loads.insert("p".into());
        assert!(m.add_step(sched, None).is_err());

        // Valid continuation.
        let mut s2 = Step::new("Service", Procedure::NonlinearStatic(cont("Preload")));
        s2.loads.insert("p".into());
        s2.loads.insert("q".into());
        m.add_step(s2, None).unwrap();

        // Preload cannot be removed, nor switched to nonlinear_geometry=true, while Service continues from it.
        assert!(matches!(m.remove_step("Preload"), Err(Error::InUse(_))));
        assert!(
            m.replace_step(Step::new(
                "Preload",
                Procedure::NonlinearStatic(NonlinearStatic { nonlinear_geometry: true, ..NonlinearStatic::default() })
            ))
            .is_err()
        );
        // Step inputs of Service include Preload's inputs.
        let before = serde_json::to_vec(&m.step_inputs("Service").unwrap()).unwrap();
        m.replace_load("p", crate::Load::Pressure { set: "s".into(), magnitude: 5.0 }).unwrap();
        let after = serde_json::to_vec(&m.step_inputs("Service").unwrap()).unwrap();
        assert_ne!(before, after);
        // A load only the predecessor uses counts too: Service's own loads do not change.
        m.add_load("r", crate::Load::Pressure { set: "s".into(), magnitude: 3.0 }).unwrap();
        m.set_load_active("Preload", "r", true).unwrap();
        let before = serde_json::to_vec(&m.step_inputs("Service").unwrap()).unwrap();
        m.replace_load("r", crate::Load::Pressure { set: "s".into(), magnitude: 7.0 }).unwrap();
        let after = serde_json::to_vec(&m.step_inputs("Service").unwrap()).unwrap();
        assert_ne!(before, after);
        // Rename Preload -> Tighten rewrites Service.continues_from.
        m.rename(crate::rename::Kind::Step, "Preload", "Tighten").unwrap();
        let Procedure::NonlinearStatic(sn) = &m.step("Service").unwrap().procedure else { panic!() };
        assert_eq!(sn.continues_from.as_deref(), Some("Tighten"));
    }

    /// A chain writes the model-wide inputs once, not once per link.
    #[test]
    fn a_continuation_chain_writes_the_shared_inputs_once() {
        let mut m = Model::default();
        for label in 1..=300 {
            m.set_node(label, [f64::from(label), 0.0, 0.0]).unwrap();
        }
        let nonlinear = |from: Option<&str>| {
            Procedure::NonlinearStatic(NonlinearStatic {
                nonlinear_geometry: false,
                continues_from: from.map(Into::into),
                ..NonlinearStatic::default()
            })
        };
        m.add_step(Step::new("A", nonlinear(None)), None).unwrap();
        m.add_step(Step::new("B", nonlinear(Some("A"))), None).unwrap();
        m.add_step(Step::new("C", nonlinear(Some("B"))), None).unwrap();
        let size = |name: &str| serde_json::to_vec(&m.step_inputs(name).unwrap()).unwrap().len();
        // Three links cost their step definitions, not three copies of the 300 nodes.
        assert!(size("C") < size("A") + size("A") / 4, "{} vs {}", size("C"), size("A"));
        assert!(size("A") < size("B") && size("B") < size("C"));
    }

    /// The step an imperfection takes its mode from is an input of the step and of everything
    /// that continues from it; a step that does not use it is not.
    #[test]
    fn an_imperfect_chain_follows_its_buckling_step() {
        let mut m = Model::default();
        m.add_set("s", Set { nodes: vec![1], ..Set::default() }).unwrap();
        m.add_load("p", crate::Load::Pressure { set: "s".into(), magnitude: 1.0 }).unwrap();
        m.add_load("q", crate::Load::Pressure { set: "s".into(), magnitude: 2.0 }).unwrap();
        let mut buck = Step::new("Buck", Procedure::Buckle { modes: 1, shift: None });
        buck.loads.insert("p".into());
        m.add_step(buck, None).unwrap();
        let imperfect = NonlinearStatic {
            nonlinear_geometry: false,
            imperfection: Some(Imperfection { step: "Buck".into(), mode: 1, scale: 0.1 }),
            ..NonlinearStatic::default()
        };
        m.add_step(Step::new("Root", Procedure::NonlinearStatic(imperfect)), None).unwrap();
        let kid = NonlinearStatic { nonlinear_geometry: false, continues_from: Some("Root".into()), ..NonlinearStatic::default() };
        m.add_step(Step::new("Kid", Procedure::NonlinearStatic(kid)), None).unwrap();
        m.add_step(Step::new("Other", Procedure::NonlinearStatic(NonlinearStatic { nonlinear_geometry: false, ..NonlinearStatic::default() })), None)
            .unwrap();
        let inputs = |m: &Model, name: &str| serde_json::to_vec(&m.step_inputs(name).unwrap()).unwrap();
        let before: Vec<Vec<u8>> = ["Root", "Kid", "Other"].iter().map(|n| inputs(&m, n)).collect();
        m.replace_load("p", crate::Load::Pressure { set: "s".into(), magnitude: 9.0 }).unwrap();
        let after: Vec<Vec<u8>> = ["Root", "Kid", "Other"].iter().map(|n| inputs(&m, n)).collect();
        assert_ne!(before[0], after[0], "the root's mode changed");
        assert_ne!(before[1], after[1], "so did everything continued from it");
        assert_eq!(before[2], after[2], "a step with no imperfection does not read the buckling step");
    }

    /// A continued step's load path rises from 0 to 1: what the step removes fades with the load
    /// factor, so a path that falls or stops short would bring it back.
    #[test]
    fn a_continued_step_takes_a_rising_load_path_only() {
        let step = |path: &[[f64; 2]], from: Option<&str>| NonlinearStatic {
            load_path: Some(path.to_vec()),
            continues_from: from.map(Into::into),
            ..NonlinearStatic::default()
        };
        let cyclic = [[0.0, 0.0], [0.5, 1.0], [1.0, 0.0]];
        let short = [[0.0, 0.0], [1.0, 0.5]];
        let rising = [[0.0, 0.0], [0.5, 0.2], [0.8, 0.2], [1.0, 1.0]];
        for path in [&cyclic[..], &short[..]] {
            assert!(step(path, None).validate().is_ok(), "an independent step cycles freely");
            let e = step(path, Some("A")).validate().unwrap_err().to_string();
            assert!(e.contains("rises from 0 to 1"), "{e}");
        }
        assert!(step(&rising, Some("A")).validate().is_ok());
    }
}
