// SPDX-License-Identifier: MIT
//! Driver data of components (mitcad#7998; the format: `docs/libraries.md`,
//! *Driver data*): what a loudspeaker driver or a passive radiator is, as the
//! design file's top-level `loudspeakers` keeps it by component.
//!
//! - A block is held as the JSON it was read as ([`DriverBlock`]) and written
//!   back unchanged: what this version does not know in it stays.
//! - Its values are plain numbers in a data sheet's units ([`VALUES`]). What
//!   the data sheet gives is kept as given; the rest is worked out when it is
//!   read, never written.
//! - The cone's faces are kept as places in the component's own axes
//!   ([`ConeFace`]): the names of faces are not the same in a linked or copied
//!   component, its axes are.
//!
//! What the document does with blocks is in `document/driver_data.rs`.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// The version of the format this version writes and reads.
pub const DRIVER_VERSION: u64 = 1;
/// The most points a measured curve keeps.
pub const MOST_POINTS: usize = 20_000;
/// The most faces of a cone.
pub const MOST_FACES: usize = 200;

/// A component's block, as written. Shared by the copies of the design's
/// state.
#[derive(Debug, Clone, PartialEq)]
pub struct DriverBlock(Arc<Value>);

/// A design's driver data beside its components' blocks, which the
/// components have ([`crate::assembly::ComponentDef::driver`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DesignDrivers {
    /// The root component's block.
    pub root: Option<DriverBlock>,
    /// The version read, when it is a newer one.
    pub version: Option<u64>,
    /// The keys of `loudspeakers` this version does not know.
    pub rest: Map<String, Value>,
}

/// What a component is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriverKind {
    /// Driven by its voice coil.
    #[default]
    Driver,
    /// A cone without a motor, moved by the air of the box.
    PassiveRadiator,
}

impl DriverKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Driver => "driver",
            Self::PassiveRadiator => "passive_radiator",
        }
    }
}

/// A value of a driver: its key in a block, its name and unit, whether a
/// passive radiator has it, and the most it may be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ValueDef {
    pub key: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub passive: bool,
    pub most: f64,
}

const fn value(
    key: &'static str,
    name: &'static str,
    unit: &'static str,
    passive: bool,
    most: f64,
) -> ValueDef {
    ValueDef {
        key,
        name,
        unit,
        passive,
        most,
    }
}

/// The values a block may give, in the order they are shown. Every one is
/// above 0, but the voice coil's inductance, which may be 0.
pub const VALUES: [ValueDef; 17] = [
    value("re", "Voice coil resistance (Re)", "Ω", false, 1000.0),
    value("le", "Voice coil inductance (Le)", "mH", false, 1000.0),
    value("bl", "Force factor (Bl)", "N/A", false, 1000.0),
    value("mms", "Moving mass (Mms)", "g", true, 100_000.0),
    value("cms", "Suspension compliance (Cms)", "mm/N", true, 1000.0),
    value("vas", "Equivalent volume (Vas)", "L", true, 100_000.0),
    value(
        "rms",
        "Mechanical resistance (Rms)",
        "kg/s",
        true,
        100_000.0,
    ),
    value("fs", "Resonance frequency (Fs)", "Hz", true, 100_000.0),
    value("qms", "Mechanical Q (Qms)", "", true, 1000.0),
    value("qes", "Electrical Q (Qes)", "", false, 1000.0),
    value("qts", "Total Q (Qts)", "", false, 1000.0),
    value("sd", "Cone area (Sd)", "cm²", true, 100_000.0),
    value("xmax", "Largest excursion (Xmax)", "mm", true, 1000.0),
    value("impedance", "Rated impedance", "Ω", false, 1000.0),
    value("power", "Rated power", "W", false, 100_000.0),
    value("sensitivity", "Sensitivity", "dB", false, 200.0),
    value("diameter", "Voice coil diameter", "mm", false, 1000.0),
];

/// A value by its key.
pub fn value_def(key: &str) -> Option<&'static ValueDef> {
    VALUES.iter().find(|def| def.key == key)
}

/// A face of the cone: a point on it and the way out of the driver's body
/// there, in the component's own axes (mm).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ConeFace {
    pub at: [f64; 3],
    pub normal: [f64; 3],
}

/// A curve measured of the driver: the level or the impedance and its phase
/// by frequency.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MeasuredCurve {
    /// Hz, then dB at the measuring distance or Ω, then degrees.
    pub points: Vec<[f64; 3]>,
    /// The frequency from which it takes the model's place, Hz; none: it is
    /// only compared with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_above: Option<f64>,
    /// The file it came from, by its name alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

impl MeasuredCurve {
    /// Why it cannot be kept, if it cannot.
    fn problem(&self, what: &str) -> Option<String> {
        if self.points.len() < 2 {
            return Some(format!("the measured {what} needs at least two points"));
        }
        if self.points.len() > MOST_POINTS {
            return Some(format!(
                "the measured {what} has more than {MOST_POINTS} points"
            ));
        }
        if self.points.iter().flatten().any(|v| !v.is_finite()) {
            return Some(format!(
                "each value of the measured {what} must be a number"
            ));
        }
        if self.points[0][0] <= 0.0 || self.points.windows(2).any(|pair| pair[1][0] <= pair[0][0]) {
            return Some(format!(
                "the frequencies of the measured {what} must be above zero and grow from each point to the next"
            ));
        }
        if self.used_above.is_some_and(|f| !(f.is_finite() && f > 0.0)) {
            return Some(format!(
                "the frequency from which the measured {what} is used must be above zero"
            ));
        }
        None
    }
}

/// What a block says, read: the values it gives, by key.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DriverGiven {
    pub kind: DriverKind,
    pub values: BTreeMap<&'static str, f64>,
    pub cone: Vec<ConeFace>,
    /// Closed at its back, as a dome tweeter: its values have its own chamber
    /// in them, and it does not meet the air of the box.
    pub closed_back: bool,
    /// The level and phase measured, and the impedance.
    pub response: Option<MeasuredCurve>,
    pub impedance: Option<MeasuredCurve>,
    /// Where the values are from, in words.
    pub source: Option<String>,
}

/// The keys of a block this version knows.
const KEYS: [&str; 7] = [
    "kind",
    "values",
    "cone",
    "closed_back",
    "response",
    "impedance",
    "source",
];

impl DriverBlock {
    pub fn new(value: Value) -> Self {
        Self(Arc::new(value))
    }

    /// The block as written.
    pub fn value(&self) -> &Value {
        &self.0
    }

    /// What the block says, or why it cannot be read, in words. A key this
    /// version does not know is no fault of it: [`DriverBlock::unknown`].
    pub fn read(&self) -> Result<DriverGiven, String> {
        let Some(map) = self.0.as_object() else {
            return Err("the driver data must be an object".to_owned());
        };
        let kind: DriverKind = match map.get("kind") {
            None => DriverKind::default(),
            Some(kind) => serde_json::from_value(kind.clone())
                .map_err(|_| "a component is a driver or a passive_radiator".to_owned())?,
        };
        let mut out = DriverGiven {
            kind,
            ..DriverGiven::default()
        };
        if let Some(values) = map.get("values") {
            let Some(values) = values.as_object() else {
                return Err("the driver's values must be an object".to_owned());
            };
            for (key, value) in values {
                let Some(def) = value_def(key) else {
                    continue;
                };
                let name = def.name;
                let Some(value) = value.as_f64().filter(|v| v.is_finite()) else {
                    return Err(format!("{name} must be a number"));
                };
                if kind == DriverKind::PassiveRadiator && !def.passive {
                    return Err(format!("a passive radiator has no {name}"));
                }
                if value < 0.0 || (value == 0.0 && key != "le") {
                    return Err(format!("{name} must be greater than zero"));
                }
                if value > def.most {
                    return Err(if def.unit.is_empty() {
                        format!("{name} must be at most {}", def.most)
                    } else {
                        format!("{name} must be at most {} {}", def.most, def.unit)
                    });
                }
                out.values.insert(def.key, value);
            }
        }
        if let Some(cone) = map.get("cone") {
            out.cone = serde_json::from_value(cone.clone())
                .map_err(|_| "each face of the cone needs a point and a direction".to_owned())?;
            let right = |face: &ConeFace| {
                let length = face.normal.iter().map(|v| v * v).sum::<f64>().sqrt();
                face.at.iter().chain(&face.normal).all(|v| v.is_finite())
                    && (length - 1.0).abs() < 1e-6
            };
            if !out.cone.iter().all(right) {
                return Err(
                    "each face of the cone needs a finite point and a direction of length 1"
                        .to_owned(),
                );
            }
            if out.cone.len() > MOST_FACES {
                return Err(format!("the cone has more than {MOST_FACES} faces"));
            }
        }
        if let Some(closed) = map.get("closed_back") {
            out.closed_back = closed
                .as_bool()
                .ok_or_else(|| "a driver is closed at its back or not: true or false".to_owned())?;
            if out.closed_back && kind == DriverKind::PassiveRadiator {
                return Err(
                    "a passive radiator cannot be closed at its back: the air of the box moves it"
                        .to_owned(),
                );
            }
        }
        for (key, what) in [("response", "response"), ("impedance", "impedance")] {
            let Some(curve) = map.get(key) else { continue };
            let curve: MeasuredCurve = serde_json::from_value(curve.clone()).map_err(|_| {
                format!("the measured {what} needs its points: frequency, value and phase")
            })?;
            if let Some(problem) = curve.problem(what) {
                return Err(problem);
            }
            if key == "impedance" {
                if curve.points.iter().any(|p| p[1] <= 0.0) {
                    return Err("each measured impedance must be greater than zero".to_owned());
                }
                out.impedance = Some(curve);
            } else {
                out.response = Some(curve);
            }
        }
        if let Some(source) = map.get("source") {
            let Some(source) = source.as_str() else {
                return Err("the source of the driver's values must be a text".to_owned());
            };
            out.source = Some(source.to_owned());
        }
        Ok(out)
    }

    /// The keys of the block, and of its values, that this version does not
    /// know: they stay, and are told as not used.
    pub fn unknown(&self) -> Vec<String> {
        let keys = self.0.as_object().into_iter().flat_map(Map::keys);
        let values = self
            .0
            .get("values")
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(Map::keys);
        keys.filter(|key| !KEYS.contains(&key.as_str()))
            .chain(values.filter(|key| value_def(key).is_none()))
            .cloned()
            .collect()
    }
}

impl DesignDrivers {
    fn is_empty(&self) -> bool {
        self.version.is_none() && self.rest.is_empty()
    }
}

/// The file's `loudspeakers`, read.
#[derive(Debug, Default)]
pub(crate) struct ReadDrivers {
    pub design: DesignDrivers,
    /// By the component's id as the file writes it.
    pub components: BTreeMap<String, DriverBlock>,
}

/// The file's `loudspeakers`, read; an error when it is not an object as the
/// format has it. What is in a block is looked at when it is used, so one a
/// newer version wrote opens.
pub(crate) fn read(value: Value) -> Result<ReadDrivers, String> {
    let Value::Object(mut map) = value else {
        return Err("loudspeakers is not an object".to_owned());
    };
    let mut out = ReadDrivers::default();
    match map.remove("version") {
        None => {}
        Some(version) => match version.as_u64() {
            Some(DRIVER_VERSION) => {}
            Some(newer) => out.design.version = Some(newer),
            None => return Err("loudspeakers.version is not a number".to_owned()),
        },
    }
    if let Some(components) = map.remove("components") {
        let Value::Object(components) = components else {
            return Err("loudspeakers.components is not an object".to_owned());
        };
        out.components = components
            .into_iter()
            .map(|(uid, block)| (uid, DriverBlock::new(block)))
            .collect();
    }
    out.design.rest = map;
    Ok(out)
}

/// The file's `loudspeakers` for a design and its components' blocks (by
/// id); None when there is nothing to write.
pub(crate) fn written<'a>(
    design: &'a DesignDrivers,
    components: impl Iterator<Item = (String, &'a DriverBlock)>,
) -> Option<Value> {
    let blocks: Map<String, Value> = components
        .map(|(uid, block)| (uid, block.value().clone()))
        .collect();
    if design.is_empty() && blocks.is_empty() {
        return None;
    }
    let mut out = Map::new();
    out.insert(
        "version".to_owned(),
        json!(design.version.unwrap_or(DRIVER_VERSION)),
    );
    if !blocks.is_empty() {
        out.insert("components".to_owned(), Value::Object(blocks));
    }
    out.extend(design.rest.clone());
    Some(Value::Object(out))
}
