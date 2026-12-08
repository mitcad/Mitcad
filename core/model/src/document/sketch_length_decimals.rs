// SPDX-License-Identifier: MIT
//! The decimal places sketch lengths are shown with (mitcad#3401): one
//! choice for each length unit of the design (`mm`, `cm`, `m`, `in`,
//! `ft`, …), so that switching the design's unit brings back the places
//! chosen for that unit. A unit without a choice of its own takes
//! [`DEFAULT_SKETCH_LENGTH_DECIMALS`], also in designs saved before.
//! Saved with the design (`sketch_length_decimals` in the file) and set
//! with the design's unit by `set_units`, in one undo step. Only the texts
//! of the application's sketch readouts follow it: values, expressions,
//! the solver and every calculation stay as they are.
//!
//! Beside them (mitcad#3618): whether decimal lengths drop their trailing
//! zeros (one choice for every length unit), and the places of angles in
//! degrees with their own trailing-zero choice; fixed places, four for
//! angles, in designs saved before. A new design starts with the
//! application's preferences for them ([`SketchDisplay`],
//! [`Document::new_design_with`]): its initial state, not a change.

use std::collections::BTreeMap;

use serde_json::Value;

use super::{DocState, Document, ModelError, invalid};
use crate::expr::LengthUnit;
use crate::kernel::Kernel;
use crate::policy::DesignPreset;

/// The decimal places of a unit without a choice of its own.
pub const DEFAULT_SKETCH_LENGTH_DECIMALS: u8 = 4;

/// The most decimal places a sketch length is shown with.
pub const MAX_SKETCH_LENGTH_DECIMALS: u8 = 12;

/// Why a number of decimal places cannot be a unit's choice, if it cannot.
pub(crate) fn check_sketch_length_decimals(decimals: u8) -> Result<(), String> {
    if decimals > MAX_SKETCH_LENGTH_DECIMALS {
        return Err(format!(
            "sketch lengths are shown with 0 to {MAX_SKETCH_LENGTH_DECIMALS} decimal places, not {decimals}"
        ));
    }
    Ok(())
}

/// The decimal places sketch angles are shown with unless the design
/// chooses others (mitcad#3618), as before it could.
pub const DEFAULT_SKETCH_ANGLE_DECIMALS: u8 = 4;

/// Why a number of decimal places cannot be the angles' choice, if it
/// cannot (0 to [`MAX_SKETCH_LENGTH_DECIMALS`], as lengths).
pub(crate) fn check_sketch_angle_decimals(decimals: u8) -> Result<(), String> {
    if decimals > MAX_SKETCH_LENGTH_DECIMALS {
        return Err(format!(
            "sketch angles are shown with 0 to {MAX_SKETCH_LENGTH_DECIMALS} decimal places, not {decimals}"
        ));
    }
    Ok(())
}

/// How a design's sketch readouts show numbers (mitcad#3618): the places
/// of lengths by unit (a unit left out shows
/// [`DEFAULT_SKETCH_LENGTH_DECIMALS`]), whether decimal lengths drop
/// their trailing zeros, the places of angles and whether angles drop
/// theirs. The default is the display of designs saved before: four fixed
/// places for both. What a new design starts with
/// ([`Document::new_design_with`]), read from the application's
/// preferences as an object of the file's fields
/// ([`SketchDisplay::from_json`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SketchDisplay {
    /// The places of lengths by the unit's symbol, 0 to 12 each.
    pub length_decimals: BTreeMap<String, u8>,
    /// Decimal lengths without trailing zeros.
    pub length_trim: bool,
    /// The places of angles in degrees, 0 to 12.
    pub angle_decimals: u8,
    /// Angles without trailing zeros.
    pub angle_trim: bool,
}

impl Default for SketchDisplay {
    fn default() -> Self {
        Self {
            length_decimals: BTreeMap::new(),
            length_trim: false,
            angle_decimals: DEFAULT_SKETCH_ANGLE_DECIMALS,
            angle_trim: false,
        }
    }
}

/// A whole number of places, as a file or a command gives it.
fn places_in(value: &Value, what: &str) -> Result<u8, String> {
    match value.as_u64().map(u8::try_from) {
        Some(Ok(places)) => Ok(places),
        _ => Err(format!("{what} is a whole number of decimal places")),
    }
}

/// True or false, as a file or a command gives it.
fn choice_in(value: &Value, what: &str) -> Result<bool, String> {
    value
        .as_bool()
        .ok_or_else(|| format!("{what} is true or false"))
}

impl SketchDisplay {
    /// The display an object of the file's fields gives
    /// (`{"sketch_length_decimals": {"mm": 2, "in": 4},
    /// "sketch_length_trim": true, "sketch_angle_decimals": 2,
    /// "sketch_angle_trim": true}`), each field optional; null is the
    /// default. A field this version does not know, a unit that is no
    /// length unit or places beyond 12 are refused in words.
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let mut display = Self::default();
        if value.is_null() {
            return Ok(display);
        }
        let Some(object) = value.as_object() else {
            return Err("the sketch display is an object of its settings".to_owned());
        };
        for (key, field) in object {
            match key.as_str() {
                "sketch_length_decimals" => {
                    let Some(units) = field.as_object() else {
                        return Err("sketch_length_decimals is an object of units".to_owned());
                    };
                    for (symbol, places) in units {
                        let Some(unit) = sketch_decimals_unit(symbol) else {
                            return Err(format!("“{symbol}” is not a length unit"));
                        };
                        let places = places_in(places, "sketch_length_decimals")?;
                        check_sketch_length_decimals(places)?;
                        let symbol = unit.symbol().to_owned();
                        display.length_decimals.insert(symbol, places);
                    }
                }
                "sketch_length_trim" => {
                    display.length_trim = choice_in(field, "sketch_length_trim")?;
                }
                "sketch_angle_decimals" => {
                    let places = places_in(field, "sketch_angle_decimals")?;
                    check_sketch_angle_decimals(places)?;
                    display.angle_decimals = places;
                }
                "sketch_angle_trim" => {
                    display.angle_trim = choice_in(field, "sketch_angle_trim")?;
                }
                other => return Err(format!("“{other}” is not a sketch display setting")),
            }
        }
        Ok(display)
    }

    /// As [`SketchDisplay::from_json`] from a JSON text; an empty text is
    /// the default.
    pub fn from_json_text(text: &str) -> Result<Self, String> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        let value: Value = serde_json::from_str(text)
            .map_err(|e| format!("the sketch display is not JSON: {e}"))?;
        Self::from_json(&value)
    }
}

/// A change of a design's sketch display (mitcad#3618), with
/// [`Document::set_units_and_sketch_display`]: the places of the units
/// listed and each other setting given; what is left out stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SketchDisplayChange {
    /// The places of these units (0 to 12 each).
    pub length_decimals: Vec<(LengthUnit, u8)>,
    /// Decimal lengths without trailing zeros, or with them.
    pub length_trim: Option<bool>,
    /// The places of angles (0 to 12).
    pub angle_decimals: Option<u8>,
    /// Angles without trailing zeros, or with them.
    pub angle_trim: Option<bool>,
}

impl DocState {
    /// A new design's state ([`DocState::new_design_from_preset`]) with
    /// `display` as its sketch display (mitcad#3618): its initial state,
    /// as the unit is. A unit whose places are the default is left out,
    /// as in a design that never chose them.
    pub(crate) fn new_design_with(
        length: LengthUnit,
        preset: DesignPreset,
        display: &SketchDisplay,
    ) -> Self {
        let mut state = Self::new_design_from_preset(length, preset);
        state.sketch_length_decimals = display
            .length_decimals
            .iter()
            .filter(|(_, places)| **places != DEFAULT_SKETCH_LENGTH_DECIMALS)
            .map(|(unit, places)| (unit.clone(), *places))
            .collect();
        state.sketch_length_trim = display.length_trim;
        state.sketch_angle_decimals = display.angle_decimals;
        state.sketch_angle_trim = display.angle_trim;
        state
    }
}

/// The length unit a saved choice's key names (its symbol), if any.
pub(crate) fn sketch_decimals_unit(symbol: &str) -> Option<LengthUnit> {
    LengthUnit::ALL
        .into_iter()
        .find(|unit| unit.symbol() == symbol)
}

/// The places `saved` gives `unit`: its own choice or the default.
fn places_of(saved: &BTreeMap<String, u8>, unit: LengthUnit) -> u8 {
    saved
        .get(unit.symbol())
        .copied()
        .unwrap_or(DEFAULT_SKETCH_LENGTH_DECIMALS)
}

impl<K: Kernel> Document<K> {
    /// The decimal places sketch lengths are shown with in `unit`: its
    /// own choice, else [`DEFAULT_SKETCH_LENGTH_DECIMALS`].
    pub fn sketch_length_decimals(&self, unit: LengthUnit) -> u8 {
        places_of(&self.state.sketch_length_decimals, unit)
    }

    /// The units with a choice of their own and their places, by the
    /// unit's symbol.
    pub fn saved_sketch_length_decimals(&self) -> &BTreeMap<String, u8> {
        &self.state.sketch_length_decimals
    }

    /// Whether decimal sketch lengths drop their trailing zeros
    /// (mitcad#3618).
    pub fn sketch_length_trim(&self) -> bool {
        self.state.sketch_length_trim
    }

    /// The decimal places sketch angles are shown with (mitcad#3618).
    pub fn sketch_angle_decimals(&self) -> u8 {
        self.state.sketch_angle_decimals
    }

    /// Whether sketch angles drop their trailing zeros (mitcad#3618).
    pub fn sketch_angle_trim(&self) -> bool {
        self.state.sketch_angle_trim
    }

    /// The design's whole sketch display (mitcad#3618), as a new design
    /// would start with it.
    pub fn sketch_display(&self) -> SketchDisplay {
        SketchDisplay {
            length_decimals: self.state.sketch_length_decimals.clone(),
            length_trim: self.state.sketch_length_trim,
            angle_decimals: self.state.sketch_angle_decimals,
            angle_trim: self.state.sketch_angle_trim,
        }
    }

    /// A new, empty design in `length` with the layout of `preset` and
    /// `display` as its sketch display (mitcad#3618: the application's
    /// preferences for new designs). Its initial state: no undo step, and
    /// it is not modified, as [`Document::new_design_in`].
    pub fn new_design_with(
        kernel: K,
        length: LengthUnit,
        preset: DesignPreset,
        display: &SketchDisplay,
    ) -> Self {
        let mut document =
            Self::from_state(kernel, DocState::new_design_with(length, preset, display));
        document.mark_saved();
        document
    }

    /// Changes the design's length unit to `length` (as
    /// [`Document::set_units`]) and the decimal places of the units in
    /// `decimals` (0 to [`MAX_SKETCH_LENGTH_DECIMALS`] each), in one undo
    /// step: `Change Units to in` when the unit changes, else `Sketch
    /// Length Decimal Places`. Nothing changes, and no undo step is made,
    /// when the unit is the design's and every unit already shows its
    /// places. Returns the parameters the unit change rewrote, as
    /// `set_units` does.
    pub fn set_units_and_sketch_decimals(
        &mut self,
        length: LengthUnit,
        decimals: &[(LengthUnit, u8)],
    ) -> Result<Vec<String>, ModelError> {
        self.set_units_and_sketch_display(
            length,
            &SketchDisplayChange {
                length_decimals: decimals.to_vec(),
                ..SketchDisplayChange::default()
            },
        )
    }

    /// As [`Document::set_units_and_sketch_decimals`], with the rest of
    /// the sketch display too (mitcad#3618): whether decimal lengths drop
    /// their trailing zeros, the places of angles (0 to 12) and whether
    /// angles drop theirs, each when `change` gives it. One undo step for
    /// all of it: `Change Units to in` when the unit changes, else `Sketch
    /// Length Decimal Places` when only lengths' places change, `Sketch
    /// Angle Decimal Places` when only angles' settings change, `Sketch
    /// Decimal Places` otherwise. Nothing changes, and no undo step is
    /// made, when nothing differs; a refused value changes nothing, not
    /// the unit either.
    pub fn set_units_and_sketch_display(
        &mut self,
        length: LengthUnit,
        change: &SketchDisplayChange,
    ) -> Result<Vec<String>, ModelError> {
        for (_, places) in &change.length_decimals {
            check_sketch_length_decimals(*places).map_err(invalid)?;
        }
        if let Some(places) = change.angle_decimals {
            check_sketch_angle_decimals(places).map_err(invalid)?;
        }
        let mut context = self.state.parameters.context();
        let unit_changes = context.default_length_unit != length;
        let mut saved = self.state.sketch_length_decimals.clone();
        for (unit, places) in &change.length_decimals {
            if places_of(&saved, *unit) != *places {
                saved.insert(unit.symbol().to_owned(), *places);
            }
        }
        let decimals_change = saved != self.state.sketch_length_decimals;
        let length_trim = change.length_trim.unwrap_or(self.state.sketch_length_trim);
        let angle_decimals = change
            .angle_decimals
            .unwrap_or(self.state.sketch_angle_decimals);
        let angle_trim = change.angle_trim.unwrap_or(self.state.sketch_angle_trim);
        let length_trim_changes = length_trim != self.state.sketch_length_trim;
        let angle_changes = angle_decimals != self.state.sketch_angle_decimals
            || angle_trim != self.state.sketch_angle_trim;
        if !unit_changes && !decimals_change && !length_trim_changes && !angle_changes {
            return Ok(Vec::new());
        }
        context.default_length_unit = length;
        self.apply_with(|state| {
            let changed = if unit_changes {
                state.parameters.set_context(context)?
            } else {
                Default::default()
            };
            let names = changed
                .iter()
                .map(|id| state.parameters.name(*id))
                .collect::<Vec<_>>();
            state.sketch_length_decimals = saved;
            state.sketch_length_trim = length_trim;
            state.sketch_angle_decimals = angle_decimals;
            state.sketch_angle_trim = angle_trim;
            let label = if unit_changes {
                format!("Change Units to {length}")
            } else if !angle_changes && !length_trim_changes {
                "Sketch Length Decimal Places".to_owned()
            } else if angle_changes && !decimals_change && !length_trim_changes {
                "Sketch Angle Decimal Places".to_owned()
            } else {
                "Sketch Decimal Places".to_owned()
            };
            Ok((label, names, !changed.is_empty()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_checked_and_units_read_by_symbol() {
        assert!(check_sketch_length_decimals(0).is_ok());
        assert!(check_sketch_length_decimals(MAX_SKETCH_LENGTH_DECIMALS).is_ok());
        assert!(check_sketch_length_decimals(MAX_SKETCH_LENGTH_DECIMALS + 1).is_err());
        assert_eq!(sketch_decimals_unit("in"), Some(LengthUnit::Inch));
        assert_eq!(sketch_decimals_unit("ft"), Some(LengthUnit::Foot));
        assert_eq!(sketch_decimals_unit("inch"), None);
        let saved = BTreeMap::from([("in".to_owned(), 6)]);
        assert_eq!(places_of(&saved, LengthUnit::Inch), 6);
        assert_eq!(
            places_of(&saved, LengthUnit::Millimetre),
            DEFAULT_SKETCH_LENGTH_DECIMALS
        );
    }

    #[test]
    fn a_sketch_display_is_read_from_the_files_fields() {
        assert_eq!(
            SketchDisplay::from_json(&Value::Null),
            Ok(SketchDisplay::default())
        );
        assert_eq!(
            SketchDisplay::from_json_text(" "),
            Ok(SketchDisplay::default())
        );
        let display = SketchDisplay::from_json_text(
            r#"{"sketch_length_decimals": {"mm": 2, "in": 4}, "sketch_length_trim": true,
                "sketch_angle_decimals": 2, "sketch_angle_trim": true}"#,
        )
        .unwrap();
        assert_eq!(
            display.length_decimals,
            BTreeMap::from([("in".to_owned(), 4), ("mm".to_owned(), 2)])
        );
        assert!(display.length_trim && display.angle_trim);
        assert_eq!(display.angle_decimals, 2);
        for bad in [
            r#"{"sketch_length_decimals": {"deg": 2}}"#,
            r#"{"sketch_length_decimals": {"mm": 13}}"#,
            r#"{"sketch_angle_decimals": 13}"#,
            r#"{"sketch_angle_decimals": -1}"#,
            r#"{"sketch_length_trim": "yes"}"#,
            r#"{"sketch_colour": 1}"#,
            r#"[]"#,
            r#"{"#,
        ] {
            assert!(SketchDisplay::from_json_text(bad).is_err(), "{bad}");
        }
        assert!(check_sketch_angle_decimals(12).is_ok());
        assert!(check_sketch_angle_decimals(13).is_err());
    }
}
