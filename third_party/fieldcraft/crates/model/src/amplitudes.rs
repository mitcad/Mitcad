//! Amplitudes: named time histories a(t) that scale loads and prescribed boundary conditions.
//!
//! An amplitude is a dimensionless factor of the step time: a load or a prescribed displacement
//! or temperature that follows amplitude `a` has the value a(t) times its own at time t of the
//! step. A model keeps its amplitudes by name; a load or boundary condition names the one it
//! follows ([`Model::set_load_amplitude`], [`Model::set_boundary_condition_amplitude`]), and one
//! that names none acts as it always did. The attachment is kept beside the load (a map from the
//! load's name to the amplitude's), so a model without amplitudes is stored exactly as before.
//!
//! Three kinds:
//! - **Tabular**: piecewise linear between `(time, value)` points with strictly increasing times,
//!   held at the end values outside them (one point is a constant).
//! - **Smooth step**: from `(t0, a0)` to `(t1, a1)` by the quintic
//!   a0 + (a1 − a0) ξ³ (10 − 15 ξ + 6 ξ²), ξ = (t − t0) / (t1 − t0) clamped to [0, 1]: the
//!   polynomial of least degree whose first and second derivatives vanish at both ends, so the
//!   ramp starts and stops without a jump in velocity or acceleration (C²).
//! - **Periodic**: a Fourier series A0 + Σₙ (Aₙ cos nω(t − t0) + Bₙ sin nω(t − t0)), n = 1…N, from
//!   `t0` on; before `t0` it is A0, the series' mean, so the history does not start with a jump
//!   from its mean (a periodic amplitude whose series is not A0 at t0 still jumps there).
//!
//! Only steps with a time use them: explicit dynamics and transient heat transfer evaluate a(t)
//! at the time of each increment. A static, nonlinear static, buckling or steady heat step has no
//! time (a nonlinear step's load path is a fraction of the step, not a time), so the model check
//! refuses an amplitude on a load or boundary condition active in one ([`crate::check`]).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    BoundaryCondition, Error, Load, Model, Result, context, finite, insert_new, not_in_use, positive, remove_existing, replace_existing, require,
};

/// Most points of a tabular amplitude.
pub const MAX_AMPLITUDE_POINTS: usize = 10_000;

/// Most terms of a periodic amplitude.
pub const MAX_PERIODIC_TERMS: usize = 64;

/// A point of a tabular amplitude: the factor `value` at `time`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AmplitudePoint {
    pub time: f64,
    pub value: f64,
}

/// The n-th term of a periodic amplitude: Aₙ cos nω(t − t0) + Bₙ sin nω(t − t0).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeriodicTerm {
    /// Aₙ, the cosine coefficient.
    pub a: f64,
    /// Bₙ, the sine coefficient.
    pub b: f64,
}

/// A time history of a dimensionless factor ([module docs](self)).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Amplitude {
    /// Linear between the points, held at the end values outside them.
    Tabular { points: Vec<AmplitudePoint> },
    /// The C² quintic step from `start_value` at `start_time` to `end_value` at `end_time`.
    SmoothStep { start_time: f64, start_value: f64, end_time: f64, end_value: f64 },
    /// A0 + Σₙ (Aₙ cos nω(t − t0) + Bₙ sin nω(t − t0)) from `start_time` (t0) on, A0 before it;
    /// `frequency` is the circular frequency ω (radians per time unit).
    Periodic {
        frequency: f64,
        #[serde(default)]
        start_time: f64,
        a0: f64,
        terms: Vec<PeriodicTerm>,
    },
}

/// The quintic smooth step s(ξ) = ξ³ (10 − 15 ξ + 6 ξ²) of ξ clamped to [0, 1] (a NaN reads 0).
fn smooth(xi: f64) -> f64 {
    if !(xi > 0.0) {
        return 0.0;
    }
    if xi >= 1.0 {
        return 1.0;
    }
    xi * xi * xi * (10.0 + xi * (-15.0 + 6.0 * xi))
}

impl Amplitude {
    /// Its `type`: `tabular`, `smooth_step` or `periodic`.
    pub fn kind(&self) -> &'static str {
        match self {
            Amplitude::Tabular { .. } => "tabular",
            Amplitude::SmoothStep { .. } => "smooth_step",
            Amplitude::Periodic { .. } => "periodic",
        }
    }

    /// The factor at time `t` (a NaN time reads the value at the start: the first point, the
    /// start value, A0).
    pub fn value(&self, t: f64) -> f64 {
        match self {
            Amplitude::Tabular { points } => {
                let (Some(first), Some(last)) = (points.first(), points.last()) else { return 0.0 };
                if !(t > first.time) {
                    return first.value;
                }
                if t >= last.time {
                    return last.value;
                }
                // The first point at or beyond t, past the first since t is beyond it.
                let i = points.partition_point(|p| p.time < t);
                match (points.get(i.wrapping_sub(1)), points.get(i)) {
                    (Some(a), Some(b)) => a.value + (t - a.time) / (b.time - a.time) * (b.value - a.value),
                    _ => last.value,
                }
            }
            Amplitude::SmoothStep { start_time, start_value, end_time, end_value } => {
                let s = smooth((t - start_time) / (end_time - start_time));
                start_value + (end_value - start_value) * s
            }
            Amplitude::Periodic { frequency, start_time, a0, terms } => {
                if !(t >= *start_time) {
                    return *a0;
                }
                let phase = frequency * (t - start_time);
                let mut sum = *a0;
                for (n, term) in (1u32..).zip(terms) {
                    let x = f64::from(n) * phase;
                    sum += term.a * libm::cos(x) + term.b * libm::sin(x);
                }
                sum
            }
        }
    }

    /// Check it: a tabular amplitude has 1 to [`MAX_AMPLITUDE_POINTS`] points with finite values
    /// and finite, strictly increasing times; a smooth step finite numbers with the end after the
    /// start; a periodic one a positive finite ω, a finite start and A0, and 1 to
    /// [`MAX_PERIODIC_TERMS`] terms of finite coefficients. Every value it can take is finite.
    pub fn validate(&self) -> Result<()> {
        match self {
            Amplitude::Tabular { points } => {
                let n = points.len();
                if !(1..=MAX_AMPLITUDE_POINTS).contains(&n) {
                    return Err(Error::Invalid(format!("a tabular amplitude needs 1 to {MAX_AMPLITUDE_POINTS} points, got {n}")));
                }
                let mut previous = f64::NEG_INFINITY;
                for p in points {
                    if !(p.time.is_finite() && p.time > previous) {
                        return Err(Error::Invalid(format!(
                            "a tabular amplitude's times must be finite and strictly increasing, got {} after {previous}",
                            p.time
                        )));
                    }
                    finite("amplitude value", p.value)?;
                    previous = p.time;
                }
            }
            Amplitude::SmoothStep { start_time, start_value, end_time, end_value } => {
                finite("start time", *start_time)?;
                finite("end time", *end_time)?;
                finite("start value", *start_value)?;
                finite("end value", *end_value)?;
                if !(end_time > start_time && (end_time - start_time).is_finite()) {
                    return Err(Error::Invalid(format!("a smooth step ends after it starts, got {start_time} to {end_time}")));
                }
                finite("the change of a smooth step", end_value - start_value)?;
            }
            Amplitude::Periodic { frequency, start_time, a0, terms } => {
                positive("circular frequency", *frequency)?;
                finite("start time", *start_time)?;
                finite("mean value A0", *a0)?;
                let n = terms.len();
                if !(1..=MAX_PERIODIC_TERMS).contains(&n) {
                    return Err(Error::Invalid(format!("a periodic amplitude needs 1 to {MAX_PERIODIC_TERMS} terms, got {n}")));
                }
                let mut bound = a0.abs();
                for t in terms {
                    finite("cosine coefficient", t.a)?;
                    finite("sine coefficient", t.b)?;
                    bound += t.a.abs() + t.b.abs();
                }
                finite("the largest value of a periodic amplitude", bound)?;
            }
        }
        Ok(())
    }
}

impl Load {
    /// Whether an amplitude can scale it: the loads with a magnitude (forces, moments, tractions,
    /// pressures, gravity, body forces, surface heat fluxes and heat sources). A centrifugal load
    /// (its speed), convection and radiation (their surroundings' temperature), a temperature
    /// field and a pipe pressure take none.
    pub fn takes_amplitude(&self) -> bool {
        matches!(
            self,
            Load::Force { .. }
                | Load::Moment { .. }
                | Load::Traction { .. }
                | Load::Pressure { .. }
                | Load::Gravity { .. }
                | Load::BodyForce { .. }
                | Load::SurfaceFlux { .. }
                | Load::HeatSource { .. }
        )
    }
}

impl BoundaryCondition {
    /// Whether an amplitude can scale it: a prescribed displacement or temperature.
    pub fn takes_amplitude(&self) -> bool {
        matches!(self, BoundaryCondition::Displacement { .. } | BoundaryCondition::Temperature { .. })
    }
}

impl Model {
    /// The amplitudes, by name.
    pub fn amplitudes(&self) -> &BTreeMap<String, Amplitude> {
        &self.amplitudes
    }

    pub fn amplitude(&self, name: &str) -> Option<&Amplitude> {
        self.amplitudes.get(name)
    }

    pub fn add_amplitude(&mut self, name: &str, amplitude: Amplitude) -> Result<()> {
        amplitude.validate().map_err(|e| context("amplitude", name, e))?;
        insert_new(&mut self.amplitudes, "amplitude", name, amplitude)
    }

    pub fn replace_amplitude(&mut self, name: &str, amplitude: Amplitude) -> Result<()> {
        amplitude.validate().map_err(|e| context("amplitude", name, e))?;
        replace_existing(&mut self.amplitudes, "amplitude", name, amplitude)
    }

    /// The loads and boundary conditions that follow an amplitude, as ``load `name` `` strings.
    pub fn amplitude_users(&self, name: &str) -> Vec<String> {
        let loads = self.load_amplitudes.iter().filter(|(_, a)| *a == name).map(|(l, _)| format!("load `{l}`"));
        let bcs = self.boundary_condition_amplitudes.iter().filter(|(_, a)| *a == name).map(|(b, _)| format!("boundary condition `{b}`"));
        loads.chain(bcs).collect()
    }

    /// Remove an amplitude no load or boundary condition follows.
    pub fn remove_amplitude(&mut self, name: &str) -> Result<()> {
        not_in_use("amplitude", name, self.amplitude_users(name))?;
        remove_existing(&mut self.amplitudes, "amplitude", name).map(|_| ())
    }

    /// The amplitude each load follows, by load name (loads that follow none are not listed).
    pub fn load_amplitudes(&self) -> &BTreeMap<String, String> {
        &self.load_amplitudes
    }

    /// The amplitude each boundary condition follows, by name.
    pub fn boundary_condition_amplitudes(&self) -> &BTreeMap<String, String> {
        &self.boundary_condition_amplitudes
    }

    /// The name of the amplitude load `name` follows.
    pub fn load_amplitude(&self, name: &str) -> Option<&str> {
        self.load_amplitudes.get(name).map(String::as_str)
    }

    /// The name of the amplitude boundary condition `name` follows.
    pub fn boundary_condition_amplitude(&self, name: &str) -> Option<&str> {
        self.boundary_condition_amplitudes.get(name).map(String::as_str)
    }

    /// The amplitude load `name` follows, when it follows one.
    pub fn amplitude_of_load(&self, name: &str) -> Option<&Amplitude> {
        self.load_amplitude(name).and_then(|a| self.amplitudes.get(a))
    }

    /// The amplitude boundary condition `name` follows, when it follows one.
    pub fn amplitude_of_boundary_condition(&self, name: &str) -> Option<&Amplitude> {
        self.boundary_condition_amplitude(name).and_then(|a| self.amplitudes.get(a))
    }

    /// Make load `load` follow `amplitude` (`None`: follow none, its value acts as it is). The
    /// load and the amplitude must exist and the load must take one ([`Load::takes_amplitude`]).
    pub fn set_load_amplitude(&mut self, load: &str, amplitude: Option<&str>) -> Result<()> {
        let l = self.loads.get(load).ok_or_else(|| Error::NotFound(format!("load `{load}`")))?;
        let Some(a) = amplitude else {
            self.load_amplitudes.remove(load);
            return Ok(());
        };
        require(&self.amplitudes, "amplitude", a).map_err(|e| context("load", load, e))?;
        if !l.takes_amplitude() {
            return Err(Error::Invalid(format!(
                "load `{load}`: a {} load takes no amplitude (amplitudes scale forces, moments, tractions, pressures, gravity, body forces, surface fluxes and heat sources)",
                l.kind()
            )));
        }
        self.load_amplitudes.insert(load.to_string(), a.to_string());
        Ok(())
    }

    /// Make boundary condition `bc` follow `amplitude` (`None`: follow none). Both must exist and
    /// the condition must prescribe a displacement or a temperature.
    pub fn set_boundary_condition_amplitude(&mut self, bc: &str, amplitude: Option<&str>) -> Result<()> {
        let b = self.boundary_conditions.get(bc).ok_or_else(|| Error::NotFound(format!("boundary condition `{bc}`")))?;
        let Some(a) = amplitude else {
            self.boundary_condition_amplitudes.remove(bc);
            return Ok(());
        };
        require(&self.amplitudes, "amplitude", a).map_err(|e| context("boundary condition", bc, e))?;
        if !b.takes_amplitude() {
            return Err(Error::Invalid(format!(
                "boundary condition `{bc}`: only a prescribed displacement or temperature takes an amplitude (a held degree of freedom stays held)"
            )));
        }
        self.boundary_condition_amplitudes.insert(bc.to_string(), a.to_string());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Set, Target};

    fn step(t0: f64, a0: f64, t1: f64, a1: f64) -> Amplitude {
        Amplitude::SmoothStep { start_time: t0, start_value: a0, end_time: t1, end_value: a1 }
    }

    fn table(points: &[(f64, f64)]) -> Amplitude {
        Amplitude::Tabular { points: points.iter().map(|&(time, value)| AmplitudePoint { time, value }).collect() }
    }

    /// The smooth step from (1, 2) to (3, 6): 2 at and before t = 1, 6 at and after t = 3, the
    /// midpoint (2 + 6) / 2 = 4 at t = 2 (s(½) = ½ exactly: ⅛ (10 − 7.5 + 1.5) = ½), and first
    /// and second derivatives ≈ 0 at both ends (central differences with h = 1e-4: the slope
    /// there is O(h²) and the curvature O(h)).
    #[test]
    fn smooth_step_ends_midpoint_and_flat_ends() {
        let a = step(1.0, 2.0, 3.0, 6.0);
        a.validate().unwrap();
        assert_eq!(a.value(1.0), 2.0);
        assert_eq!(a.value(3.0), 6.0);
        assert_eq!(a.value(0.0), 2.0, "held before the start");
        assert_eq!(a.value(10.0), 6.0, "held after the end");
        assert_eq!(a.value(2.0), 4.0, "the midpoint is (a0 + a1) / 2");
        assert_eq!(a.value(f64::NAN), 2.0);
        // s(¼) = 1/64 (10 − 3.75 + 0.375) = 0.103515625: 2 + 4 × 0.103515625 = 2.4140625.
        assert!((a.value(1.5) - 2.414_062_5).abs() < 1e-15);
        let h = 1e-4;
        for t in [1.0, 3.0] {
            let slope = (a.value(t + h) - a.value(t - h)) / (2.0 * h);
            let curvature = (a.value(t + h) - 2.0 * a.value(t) + a.value(t - h)) / (h * h);
            // The full step's peak slope is 4 × 15/8 / 2 = 3.75 and peak curvature ≈ 5.8.
            assert!(slope.abs() < 1e-6, "slope {slope} at {t}");
            assert!(curvature.abs() < 1e-2, "curvature {curvature} at {t}");
        }
        // The peak slope, at the midpoint: (a1 − a0) / (t1 − t0) × 15/8 = 2 × 1.875 = 3.75.
        let mid = (a.value(2.0 + h) - a.value(2.0 - h)) / (2.0 * h);
        assert!((mid - 3.75).abs() < 1e-6, "{mid}");
        for bad in [step(1.0, 0.0, 1.0, 1.0), step(2.0, 0.0, 1.0, 1.0), step(0.0, f64::NAN, 1.0, 1.0), step(0.0, -f64::MAX, 1.0, f64::MAX)] {
            assert!(bad.validate().is_err(), "{bad:?}");
        }
    }

    /// Points (0, 0), (2, 1), (4, −1): 0.5 at t = 1, 0 at t = 3, held at 0 before 0 and at −1
    /// after 4; a single point is a constant.
    #[test]
    fn tabular_interpolates_clamps_and_validates() {
        let a = table(&[(0.0, 0.0), (2.0, 1.0), (4.0, -1.0)]);
        a.validate().unwrap();
        assert_eq!(a.value(1.0), 0.5);
        assert_eq!(a.value(2.0), 1.0);
        assert_eq!(a.value(3.0), 0.0);
        assert_eq!(a.value(3.5), -0.5);
        assert_eq!(a.value(-5.0), 0.0);
        assert_eq!(a.value(9.0), -1.0);
        assert_eq!(a.value(f64::NAN), 0.0);
        let one = table(&[(1.0, 0.25)]);
        one.validate().unwrap();
        assert_eq!((one.value(0.0), one.value(1.0), one.value(7.0)), (0.25, 0.25, 0.25));
        let errors = [
            table(&[]),
            table(&[(0.0, 0.0), (0.0, 1.0)]),
            table(&[(1.0, 0.0), (0.5, 1.0)]),
            table(&[(f64::NAN, 0.0)]),
            table(&[(0.0, f64::INFINITY)]),
            table(&std::iter::repeat_n((0.0, 0.0), MAX_AMPLITUDE_POINTS + 1).collect::<Vec<_>>()),
        ];
        for bad in errors {
            let e = bad.validate().unwrap_err().to_string();
            assert!(e.contains("amplitude") || e.contains("value"), "{e}");
        }
        let long: Vec<(f64, f64)> = (0..MAX_AMPLITUDE_POINTS).map(|i| (i as f64, 1.0)).collect();
        assert!(table(&long).validate().is_ok());
    }

    /// A0 = 0.5, ω = 2, t0 = 1, terms (A1, B1) = (1, 0), (A2, B2) = (0, 3):
    /// at t = 1 the value is 0.5 + 1 = 1.5; at t = 1 + π/4 (ωτ = π/2) it is
    /// 0.5 + cos(π/2) + 3 sin(π) = 0.5 (to round-off); at t = 1.5 (ωτ = 1)
    /// 0.5 + cos 1 + 3 sin 2 = 0.5 + 0.540302305868… + 2.727892280477… = 3.768194586345…;
    /// before t0 it is A0 = 0.5.
    #[test]
    fn periodic_values_by_hand() {
        let a = Amplitude::Periodic {
            frequency: 2.0,
            start_time: 1.0,
            a0: 0.5,
            terms: vec![PeriodicTerm { a: 1.0, b: 0.0 }, PeriodicTerm { a: 0.0, b: 3.0 }],
        };
        a.validate().unwrap();
        assert_eq!(a.value(1.0), 1.5);
        assert!((a.value(1.0 + std::f64::consts::FRAC_PI_4) - 0.5).abs() < 1e-14);
        assert!((a.value(1.5) - 3.768_194_586_345_1).abs() < 1e-12, "{}", a.value(1.5));
        assert_eq!(a.value(0.0), 0.5);
        assert_eq!(a.value(f64::NAN), 0.5);
        let with = |frequency: f64, terms: Vec<PeriodicTerm>| Amplitude::Periodic { frequency, start_time: 0.0, a0: 0.0, terms };
        let term = PeriodicTerm { a: 1.0, b: 1.0 };
        for bad in [
            with(0.0, vec![term]),
            with(-1.0, vec![term]),
            with(f64::INFINITY, vec![term]),
            with(1.0, vec![]),
            with(1.0, vec![term; MAX_PERIODIC_TERMS + 1]),
            with(1.0, vec![PeriodicTerm { a: f64::NAN, b: 0.0 }]),
            with(1.0, vec![PeriodicTerm { a: f64::MAX, b: f64::MAX }]),
        ] {
            assert!(bad.validate().is_err(), "{bad:?}");
        }
        assert!(with(1.0, vec![term; MAX_PERIODIC_TERMS]).validate().is_ok());
    }

    #[test]
    fn serde_forms_and_typos() {
        let a: Amplitude =
            serde_json::from_value(serde_json::json!({"type": "periodic", "frequency": 3, "a0": 0, "terms": [{"a": 1, "b": 0}]})).unwrap();
        assert_eq!(a, Amplitude::Periodic { frequency: 3.0, start_time: 0.0, a0: 0.0, terms: vec![PeriodicTerm { a: 1.0, b: 0.0 }] });
        let s = step(0.0, 0.0, 1.0, 1.0);
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json, serde_json::json!({"type": "smooth_step", "start_time": 0.0, "start_value": 0.0, "end_time": 1.0, "end_value": 1.0}));
        assert_eq!(serde_json::from_value::<Amplitude>(json).unwrap(), s);
        let typo = serde_json::json!({"type": "tabular", "points": [{"time": 0, "valeu": 1}]});
        assert!(serde_json::from_value::<Amplitude>(typo).is_err(), "typos are errors");
    }

    /// A model with load `push` and boundary condition `move` following amplitude `ramp`.
    fn model() -> Model {
        let mut m = Model::default();
        m.add_set("s", Set { nodes: vec![1], ..Set::default() }).unwrap();
        m.add_amplitude("ramp", table(&[(0.0, 0.0), (1.0, 1.0)])).unwrap();
        m.add_load("push", Load::Force { target: Target::Set("s".into()), vector: [1.0, 0.0, 0.0], distribution: Default::default() }).unwrap();
        m.add_load("warm", Load::Temperature { target: Target::Set("s".into()), value: 300.0 }).unwrap();
        m.add_boundary_condition(
            "move",
            BoundaryCondition::Displacement { target: Target::Set("s".into()), values: [Some(1.0), None, None, None, None, None] },
        )
        .unwrap();
        m.add_boundary_condition("hold", BoundaryCondition::Fixed { target: Target::Set("s".into()) }).unwrap();
        m.set_load_amplitude("push", Some("ramp")).unwrap();
        m.set_boundary_condition_amplitude("move", Some("ramp")).unwrap();
        m
    }

    #[test]
    fn attachments_are_checked_and_block_removal() {
        let mut m = model();
        assert_eq!(m.amplitude_of_load("push"), m.amplitude("ramp"));
        assert_eq!(m.boundary_condition_amplitude("move"), Some("ramp"));
        assert!(m.set_load_amplitude("push", Some("nope")).unwrap_err().to_string().contains("amplitude `nope`"));
        assert!(m.set_load_amplitude("nope", Some("ramp")).is_err());
        assert!(m.set_load_amplitude("warm", Some("ramp")).unwrap_err().to_string().contains("takes no amplitude"));
        assert!(m.set_boundary_condition_amplitude("hold", Some("ramp")).is_err());
        let e = m.remove_amplitude("ramp").unwrap_err();
        assert!(matches!(&e, Error::InUse(t) if t.contains("load `push`") && t.contains("boundary condition `move`")), "{e}");
        // The load's kind cannot change to one that takes no amplitude while it follows one.
        assert!(m.replace_load("push", Load::Temperature { target: Target::Set("s".into()), value: 1.0 }).is_err());
        m.set_load_amplitude("push", None).unwrap();
        m.remove_boundary_condition("move").unwrap();
        assert!(m.boundary_condition_amplitudes().is_empty(), "a removed condition takes its attachment with it");
        m.remove_amplitude("ramp").unwrap();
        assert!(m.amplitudes().is_empty());
        assert!(m.add_amplitude("bad", table(&[])).unwrap_err().to_string().contains("amplitude `bad`"));
    }

    #[test]
    fn renames_follow_the_references() {
        let mut m = model();
        m.rename(crate::rename::Kind::Amplitude, "ramp", "slope").unwrap();
        assert_eq!(m.load_amplitude("push"), Some("slope"));
        assert_eq!(m.boundary_condition_amplitude("move"), Some("slope"));
        m.rename(crate::rename::Kind::Load, "push", "shove").unwrap();
        m.rename(crate::rename::Kind::BoundaryCondition, "move", "drive").unwrap();
        assert_eq!(m.load_amplitude("shove"), Some("slope"));
        assert_eq!(m.boundary_condition_amplitude("drive"), Some("slope"));
        assert!(m.load_amplitude("push").is_none());
        assert!(m.rename(crate::rename::Kind::Amplitude, "slope", "1bad").is_err());
    }

    /// The model file: amplitudes and attachments round-trip; a model without any writes none of
    /// the new keys, and an old file without them reads as before.
    #[test]
    fn serde_round_trip_and_old_files() {
        let m = model();
        let text = serde_json::to_string(&m).unwrap();
        let back: Model = serde_json::from_str(&text).unwrap();
        assert_eq!(back, m);
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(json["load_amplitudes"]["push"], "ramp");
        assert_eq!(json["boundary_condition_amplitudes"]["move"], "ramp");
        let plain = serde_json::to_value(Model::default()).unwrap();
        for key in ["amplitudes", "load_amplitudes", "boundary_condition_amplitudes"] {
            assert!(plain.get(key).is_none(), "{key}");
        }
        // The same file as one written before amplitudes existed: none of the three keys.
        let mut old = json.clone();
        for key in ["amplitudes", "load_amplitudes", "boundary_condition_amplitudes"] {
            old.as_object_mut().unwrap().remove(key);
        }
        let read: Model = serde_json::from_value(old.clone()).unwrap();
        assert!(read.amplitudes().is_empty() && read.load_amplitude("push").is_none() && read.load("push").is_some());
        assert_eq!(serde_json::to_value(&read).unwrap(), old, "written back byte for byte the same");
        // An attachment to an amplitude the file lacks is refused like any dangling name.
        let mut dangling: serde_json::Value = serde_json::from_str(&text).unwrap();
        dangling["amplitudes"] = serde_json::json!({});
        assert!(serde_json::from_value::<Model>(dangling).is_err());
    }

    /// Times are a time quantity: shown in milliseconds, 0.5 s reads 500; ω (rad/s) 2 reads
    /// 0.002 rad/ms; the values are factors and do not change.
    #[test]
    fn times_convert_with_the_unit_system() {
        let mut m = Model::default();
        m.add_amplitude("t", table(&[(0.0, 0.0), (0.5, 2.0)])).unwrap();
        m.add_amplitude("p", Amplitude::Periodic { frequency: 2.0, start_time: 0.25, a0: 1.0, terms: vec![PeriodicTerm { a: 1.0, b: 0.0 }] })
            .unwrap();
        let ms = |q: crate::units::Quantity, v: f64| {
            Some(match q {
                crate::units::Quantity::Time => v * 1000.0,
                crate::units::Quantity::AngularVelocity => v / 1000.0,
                _ => v,
            })
        };
        let c = m.converted(&ms).unwrap();
        assert_eq!(c.amplitude("t"), Some(&table(&[(0.0, 0.0), (500.0, 2.0)])));
        assert_eq!(
            c.amplitude("p"),
            Some(&Amplitude::Periodic { frequency: 0.002, start_time: 250.0, a0: 1.0, terms: vec![PeriodicTerm { a: 1.0, b: 0.0 }] })
        );
    }
}
