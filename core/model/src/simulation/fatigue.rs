// SPDX-License-Identifier: MIT
//! Fatigue studies (mitcad#6150): how many times the loads of a static
//! study may repeat before its bodies crack. A fatigue study has no bodies,
//! supports, loads or mesh of its own: it names a static study and says how
//! that study's load cases repeat, how the stress is counted and what makes
//! the part weaker than the material's smooth specimen. The calculation is
//! `mitcad_fea::fatigue`, on the static study's stresses.
//!
//! A body's S-N curve is its material's own; a steel without one gets a
//! curve estimated from its tensile strength, marked as estimated wherever
//! it is shown. Another material without a curve is refused in words.
//!
//! The results are kept in the session only: they follow from the static
//! study's stored results in a moment.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use mitcad_fea::fatigue::evaluate::{MOST_SAFETY, evaluate};
use mitcad_fea::fatigue::{
    BodyFatigue, Criterion, CyclePart, EventLoad, FactorValues, FatigueEvent, FatigueField,
    FatigueSettings, Finish, Loading, MeanStress, PartCurve, PartFactors, Reliability, SnCurve,
    curve, rainflow, rainflow_repeating,
};
use mitcad_fea::store::StoredResults;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::load_history::check_factors;
use super::vibration::swinging_case;
use super::{SimulationStudy, StudyKind};
use crate::fingerprint::Fingerprint;
use crate::material::{Material, MaterialClass, MaterialProperties, material_class};

/// The most load cycles a study lists.
pub const MAX_EVENTS: usize = 50;
/// The longest life shown on the bodies: this many cycles or more.
pub const MOST_LIFE: f64 = 1e9;
/// The largest damage told: the part breaks at the first load.
pub const MOST_DAMAGE: f64 = 1e9;
/// The shortest life the stress life method holds for.
const SHORTEST_LIFE: f64 = 1e3;
/// The largest notch factor taken.
const MOST_NOTCH: f64 = 10.0;

/// What the results leave out, in words.
pub const LIMITS: [&str; 8] = [
    "The life is that of metals under many cycles in the elastic range (the stress life method); where the stress goes over the yield strength, or the life is under a thousand cycles, the numbers do not hold.",
    "Welds, plastics, printed parts, corrosion, heat and the growth of a crack are not in it.",
    "A stress peak at a sharp inner corner is not real, and neither is the life there: model the corner's rounding, or look at the stress beside it.",
    "Cycles under the endurance limit are harmless only where every cycle is under it. Beside a larger one they count by a flatter line under the limit (Haibach's rule). With cycles of unlike sizes steel parts have cracked at a damage of about 0.3 on the average, not 1.",
    "Every load of a load case comes and goes with it, also one that stays on in use, such as weight or a tightened fit. The stress swing can then be told far too small. For such a load choose Between Two Load Cases: one with all the loads, one with only those that stay on.",
    "Several load cycles count as if they took turns: from the highest stress of one to the lowest of another is a cycle too. Where they never follow each other, the part lasts longer than told.",
    "Lives of equal parts under equal loads differ by many times: test a part whose breaking would hurt someone.",
    "Loads that turn the stress to other directions out of step with each other can do more harm than is counted here.",
];

fn write_reliability<S: Serializer>(value: &Reliability, out: S) -> Result<S::Ok, S::Error> {
    out.serialize_f64(value.percent())
}

fn read_reliability<'de, D: Deserializer<'de>>(from: D) -> Result<Reliability, D::Error> {
    let percent = f64::deserialize(from)?;
    Reliability::of_percent(percent).ok_or_else(|| {
        serde::de::Error::custom("the reliability is 50, 90, 95, 99, 99.9 or 99.99 %")
    })
}

fn write_factors<S: Serializer>(factors: &Arc<Vec<f64>>, out: S) -> Result<S::Ok, S::Error> {
    factors.as_ref().serialize(out)
}

fn read_factors<'de, D: Deserializer<'de>>(from: D) -> Result<Arc<Vec<f64>>, D::Error> {
    Vec::deserialize(from).map(Arc::new)
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Criterion", rename_all = "snake_case")]
enum CriterionForm {
    SignedVonMises,
    LargestPrincipal,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "MeanStress", rename_all = "snake_case")]
enum MeanStressForm {
    Goodman,
    Gerber,
    Soderberg,
    None,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Finish", rename_all = "snake_case")]
enum FinishForm {
    Polished,
    Ground,
    Machined,
    HotRolled,
    AsForged,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Loading", rename_all = "snake_case")]
enum LoadingForm {
    Bending,
    Axial,
    Torsion,
}

/// How a load repeats.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventCycle {
    /// The load case one way and the other.
    Reversed {
        /// Empty: the static study's only load case.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        load_case: String,
    },
    /// From no load to the load case and back.
    ZeroToFull {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        load_case: String,
    },
    /// From the load case to `ratio` times it and back.
    Ratio {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        load_case: String,
        /// The lowest load over the highest.
        ratio: f64,
    },
    /// From one load case to another and back.
    Between { load_case: String, other: String },
    /// Factors of the load case one after another, counted by the rainflow
    /// method.
    History {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        load_case: String,
        /// The history's turning points.
        #[serde(serialize_with = "write_factors", deserialize_with = "read_factors")]
        factors: Arc<Vec<f64>>,
        /// The name of the file they came from, for people.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        file: String,
    },
}

/// Load cycles of a study: something that happens a number of times.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudyEvent {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// How many times: cycles, or passes of a history.
    pub cycles: f64,
    #[serde(flatten)]
    pub load: EventCycle,
}

/// A fatigue study's own values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StudyFatigue {
    /// The static study whose stresses repeat, or the vibration study whose
    /// stress swings (mitcad#6433); empty: not named yet.
    pub study: String,
    /// The frequency of a vibration study the stress swings at, Hz; none:
    /// that of its largest stress.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frequency: Option<f64>,
    /// The load cycles; the damage of all of them adds up, counted as if
    /// they took turns.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<StudyEvent>,
    /// The stress that is counted.
    #[serde(with = "CriterionForm")]
    pub criterion: Criterion,
    /// How a mean stress lowers what is stood.
    #[serde(with = "MeanStressForm")]
    pub mean_stress: MeanStress,
    #[serde(with = "FinishForm")]
    pub finish: Finish,
    /// The diameter of the loaded section, mm; none: the size is not
    /// counted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diameter: Option<f64>,
    #[serde(with = "LoadingForm")]
    pub loading: Loading,
    /// The share of parts that live as long, in percent.
    #[serde(
        serialize_with = "write_reliability",
        deserialize_with = "read_reliability"
    )]
    pub reliability: Reliability,
    /// The fatigue notch factor of a notch that is not modelled.
    pub notch: f64,
}

impl Default for StudyFatigue {
    fn default() -> Self {
        Self {
            study: String::new(),
            frequency: None,
            events: Vec::new(),
            criterion: Criterion::SignedVonMises,
            mean_stress: MeanStress::Goodman,
            finish: Finish::Machined,
            diameter: None,
            loading: Loading::Axial,
            reliability: Reliability::P99,
            notch: 1.0,
        }
    }
}

impl EventCycle {
    /// The load cases it names; an empty one is the study's only case.
    pub fn load_cases(&self) -> impl Iterator<Item = &str> {
        let (first, second) = match self {
            Self::Reversed { load_case }
            | Self::ZeroToFull { load_case }
            | Self::Ratio { load_case, .. }
            | Self::History { load_case, .. } => (load_case, None),
            Self::Between { load_case, other } => (load_case, Some(other)),
        };
        std::iter::once(first).chain(second).map(String::as_str)
    }

    /// Gives the load cases it names the name `renamed` has for them; one it
    /// has none for keeps its own.
    pub fn rename_load_cases(&mut self, renamed: impl Fn(&str) -> Option<String>) {
        let (first, second) = match self {
            Self::Reversed { load_case }
            | Self::ZeroToFull { load_case }
            | Self::Ratio { load_case, .. }
            | Self::History { load_case, .. } => (load_case, None),
            Self::Between { load_case, other } => (load_case, Some(other)),
        };
        for name in std::iter::once(first).chain(second) {
            if let Some(new) = renamed(name) {
                *name = new;
            }
        }
    }

    fn check(&self) -> Result<(), String> {
        match self {
            Self::Reversed { .. } | Self::ZeroToFull { .. } => Ok(()),
            Self::Ratio { ratio, .. } => {
                if ratio.is_finite() && *ratio < 1.0 {
                    Ok(())
                } else {
                    Err(
                        "the load ratio is the lowest load over the highest, a number under 1"
                            .to_owned(),
                    )
                }
            }
            Self::Between { load_case, other } => {
                if load_case.trim().is_empty() || other.trim().is_empty() {
                    Err("it needs the two load cases it goes between".to_owned())
                } else if load_case == other {
                    Err("it goes between two different load cases".to_owned())
                } else {
                    Ok(())
                }
            }
            Self::History { factors, .. } => check_factors(factors),
        }
    }

    /// The cycles of one pass as factors of its load case, equal ones
    /// together; none for one between two load cases.
    fn parts(&self, repeats: bool) -> Vec<CyclePart> {
        let one = |amplitude: f64, mean: f64| {
            vec![CyclePart {
                amplitude,
                mean,
                count: 1.0,
            }]
        };
        match self {
            Self::Reversed { .. } => one(1.0, 0.0),
            Self::ZeroToFull { .. } => one(0.5, 0.5),
            Self::Ratio { ratio, .. } => one(0.5 * (1.0 - ratio), 0.5 * (1.0 + ratio)),
            Self::Between { .. } => Vec::new(),
            Self::History { factors, .. } => {
                let mut counted = if repeats {
                    rainflow_repeating(factors)
                } else {
                    rainflow(factors)
                };
                counted.sort_by(|a, b| a.range.total_cmp(&b.range).then(a.mean.total_cmp(&b.mean)));
                let mut parts: Vec<CyclePart> = Vec::new();
                for cycle in counted {
                    let amplitude = 0.5 * cycle.range;
                    match parts.last_mut() {
                        Some(last) if last.amplitude == amplitude && last.mean == cycle.mean => {
                            last.count += cycle.count;
                        }
                        _ => parts.push(CyclePart {
                            amplitude,
                            mean: cycle.mean,
                            count: cycle.count,
                        }),
                    }
                }
                parts
            }
        }
    }
}

impl StudyFatigue {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Why a study cannot keep the values, if it cannot.
    pub fn check(&self, study: &SimulationStudy) -> Result<(), String> {
        let name = &study.name;
        if study.kind != StudyKind::Fatigue {
            return if self.is_default() {
                Ok(())
            } else {
                Err(format!("{name}: only a fatigue study takes load cycles"))
            };
        }
        if !study.bodies.is_empty()
            || !study.materials.is_empty()
            || !study.supports.is_empty()
            || !study.loads.is_empty()
            || !study.load_cases.is_empty()
        {
            return Err(format!(
                "{name}: a fatigue study takes its bodies, supports and loads from its static study"
            ));
        }
        if self.study == *name {
            return Err(format!("{name}: a fatigue study cannot name itself"));
        }
        if self.frequency.is_some_and(|f| !(f.is_finite() && f > 0.0)) {
            return Err(format!("{name}: the frequency must be above 0"));
        }
        if self.events.len() > MAX_EVENTS {
            return Err(format!(
                "{name}: a fatigue study takes at most {MAX_EVENTS} load cycles"
            ));
        }
        for (i, event) in self.events.iter().enumerate() {
            let label = event_label(event, i);
            if !(event.cycles.is_finite() && event.cycles > 0.0) {
                return Err(format!(
                    "{name}: {label}: the number of cycles must be above zero"
                ));
            }
            event
                .load
                .check()
                .map_err(|e| format!("{name}: {label}: {e}"))?;
        }
        if let Some(diameter) = self.diameter
            && !(diameter.is_finite() && diameter > 0.0 && diameter <= curve::MOST_DIAMETER)
        {
            return Err(format!(
                "{name}: the section's diameter must be above 0 and at most {} mm: the size's effect is not known beyond it",
                curve::MOST_DIAMETER
            ));
        }
        if !(self.notch.is_finite() && (1.0..=MOST_NOTCH).contains(&self.notch)) {
            return Err(format!(
                "{name}: the notch factor must be from 1 (no notch) to {MOST_NOTCH}"
            ));
        }
        Ok(())
    }

    /// The part's factors.
    pub fn part_factors(&self) -> PartFactors {
        PartFactors {
            finish: self.finish,
            diameter: self.diameter,
            loading: self.loading,
            reliability: self.reliability,
            notch: self.notch,
        }
    }

    /// Every cycle asked for, a pass of a history as one.
    pub fn cycles(&self) -> f64 {
        self.events.iter().map(|e| e.cycles).sum()
    }

    /// The events with their load cases among `cases`; why one cannot be
    /// used, in words.
    pub fn events_of(&self, cases: &[String]) -> Result<Vec<FatigueEvent>, String> {
        let events = self.events.iter().enumerate();
        events
            .map(|(i, event)| {
                let label = event_label(event, i);
                let mut found = [0; 2];
                for (slot, name) in found.iter_mut().zip(event.load.load_cases()) {
                    *slot = case_index(cases, name).map_err(|e| format!("{label}: {e}"))?;
                }
                let load = match &event.load {
                    EventCycle::Between { .. } => EventLoad::Between {
                        first: found[0],
                        second: found[1],
                    },
                    own => EventLoad::Case {
                        case: found[0],
                        parts: own.parts(event.cycles > 1.0),
                    },
                };
                Ok(FatigueEvent {
                    cycles: event.cycles,
                    load,
                })
            })
            .collect()
    }
}

/// An event's name, or its number without one.
pub fn event_label(event: &StudyEvent, index: usize) -> String {
    let name = event.name.trim();
    if name.is_empty() {
        format!("load cycles {}", index + 1)
    } else {
        name.to_owned()
    }
}

fn case_index(cases: &[String], name: &str) -> Result<usize, String> {
    if name.is_empty() {
        return if cases.len() == 1 {
            Ok(0)
        } else {
            Err("choose which of the static study's load cases repeats".to_owned())
        };
    }
    cases
        .iter()
        .position(|case| case == name)
        .ok_or_else(|| format!("the static study has no load case {name}"))
}

/// The curves a body's life is read from.
#[derive(Debug, Clone, PartialEq)]
pub struct BodyCurve {
    pub material: String,
    pub tensile: Option<f64>,
    pub yielding: Option<f64>,
    /// The specimen's curve.
    pub curve: SnCurve,
    pub factors: FactorValues,
    /// The part's curve.
    pub part: PartCurve,
    /// The endurance limit is estimated, and the steel seems to be an
    /// austenitic stainless one ([`is_austenitic`]).
    pub austenitic: bool,
}

/// Whether a metal is a steel by its density (g/cm³) and Young's modulus
/// (MPa): the only one whose curve is estimated.
fn is_steel(material: &Material) -> bool {
    (7.6..=8.1).contains(&material.density)
        && material
            .properties
            .youngs_modulus
            .is_some_and(|e| (180_000.0..=220_000.0).contains(&e))
}

/// Whether a steel is an austenitic stainless one by its density (g/cm³; 7.9
/// to 8.0, other steels up to 7.87) and Young's modulus (MPa; 193 to 200
/// GPa). Those measured stand 0.45 ± 0.04 of their tensile strength (Total
/// Materia, "Fatigue of Metals: Part Three", INCO's data), other steels
/// about 0.5.
fn is_austenitic(material: &Material) -> bool {
    is_steel(material)
        && material.density >= 7.88
        && material
            .properties
            .youngs_modulus
            .is_some_and(|e| e <= 202_000.0)
}

/// A material's S-N curve and the part's; why there is none, in words.
pub fn body_curve(values: &StudyFatigue, material: &Material) -> Result<BodyCurve, String> {
    let name = &material.name;
    if material_class(material) != MaterialClass::Metal {
        return Err(format!(
            "{name} is not a metal: only the fatigue of metals is calculated"
        ));
    }
    let properties = &material.properties;
    let tensile = properties.tensile_strength;
    let yielding = properties.yield_strength;
    let curve = if properties.sn_curve.len() > 1 {
        SnCurve::new(properties.sn_curve.clone(), properties.endurance_limit)
    } else if !properties.sn_curve.is_empty() {
        Err("its S-N curve needs two points or more".to_owned())
    } else if !is_steel(material) {
        Err("it has no S-N curve, and one is estimated for steels only: give the material its S-N curve in Materials".to_owned())
    } else {
        match (tensile, properties.endurance_limit) {
            (Some(tensile), None) => SnCurve::estimated_steel(tensile),
            (Some(tensile), Some(limit)) => SnCurve::estimated_with(tensile, limit),
            (None, _) => Err("it has no S-N curve, and no tensile strength to estimate one from: give the material either in Materials".to_owned()),
        }
    }
    .map_err(|e| format!("{name}: {e}"))?;
    if values.finish != Finish::Polished && tensile.is_none() {
        return Err(format!(
            "{name}: the surface finish counts by the tensile strength, which the material does not give"
        ));
    }
    let lacks = match values.mean_stress {
        MeanStress::Goodman | MeanStress::Gerber => tensile.is_none().then_some("tensile strength"),
        MeanStress::Soderberg => yielding.is_none().then_some("yield strength"),
        MeanStress::None => None,
    };
    if let Some(strength) = lacks {
        return Err(format!(
            "{name}: the mean stress counts by the {strength}, which the material does not give"
        ));
    }
    let factors = values.part_factors().values(
        // Not read without a finish.
        tensile.unwrap_or(f64::INFINITY),
        values.criterion == Criterion::SignedVonMises,
    );
    Ok(BodyCurve {
        material: name.clone(),
        tensile,
        yielding,
        part: curve.part(&factors),
        austenitic: curve.estimated()
            && properties.endurance_limit.is_none()
            && is_austenitic(material),
        curve,
        factors,
    })
}

/// The key of a fatigue study's results: the static study's key, its own
/// values without names and what it reads of the materials.
pub fn fatigue_key(source: &str, values: &StudyFatigue, materials: &[&Material]) -> String {
    let mut counted = values.clone();
    counted.study.clear();
    for event in &mut counted.events {
        event.name.clear();
        if let EventCycle::History { file, .. } = &mut event.load {
            file.clear();
        }
    }
    let mut fingerprint = Fingerprint::new("simulation-fatigue-v2");
    fingerprint.str(source);
    fingerprint.str(&serde_json::to_string(&counted).expect("the values serialize"));
    for material in materials {
        fingerprint.str(&material.name);
        fingerprint.str(material_class(material).id());
        fingerprint.bytes(&material.density.to_bits().to_le_bytes());
        // The loss factor (mitcad#7998) changes no life: results from
        // before the materials had one stay current.
        let read = MaterialProperties {
            loss_factor: None,
            ..material.properties.clone()
        };
        fingerprint.str(&serde_json::to_string(&read).expect("the properties serialize"));
    }
    format!("{:032x}", fingerprint.finish())
}

/// The numbers of the factors, each what it multiplies the curve by.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FactorNumbers {
    pub finish: f64,
    pub size: f64,
    pub loading: f64,
    pub reliability: f64,
    /// Divides the curve.
    pub notch: f64,
}

/// A body's curves: cycles and stress amplitude in MPa.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CurveNumbers {
    pub material: String,
    /// The specimen's curve is estimated from the tensile strength.
    pub estimated: bool,
    pub specimen: Vec<[f64; 2]>,
    pub part: Vec<[f64; 2]>,
    /// The endurance limits; none: every stress ends somewhere.
    pub specimen_limit: Option<f64>,
    pub part_limit: Option<f64>,
    pub factors: FactorNumbers,
}

impl From<&BodyCurve> for CurveNumbers {
    fn from(body: &BodyCurve) -> Self {
        let f = &body.factors;
        Self {
            material: body.material.clone(),
            estimated: body.curve.estimated(),
            specimen: body.curve.specimen().corners(),
            part: body.part.corners(),
            specimen_limit: body.curve.limit(),
            part_limit: body.part.limit(),
            factors: FactorNumbers {
                finish: f.finish,
                size: f.size,
                loading: f.loading,
                reliability: f.reliability,
                notch: f.notch,
            },
        }
    }
}

/// What load cycles do at a body's worst point (MPa).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventNumbers {
    pub name: String,
    pub cycles: f64,
    /// With its part of the cycles it makes together with others.
    pub damage: f64,
    /// Of its own most damaging cycle.
    pub amplitude: f64,
    pub mean: f64,
    /// The fully reversed amplitude that does as much; none: the mean
    /// stress alone breaks the part.
    pub reversed: Option<f64>,
    /// The cycles the part stands of it; none: without end.
    pub life: Option<f64>,
}

/// The cycle from one event's stress to another's at a body's worst point
/// (MPa), where it does more damage than any event's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TogetherNumbers {
    /// The two events' names.
    pub names: [String; 2],
    pub amplitude: f64,
    pub mean: f64,
    /// As an event's.
    pub reversed: Option<f64>,
}

/// A body's worst point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BodyNumbers {
    pub name: String,
    pub curve: CurveNumbers,
    /// The cycles until a crack starts, in the events' proportions; none:
    /// without end.
    pub life: Option<f64>,
    /// How many times the part lasts the cycles asked for; none: without
    /// end.
    pub repeats: Option<f64>,
    pub damage: f64,
    /// What the loads can be multiplied by for the cycles asked for: the
    /// lowest over the body's surface, and its place, which is not always
    /// `at`, the place that cracks first.
    pub safety_factor: f64,
    #[serde(default)]
    pub safety_factor_at: [f64; 3],
    pub at: [f64; 3],
    /// The largest von Mises stress on its surface and its place, MPa.
    pub largest_stress: f64,
    pub largest_stress_at: [f64; 3],
    pub yield_strength: Option<f64>,
    /// What the loads can be multiplied by before the material yields at
    /// the first of them: the yield strength over the largest stress; none
    /// without a yield strength or a stress.
    #[serde(default)]
    pub yield_safety_factor: Option<f64>,
    pub events: Vec<EventNumbers>,
    /// None where the events' own cycles are the most damaging ones.
    #[serde(default)]
    pub together: Option<TogetherNumbers>,
}

/// A fatigue study's results without the fields on the mesh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FatigueNumbers {
    pub key: String,
    /// The static study.
    pub source: String,
    /// The cycles asked for, all events together.
    pub cycles: f64,
    pub verdict: String,
    /// The body that cracks first, an index into `bodies`; its numbers
    /// follow.
    pub worst_body: usize,
    pub life: Option<f64>,
    pub repeats: Option<f64>,
    pub damage: f64,
    /// The lowest of the bodies', with its place and its body (an index
    /// into `bodies`).
    pub safety_factor: f64,
    #[serde(default)]
    pub safety_factor_at: [f64; 3],
    #[serde(default)]
    pub safety_factor_body: usize,
    pub at: [f64; 3],
    pub bodies: Vec<BodyNumbers>,
    pub warnings: Vec<String>,
}

/// What the results give on the bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FatigueQuantity {
    /// Cycles, at most [`MOST_LIFE`]; at least one.
    Life,
    /// Miner's sum, at most [`MOST_DAMAGE`].
    Damage,
    FatigueSafetyFactor,
    /// MPa.
    EquivalentAlternatingStress,
}

/// A fatigue study's results.
#[derive(Debug, Clone)]
pub struct FatigueResults {
    pub numbers: FatigueNumbers,
    pub field: FatigueField,
    /// The static study's results, whose mesh the field is on.
    pub source: Arc<StoredResults>,
    /// The highest of the bodies' tensile strengths (yield strengths where
    /// there is none), MPa: a stress that breaks at the first load.
    pub breaking: f64,
}

impl FatigueResults {
    /// What the equivalent alternating stress shows where the mean stress
    /// alone breaks the part, which no fully reversed stress equals: it
    /// stands for itself and everything over it. None where there is no such
    /// place.
    pub fn breaking_stress(&self) -> Option<f64> {
        let stresses = self.field.reversed.iter().copied();
        let finite = stresses.clone().filter(|v| v.is_finite());
        let most = finite.fold(self.breaking, f64::max);
        stresses.clone().any(|v| v == f64::INFINITY).then_some(most)
    }

    /// A quantity at every node of the mesh.
    pub fn values(&self, quantity: FatigueQuantity) -> Vec<f64> {
        let of = |values: &[f64], shown: &dyn Fn(f64) -> f64| {
            values.iter().map(|v| shown(*v)).collect::<Vec<f64>>()
        };
        match quantity {
            FatigueQuantity::Life => of(&self.field.damage, &|damage| {
                (self.numbers.cycles / damage).clamp(1.0, MOST_LIFE)
            }),
            FatigueQuantity::Damage => of(&self.field.damage, &|damage| damage.min(MOST_DAMAGE)),
            FatigueQuantity::FatigueSafetyFactor => self.field.safety.clone(),
            FatigueQuantity::EquivalentAlternatingStress => {
                let most = self.breaking_stress().unwrap_or(f64::INFINITY);
                of(&self.field.reversed, &|stress| stress.min(most))
            }
        }
    }
}

/// A number of cycles for people: two digits, grouped (`84 000`).
struct Cycles(f64);

impl fmt::Display for Cycles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = format!("{:.0}", self.0);
        for (i, digit) in text.chars().enumerate() {
            if i > 0 && (text.len() - i).is_multiple_of(3) {
                f.write_str(" ")?;
            }
            write!(f, "{digit}")?;
        }
        Ok(())
    }
}

/// `value` with two significant digits.
fn rounded(value: f64) -> f64 {
    if value <= 0.0 || !value.is_finite() {
        return value;
    }
    let step = 10f64.powf(value.log10().floor() - 1.0);
    (value / step).round() * step
}

/// The life in words.
fn verdict(cycles: f64, life: Option<f64>, repeats: Option<f64>) -> String {
    let asked = Cycles(cycles);
    match (life, repeats) {
        (Some(life), Some(repeats)) if repeats >= 1.0 => {
            if life > MOST_LIFE {
                format!(
                    "Lasts the {asked} cycles, and more than {} in all",
                    Cycles(MOST_LIFE)
                )
            } else {
                format!(
                    "Lasts the {asked} cycles {} times: a crack starts after about {}",
                    significant(repeats),
                    Cycles(rounded(life))
                )
            }
        }
        (Some(life), _) if life >= 1.0 => format!(
            "Cracks after about {} cycles, before the {asked} asked for",
            Cycles(rounded(life))
        ),
        (Some(_), _) => "Breaks at the first load".to_owned(),
        (None, _) => format!("Lasts the {asked} cycles, and any number of them"),
    }
}

fn significant(value: f64) -> String {
    crate::material_units::significant(value, 2)
}

/// The fatigue of a static study's results under a fatigue study's values;
/// `curves` are the bodies' in the results' order.
pub fn solve_fatigue(
    values: &StudyFatigue,
    key: String,
    source: Arc<StoredResults>,
    curves: &[BodyCurve],
    cancel: Option<&AtomicBool>,
) -> Result<FatigueResults, String> {
    // A vibration's stress at its frequency, as one load case (mitcad#6433).
    let source = if source.vibration.is_some() {
        swinging_case(&source, values.frequency)?
    } else {
        source
    };
    let cases: Vec<String> = source
        .solution
        .cases
        .iter()
        .map(|case| case.load_case.clone())
        .collect();
    let events = values.events_of(&cases)?;
    let bodies: Vec<BodyFatigue> = curves
        .iter()
        .map(|body| {
            let [tensile, yielding] = body.factors.strengths();
            BodyFatigue {
                curve: body.part.clone(),
                notch: body.factors.notch,
                tensile: tensile * body.tensile.unwrap_or(f64::INFINITY),
                yielding: yielding * body.yielding.unwrap_or(f64::INFINITY),
            }
        })
        .collect();
    let settings = FatigueSettings {
        criterion: values.criterion,
        mean: values.mean_stress,
    };
    let field = evaluate(
        &source.mesh,
        &source.solution,
        &bodies,
        &events,
        settings,
        cancel,
    )
    .map_err(|e| e.to_string())?;

    let cycles = values.cycles();
    let mut numbers = Vec::with_capacity(curves.len());
    for ((name, curve), worst) in source.bodies.iter().zip(curves).zip(&field.bodies) {
        let Some(worst) = worst else {
            return Err(format!("body {name} has no surface"));
        };
        let (stress_node, largest_stress) = worst.largest_stress;
        let ends = worst.damage > 0.0;
        numbers.push(BodyNumbers {
            name: name.clone(),
            curve: curve.into(),
            life: ends.then(|| cycles / worst.damage),
            repeats: ends.then(|| 1.0 / worst.damage),
            damage: worst.damage.min(MOST_DAMAGE),
            safety_factor: worst.lowest_safety.1,
            safety_factor_at: source.mesh.nodes[worst.lowest_safety.0],
            at: source.mesh.nodes[worst.node],
            largest_stress,
            largest_stress_at: source.mesh.nodes[stress_node],
            yield_strength: curve.yielding,
            yield_safety_factor: curve
                .yielding
                .filter(|_| largest_stress > 0.0)
                .map(|yielding| yielding / largest_stress),
            events: values
                .events
                .iter()
                .enumerate()
                .zip(&worst.events)
                .map(|((i, event), share)| EventNumbers {
                    name: event_label(event, i),
                    cycles: event.cycles,
                    damage: share.damage.min(MOST_DAMAGE),
                    amplitude: share.largest.amplitude,
                    mean: share.largest.mean,
                    reversed: Some(share.largest.reversed).filter(|v| v.is_finite()),
                    life: Some(share.largest.life).filter(|v| v.is_finite()),
                })
                .collect(),
            together: worst.together.map(|together| TogetherNumbers {
                names: together
                    .events
                    .map(|index| event_label(&values.events[index], index)),
                amplitude: together.cycle.amplitude,
                mean: together.cycle.mean,
                reversed: Some(together.cycle.reversed).filter(|v| v.is_finite()),
            }),
        });
    }
    let worst_body = (0..numbers.len())
        .max_by(|&a, &b| {
            let (a, b) = (&numbers[a], &numbers[b]);
            a.damage
                .total_cmp(&b.damage)
                .then(b.safety_factor.total_cmp(&a.safety_factor))
        })
        .ok_or_else(|| "the static study has no solid body".to_owned())?;
    let weakest_body = (0..numbers.len())
        .min_by(|&a, &b| {
            numbers[a]
                .safety_factor
                .total_cmp(&numbers[b].safety_factor)
        })
        .unwrap_or(worst_body);
    let worst = &numbers[worst_body];
    let weakest = &numbers[weakest_body];
    let numbers = FatigueNumbers {
        key,
        source: values.study.clone(),
        cycles,
        verdict: verdict(cycles, worst.life, worst.repeats),
        worst_body,
        life: worst.life,
        repeats: worst.repeats,
        damage: worst.damage,
        safety_factor: weakest.safety_factor,
        safety_factor_at: weakest.safety_factor_at,
        safety_factor_body: weakest_body,
        at: worst.at,
        warnings: warnings(values, &numbers, curves),
        bodies: numbers,
    };
    let breaking = curves
        .iter()
        .filter_map(|curve| curve.tensile.or(curve.yielding))
        .fold(0.0, f64::max);
    Ok(FatigueResults {
        numbers,
        field,
        source,
        breaking,
    })
}

/// What makes the results less sure than their limits say, in words.
/// `curves` are the bodies'.
fn warnings(values: &StudyFatigue, bodies: &[BodyNumbers], curves: &[BodyCurve]) -> Vec<String> {
    let mut found = Vec::new();
    for (body, curve) in bodies.iter().zip(curves) {
        let name = &body.name;
        if body.curve.estimated {
            found.push(format!(
                "{name}: the S-N curve is estimated from the tensile strength of {}, not measured. Give the material its own curve for a surer life.",
                body.curve.material
            ));
        }
        if curve.austenitic {
            found.push(format!(
                "{name}: {} seems to be an austenitic stainless steel. Those stand about 0.45 times their tensile strength without end, not the 0.5 times counted here, which is 10 % too much.",
                body.curve.material
            ));
        }
        if let Some(yielding) = body.yield_strength
            && body.largest_stress > yielding
        {
            found.push(format!(
                "{name}: the stress reaches {} MPa, over the yield strength of {} MPa. The material yields there, and the life is not to be trusted.",
                crate::material_units::significant(body.largest_stress, 3),
                crate::material_units::significant(yielding, 3)
            ));
        } else if body.life.is_some_and(|life| life < SHORTEST_LIFE) {
            found.push(format!(
                "{name}: the life is under a thousand cycles, where this method does not hold."
            ));
        }
        // First-cycle yielding beside the fatigue (Langer's line).
        if let Some(factor) = body
            .yield_safety_factor
            .filter(|factor| (1.0..body.safety_factor).contains(factor))
        {
            found.push(format!(
                "{name}: the material yields when the loads grow {} times, before the fatigue safety factor is reached. Use the lower number.",
                significant(factor)
            ));
        }
        if body.safety_factor >= MOST_SAFETY {
            found.push(format!(
                "{name}: the loads can grow {MOST_SAFETY} times or more: is the static study's load the real one?"
            ));
        }
        if let Some(together) = &body.together {
            let [one, other] = &together.names;
            found.push(format!(
                "{name}: {one} and {other} count as taking turns. The stress amplitude from one to the other is {} MPa and does more harm than either alone. If they never follow each other, the part lasts longer than told.",
                crate::material_units::significant(together.amplitude, 3)
            ));
        }
        // The part's strength at the cycles of the first point measured. The
        // part's own curve may begin before it, at 10³ cycles.
        let measured = curve.curve.points().first();
        let first = measured.map_or(f64::INFINITY, |p| curve.part.strength(p[0]));
        let stresses = body.events.iter().map(|e| e.reversed);
        let together = body.together.as_ref().map(|t| t.reversed);
        if !body.curve.estimated
            && stresses
                .chain(together)
                .any(|stress| stress.is_none_or(|stress| stress > first))
        {
            found.push(format!(
                "{name}: the stress is over the first point of the S-N curve of {}: the curve is continued beyond it.",
                body.curve.material
            ));
        }
    }
    if values.loading == Loading::Axial && bodies.iter().any(|body| body.curve.estimated) {
        found.push(
            "The estimate for a part that is pulled and pushed follows Shigley's textbook. Others count about 17 % less strength for it: leave a margin."
                .to_owned(),
        );
    }
    if values.finish != Finish::Polished && bodies.iter().any(|body| !body.curve.estimated) {
        found.push(
            "The surface finish counts as it does for steels. For a curve measured on the part's own surface choose Polished."
                .to_owned(),
        );
    }
    found
}
