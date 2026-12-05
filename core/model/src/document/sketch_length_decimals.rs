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

use std::collections::BTreeMap;

use super::{Document, ModelError, invalid};
use crate::expr::LengthUnit;
use crate::kernel::Kernel;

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
        for (_, places) in decimals {
            check_sketch_length_decimals(*places).map_err(invalid)?;
        }
        let mut context = self.state.parameters.context();
        let unit_changes = context.default_length_unit != length;
        let mut saved = self.state.sketch_length_decimals.clone();
        for (unit, places) in decimals {
            if places_of(&saved, *unit) != *places {
                saved.insert(unit.symbol().to_owned(), *places);
            }
        }
        let decimals_change = saved != self.state.sketch_length_decimals;
        if !unit_changes && !decimals_change {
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
            let label = if unit_changes {
                format!("Change Units to {length}")
            } else {
                "Sketch Length Decimal Places".to_owned()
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
}
