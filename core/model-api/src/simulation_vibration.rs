// SPDX-License-Identifier: MIT
//! Vibration studies in the API (mitcad#6433): their results in brief with
//! the largest stress of the range, the curve of a picked point with its
//! peaks named by mode, the fields of `simulation_field` (over the whole
//! range, or at a frequency with the shape at a phase of the period), and
//! their part of the report. See `reference/simulation.md`, "Simulation
//! studies: vibration".
//!
//! Lengths are in mm, stresses in MPa, frequencies in Hz, accelerations in
//! g, phases in degrees.

use std::fmt::Write as _;

use serde_json::{Value, json};

use super::ApiError;
use super::simulation::{
    FieldQuery, extremes, field_probes, hidden_extremes, iso_surfaces_json, outline_json,
    probe_labels, section_of,
};
use super::simulation_report::{Units, escape, number, table, value_at};
use super::simulation_safety::Placed;
use mitcad_fea::Mesh;
use mitcad_fea::modal::mode_name;
use mitcad_fea::probe::{Location, locate, node_value_at};
use mitcad_fea::store::StoredResults;
use mitcad_fea::surface::{drawn_places, node_field};
use mitcad_fea::vibration::{
    Excitation, FrequencyPoint, PlaceSwing, RandomFields, VibrationResults, largest_size, swing,
};
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::vibration::{
    LIMITS, LoadPhase, Motion, Shaking, StudyVibration, USUAL_DAMPING, worst_frequency,
};
use mitcad_model::simulation::{STANDARD_GRAVITY, SimulationStudy, StudyKind};

/// A random vibration's largest value counted on, in root mean squares: it
/// is passed for 0.3 % of the time.
const SIGMAS: f64 = 3.0;

/// Whether a study is a vibration study.
pub(super) fn is_vibration<K: Kernel>(doc: &Document<K>, name: &str) -> bool {
    doc.simulation_study(name)
        .is_ok_and(|study| study.kind == StudyKind::Vibration)
}

fn size(v: &[f64; 3]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

fn in_g(acceleration: f64) -> f64 {
    acceleration / STANDARD_GRAVITY
}

/// The mode a frequency is a resonance of: the nearest one within the width
/// of its peak.
fn resonance(vibration: &VibrationResults, frequency: f64) -> Option<usize> {
    let away = |mode: usize| {
        let own = vibration.modes[mode].frequency();
        ((frequency - own) / own).abs()
    };
    (0..vibration.modes.len())
        .filter(|&mode| {
            let near = away(mode);
            near.is_finite() && near <= 0.01 + 2.0 * vibration.modes[mode].damping
        })
        .min_by(|a, b| away(*a).total_cmp(&away(*b)))
}

/// The mode that moves the bodies the most at a point of the range.
fn leading(mesh: &Mesh, vibration: &VibrationResults, point: &FrequencyPoint) -> Option<usize> {
    let place = locate(mesh, *mesh.nodes.get(point.displacement.node)?)?;
    let moves = vibration.place(mesh, place, &[point.frequency]);
    moves.first().and_then(|(_, mode)| *mode)
}

fn mode_json(mode: Option<usize>) -> Value {
    mode.map_or(Value::Null, |mode| json!(mode + 1))
}

/// The places of a curve that stand above both of their neighbours, each
/// with the mode that `mode` gives it; of several of one mode the highest.
fn peaks(values: &[f64], mode: impl Fn(usize) -> Option<usize>) -> Vec<(usize, Option<usize>)> {
    let mut found: Vec<(usize, Option<usize>)> = Vec::new();
    for at in 1..values.len().saturating_sub(1) {
        if !(values[at] > values[at - 1] && values[at] >= values[at + 1]) {
            continue;
        }
        let own = mode(at);
        match found.iter_mut().find(|(_, known)| *known == own) {
            Some(known) if values[known.0] < values[at] => known.0 = at,
            Some(_) => {}
            None => found.push((at, own)),
        }
    }
    found.sort_by_key(|(at, _)| *at);
    found
}

/// A body's largest stress of the range, or three times its RMS stress.
struct BodyStress {
    value: f64,
    node: usize,
    /// The frequency it comes at; none under a random shaking.
    frequency: Option<f64>,
    yields: Option<f64>,
}

impl BodyStress {
    fn safety(&self) -> Option<f64> {
        self.yields
            .filter(|_| self.value > 0.0)
            .map(|yields| yields / self.value)
    }
}

/// Each body's largest stress; none for a body without a node.
fn body_stresses(
    results: &StoredResults,
    vibration: &VibrationResults,
    placed: &Placed,
) -> Vec<Option<BodyStress>> {
    let (stress, factor) = match &vibration.random {
        Some(random) => (&random.stress, SIGMAS),
        None => (&vibration.envelope.stress, 1.0),
    };
    let mut found: Vec<Option<BodyStress>> = results.bodies.iter().map(|_| None).collect();
    for (node, body) in results.mesh.node_bodies().into_iter().enumerate() {
        let (Some(value), Some(own)) = (stress.get(node), found.get_mut(body)) else {
            continue;
        };
        let value = factor * value;
        if own.as_ref().is_some_and(|own| own.value >= value) {
            continue;
        }
        *own = Some(BodyStress {
            value,
            node,
            frequency: vibration.envelope.stress_frequency.get(node).copied(),
            yields: placed.solids.get(body).and_then(|strength| strength.yields),
        });
    }
    found
}

/// The body closest to its yield strength, and how much of it the stress
/// is.
fn hardest(bodies: &[Option<BodyStress>]) -> Option<(usize, f64)> {
    bodies
        .iter()
        .enumerate()
        .filter_map(|(index, body)| {
            let own = body.as_ref()?;
            Some((index, own.value / own.yields?))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// The results in one sentence, without its full stop.
fn verdict(vibration: &VibrationResults, bodies: &[Option<BodyStress>]) -> String {
    let hardest = hardest(bodies);
    let percent = hardest.map(|(_, share)| number(three_digits(100.0 * share)));
    if vibration.random.is_some() {
        return match percent {
            Some(percent) => {
                format!("Three times the RMS stress is {percent} % of the yield strength")
            }
            None => "Shaken at random, without a yield strength to compare with".to_owned(),
        };
    }
    // The body closest to yielding, else the one with the largest stress.
    let told = hardest
        .and_then(|(body, _)| bodies[body].as_ref())
        .or_else(|| {
            let own = bodies.iter().flatten();
            own.max_by(|a, b| a.value.total_cmp(&b.value))
        });
    let frequency = told
        .and_then(|own| own.frequency)
        .unwrap_or_else(|| worst_frequency(vibration));
    let shown = number(three_digits(frequency));
    let at = match resonance(vibration, frequency) {
        Some(mode) => format!(
            "The stress is the largest at {shown} Hz, a natural frequency (mode {})",
            mode + 1
        ),
        None => format!("The stress is the largest at {shown} Hz, away from a natural frequency"),
    };
    match percent {
        Some(percent) => format!("{at}: {percent} % of the yield strength"),
        None => at,
    }
}

/// A number rounded to three significant digits.
fn three_digits(value: f64) -> f64 {
    if value == 0.0 || !value.is_finite() {
        return value;
    }
    let unit = 10f64.powi(value.abs().log10().floor() as i32 - 2);
    (value / unit).round() * unit
}

/// What makes the numbers less than they look, in words.
fn warnings(
    results: &StoredResults,
    vibration: &VibrationResults,
    bodies: &[Option<BodyStress>],
) -> Vec<String> {
    let mut found = Vec::new();
    for (name, own) in results.bodies.iter().zip(bodies) {
        let Some(own) = own
            .as_ref()
            .filter(|own| own.safety().is_some_and(|s| s < 1.0))
        else {
            continue;
        };
        found.push(match own.frequency {
            Some(frequency) => format!(
                "{name}: the stress passes the yield strength at {} Hz. The part bends for good or breaks there, and the numbers above the yield strength are not real.",
                number(three_digits(frequency))
            ),
            None => format!(
                "{name}: three times the RMS stress passes the yield strength. The part can bend for good or break."
            ),
        });
    }
    // Still growing where the range ends.
    if let [.., before, last] = vibration.points.as_slice()
        && vibration
            .worst()
            .is_some_and(|worst| worst.frequency == last.frequency)
        && last.stress.value > 1.001 * before.stress.value
    {
        let above = vibration
            .modes
            .iter()
            .position(|mode| mode.frequency() > last.frequency);
        found.push(match above {
            Some(mode) => format!(
                "The stress still grows where the range ends: mode {} is above it, at {} Hz. Raise the highest frequency to see how large it gets.",
                mode + 1,
                number(three_digits(vibration.modes[mode].frequency()))
            ),
            None => "The stress still grows where the range ends. Raise the highest frequency to see how large it gets.".to_owned(),
        });
    }
    found
}

/// What shook the bodies, as the results have it.
fn shaking_word(excitation: &Excitation) -> &'static str {
    match excitation {
        Excitation::Loads { .. } => "loads",
        Excitation::Base { .. } => "supports",
        Excitation::Random { .. } => "random",
    }
}

/// The largest root mean square of a vector's size over the nodes, and
/// where.
fn largest_rms(values: &[[f64; 3]]) -> (f64, usize) {
    values
        .iter()
        .enumerate()
        .map(|(node, v)| (size(v), node))
        .fold(
            (0.0, 0),
            |most, own| if own.0 > most.0 { own } else { most },
        )
}

fn random_json(mesh: &Mesh, random: &RandomFields) -> [Value; 2] {
    let (moved, displacement_at) = largest_rms(&random.displacement);
    let (shaken, acceleration_at) = largest_rms(&random.acceleration);
    let (stress, stress_at) = random
        .stress
        .iter()
        .enumerate()
        .map(|(node, s)| (*s, node))
        .fold(
            (0.0, 0),
            |most, own| if own.0 > most.0 { own } else { most },
        );
    [1.0, SIGMAS].map(|factor| {
        json!({
            "stress": {"value": factor * stress, "at": mesh.nodes.get(stress_at)},
            "displacement": {"value": factor * moved, "at": mesh.nodes.get(displacement_at)},
            "acceleration": {"value": factor * in_g(shaken), "at": mesh.nodes.get(acceleration_at)},
        })
    })
}

/// A vibration study's results in brief: `simulation_results`' `vibration`,
/// and what they warn of.
pub(super) fn summary_json(
    results: &StoredResults,
    vibration: &VibrationResults,
    placed: &Placed,
) -> (Value, Vec<String>) {
    let mesh = &results.mesh;
    let bodies = body_stresses(results, vibration, placed);
    // The share of the bodies' mass that a shaking along X, Y and Z moves.
    let share = |mode: usize| -> [f64; 3] {
        std::array::from_fn(|k| {
            let total = vibration.total_mass[k];
            if total > 0.0 {
                vibration.modes[mode].effective_mass[k] / total
            } else {
                0.0
            }
        })
    };
    let modes: Vec<Value> = vibration
        .modes
        .iter()
        .enumerate()
        .map(|(index, mode)| {
            let frequency = mode.frequency();
            json!({
                "mode": index + 1,
                "name": mode_name(index),
                "frequency": frequency,
                "damping": mode.damping,
                "mass_fraction": share(index),
                "in_range": (vibration.from..=vibration.to).contains(&frequency),
            })
        })
        .collect();
    let rows: Vec<Value> = results
        .bodies
        .iter()
        .zip(&bodies)
        .map(|(name, own)| match own {
            Some(own) => json!({
                "name": name,
                "stress": own.value,
                "at": mesh.nodes.get(own.node),
                "frequency": own.frequency,
                "yield_strength": own.yields,
                "safety_factor": own.safety(),
            }),
            None => json!({"name": name}),
        })
        .collect();
    let node_bodies = mesh.node_bodies();
    let body_of = |node: usize| {
        node_bodies
            .get(node)
            .and_then(|body| results.bodies.get(*body))
    };
    let mut answer = json!({
        "shaking": shaking_word(&vibration.excitation),
        "from": vibration.from,
        "to": vibration.to,
        "modes": modes,
        "bodies": rows,
        "safety_factor": hardest(&bodies).map(|(_, share)| 1.0 / share).filter(|s| s.is_finite()),
        "verdict": verdict(vibration, &bodies),
        "limits": LIMITS,
    });
    if let Some(random) = &vibration.random {
        let [rms, most] = random_json(mesh, random);
        answer["rms"] = rms;
        answer["three_sigma"] = most;
    } else {
        // Each quantity's largest value of the range.
        let largest = |pick: fn(&FrequencyPoint) -> mitcad_fea::vibration::Largest, unit: f64| {
            let point = vibration
                .points
                .iter()
                .max_by(|a, b| pick(a).value.total_cmp(&pick(b).value));
            point.map_or(Value::Null, |point| {
                let own = pick(point);
                json!({
                    "value": own.value / unit,
                    "at": mesh.nodes.get(own.node),
                    "body": body_of(own.node),
                    "frequency": point.frequency,
                    "mode": mode_json(resonance(vibration, point.frequency)),
                })
            })
        };
        answer["largest_stress"] = largest(|point| point.stress, 1.0);
        answer["largest_displacement"] = largest(|point| point.displacement, 1.0);
        answer["largest_acceleration"] = largest(|point| point.acceleration, STANDARD_GRAVITY);
        let list = |pick: fn(&FrequencyPoint) -> f64| -> Vec<f64> {
            vibration.points.iter().map(pick).collect()
        };
        let stresses = list(|point| point.stress.value);
        let found = peaks(&stresses, |at| {
            leading(mesh, vibration, &vibration.points[at])
        });
        let found: Vec<Value> = found
            .into_iter()
            .map(|(at, mode)| {
                let point = &vibration.points[at];
                json!({
                    "frequency": point.frequency,
                    "mode": mode_json(mode),
                    "name": mode.map(mode_name),
                    "stress": point.stress.value,
                    "displacement": point.displacement.value,
                    "acceleration": in_g(point.acceleration.value),
                })
            })
            .collect();
        answer["peaks"] = json!(found);
        answer["curve"] = json!({
            "frequency": list(|point| point.frequency),
            "stress": stresses,
            "displacement": list(|point| point.displacement.value),
            "acceleration": list(|point| in_g(point.acceleration.value)),
        });
    }
    (answer, warnings(results, vibration, &bodies))
}

/// A solved vibration study's row in `simulation_studies`.
pub(super) fn studies_row(
    results: &StoredResults,
    placed: &Placed,
    current: bool,
) -> Option<Value> {
    let vibration = results.vibration.as_ref()?;
    let bodies = body_stresses(results, vibration, placed);
    Some(json!({
        "verdict": verdict(vibration, &bodies),
        "safety_factor": hardest(&bodies).map(|(_, share)| 1.0 / share).filter(|s| s.is_finite()),
        "random": vibration.random.is_some(),
        "current": current,
    }))
}

/// The amplitude of a place's swing as a vector's size.
fn amplitude(values: &[mitcad_fea::vibration::Complex; 3]) -> f64 {
    largest_size(&values.map(|v| v.re), &values.map(|v| v.im))
}

/// A picked point of `simulation_results`: its largest stress, and its
/// displacement and acceleration over the frequencies with their peaks, or
/// what a random shaking does to it.
pub(super) fn probe_json(
    results: &StoredResults,
    vibration: &VibrationResults,
    location: Location,
) -> Value {
    let mesh = &results.mesh;
    let frequencies = vibration.frequencies();
    let places = vibration.place(mesh, location, &frequencies);
    if let Some(random) = &vibration.random {
        let [displacement, acceleration] = vibration.random_place(mesh, location);
        let acceleration = acceleration.map(in_g);
        let stress = node_value_at(mesh, &random.stress, location).unwrap_or(0.0);
        let of = |factor: f64| {
            json!({
                "stress": factor * stress,
                "displacement": factor * size(&displacement),
                "displacement_xyz": displacement.map(|v| factor * v),
                "acceleration": factor * size(&acceleration),
                "acceleration_xyz": acceleration.map(|v| factor * v),
            })
        };
        // The squares of the parts per Hz, X, Y and Z together.
        let density = |values: &[mitcad_fea::vibration::Complex; 3]| -> f64 {
            values.iter().map(|v| v.size().powi(2)).sum()
        };
        let moved: Vec<f64> = places
            .iter()
            .map(|(own, _)| density(&own.displacement))
            .collect();
        let shaken: Vec<f64> = places
            .iter()
            .map(|(own, _)| density(&own.acceleration) / STANDARD_GRAVITY.powi(2))
            .collect();
        return json!({
            "rms": of(1.0),
            "three_sigma": of(SIGMAS),
            "curve": {
                "frequency": frequencies,
                "displacement_density": moved,
                "acceleration_density": shaken,
            },
        });
    }
    let list = |pick: &dyn Fn(&PlaceSwing) -> f64| -> Vec<f64> {
        places.iter().map(|(own, _)| pick(own)).collect()
    };
    let displacement = list(&|own| amplitude(&own.displacement));
    let acceleration = list(&|own| in_g(amplitude(&own.acceleration)));
    let found: Vec<Value> = peaks(&displacement, |at| places[at].1)
        .into_iter()
        .map(|(at, mode)| {
            json!({
                "frequency": frequencies[at],
                "mode": mode_json(mode),
                "name": mode.map(mode_name),
                "displacement": displacement[at],
                "acceleration": acceleration[at],
            })
        })
        .collect();
    // Along X, Y and Z, each with its phase.
    let along: Vec<[f64; 3]> = places
        .iter()
        .map(|(own, _)| own.displacement.map(|v| v.size()))
        .collect();
    let phase: Vec<[f64; 3]> = places
        .iter()
        .map(|(own, _)| own.displacement.map(|v| v.phase().to_degrees()))
        .collect();
    let envelope = &vibration.envelope;
    // At the frequency of the nearest of the element's nodes.
    let nearest = {
        let place = mesh.elements[location.element].nodes;
        let weights = mitcad_fea::element::shape(location.natural);
        let own = place.iter().zip(weights);
        own.max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(node, _)| *node)
    };
    json!({
        "largest_stress": node_value_at(mesh, &envelope.stress, location),
        "stress_frequency": nearest.and_then(|node| envelope.stress_frequency.get(node)),
        "peaks": found,
        "curve": {
            "frequency": frequencies,
            "displacement": displacement,
            "acceleration": acceleration,
            "displacement_xyz": along,
            "phase_xyz": phase,
        },
    })
}

/// What `simulation_field` colors a vibration study's bodies by.
#[derive(Clone, Copy, PartialEq)]
enum VibrationQuantity {
    /// Over the whole range.
    LargestStress,
    StressFrequency,
    LargestDisplacement,
    LargestAcceleration,
    /// At a frequency.
    Stress,
    Displacement,
    Acceleration,
    /// Of a random vibration: times its RMS.
    RandomStress(f64),
    RandomDisplacement(f64),
    RandomAcceleration(f64),
}

const SWEPT_NAMES: &str = "largest_stress, stress_frequency, largest_displacement, largest_acceleration, stress, displacement or acceleration";
const RANDOM_NAMES: &str = "rms_stress, three_sigma_stress, rms_displacement, three_sigma_displacement, rms_acceleration or three_sigma_acceleration";

impl VibrationQuantity {
    fn named(name: &str, random: bool) -> Option<Self> {
        Some(if random {
            match name {
                "rms_stress" => Self::RandomStress(1.0),
                "three_sigma_stress" | "von_mises" => Self::RandomStress(SIGMAS),
                "rms_displacement" => Self::RandomDisplacement(1.0),
                "three_sigma_displacement" => Self::RandomDisplacement(SIGMAS),
                "rms_acceleration" => Self::RandomAcceleration(1.0),
                "three_sigma_acceleration" => Self::RandomAcceleration(SIGMAS),
                _ => return None,
            }
        } else {
            match name {
                "largest_stress" | "von_mises" => Self::LargestStress,
                "stress_frequency" => Self::StressFrequency,
                "largest_displacement" => Self::LargestDisplacement,
                "largest_acceleration" => Self::LargestAcceleration,
                "stress" => Self::Stress,
                "displacement" => Self::Displacement,
                "acceleration" => Self::Acceleration,
                _ => return None,
            }
        })
    }

    fn unit(self) -> &'static str {
        match self {
            Self::LargestStress | Self::Stress | Self::RandomStress(_) => "MPa",
            Self::StressFrequency => "Hz",
            Self::LargestDisplacement | Self::Displacement | Self::RandomDisplacement(_) => "mm",
            Self::LargestAcceleration | Self::Acceleration | Self::RandomAcceleration(_) => "g",
        }
    }
}

/// The bodies' size: their box's diagonal.
fn diagonal(mesh: &Mesh) -> f64 {
    let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for node in &mesh.nodes {
        for k in 0..3 {
            low[k] = low[k].min(node[k]);
            high[k] = high[k].max(node[k]);
        }
    }
    let across: [f64; 3] = std::array::from_fn(|k| high[k] - low[k]);
    size(&across)
}

/// The shape a field is drawn in.
struct Shape {
    /// Every node's displacement.
    moved: Vec<[f64; 3]>,
    scale: f64,
    /// Hz, and degrees; none under a random shaking.
    moment: Option<(f64, f64)>,
    /// Both parts of the swing.
    parts: Option<[Vec<[f64; 3]>; 2]>,
}

/// The shape at the query's frequency (that of the largest stress without
/// one) and phase (that of the largest movement).
fn shape_of(
    results: &StoredResults,
    vibration: &VibrationResults,
    query: &FieldQuery,
) -> Result<Shape, ApiError> {
    let study = &query.study;
    if query
        .scale
        .is_some_and(|scale| !(scale.is_finite() && scale >= 0.0))
    {
        return Err(ApiError("the scale must not be negative".to_owned()));
    }
    if vibration.random.is_some() {
        if query.frequency.is_some() || query.phase.is_some() || query.motion {
            return Err(ApiError(format!(
                "{study} shakes at random: it has no frequency, phase or motion to show"
            )));
        }
        return Ok(Shape {
            moved: vec![[0.0; 3]; results.mesh.nodes.len()],
            scale: 0.0,
            moment: None,
            parts: None,
        });
    }
    let frequency = query
        .frequency
        .unwrap_or_else(|| worst_frequency(vibration));
    let near = 1e-9 * frequency;
    if !(vibration.from - near..=vibration.to + near).contains(&frequency) {
        return Err(ApiError(format!(
            "{study} is solved from {} to {} Hz: choose a frequency between them",
            number(vibration.from),
            number(vibration.to)
        )));
    }
    if query.phase.is_some_and(|phase| !phase.is_finite()) {
        return Err(ApiError("the phase must be a number".to_owned()));
    }
    let swinging = vibration.swing(frequency);
    let dot = |a: &[f64; 3], b: &[f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // The most that a node moves, and the phase it does it at.
    let (largest, phase) = swinging
        .re
        .iter()
        .zip(&swinging.im)
        .map(|(re, im)| swing(dot(re, re), dot(im, im), dot(re, im)))
        .fold(
            (0.0, 0.0),
            |most, own| if own.0 > most.0 { own } else { most },
        );
    let phase = query.phase.map_or(phase, f64::to_radians);
    let bodies = diagonal(&results.mesh);
    let scale = query
        .scale
        .unwrap_or(if largest > 0.0 && bodies.is_finite() {
            0.05 * bodies / largest
        } else {
            0.0
        });
    Ok(Shape {
        moved: swinging.at(phase),
        scale,
        moment: Some((frequency, phase.to_degrees())),
        parts: Some([swinging.re, swinging.im]),
    })
}

/// Each node's value of a quantity.
fn node_quantity(
    results: &StoredResults,
    vibration: &VibrationResults,
    quantity: VibrationQuantity,
    shape: &Shape,
) -> Result<Vec<f64>, ApiError> {
    let envelope = &vibration.envelope;
    let to_g = |values: &[f64]| -> Vec<f64> { values.iter().map(|a| in_g(*a)).collect() };
    let frequency = shape
        .moment
        .map_or(vibration.to, |(frequency, _)| frequency);
    let random = || {
        vibration
            .random
            .as_ref()
            .ok_or_else(|| ApiError("the study does not shake at random".to_owned()))
    };
    Ok(match quantity {
        VibrationQuantity::LargestStress => envelope.stress.clone(),
        VibrationQuantity::StressFrequency => envelope.stress_frequency.clone(),
        VibrationQuantity::LargestDisplacement => envelope.displacement.clone(),
        VibrationQuantity::LargestAcceleration => to_g(&envelope.acceleration),
        VibrationQuantity::Stress => {
            vibration
                .stress_at(&results.mesh, frequency)
                .map_err(|e| ApiError(e.to_string()))?
                .0
        }
        VibrationQuantity::Displacement => vibration.amplitudes(frequency).0,
        VibrationQuantity::Acceleration => to_g(&vibration.amplitudes(frequency).1),
        VibrationQuantity::RandomStress(times) => {
            random()?.stress.iter().map(|s| times * s).collect()
        }
        VibrationQuantity::RandomDisplacement(times) => {
            let values = random()?.displacement.iter();
            values.map(|u| times * size(u)).collect()
        }
        VibrationQuantity::RandomAcceleration(times) => {
            let values = random()?.acceleration.iter();
            values.map(|a| times * in_g(size(a))).collect()
        }
    })
}

/// The `simulation_field` of a vibration study: a quantity of the whole
/// range, or the amplitude at `frequency`, on the shape the bodies have at
/// `phase` of the period. The values are amplitudes, so they stay as the
/// phase goes on; with `motion` both parts of the shape are given, to be
/// played without another query.
pub(super) fn field_json<K: Kernel>(
    doc: &Document<K>,
    query: &FieldQuery,
) -> Result<Value, ApiError> {
    let study = &query.study;
    if query.load_case.is_some() {
        return Err(ApiError(format!(
            "{study} has no load cases: choose a frequency"
        )));
    }
    let key = doc.simulation_key(study)?;
    let found = doc.simulation_results(study);
    let Some((results, vibration)) = found
        .as_ref()
        .and_then(|results| Some((results, results.vibration.as_ref()?)))
    else {
        return Ok(json!({"study": study, "solved": false}));
    };
    let random = vibration.random.is_some();
    let name = query.quantity.as_deref().unwrap_or(if random {
        "three_sigma_stress"
    } else {
        "largest_stress"
    });
    let quantity = VibrationQuantity::named(name, random).ok_or_else(|| {
        let names = if random { RANDOM_NAMES } else { SWEPT_NAMES };
        ApiError(format!("{study} has no {name} ({names})"))
    })?;
    if query.motion && query.section.is_some() {
        return Err(ApiError(
            "the motion is not given with a section: ask for the phases one by one".to_owned(),
        ));
    }
    let mesh = &results.mesh;
    let shape = shape_of(results, vibration, query)?;
    let nodal = node_quantity(results, vibration, quantity, &shape)?;
    let places = drawn_places(mesh, Some(&shape.moved), shape.scale);
    let field = node_field(mesh, &nodal, Some(&shape.moved), shape.scale);
    let motion = match shape.parts.as_ref().filter(|_| query.motion) {
        // The drawn points' own, in the order of `points`.
        Some(parts) => {
            let still = node_field(mesh, &nodal, None, 0.0).points;
            let [re, im] = parts.each_ref().map(|part| {
                node_field(mesh, &nodal, Some(part), 1.0)
                    .points
                    .iter()
                    .zip(&still)
                    .flat_map(|(moved, still)| [0, 1, 2].map(|k| moved[k] - still[k]))
                    .collect::<Vec<f64>>()
            });
            let still: Vec<f64> = still.into_iter().flatten().collect();
            json!({"points": still, "re": re, "im": im})
        }
        None => Value::Null,
    };
    let iso = iso_surfaces_json(query, mesh, Some(&nodal), &places)?;
    let outline = if query.outline {
        outline_json(&node_field(mesh, &nodal, None, 0.0))
    } else {
        Value::Null
    };
    let (field, section, _) = match &query.section {
        None => (field, Value::Null, None),
        Some(input) => section_of(&field, mesh, &places, &nodal, input)?,
    };
    let range = [field.min, field.max];
    let hidden = hidden_extremes(mesh, &results.bodies, name, &nodal, &places, range);
    let probes = probe_labels(
        results,
        &field_probes(doc, query),
        |location| node_value_at(mesh, &nodal, location),
        |at, location| {
            let nodes = &mesh.elements[location.element].nodes;
            let weights = mitcad_fea::element::shape(location.natural);
            let mut drawn = at;
            for (node, weight) in nodes.iter().zip(weights) {
                for (own, moved) in drawn.iter_mut().zip(shape.moved[*node]) {
                    *own += shape.scale * weight * moved;
                }
            }
            drawn
        },
    );
    let points: Vec<f64> = field.points.iter().flatten().copied().collect();
    let triangles: Vec<u32> = field.triangles.iter().flatten().copied().collect();
    let (min_at, max_at) = extremes(&field.points, &field.values);
    Ok(json!({
        "study": study,
        "solved": true,
        "current": results.key == key,
        "load_case": Value::Null,
        "quantity": name,
        "unit": quantity.unit(),
        "frequency": shape.moment.map(|(frequency, _)| frequency),
        "phase": shape.moment.map(|(_, phase)| phase),
        "mode": mode_json(shape.moment.and_then(|(frequency, _)| resonance(vibration, frequency))),
        "motion": motion,
        "scale": shape.scale,
        "min": field.min,
        "max": field.max,
        "min_at": min_at,
        "max_at": max_at,
        "hidden": hidden,
        "points": points,
        "values": field.values,
        "triangles": triangles,
        "section": section,
        "probes": probes,
        "iso": iso,
        "outline": outline,
    }))
}

/// A share of critical damping in percent.
fn percent(share: f64) -> String {
    format!("{} %", number(100.0 * share))
}

/// A direction in words where it is an axis's.
fn direction_words(direction: &[f64; 3]) -> String {
    for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
        if direction[k] != 0.0 && (0..3).all(|other| other == k || direction[other] == 0.0) {
            return (*axis).to_owned();
        }
    }
    let parts: Vec<String> = direction.iter().map(|d| number(*d)).collect();
    format!("({})", parts.join(", "))
}

/// A vibration study's own set-up in the report: what shakes the bodies,
/// the range and the damping.
pub(super) fn setup_html(out: &mut String, study: &SimulationStudy, units: &Units) {
    let values: &StudyVibration = &study.vibration;
    out.push_str("<h3>Vibration</h3>\n");
    let mut rows = Vec::new();
    let mut row = |name: &str, value: String| rows.push(vec![name.to_owned(), value]);
    match &values.shaking {
        Shaking::Loads { .. } => row("Shaken by", "the loads, all at the same time".to_owned()),
        Shaking::Supports {
            direction,
            motion,
            size,
        } => {
            row("Shaken by", "the supports, all together".to_owned());
            row("Direction", direction_words(direction));
            row(
                "Amplitude",
                match motion {
                    Motion::Acceleration => format!("{} g", number(*size)),
                    Motion::Displacement => units.length.text(*size),
                    Motion::Speed => format!("{}/s", units.length.text(*size)),
                },
            );
        }
        Shaking::Random { direction, .. } => {
            row("Shaken by", "the supports, at random".to_owned());
            row("Direction", direction_words(direction));
            if let Some(rms) = values.shaking.rms() {
                row("RMS acceleration", format!("{} g", number(rms)));
            }
        }
    }
    let [from, to] = values.range();
    row(
        "Frequencies",
        format!("{} to {} Hz", number(from), number(to)),
    );
    row("Damping, share of critical", percent(values.damping));
    for own in &values.mode_damping {
        row(
            &format!("Damping of mode {}", own.mode),
            percent(own.damping),
        );
    }
    table(out, &["Setting", "Value"], &rows);
    let usual: Vec<String> = USUAL_DAMPING
        .iter()
        .map(|(what, low, high)| format!("{what} {} to {}", number(100.0 * low), percent(*high)))
        .collect();
    let _ = writeln!(
        out,
        "<p class=\"note\">Usual damping: {}.</p>",
        escape(&usual.join(", "))
    );
    match &values.shaking {
        Shaking::Loads { phases } if !phases.is_empty() => {
            let rows: Vec<Vec<String>> = phases
                .iter()
                .map(|LoadPhase { load, phase }| vec![escape(load), format!("{}°", number(*phase))])
                .collect();
            table(out, &["Load", "Ahead by"], &rows);
        }
        Shaking::Random { spectrum, .. } => {
            let rows: Vec<Vec<String>> = spectrum
                .iter()
                .map(|[frequency, density]| {
                    vec![
                        format!("{} Hz", number(*frequency)),
                        format!("{} g²/Hz", number(*density)),
                    ]
                })
                .collect();
            table(out, &["Frequency", "Acceleration density"], &rows);
        }
        _ => {}
    }
}

/// A frequency of an answer.
fn hertz(value: &Value) -> String {
    value
        .as_f64()
        .map_or_else(|| "–".to_owned(), |f| format!("{} Hz", number(f)))
}

fn gravities(value: &Value) -> String {
    value
        .as_f64()
        .map_or_else(|| "–".to_owned(), |a| format!("{} g", number(a)))
}

/// An acceleration with its place.
fn gravities_at(value: &Value, units: &Units) -> String {
    let at: Vec<f64> = value["at"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    let own = gravities(&value["value"]);
    if at.len() == 3 {
        format!("{own} at {}", units.length.vector(&at))
    } else {
        own
    }
}

/// A vibration study's results in the report, from `simulation_results`'
/// `vibration`.
pub(super) fn results_html(out: &mut String, vibration: &Value, units: &Units) {
    let list = |key: &str| vibration[key].as_array().cloned().unwrap_or_default();
    let words = |value: &Value| escape(value.as_str().unwrap_or_default());
    let _ = writeln!(out, "<p><b>{}.</b></p>", words(&vibration["verdict"]));
    let random = vibration["rms"].is_object();
    if random {
        out.push_str("<h3>Largest values</h3>\n");
        let row = |name: &str, own: &Value| {
            vec![
                name.to_owned(),
                value_at(&own["stress"], units.stress, units.length),
                value_at(&own["displacement"], units.length, units.length),
                gravities_at(&own["acceleration"], units),
            ]
        };
        table(
            out,
            &["Value", "Von Mises stress", "Displacement", "Acceleration"],
            &[
                row("RMS", &vibration["rms"]),
                row("Three times the RMS", &vibration["three_sigma"]),
            ],
        );
        out.push_str("<p class=\"note\">The movement stays within three times the RMS for 99.7 % of the time.</p>\n");
    } else {
        out.push_str("<h3>Largest values</h3>\n");
        let row = |name: &str, own: &Value, shown: String| {
            vec![name.to_owned(), shown, hertz(&own["frequency"])]
        };
        let [stress, displacement, acceleration] = [
            "largest_stress",
            "largest_displacement",
            "largest_acceleration",
        ]
        .map(|key| &vibration[key]);
        table(
            out,
            &["Value", "Amplitude", "Frequency"],
            &[
                row(
                    "Von Mises stress",
                    stress,
                    value_at(stress, units.stress, units.length),
                ),
                row(
                    "Displacement",
                    displacement,
                    value_at(displacement, units.length, units.length),
                ),
                row(
                    "Acceleration",
                    acceleration,
                    gravities_at(acceleration, units),
                ),
            ],
        );
        let rows: Vec<Vec<String>> = list("peaks")
            .iter()
            .map(|peak| {
                let value = |key: &str| peak[key].as_f64().unwrap_or(0.0);
                vec![
                    words(&peak["name"]),
                    hertz(&peak["frequency"]),
                    units.stress.text(value("stress")),
                    units.length.text(value("displacement")),
                    gravities(&peak["acceleration"]),
                ]
            })
            .collect();
        if !rows.is_empty() {
            out.push_str("<h3>Peaks</h3>\n");
            table(
                out,
                &[
                    "Mode",
                    "Frequency",
                    "Von Mises stress",
                    "Displacement",
                    "Acceleration",
                ],
                &rows,
            );
        }
    }
    out.push_str("<h3>Bodies</h3>\n");
    let rows: Vec<Vec<String>> = list("bodies")
        .iter()
        .map(|body| {
            let stress = json!({"value": body["stress"], "at": body["at"]});
            vec![
                words(&body["name"]),
                value_at(&stress, units.stress, units.length),
                if random {
                    "–".to_owned()
                } else {
                    hertz(&body["frequency"])
                },
                body["safety_factor"]
                    .as_f64()
                    .map_or_else(|| "no yield strength given".to_owned(), number),
            ]
        })
        .collect();
    table(
        out,
        &[
            "Body",
            if random {
                "Three times the RMS stress"
            } else {
                "Largest von Mises stress"
            },
            "Frequency",
            "Safety factor",
        ],
        &rows,
    );
    out.push_str("<h3>Modes</h3>\n");
    let rows: Vec<Vec<String>> = list("modes")
        .iter()
        .map(|mode| {
            let mass: Vec<String> = mode["mass_fraction"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|share| percent(share.as_f64().unwrap_or(0.0)))
                .collect();
            vec![
                words(&mode["name"]),
                hertz(&mode["frequency"]),
                percent(mode["damping"].as_f64().unwrap_or(0.0)),
                mass.join(", "),
            ]
        })
        .collect();
    if rows.is_empty() {
        out.push_str("<p>None up to twice the highest frequency.</p>\n");
    } else {
        table(
            out,
            &[
                "Mode",
                "Frequency",
                "Damping",
                "Share of the mass along X, Y, Z",
            ],
            &rows,
        );
    }
    out.push_str("<h3>Limits</h3>\n");
    for limit in LIMITS {
        let _ = writeln!(out, "<p class=\"note\">{}</p>", escape(limit));
    }
}

/// The picked points of a vibration study in the report.
pub(super) fn probes_html(out: &mut String, probes: &[Value], units: &Units) {
    let rows: Vec<Vec<String>> = probes
        .iter()
        .flat_map(|probe| {
            let at: Vec<f64> = probe["at"]
                .as_array()
                .map(|a| a.iter().filter_map(Value::as_f64).collect())
                .unwrap_or_default();
            let point = match probe["name"].as_str() {
                Some(name) => format!("{}: {}", escape(name), units.length.vector(&at)),
                None => units.length.vector(&at),
            };
            let own = &probe["vibration"];
            let length = |value: &Value| {
                value
                    .as_f64()
                    .map_or_else(|| "–".to_owned(), |v| units.length.text(v))
            };
            let line = |what: String, own: &Value| {
                vec![
                    point.clone(),
                    what,
                    length(&own["displacement"]),
                    gravities(&own["acceleration"]),
                ]
            };
            if !own.is_object() {
                return vec![line("outside the bodies".to_owned(), &Value::Null)];
            }
            if own["rms"].is_object() {
                return vec![
                    line("RMS".to_owned(), &own["rms"]),
                    line("three times the RMS".to_owned(), &own["three_sigma"]),
                ];
            }
            own["peaks"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|peak| {
                    let name = escape(peak["name"].as_str().unwrap_or("peak"));
                    line(format!("{name}, {}", hertz(&peak["frequency"])), peak)
                })
                .collect()
        })
        .collect();
    if rows.is_empty() {
        return;
    }
    out.push_str("<h3>Probes</h3>\n");
    table(
        out,
        &["Point", "Peak", "Displacement", "Acceleration"],
        &rows,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation_report::ReportUnits;
    use crate::simulation_safety::BodyStrength;
    use mitcad_fea::mesh::{TET10_EDGES, Tet10};
    use mitcad_fea::vibration::{Complex, Envelope, Largest, VibrationMode, density_at};
    use mitcad_fea::{Method, StaticSolution};
    use std::f64::consts::PI;

    /// One tetrahedron with its corner at the origin and legs of 10 mm.
    fn mesh() -> Mesh {
        let corners = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
        ];
        let mut nodes = corners.to_vec();
        for [a, b] in TET10_EDGES {
            nodes.push([0, 1, 2].map(|k| 0.5 * (corners[a][k] + corners[b][k])));
        }
        Mesh {
            nodes,
            elements: vec![Tet10 {
                nodes: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                body: 0,
            }],
            ..Mesh::default()
        }
    }

    /// A vibration of one mode at 100 Hz, damped by 2 %, that stretches the
    /// tetrahedron along X: its curve and its largest values are worked out
    /// here from its response at each frequency.
    fn one_mode(excitation: Excitation) -> StoredResults {
        let mesh = mesh();
        let shape = mesh.nodes.iter().map(|p| [100.0 * p[0], 0.0, 0.0]);
        let mode = VibrationMode {
            eigenvalue: (200.0 * PI).powi(2),
            damping: 0.02,
            effective_mass: [2e-6, 0.0, 0.0, 0.0, 0.0, 0.0],
            force: Complex::new(1.0, 0.0),
            shape: shape.collect(),
        };
        let random = matches!(excitation, Excitation::Random { .. });
        let mut vibration = VibrationResults {
            excitation,
            from: 10.0,
            to: 400.0,
            modes: vec![mode],
            rest: Vec::new(),
            total_mass: [4e-6; 6],
            elastic: vec![[121_153.8, 80_769.2]],
            points: Vec::new(),
            envelope: Envelope::default(),
            random: None,
        };
        let count = mesh.nodes.len();
        if random {
            vibration.random = Some(RandomFields {
                stress: vec![50.0; count],
                displacement: mesh.nodes.iter().map(|p| [0.01 * p[0], 0.0, 0.0]).collect(),
                acceleration: vec![[2.0 * STANDARD_GRAVITY, 0.0, 0.0]; count],
            });
        } else {
            let mut envelope = Envelope {
                stress: vec![0.0; count],
                stress_frequency: vec![0.0; count],
                displacement: vec![0.0; count],
                acceleration: vec![0.0; count],
            };
            for frequency in vibration.frequencies() {
                let mut point = FrequencyPoint {
                    frequency,
                    ..FrequencyPoint::default()
                };
                let (stress, _) = vibration.stress_at(&mesh, frequency).unwrap();
                let (displacement, acceleration) = vibration.amplitudes(frequency);
                for node in 0..count {
                    let take = |most: &mut Largest, value: f64| {
                        if value > most.value {
                            *most = Largest { value, node };
                        }
                    };
                    take(&mut point.stress, stress[node]);
                    take(&mut point.displacement, displacement[node]);
                    take(&mut point.acceleration, acceleration[node]);
                    if stress[node] > envelope.stress[node] {
                        envelope.stress[node] = stress[node];
                        envelope.stress_frequency[node] = frequency;
                    }
                    let moved = &mut envelope.displacement[node];
                    *moved = moved.max(displacement[node]);
                    let shaken = &mut envelope.acceleration[node];
                    *shaken = shaken.max(acceleration[node]);
                }
                vibration.points.push(point);
            }
            vibration.envelope = envelope;
        }
        StoredResults {
            key: "k".to_owned(),
            mesh,
            bodies: vec!["Arm <A>".to_owned()],
            mesh_info: String::new(),
            solution: StaticSolution {
                cases: Vec::new(),
                method: Method::Direct,
                dofs: 12,
                memory: 0,
                device: "CPU".to_owned(),
                gpu_full: None,
            },
            eigen: None,
            thermal: None,
            nonlinear: None,
            contact: None,
            structural: None,
            topology: None,
            printed: None,
            vibration: Some(vibration),
            impact: None,
        }
    }

    fn swinging() -> StoredResults {
        one_mode(Excitation::Loads { phases: vec![0.0] })
    }

    fn shaken_at_random() -> StoredResults {
        one_mode(Excitation::Random {
            direction: [1.0, 0.0, 0.0],
            spectrum: vec![[10.0, 1e6], [400.0, 1e6]],
        })
    }

    fn strong(yields: Option<f64>) -> Placed {
        Placed {
            solids: vec![BodyStrength {
                yields,
                ..BodyStrength::default()
            }],
            ..Placed::default()
        }
    }

    fn close(found: &Value, wanted: f64) {
        let found = found.as_f64().expect("a number");
        assert!(
            (found - wanted).abs() <= 1e-3 * wanted.abs(),
            "{found} is not {wanted}"
        );
    }

    /// At the natural frequency the mode's factor is `1 / (2 ζ ω²)`; the
    /// corner at x = 10 moves 1000 times that.
    #[test]
    fn the_results_name_the_peak_by_its_mode() {
        let results = swinging();
        let vibration = results.vibration.as_ref().unwrap();
        let square = (200.0 * PI).powi(2);
        let moved = 1000.0 / (2.0 * 0.02 * square);
        let stress = vibration.worst().unwrap().stress.value;
        let (answer, warnings) = summary_json(&results, vibration, &strong(Some(2.0 * stress)));
        assert_eq!(answer["shaking"], "loads");
        assert_eq!(answer["modes"][0]["name"], "Mode 1");
        assert_eq!(answer["modes"][0]["in_range"], true);
        close(&answer["modes"][0]["mass_fraction"][0], 0.5);
        close(&answer["largest_displacement"]["value"], moved);
        close(&answer["largest_displacement"]["frequency"], 100.0);
        assert_eq!(answer["largest_displacement"]["mode"], 1);
        assert_eq!(
            answer["largest_displacement"]["at"],
            json!([10.0, 0.0, 0.0])
        );
        close(
            &answer["largest_acceleration"]["value"],
            moved * square / STANDARD_GRAVITY,
        );
        assert_eq!(answer["peaks"].as_array().unwrap().len(), 1);
        assert_eq!(answer["peaks"][0]["name"], "Mode 1");
        assert_eq!(answer["bodies"][0]["name"], "Arm <A>");
        close(&answer["safety_factor"], 2.0);
        assert_eq!(
            answer["verdict"],
            "The stress is the largest at 100 Hz, a natural frequency (mode 1): 50 % of the yield strength"
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        // Past the yield strength it is said; without one there is no
        // factor.
        let (_, warnings) = summary_json(&results, vibration, &strong(Some(0.5 * stress)));
        assert!(warnings[0].starts_with("Arm <A>: the stress passes the yield strength at 100 Hz"));
        let (answer, _) = summary_json(&results, vibration, &strong(None));
        assert_eq!(answer["safety_factor"], Value::Null);
        assert_eq!(
            answer["verdict"],
            "The stress is the largest at 100 Hz, a natural frequency (mode 1)"
        );
    }

    /// A range that ends under the natural frequency: the stress still
    /// grows, and the mode above is named.
    #[test]
    fn a_range_that_ends_too_soon_is_said() {
        let mut results = swinging();
        let vibration = results.vibration.as_mut().unwrap();
        vibration.points.retain(|point| point.frequency < 80.0);
        vibration.to = vibration.points.last().unwrap().frequency;
        let vibration = results.vibration.as_ref().unwrap();
        let (answer, warnings) = summary_json(&results, vibration, &strong(None));
        assert!(
            warnings[0].contains("mode 1 is above it, at 100 Hz"),
            "{warnings:?}"
        );
        assert_eq!(answer["peaks"], json!([]));
    }

    /// The corner's curve: half a period behind far above the natural
    /// frequency, a quarter at it.
    #[test]
    fn a_picked_point_has_its_curve_and_its_peak() {
        let results = swinging();
        let vibration = results.vibration.as_ref().unwrap();
        let place = locate(&results.mesh, [5.0, 0.0, 0.0]).unwrap();
        let probe = probe_json(&results, vibration, place);
        let peak = &probe["peaks"][0];
        assert_eq!(
            (&peak["mode"], &peak["name"]),
            (&json!(1), &json!("Mode 1"))
        );
        close(&peak["frequency"], 100.0);
        close(&peak["displacement"], 500.0 / (0.04 * (200.0 * PI).powi(2)));
        let curve = &probe["curve"];
        let frequencies = curve["frequency"].as_array().unwrap();
        let at = frequencies
            .iter()
            .position(|f| (f.as_f64().unwrap() - 100.0).abs() < 1e-6)
            .unwrap();
        close(&curve["phase_xyz"][at][0], -90.0);
        let last = curve["phase_xyz"][frequencies.len() - 1][0]
            .as_f64()
            .unwrap();
        assert!((-180.0..-178.0).contains(&last), "{last}");
        close(&probe["stress_frequency"], 100.0);
        close(
            &curve["displacement"][at],
            curve["displacement_xyz"][at][0].as_f64().unwrap(),
        );
    }

    #[test]
    fn a_random_shaking_has_its_rms_and_three_times_it() {
        let results = shaken_at_random();
        let vibration = results.vibration.as_ref().unwrap();
        let (answer, _) = summary_json(&results, vibration, &strong(Some(300.0)));
        assert_eq!(answer["shaking"], "random");
        close(&answer["rms"]["stress"]["value"], 50.0);
        close(&answer["three_sigma"]["stress"]["value"], 150.0);
        close(&answer["three_sigma"]["displacement"]["value"], 0.3);
        close(&answer["rms"]["acceleration"]["value"], 2.0);
        close(&answer["safety_factor"], 2.0);
        assert_eq!(
            answer["verdict"],
            "Three times the RMS stress is 50 % of the yield strength"
        );
        assert!(answer.get("curve").is_none() && answer.get("peaks").is_none());
        // Its density at a point is the response's square times the
        // spectrum's.
        let place = locate(&results.mesh, [10.0, 0.0, 0.0]).unwrap();
        let probe = probe_json(&results, vibration, place);
        let first = 10.0;
        let square = (200.0 * PI).powi(2);
        let slow = square * (1.0 - 0.01);
        let damped = 2.0 * 0.02 * square * 0.1;
        let response = 1000.0 / slow.hypot(damped);
        close(&probe["curve"]["frequency"][0], first);
        close(
            &probe["curve"]["displacement_density"][0],
            response * response * density_at(&[[10.0, 1e6], [400.0, 1e6]], first),
        );
        close(&probe["three_sigma"]["stress"], 150.0);
    }

    #[test]
    fn the_report_shows_the_results() {
        let results = swinging();
        let vibration = results.vibration.as_ref().unwrap();
        let (answer, _) = summary_json(&results, vibration, &strong(None));
        let units = Units::of(ReportUnits::Inch);
        let mut out = String::new();
        results_html(&mut out, &answer, &units);
        let place = locate(&results.mesh, [5.0, 0.0, 0.0]).unwrap();
        let probe = json!({"name": "Tip", "at": [5.0, 0.0, 0.0],
                           "vibration": probe_json(&results, vibration, place)});
        probes_html(&mut out, &[probe], &units);
        for part in [
            "<p><b>The stress is the largest at 100 Hz, a natural frequency (mode 1).</b></p>",
            "Arm &lt;A&gt;",
            "<td>100 Hz</td>",
            "<td>2 %</td>",
            "no yield strength given",
            " psi",
            " in at ",
            "<td>Mode 1, 100 Hz</td>",
            &escape(LIMITS[1]),
        ] {
            assert!(out.contains(part), "{part} is not in {out}");
        }
        let random = shaken_at_random();
        let vibration = random.vibration.as_ref().unwrap();
        let (answer, _) = summary_json(&random, vibration, &strong(Some(300.0)));
        let mut out = String::new();
        results_html(&mut out, &answer, &Units::of(ReportUnits::Metric));
        for part in [
            "<td>Three times the RMS</td>",
            "150 MPa",
            "99.7 %",
            "<td>2</td>",
        ] {
            assert!(out.contains(part), "{part} is not in {out}");
        }
    }

    #[test]
    fn the_report_shows_the_set_up() {
        let written = |vibration: Value| {
            let study: SimulationStudy = serde_json::from_value(json!({
                "name": "V", "kind": "vibration", "bodies": [], "vibration": vibration
            }))
            .unwrap();
            let mut out = String::new();
            setup_html(&mut out, &study, &Units::of(ReportUnits::Inch));
            out
        };
        let base = written(
            json!({"shaking": {"type": "supports", "direction": [0, 0, 1],
            "motion": "displacement", "size": 2.54}, "mode_damping": [{"mode": 2, "damping": 0.005}]}),
        );
        for part in [
            "<td>Z</td>",
            "<td>0.1 in</td>",
            "<td>10 to 1000 Hz</td>",
            "<td>2 %</td>",
            "<td>Damping of mode 2</td><td>0.5 %</td>",
            "one piece of metal 0.2 to 1 %",
        ] {
            assert!(base.contains(part), "{part} is not in {base}");
        }
        let random = written(json!({"shaking": {"type": "random", "direction": [1, 1, 0],
            "spectrum": [[100, 0.04], [1100, 0.04]]}}));
        for part in ["(1, 1, 0)", "<td>6.325 g</td>", "<td>0.04 g²/Hz</td>"] {
            assert!(random.contains(part), "{part} is not in {random}");
        }
    }

    #[test]
    fn a_curves_peaks_are_the_highest_of_each_mode() {
        let curve = [1.0, 3.0, 2.0, 4.0, 1.0, 5.0, 5.0, 0.0, 9.0];
        let of = |at: usize| Some(usize::from(at > 4));
        // The second of mode 0 is higher; a flat top counts once, and the
        // end of the range is no peak.
        assert_eq!(peaks(&curve, of), [(3, Some(0)), (5, Some(1))]);
        assert!(peaks(&[1.0, 2.0], of).is_empty() && peaks(&[], of).is_empty());
    }
}
