// SPDX-License-Identifier: MIT
//! A loudspeaker driver's whole set of values (mitcad#7998): what follows
//! from the values its block gives, which of them contradict each other, and
//! the driver's files (`.wdr`, `.frd`, `.zma`) as keys of a block. The
//! relations and the files' readers are `mitcad_acoustics`'s, in SI units; a
//! block has a data sheet's units ([`crate::driver_data::VALUES`]).

pub use mitcad_acoustics::Air;
use mitcad_acoustics::driver::TOLERANCE;
use mitcad_acoustics::files::{read_frd, read_wdr, read_zma};
use mitcad_acoustics::{Curve, Driver, DriverValues, PassiveRadiator, Quantity, complete};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::driver_data::{DriverGiven, DriverKind, MeasuredCurve, ValueDef, value_def};

/// Each value of a block that the relations know, with the SI unit's share
/// of the block's unit.
const QUANTITIES: [(&str, Quantity, f64); 16] = [
    ("re", Quantity::Re, 1.0),
    ("le", Quantity::Le, 1e-3),
    ("bl", Quantity::Bl, 1.0),
    ("mms", Quantity::Mms, 1e-3),
    ("cms", Quantity::Cms, 1e-3),
    ("vas", Quantity::Vas, 1e-3),
    ("rms", Quantity::Rms, 1.0),
    ("fs", Quantity::Fs, 1.0),
    ("qms", Quantity::Qms, 1.0),
    ("qes", Quantity::Qes, 1.0),
    ("qts", Quantity::Qts, 1.0),
    ("sd", Quantity::Sd, 1e-4),
    ("xmax", Quantity::Xmax, 1e-3),
    ("impedance", Quantity::RatedImpedance, 1.0),
    ("power", Quantity::Power, 1.0),
    ("sensitivity", Quantity::Sensitivity, 1.0),
];

/// A number without the noise of a change of units: ten digits.
fn tidy(value: f64) -> f64 {
    format!("{value:.9e}").parse().unwrap_or(value)
}

/// The block's value (its definition and number) of an SI one.
fn block_value(quantity: Quantity, value: f64) -> Option<(&'static ValueDef, f64)> {
    let (key, _, unit) = QUANTITIES.iter().find(|(_, q, _)| *q == quantity)?;
    Some((value_def(key)?, tidy(value / unit)))
}

/// A value with its name and unit, for a list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NamedValue {
    pub key: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub value: f64,
}

impl NamedValue {
    fn of(quantity: Quantity, value: f64) -> Option<Self> {
        let (def, value) = block_value(quantity, value)?;
        Some(Self {
            key: def.key,
            name: def.name,
            unit: def.unit,
            value,
        })
    }
}

/// A given value that does not agree with the others.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ValueConflict {
    pub key: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub given: f64,
    /// What the other values give for it.
    pub follows: f64,
    /// The given value over the one that follows, less one, in percent; of a
    /// sensitivity the difference in dB.
    pub difference: f64,
    /// The same in words.
    pub text: String,
}

/// What follows from a block's values.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct WholeValues {
    /// The values that were not given.
    pub derived: Vec<NamedValue>,
    pub contradictions: Vec<ValueConflict>,
    /// Why the values are not enough for a loudspeaker study, in words;
    /// none: they are.
    pub missing: Option<String>,
}

impl DriverGiven {
    /// The given values in SI units.
    pub fn si(&self) -> DriverValues {
        let mut out = DriverValues::new();
        for (key, quantity, unit) in QUANTITIES {
            out.set(quantity, self.values.get(key).map(|value| value * unit));
        }
        out
    }

    /// What follows from the given values in such air.
    pub fn whole(&self, air: &Air) -> WholeValues {
        let given = self.si();
        let completed = match complete(&given, air, TOLERANCE) {
            Ok(completed) => completed,
            Err(why) => {
                return WholeValues {
                    missing: Some(why.to_string()),
                    ..WholeValues::default()
                };
            }
        };
        let missing = match self.kind {
            DriverKind::Driver => Driver::from_values(&given, air).err(),
            DriverKind::PassiveRadiator => PassiveRadiator::from_values(&given, air).err(),
        };
        let derived = completed
            .derived
            .iter()
            .filter_map(|quantity| NamedValue::of(*quantity, completed.values.get(*quantity)?))
            // A passive radiator has no motor to tell of.
            .filter(|value| {
                self.kind == DriverKind::Driver
                    || value_def(value.key).is_some_and(|def| def.passive)
            })
            .collect();
        let contradictions = completed
            .contradictions
            .iter()
            .filter_map(|c| {
                let (def, given) = block_value(c.quantity, c.given)?;
                let (_, follows) = block_value(c.quantity, c.follows)?;
                let level = c.quantity == Quantity::Sensitivity;
                let difference = if level {
                    c.difference()
                } else {
                    c.difference() * 100.0
                };
                Some(ValueConflict {
                    key: def.key,
                    name: def.name,
                    unit: def.unit,
                    given,
                    follows,
                    difference,
                    text: conflict_text(def, given, follows, difference, level),
                })
            })
            .collect();
        WholeValues {
            derived,
            contradictions,
            missing: missing.map(|why| why.to_string()),
        }
    }

    /// The driver as the calculations take it. Refused with the first value
    /// that is missing.
    pub fn driver(&self, air: &Air) -> Result<Driver, String> {
        if self.kind != DriverKind::Driver {
            return Err("a passive radiator has no voice coil".to_owned());
        }
        Driver::from_values(&self.si(), air).map_err(|e| e.to_string())
    }

    /// The passive radiator as the calculations take it.
    pub fn passive_radiator(&self, air: &Air) -> Result<PassiveRadiator, String> {
        PassiveRadiator::from_values(&self.si(), air).map_err(|e| e.to_string())
    }
}

/// `value` with three digits that count.
fn short(value: f64) -> String {
    if value == 0.0 || !value.is_finite() {
        return "0".to_owned();
    }
    let digits = (2 - value.abs().log10().floor() as i32).clamp(0, 9) as usize;
    let text = format!("{value:.digits$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

fn conflict_text(def: &ValueDef, given: f64, follows: f64, difference: f64, level: bool) -> String {
    let name = def.name;
    let with = |value: f64| {
        if def.unit.is_empty() {
            short(value)
        } else {
            format!("{} {}", short(value), def.unit)
        }
    };
    let (given, follows) = (with(given), with(follows));
    let much = short(difference.abs());
    match (level, difference > 0.0) {
        (true, true) => {
            format!(
                "{name} is given as {given}, {much} dB more than the {follows} that the other values give"
            )
        }
        (true, false) => {
            format!(
                "{name} is given as {given}, {much} dB less than the {follows} that the other values give"
            )
        }
        (false, true) => {
            format!(
                "{name} is given as {given}, {much} % more than the {follows} that the other values give"
            )
        }
        (false, false) => {
            format!(
                "{name} is given as {given}, {much} % less than the {follows} that the other values give"
            )
        }
    }
}

/// A file of a driver, read: what it is and the keys of a block it gives.
#[derive(Debug, Clone, PartialEq)]
pub struct DriverFileRead {
    /// `values`, `response` or `impedance`.
    pub what: &'static str,
    /// Changes for [`crate::Document::edit_driver_data`].
    pub changes: Map<String, Value>,
    /// The values of a `.wdr` file, to be shown before they are taken.
    pub values: Vec<NamedValue>,
    /// The lines of a `.wdr` file that MitCad has no use for.
    pub others: Vec<(String, String)>,
}

/// Reads a driver's file by its ending: `.wdr` (its values), `.frd` (level
/// and phase) or `.zma` (impedance and phase). `name` is the file's name
/// without its folder.
pub fn read_driver_file(name: &str, text: &str) -> Result<DriverFileRead, String> {
    let ending = name
        .rsplit_once('.')
        .map(|(_, ending)| ending.to_ascii_lowercase())
        .unwrap_or_default();
    let mut changes = Map::new();
    match ending.as_str() {
        "wdr" => {
            let file = read_wdr(text).map_err(|e| e.to_string())?;
            let values: Vec<NamedValue> = file
                .values
                .known()
                .filter_map(|(quantity, value)| NamedValue::of(quantity, value))
                .collect();
            let block: Map<String, Value> = values
                .iter()
                .map(|value| (value.key.to_owned(), json!(value.value)))
                .collect();
            changes.insert("values".to_owned(), Value::Object(block));
            let source = [&file.brand, &file.model, &file.comment]
                .into_iter()
                .map(|part| part.trim())
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let source = if source.is_empty() {
                name.to_owned()
            } else {
                source
            };
            changes.insert("source".to_owned(), json!(source));
            Ok(DriverFileRead {
                what: "values",
                changes,
                values,
                others: file.others,
            })
        }
        "frd" | "zma" => {
            let (what, curve) = if ending == "frd" {
                ("response", read_frd(text))
            } else {
                ("impedance", read_zma(text))
            };
            let curve = curve.map_err(|e| e.to_string())?;
            changes.insert(what.to_owned(), json!(measured(&curve, name)));
            Ok(DriverFileRead {
                what,
                changes,
                values: Vec::new(),
                others: Vec::new(),
            })
        }
        _ => Err("a driver's file ends with .wdr, .frd or .zma".to_owned()),
    }
}

fn measured(curve: &Curve, name: &str) -> MeasuredCurve {
    MeasuredCurve {
        points: curve
            .frequencies
            .iter()
            .zip(&curve.values)
            .enumerate()
            .map(|(i, (f, value))| [*f, *value, curve.phases.get(i).copied().unwrap_or(0.0)])
            .collect(),
        used_above: None,
        file: Some(name.to_owned()),
    }
}

impl MeasuredCurve {
    /// The curve as the calculations take it: without phases when none was
    /// measured, all of them 0.
    pub fn curve(&self) -> Curve {
        let has_phase = self.points.iter().any(|p| p[2] != 0.0);
        Curve {
            frequencies: self.points.iter().map(|p| p[0]).collect(),
            values: self.points.iter().map(|p| p[1]).collect(),
            phases: if has_phase {
                self.points.iter().map(|p| p[2]).collect()
            } else {
                Vec::new()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver_data::{DriverBlock, VALUES};

    fn given(values: Value) -> DriverGiven {
        DriverBlock::new(json!({"values": values})).read().unwrap()
    }

    fn derived(whole: &WholeValues, key: &str) -> f64 {
        whole
            .derived
            .iter()
            .find(|v| v.key == key)
            .unwrap_or_else(|| panic!("{key} does not follow: {whole:?}"))
            .value
    }

    fn near(value: f64, wanted: f64) {
        assert!(
            (value / wanted - 1.0).abs() < 1e-6,
            "{value} is not {wanted}"
        );
    }

    /// The same driver given by its motor and moving parts and by its Q
    /// values: each side gives the other. Worked out by hand from
    /// `Fs = 1 / (2π √(Mms Cms))`, `Qes = 2π Fs Mms Re / Bl²`,
    /// `Vas = ρ c² Sd² Cms`, in a block's units.
    #[test]
    fn either_side_of_a_data_sheet_gives_the_other() {
        let air = Air::default();
        let parts = given(
            json!({"re": 5.6, "bl": 6.5, "mms": 12.0, "cms": 1.0, "rms": 1.2,
                                 "sd": 133.0}),
        );
        let whole = parts.whole(&air);
        assert_eq!(whole.missing, None);
        let fs = 1.0 / (std::f64::consts::TAU * (0.012f64 * 0.001).sqrt());
        near(derived(&whole, "fs"), fs);
        near(
            derived(&whole, "qms"),
            std::f64::consts::TAU * fs * 0.012 / 1.2,
        );
        let qes = std::f64::consts::TAU * fs * 0.012 * 5.6 / (6.5 * 6.5);
        near(derived(&whole, "qes"), qes);
        // Litres: 1.204 × 343² × 0.0133² × 0.001 m³ × 1000.
        near(
            derived(&whole, "vas"),
            1.204 * 343.0 * 343.0 * 0.0133 * 0.0133,
        );

        let sheet = given(json!({"re": 5.6, "sd": 133.0, "fs": derived(&whole, "fs"),
                                 "qms": derived(&whole, "qms"), "qes": derived(&whole, "qes"),
                                 "vas": derived(&whole, "vas")}));
        let back = sheet.whole(&air);
        for (key, wanted) in [("bl", 6.5), ("mms", 12.0), ("cms", 1.0), ("rms", 1.2)] {
            near(derived(&back, key), wanted);
        }
        assert_eq!(back.contradictions, []);
    }

    /// Qts = 0.5 beside Qms = 4 and Qes = 0.5, which give 0.444: the value
    /// is named with its difference, and the given one is not changed.
    #[test]
    fn values_that_contradict_each_other_are_named_with_the_difference() {
        let sheet = given(
            json!({"re": 5.6, "sd": 133.0, "fs": 45.0, "qms": 4.0, "qes": 0.5,
                                 "vas": 14.0, "qts": 0.5}),
        );
        let whole = sheet.whole(&Air::default());
        let [conflict] = &whole.contradictions[..] else {
            panic!("{whole:?}");
        };
        assert_eq!((conflict.key, conflict.given), ("qts", 0.5));
        near(conflict.follows, 1.0 / (1.0 / 4.0 + 1.0 / 0.5));
        near(conflict.difference, 12.5);
        assert!(
            conflict.text.contains("12.5 % more than the 0.444"),
            "{}",
            conflict.text
        );
        assert_eq!(whole.missing, None);

        // What is missing is told by its name.
        let whole = given(json!({"re": 5.6, "fs": 45.0})).whole(&Air::default());
        assert!(whole.missing.is_some_and(|why| why.contains("missing")));
    }

    /// Every value a block may give is known to the relations, but the voice
    /// coil's diameter.
    #[test]
    fn every_value_has_its_quantity() {
        let unknown: Vec<&str> = VALUES
            .iter()
            .map(|def| def.key)
            .filter(|key| !QUANTITIES.iter().any(|(known, ..)| known == key))
            .collect();
        assert_eq!(unknown, ["diameter"]);
    }

    #[test]
    fn a_drivers_files_give_changes_in_a_blocks_units() {
        let read = read_driver_file(
            "woofer.WDR",
            "[Driver]\r\nBrand=\r\nModel=Test woofer\r\nFs=45\r\nVas=0,014\r\nSd=0.0133\r\nLe=0.0005\r\nColour=black\r\n",
        )
        .unwrap();
        assert_eq!(read.what, "values");
        assert_eq!(
            Value::Object(read.changes),
            json!({"values": {"fs": 45.0, "vas": 14.0, "sd": 133.0, "le": 0.5},
                   "source": "Test woofer"})
        );
        assert_eq!(read.others, [("Colour".to_owned(), "black".to_owned())]);

        let read =
            read_driver_file("tweeter.frd", "* level\n1000 88.5 -20\n2000 89 -45\n").unwrap();
        let block = DriverBlock::new(Value::Object(read.changes));
        let curve = block.read().unwrap().response.unwrap();
        assert_eq!(curve.points, [[1000.0, 88.5, -20.0], [2000.0, 89.0, -45.0]]);
        assert_eq!(curve.file.as_deref(), Some("tweeter.frd"));
        let read = read_driver_file("tweeter.zma", "20 6.1 10\n40 9 25\n").unwrap();
        assert_eq!(read.what, "impedance");
        assert!(read_driver_file("tweeter.txt", "20 6.1\n").is_err());
    }
}
