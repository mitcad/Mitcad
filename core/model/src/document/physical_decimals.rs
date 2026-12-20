// SPDX-License-Identifier: MIT
//! The design's precision of physical quantities (mitcad#3189): how many
//! decimals masses, areas and volumes are shown with in Physical
//! Properties and in drawings' title blocks, or the automatic texts they
//! had before. Saved with the design (`physical_decimals` in the file), so
//! that everyone who opens it, and its exported drawings, read the same
//! texts. Only the texts change: values, stored properties and every
//! calculation stay as they are.
//!
//! Beside them the design's Thousands separator (mitcad#4791): property
//! values of 1000 and more with their digits grouped by three, and
//! [`DocState::value_text`], which writes every shown property value with
//! its own decimals (a stored number's or quantity's), the design's
//! decimals, a drawing's decimal separator and the grouping.
//!
//! Since mitcad#5675 the design's Decimals are also those of every stored
//! number, length and angle whose own Decimals is Automatic, and of the
//! numbers a stored text's `{param:Name}` references fill in
//! ([`DocState::property_decimals`]); values worked out (a computed length,
//! Thickness) and parameters in drawings' own texts keep their automatic
//! texts.

use super::{DocState, Document, ModelError, invalid};
use crate::drawing::DecimalSeparator;
use crate::kernel::Kernel;
use crate::properties::{
    BaseType, DisplayUnit, MAX_PHYSICAL_DECIMALS, Property, PropertyValue, Source,
    format_value_fixed, shown_decimals, stored_decimals,
};

/// Why a number of decimals cannot be the design's precision, if it
/// cannot.
pub(crate) fn check_physical_decimals(decimals: u8) -> Result<(), String> {
    if decimals > MAX_PHYSICAL_DECIMALS {
        return Err(format!(
            "masses, areas and volumes are shown with 0 to {MAX_PHYSICAL_DECIMALS} decimals, not {decimals}"
        ));
    }
    Ok(())
}

impl<K: Kernel> Document<K> {
    /// The decimals masses, areas and volumes are shown with in Physical
    /// Properties and title blocks; none for the automatic texts.
    pub fn physical_decimals(&self) -> Option<u8> {
        self.state.physical_decimals
    }

    /// Sets the decimals masses, areas and volumes are shown with (0 to
    /// [`MAX_PHYSICAL_DECIMALS`]), or back to the automatic texts with
    /// None; an undo step `Physical Properties Precision` that recomputes
    /// nothing, none when nothing changes.
    pub fn set_physical_decimals(&mut self, decimals: Option<u8>) -> Result<(), ModelError> {
        if let Some(decimals) = decimals {
            check_physical_decimals(decimals).map_err(invalid)?;
        }
        if self.state.physical_decimals == decimals {
            return Ok(());
        }
        self.apply_with(|state| {
            state.physical_decimals = decimals;
            Ok(("Physical Properties Precision".to_owned(), (), false))
        })
    }

    /// Whether property values of 1000 and more group their digits by
    /// three (mitcad#4791).
    pub fn thousands_separator(&self) -> bool {
        self.state.thousands_separator
    }

    /// Turns the grouping of property values' digits on or off
    /// (mitcad#4791): an undo step `Thousands Separator` that recomputes
    /// nothing, none when nothing changes.
    pub fn set_thousands_separator(&mut self, on: bool) -> Result<(), ModelError> {
        if self.state.thousands_separator == on {
            return Ok(());
        }
        self.apply_with(|state| {
            state.thousands_separator = on;
            Ok(("Thousands Separator".to_owned(), (), false))
        })
    }
}

/// How a property value's number is written where it is shown
/// (mitcad#4791): with a drawing's decimal separator, and with its digits
/// grouped by three when the design's Thousands separator is on. A value
/// being edited and a CSV export take it [`ValueStyle::PLAIN`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ValueStyle {
    pub separator: DecimalSeparator,
    /// Grouped when the design asks for it; never when false.
    pub grouped: bool,
}

impl ValueStyle {
    /// As Property Sets and the bills of materials show it.
    pub const SHOWN: Self = Self {
        separator: DecimalSeparator::Point,
        grouped: true,
    };
    /// As it is typed and exported: never grouped.
    pub const PLAIN: Self = Self {
        separator: DecimalSeparator::Point,
        grouped: false,
    };

    /// As a drawing with `separator` shows it.
    pub fn shown(separator: DecimalSeparator) -> Self {
        Self {
            separator,
            grouped: true,
        }
    }
}

impl DocState {
    /// The decimals a property of type `base` is shown with (mitcad#5675):
    /// a stored one's own, else the design's Decimals ([`stored_decimals`]:
    /// a number, a length or an angle on Automatic follows them as a
    /// mass, an area or a volume does; a text's are those of the numbers
    /// its parameter references fill in); a value worked out (a computed
    /// length, Thickness) none of its own, as before.
    pub(crate) fn property_decimals(&self, base: BaseType, property: &Property) -> Option<u8> {
        if property.source == Source::Computed {
            property.decimals
        } else {
            stored_decimals(base, property.decimals, self.physical_decimals)
        }
    }

    /// A property value's text as the design shows it (mitcad#4791): its
    /// own decimals over the design's decimals of physical quantities
    /// ([`shown_decimals`]), a number written with `style`'s decimal
    /// separator and its digits grouped by three when the style and the
    /// design's Thousands separator say so; a text, a whole number and a
    /// yes/no as [`format_value_fixed`] writes them.
    pub(crate) fn value_text(
        &self,
        base: BaseType,
        value: &PropertyValue,
        own_decimals: Option<u8>,
        unit: Option<DisplayUnit>,
        label: Option<&str>,
        style: ValueStyle,
    ) -> String {
        let decimals = shown_decimals(base, own_decimals, self.physical_decimals);
        let text = format_value_fixed(base, value, unit, label, decimals);
        match value {
            PropertyValue::Number(_) => {
                let text = style.separator.write(&text);
                if style.grouped && self.thousands_separator {
                    style.separator.group(&text)
                } else {
                    text
                }
            }
            _ => text,
        }
    }
}
