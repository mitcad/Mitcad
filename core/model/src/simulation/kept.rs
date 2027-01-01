// SPDX-License-Identifier: MIT
//! What a flow study (propeller, wind turbine, pump, airflow, aerodynamics)
//! and a static study keep of their
//! results to compare them (mitcad#6123): the values of the design's
//! parameters the study lists, its settings, and the numbers and curves of
//! the result by name with their units, never a mesh or a flow field. Kept
//! results are saved with the study in the design; the rows of a
//! parameter's range are the same [`Snapshot`] in the session.
//!
//! Each kind gives its numbers and curves by one table, its [`Compared`]:
//! a new number of a kind is a new row there and needs nothing else. The
//! names are those `simulation_results` gives where it has the number. The
//! settings are read off the study's own values ([`settings`]), so that a
//! new setting is compared without a line here; [`UNITS`] knows the units.

use std::sync::Arc;

use mitcad_flow::Ended;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use super::aerodynamics::AerodynamicsResults;
use super::fan::FanResults;
use super::propeller::PropellerResults;
use super::pump::PumpResults;
use super::wind_turbine::{WindTurbineResults, rpm};
use super::{SimulationState, SimulationStudy, StudyKind};
use crate::simulation::aircraft_load::FlightValue;

/// The most parameters of the design a study lists.
pub const MAX_PARAMETERS: usize = 20;
/// The most results a study keeps.
pub const MAX_KEPT: usize = 50;
/// The most points of an airflow's force over time.
const HISTORY: usize = 200;
/// Millimeters in a meter, and square ones in a square meter.
const MM: f64 = 1e3;
const MM2: f64 = 1e6;

/// Whether a kind of study lists parameters, keeps results and solves a
/// parameter's range.
pub fn compares(kind: StudyKind) -> bool {
    matches!(
        kind,
        StudyKind::Propeller
            | StudyKind::WindTurbine
            | StudyKind::Fan
            | StudyKind::Pump
            | StudyKind::Airflow
            | StudyKind::Aerodynamics
            | StudyKind::Loudspeaker
            | StudyKind::Static
    )
}

/// A parameter of the design with the value it had.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeptParameter {
    pub name: String,
    /// In millimeters, radians or as a plain number.
    pub value: f64,
    /// As the parameter's unit shows it, `120 mm`.
    #[serde(default)]
    pub text: String,
}

/// A setting's value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SettingValue {
    Flag(bool),
    Number(f64),
    Text(String),
}

/// A setting of the study when the result was solved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeptSetting {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
    pub value: SettingValue,
}

/// A number of a result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeptNumber {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
    pub value: f64,
}

/// A curve of a result: `name` in `unit` over `over` in `over_unit`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeptCurve {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
    pub over: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub over_unit: String,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

/// A result as it is compared.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<KeptParameter>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<KeptSetting>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub numbers: Vec<KeptNumber>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curves: Vec<KeptCurve>,
    /// What makes the numbers less sure, in words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// A result kept under a name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeptResult {
    pub name: String,
    #[serde(flatten)]
    pub result: Snapshot,
}

/// What the results of a kind of study give to keep and compare.
pub trait Compared {
    /// The numbers, the most asked for first.
    fn numbers(&self) -> Vec<KeptNumber>;
    /// The curves of the study's charts.
    fn curves(&self) -> Vec<KeptCurve>;
    /// What makes them less sure than the method's limits say, in words.
    fn warnings(&self) -> Vec<String>;
}

impl Snapshot {
    /// The numbers, curves and warnings of results; the parameters and the
    /// settings are the study's.
    pub fn of(results: &impl Compared) -> Self {
        Self {
            numbers: results.numbers(),
            curves: results.curves(),
            warnings: results.warnings(),
            ..Self::default()
        }
    }

    /// A number by its name.
    pub fn number(&self, name: &str) -> Option<f64> {
        self.numbers
            .iter()
            .find(|number| number.name == name)
            .map(|number| number.value)
    }

    /// Why a file's result cannot be kept, if it cannot.
    fn check(&self) -> Result<(), String> {
        for curve in &self.curves {
            if curve.x.len() != curve.y.len() {
                return Err(format!(
                    "its curve {} has {} places and {} values",
                    curve.name,
                    curve.x.len(),
                    curve.y.len()
                ));
            }
        }
        Ok(())
    }
}

/// Kept results are shared by the undo steps; the file has them as a plain
/// list.
pub(super) fn write<S: Serializer>(
    kept: &[Arc<KeptResult>],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(kept.iter().map(|k| &**k))
}

/// See [`write`].
pub(super) fn read<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Arc<KeptResult>>, D::Error> {
    let kept = Vec::<KeptResult>::deserialize(deserializer)?;
    Ok(kept.into_iter().map(Arc::new).collect())
}

impl SimulationState {
    /// The studies' parameters and the values kept of them follow a
    /// parameter's new name.
    pub fn rename_parameter(&mut self, old: &str, new: &str) {
        for study in &mut self.studies {
            for name in study.parameters.iter_mut().filter(|name| *name == old) {
                new.clone_into(name);
            }
            // The lengths of a loudspeaker's ports (mitcad#7998).
            let ports = study.loudspeaker.ports.iter_mut();
            for name in ports.filter_map(|port| port.parameter.as_mut()) {
                if name == old {
                    new.clone_into(name);
                }
            }
            for kept in &mut study.kept_results {
                if kept.result.parameters.iter().any(|p| p.name == old) {
                    for parameter in &mut Arc::make_mut(kept).result.parameters {
                        if parameter.name == old {
                            new.clone_into(&mut parameter.name);
                        }
                    }
                }
            }
        }
    }
}

impl SimulationStudy {
    /// A kept result by its name.
    pub fn kept_result(&self, name: &str) -> Option<&Arc<KeptResult>> {
        self.kept_results.iter().find(|kept| kept.name == name)
    }

    /// Why the study cannot keep its parameters and results, if it cannot.
    /// A parameter the design has no more stays listed: it is told where
    /// the parameters are used.
    pub(super) fn check_kept(&self) -> Result<(), String> {
        let name = &self.name;
        if !compares(self.kind) && !(self.parameters.is_empty() && self.kept_results.is_empty()) {
            return Err(format!(
                "{name}: a study of this type does not list the design's parameters and keeps no results to compare"
            ));
        }
        if self.parameters.len() > MAX_PARAMETERS {
            return Err(format!(
                "{name}: a study lists at most {MAX_PARAMETERS} parameters"
            ));
        }
        for (i, parameter) in self.parameters.iter().enumerate() {
            if self.parameters[..i].contains(parameter) {
                return Err(format!(
                    "{name}: parameter {parameter} is listed more than once"
                ));
            }
        }
        if self.kept_results.len() > MAX_KEPT {
            return Err(format!("{name}: a study keeps at most {MAX_KEPT} results"));
        }
        for (i, kept) in self.kept_results.iter().enumerate() {
            let label = &kept.name;
            if label.trim().is_empty() {
                return Err(format!("{name}: a kept result needs a name"));
            }
            if self.kept_results[..i].iter().any(|k| k.name == *label) {
                return Err(format!("{name}: a kept result {label} exists"));
            }
            kept.result
                .check()
                .map_err(|e| format!("{name}: kept result {label}: {e}"))?;
        }
        Ok(())
    }

    /// The next free name of a kept result, `Result 1`.
    pub fn next_result_name(&self) -> String {
        (1..)
            .map(|n| format!("Result {n}"))
            .find(|name| self.kept_result(name).is_none())
            .expect("a free name")
    }
}

/// The numbers of a result as they are written down: one that is not known
/// or not finite is left out.
#[derive(Default)]
struct Numbers(Vec<KeptNumber>);

impl Numbers {
    fn put(&mut self, name: &str, unit: &str, value: impl Into<Option<f64>>) {
        let value: Option<f64> = value.into();
        if let Some(value) = value.filter(|v| v.is_finite()) {
            self.0.push(KeptNumber {
                name: name.to_owned(),
                unit: unit.to_owned(),
                value,
            });
        }
    }
}

/// The curves of a result over one quantity: a place without a value is
/// left out, and so is a curve without two places.
struct Curves {
    over: &'static str,
    over_unit: &'static str,
    found: Vec<KeptCurve>,
}

impl Curves {
    fn over(over: &'static str, over_unit: &'static str) -> Self {
        Self {
            over,
            over_unit,
            found: Vec::new(),
        }
    }

    fn put<T, V: Into<Option<f64>>>(
        &mut self,
        name: &str,
        unit: &str,
        rows: &[T],
        point: impl Fn(&T) -> (f64, V),
    ) {
        let (x, y): (Vec<f64>, Vec<f64>) = rows
            .iter()
            .filter_map(|row| {
                let (x, y) = point(row);
                let y: Option<f64> = y.into();
                Some((x, y?))
            })
            .filter(|(x, y)| x.is_finite() && y.is_finite())
            .unzip();
        if x.len() > 1 {
            self.found.push(KeptCurve {
                name: name.to_owned(),
                unit: unit.to_owned(),
                over: self.over.to_owned(),
                over_unit: self.over_unit.to_owned(),
                x,
                y,
            });
        }
    }
}

impl Compared for PropellerResults {
    fn numbers(&self) -> Vec<KeptNumber> {
        let at = &self.performance;
        let mut out = Numbers::default();
        out.put("thrust", "N", at.thrust);
        out.put("torque", "N·m", at.torque);
        out.put("power", "W", at.power);
        out.put("efficiency", "", at.efficiency);
        out.put("figure_of_merit", "", at.figure_of_merit);
        out.put("ct", "", at.ct);
        out.put("cp", "", at.cp);
        out.put("advance_ratio", "", at.advance_ratio);
        out.put("tip_mach", "", at.tip_mach);
        out.put("reynolds", "", at.reynolds);
        out.put("stalled", "", at.stalled);
        out.put("end_speed", "m/s", self.sweep.end);
        out.put("diameter", "mm", 2.0 * self.shape.radius);
        out.0
    }

    fn curves(&self) -> Vec<KeptCurve> {
        let rows = &self.sweep.points;
        let mut out = Curves::over("flight_speed", "m/s");
        out.put("thrust", "N", rows, |p| (p.speed, p.thrust));
        out.put("torque", "N·m", rows, |p| (p.speed, p.torque));
        out.put("power", "W", rows, |p| (p.speed, p.power));
        out.put("efficiency", "", rows, |p| (p.speed, p.efficiency));
        out.put("ct", "", rows, |p| (p.speed, p.ct));
        out.put("cp", "", rows, |p| (p.speed, p.cp));
        out.found
    }

    fn warnings(&self) -> Vec<String> {
        self.warnings.clone()
    }
}

impl Compared for WindTurbineResults {
    fn numbers(&self) -> Vec<KeptNumber> {
        let at = &self.performance;
        let best = self.curves.best;
        let mut out = Numbers::default();
        out.put("power", "W", at.power);
        out.put("torque", "N·m", at.torque);
        out.put("thrust", "N", at.thrust);
        out.put("power_coefficient", "", at.power_coefficient);
        out.put("thrust_coefficient", "", at.thrust_coefficient);
        out.put("tip_speed_ratio", "", at.tip_speed_ratio);
        out.put("starting_torque", "N·m", self.starting_torque);
        out.put("best_rotation_speed", "rpm", best.map(|p| rpm(p.rotation)));
        out.put("best_power", "W", best.map(|p| p.power));
        let coefficient = best.map(|p| p.power_coefficient);
        out.put("best_power_coefficient", "", coefficient);
        out.put("runaway_speed", "rpm", self.curves.runaway.map(rpm));
        out.put("stalled", "", at.stalled);
        out.put("tip_mach", "", at.tip_mach);
        out.put("reynolds", "", at.reynolds);
        out.put("diameter", "mm", 2.0 * self.shape.radius);
        out.0
    }

    fn curves(&self) -> Vec<KeptCurve> {
        let rows = &self.curves.by_ratio;
        let mut out = Curves::over("tip_speed_ratio", "");
        out.put("power_coefficient", "", rows, |p| {
            (p.tip_speed_ratio, p.power_coefficient)
        });
        out.put("thrust_coefficient", "", rows, |p| {
            (p.tip_speed_ratio, p.thrust_coefficient)
        });
        let mut found = out.found;
        let mut out = Curves::over("wind_speed", "m/s");
        out.put("power", "W", &self.curves.by_wind, |p| (p.wind, p.power));
        let rows = &self.curves.by_wind_at_best;
        out.put("power_at_best_speed", "W", rows, |p| (p.wind, p.power));
        out.put("best_rotation_speed", "rpm", rows, |p| {
            (p.wind, rpm(p.rotation))
        });
        found.extend(out.found);
        found
    }

    fn warnings(&self) -> Vec<String> {
        self.warnings.clone()
    }
}

impl Compared for FanResults {
    fn numbers(&self) -> Vec<KeptNumber> {
        let best = &self.best;
        let standing = self.standing.as_ref();
        let mut out = Numbers::default();
        out.put("flow", "m³/h", best.flow);
        out.put("pressure", "Pa", best.pressure);
        out.put("shaft_power", "W", best.shaft_power);
        out.put("torque", "N·m", best.torque);
        out.put("efficiency", "%", best.efficiency);
        out.put("free_flow", "m³/h", self.curve.last().map(|p| p.flow));
        let highest = self.curve.iter().map(|p| p.pressure).reduce(f64::max);
        out.put("highest_pressure", "Pa", highest);
        out.put("standing_thrust", "N", standing.map(|s| s.thrust));
        out.put("standing_power", "W", standing.map(|s| s.shaft_power));
        out.put("figure_of_merit", "", standing.map(|s| s.figure_of_merit));
        out.put("tip_mach", "", self.tip_mach);
        out.put("diameter", "mm", self.shape.diameter);
        out.put("gap", "mm", self.shape.gap);
        out.0
    }

    fn curves(&self) -> Vec<KeptCurve> {
        let rows = &self.curve;
        let mut out = Curves::over("flow", "m³/h");
        out.put("pressure", "Pa", rows, |p| (p.flow, p.pressure));
        out.put("shaft_power", "W", rows, |p| (p.flow, p.shaft_power));
        out.put("efficiency", "%", rows, |p| (p.flow, p.efficiency));
        out.found
    }

    fn warnings(&self) -> Vec<String> {
        self.warnings.clone()
    }
}

impl Compared for PumpResults {
    fn numbers(&self) -> Vec<KeptNumber> {
        let best = &self.best;
        let mut out = Numbers::default();
        out.put("flow", "m³/h", best.flow);
        out.put("flow_low", "m³/h", best.flow_low);
        out.put("flow_high", "m³/h", best.flow_high);
        out.put("head", "m", best.head);
        out.put("pressure_rise", "bar", best.pressure_rise);
        out.put("shaft_power", "W", best.shaft_power);
        out.put("efficiency", "%", best.efficiency);
        out.put("torque", "N·m", best.torque);
        out.put("npsh_low", "m", self.npsh.low);
        out.put("npsh_high", "m", self.npsh.high);
        out.put("specific_speed", "", best.specific_speed);
        out.put("throat_area", "mm²", self.casing.throat_area);
        out.put("outlet_diameter", "mm", self.impeller.outlet.diameter);
        out.0
    }

    fn curves(&self) -> Vec<KeptCurve> {
        let rows = &self.curve;
        let mut out = Curves::over("flow", "m³/h");
        out.put("head", "m", rows, |p| (p.flow, p.head));
        out.put("shaft_power", "W", rows, |p| (p.flow, p.shaft_power));
        out.put("efficiency", "%", rows, |p| (p.flow, p.efficiency));
        out.put("npsh_low", "m", rows, |p| (p.flow, p.npsh_low));
        out.put("npsh_high", "m", rows, |p| (p.flow, p.npsh_high));
        out.found
    }

    fn warnings(&self) -> Vec<String> {
        self.warnings.clone()
    }
}

impl Compared for mitcad_flow::Results {
    fn numbers(&self) -> Vec<KeptNumber> {
        let [drag, side, lift] = self.force();
        let [drag_coefficient, side_coefficient, lift_coefficient] = self.summary.force;
        let mut out = Numbers::default();
        out.put("drag", "N", drag);
        out.put("lift", "N", lift);
        out.put("side", "N", side);
        out.put("largest_across", "N", self.largest_across());
        out.put("drag_coefficient", "", drag_coefficient);
        out.put("lift_coefficient", "", lift_coefficient);
        out.put("side_coefficient", "", side_coefficient);
        out.put("frontal_area", "mm²", self.numbers.frontal_area);
        out.put("shedding_frequency", "Hz", self.shedding_frequency());
        out.put("reynolds", "", self.numbers.reynolds);
        // The cells follow the bodies' size, and the numbers follow them.
        out.put("cell_size", "mm", self.numbers.cell_size);
        out.0
    }

    /// The forces over the time, from which one sees whether they settled.
    fn curves(&self) -> Vec<KeptCurve> {
        let readings = &self.track.readings;
        let every = readings.len().div_ceil(HISTORY).max(1);
        let rows: Vec<_> = readings.iter().skip(every - 1).step_by(every).collect();
        // The wind passes the bodies' length in this time.
        let length_time = self.numbers.length / MM / self.speed;
        let one = self.force_of_one();
        let mut out = Curves::over("time", "s");
        for (name, k) in [("drag", 0), ("lift", 2), ("side", 1)] {
            out.put(name, "N", &rows, |r| {
                (r.travel * length_time, r.force[k] * one)
            });
        }
        out.found
    }

    fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        out.extend(self.numbers.warning(&[]));
        if self.summary.swings {
            out.push(mitcad_flow::results::SWINGS.to_owned());
        }
        match self.ended {
            Ended::Stopped => {
                out.push("The analysis was stopped before the force settled.".to_owned());
            }
            Ended::Longest => {
                out.push("The force had not settled when the analysis ended.".to_owned());
            }
            Ended::Settled | Ended::Running => {}
        }
        out
    }
}

impl Compared for AerodynamicsResults {
    fn numbers(&self) -> Vec<KeptNumber> {
        let aero = &self.aero;
        let mut out = Numbers::default();
        let stall = aero.stall.as_ref();
        out.put("stall_speed", "m/s", stall.map(|s| s.speed));
        out.put("stall_angle", "°", stall.map(|s| s.angle));
        out.put("highest_lift", "", stall.map(|s| s.lift));
        let glide = aero.best_glide.as_ref();
        out.put("best_lift_to_drag", "", glide.map(|g| g.lift_to_drag));
        out.put("best_glide_speed", "m/s", glide.map(|g| g.speed));
        // The flight at the study's speed.
        let level = aero.level.as_ref();
        out.put("speed", "m/s", aero.speed);
        out.put("lift_to_drag", "", level.map(|l| l.lift_to_drag));
        out.put("drag", "N", level.map(|l| l.drag));
        out.put("sink_rate", "m/s", level.map(|l| l.sink_rate));
        out.put("angle_of_attack", "°", level.map(|l| l.angle));
        out.put("elevator", "°", level.map(|l| l.elevator));
        out.put("stability_margin", "", aero.stability_margin);
        let ahead = aero
            .neutral_point
            .zip(aero.mass)
            .map(|(neutral, mass)| MM * (neutral - mass.center[0]));
        out.put("ahead_of_neutral_point", "mm", ahead);
        // Only when the sources of the section data disagree on it.
        let spread = self.neutral_spread.map(|s| MM * (s.rear - s.front));
        out.put("neutral_point_spread", "mm", spread);
        out.put("mass", "kg", aero.mass.map(|m| m.mass));
        out.put("area", "mm²", MM2 * aero.reference.area);
        out.put("span", "mm", MM * aero.reference.span);
        out.0
    }

    fn curves(&self) -> Vec<KeptCurve> {
        let rows = &self.aero.angles;
        let mut out = Curves::over("angle_of_attack", "°");
        out.put("lift_coefficient", "", rows, |r| (r.angle, r.lift));
        out.put("drag_coefficient", "", rows, |r| (r.angle, r.drag));
        out.put("moment_coefficient", "", rows, |r| (r.angle, r.moment));
        let rows = &self.aero.speeds;
        let mut by_speed = Curves::over("speed", "m/s");
        by_speed.put("lift_to_drag", "", rows, |r| (r.speed, r.lift_to_drag));
        by_speed.put("sink_rate", "m/s", rows, |r| (r.speed, r.sink_rate));
        by_speed.put("drag", "N", rows, |r| (r.speed, r.drag));
        by_speed.put("elevator", "°", rows, |r| (r.speed, r.elevator));
        out.found.append(&mut by_speed.found);
        out.found
    }

    fn warnings(&self) -> Vec<String> {
        self.aero.warnings.clone()
    }
}

/// A loudspeaker study's result (mitcad#7998): Box Response, and what the
/// longer solves give while they are current.
pub fn of_loudspeaker(whole: &super::loudspeaker_results::Whole<'_>) -> Snapshot {
    Snapshot::of(whole)
}

impl Compared for super::loudspeaker_results::Whole<'_> {
    fn numbers(&self) -> Vec<KeptNumber> {
        let own = self.response;
        let largest = |values: &[f64]| values.iter().copied().reduce(f64::max);
        let mut out = Numbers::default();
        out.put("lower_limit", "Hz", own.lower_limit);
        out.put("tuning", "Hz", own.tunings.first().map(|t| t.frequency));
        out.put("volume", "L", own.chambers.first().map(|c| c.volume));
        let lowest = own.impedance.iter().map(|z| z.lowest).reduce(f64::min);
        out.put("lowest_impedance", "Ω", lowest);
        let excursion = own.drivers.iter().filter(|d| !d.passive);
        let excursion = excursion.filter_map(|d| largest(&d.excursion));
        out.put("largest_excursion", "mm", excursion.reduce(f64::max));
        let port = own.ports.iter().filter_map(|p| largest(&p.speed));
        out.put("port_speed", "m/s", port.reduce(f64::max));
        if let Some(most) = self.inside.as_ref().and_then(|i| i.liveliest.as_ref()) {
            out.put("panel_frequency", "Hz", most.frequency);
            out.put("panel_speed", "mm/s", most.speed);
        }
        if let Some(sound) = &self.outside {
            // The walls' loudest place beside the drivers.
            out.put("walls_sound", "dB", {
                let shares: Vec<f64> = sound.walls.iter().flatten().copied().collect();
                largest(&shares)
            });
        }
        out.0
    }

    fn curves(&self) -> Vec<KeptCurve> {
        let own = self.response;
        let over = |frequencies: &[f64], values: &[f64]| -> Vec<(f64, f64)> {
            frequencies
                .iter()
                .copied()
                .zip(values.iter().copied())
                .collect()
        };
        let mut out = Curves::over("frequency", "Hz");
        let rows = over(&own.frequencies, &own.level);
        out.put("level", "dB", &rows, |p| *p);
        if let Some(impedance) = own.impedance.first() {
            let rows = over(&own.frequencies, &impedance.size);
            out.put("impedance", "Ω", &rows, |p| *p);
        }
        if let Some(driver) = own.drivers.iter().find(|d| !d.passive) {
            let rows = over(&own.frequencies, &driver.excursion);
            out.put("excursion", "mm", &rows, |p| *p);
        }
        if let Some(port) = own.ports.first() {
            let rows = over(&own.frequencies, &port.speed);
            out.put("port_speed", "m/s", &rows, |p| *p);
        }
        if let Some(inside) = &self.inside {
            let rows = over(&inside.frequencies, &inside.level);
            out.put("level_with_walls", "dB", &rows, |p| *p);
        }
        if let Some(sound) = &self.outside {
            let rows = over(&sound.frequencies, &sound.level);
            out.put("level_around", "dB", &rows, |p| *p);
            let rows = over(&sound.frequencies, &sound.directivity_index);
            out.put("directivity_index", "dB", &rows, |p| *p);
        }
        out.found
    }

    fn warnings(&self) -> Vec<String> {
        self.response.warnings.clone()
    }
}

/// The units of the settings that have one; of a setting in a named item
/// (`added_masses.Battery.mass`) by the item's list.
const UNITS: &[(&str, &str)] = &[
    ("rotation_speed", "rpm"),
    ("flight_speed", "m/s"),
    ("wind_speed", "m/s"),
    ("speed", "m/s"),
    ("height", "m"),
    ("temperature", "°C"),
    ("axis.origin", "mm"),
    ("blade_start", "mm"),
    ("liquid.temperature", "°C"),
    ("liquid.density", "g/cm³"),
    ("liquid.viscosity", "mm²/s"),
    ("ring_gap", "mm"),
    ("roughness", "mm"),
    ("throat_area", "mm²"),
    ("fluid.density", "kg/m³"),
    ("fluid.viscosity", "Pa·s"),
    ("ground", "mm"),
    ("cell_size", "mm"),
    ("mass", "kg"),
    ("center_of_gravity", "mm"),
    ("extra_drag_area", "mm²"),
    ("added_masses.*.mass", "kg"),
    ("added_masses.*.at", "mm"),
    ("voltage", "V"),
    ("distance", "mm"),
    ("radiation.distance", "mm"),
    ("radiation.lowest", "Hz"),
    ("radiation.highest", "Hz"),
    ("radiation.angle_step", "°"),
    ("air_and_walls.highest", "Hz"),
    ("fit.from", "Hz"),
    ("fit.to", "Hz"),
    ("fit.level", "dB"),
    ("fit.least_impedance", "Ω"),
    ("ports.*.length", "mm"),
    ("ways.*.wire", "mm"),
];

fn unit_of(name: &str) -> &'static str {
    // The item's own name may have full stops in it.
    let general = match (name.split_once('.'), name.rsplit_once('.')) {
        (Some((list, rest)), Some((_, last))) if rest.contains('.') => {
            format!("{list}.*.{last}")
        }
        _ => name.to_owned(),
    };
    UNITS
        .iter()
        .find(|(known, _)| *known == general)
        .map_or("", |(_, unit)| unit)
}

/// The settings of a study a result follows besides the design's shapes:
/// its bodies, and its kind's own values as the file has them, flattened
/// to `list.item.value`. One that is left at "found by MitCad" or "none"
/// is not among them. A static study's are its supports, loads, load cases,
/// materials and mesh, without the angle and the speed of its Aircraft Loads:
/// those are values a range varies, as parameters are.
pub fn settings(study: &SimulationStudy) -> Vec<KeptSetting> {
    let values = match study.kind {
        StudyKind::Propeller => serde_json::to_value(&study.propeller),
        StudyKind::WindTurbine => serde_json::to_value(&study.wind_turbine),
        StudyKind::Fan => serde_json::to_value(&study.fan),
        StudyKind::Pump => serde_json::to_value(&study.pump),
        StudyKind::Airflow => serde_json::to_value(&study.airflow),
        StudyKind::Aerodynamics => serde_json::to_value(&study.aerodynamics),
        StudyKind::Loudspeaker => serde_json::to_value(&study.loudspeaker),
        // What holds and loads the bodies, and the mesh (mitcad#8144).
        // The angle and the speed of an Aircraft Load are told as parameters.
        StudyKind::Static => {
            let mut loads = study.loads.clone();
            for load in &mut loads {
                for flight in FlightValue::ALL {
                    flight.put(load, None);
                }
            }
            serde_json::to_value(serde_json::json!({
                "supports": study.supports,
                "loads": loads,
                "load_cases": study.load_cases,
                "materials": study.materials,
                "mesh": study.mesh,
            }))
        }
        _ => return Vec::new(),
    }
    .expect("a study's values always serialize");
    let bodies = serde_json::to_value(&study.bodies).expect("a study's bodies always serialize");
    let mut out = Vec::new();
    flatten("bodies", &bodies, &mut out);
    flatten("", &values, &mut out);
    out
}

fn flatten(name: &str, value: &Value, out: &mut Vec<KeptSetting>) {
    let within = |key: &str| {
        if name.is_empty() {
            key.to_owned()
        } else {
            format!("{name}.{key}")
        }
    };
    let mut put = |value: SettingValue| {
        out.push(KeptSetting {
            name: name.to_owned(),
            unit: unit_of(name).to_owned(),
            value,
        });
    };
    match value {
        Value::Null => {}
        Value::Bool(flag) => put(SettingValue::Flag(*flag)),
        Value::Number(number) => {
            if let Some(number) = number.as_f64() {
                put(SettingValue::Number(number));
            }
        }
        Value::String(text) => put(SettingValue::Text(text.clone())),
        Value::Object(fields) => {
            for (key, value) in fields {
                flatten(&within(key), value, out);
            }
        }
        Value::Array(items) if items.is_empty() => {}
        Value::Array(items) if items.iter().all(|item| item["name"].is_string()) => {
            for item in items {
                let own = within(item["name"].as_str().unwrap_or_default());
                for (key, value) in item.as_object().into_iter().flatten() {
                    if key != "name" {
                        flatten(&format!("{own}.{key}"), value, out);
                    }
                }
            }
        }
        Value::Array(_) => put(SettingValue::Text(words(value))),
    }
}

/// A list as one text: a point `(1, 0, 0)`, bodies `F1.b0; F2.b0`, rows
/// `at 0.5 chord 120; at 1 chord 90`.
fn words(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Array(items) => {
            let numbers = items.iter().all(Value::is_number);
            let parts: Vec<String> = items.iter().map(words).collect();
            if numbers {
                format!("({})", parts.join(", "))
            } else {
                parts.join("; ")
            }
        }
        Value::Object(fields) => {
            let parts: Vec<String> = fields
                .iter()
                .map(|(key, value)| match key.as_str() {
                    "body" => words(value),
                    _ => format!("{key} {}", words(value)),
                })
                .collect();
            parts.join(" ")
        }
        other => other.to_string(),
    }
}
