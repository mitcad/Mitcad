// SPDX-License-Identifier: MIT
//! 100 % sparse infill and the patterns that print it (mitcad#7719). At
//! that density the infill is solid, and a slicer lays it only in a pattern
//! that it can also lay a top surface in. The one place of the rule: the
//! model's warnings read it here, and the application through `print_keys`.
//!
//! Read as interface facts from the slicers' option definitions and checks
//! (`src/libslic3r/PrintConfig.cpp`, `src/slic3r/GUI/ConfigManipulation.cpp`):
//! PrusaSlicer (`validate`), Bambu Studio and QIDI Studio (`validate_cli`)
//! refuse a sparse infill pattern at 100 % that is none of their top surface
//! patterns, and their windows ask to change it to rectilinear. OrcaSlicer
//! has the same patterns among its top surface's, but no such check; it is
//! held to the rule as the rest of the family, whose project file it shares.
//! UltiMaker Cura's definitions have no such limit.

use super::{Dialect, Value};

/// The key of the sparse infill's density.
pub const DENSITY: &str = "fill_density";
/// The key of its pattern.
pub const PATTERN: &str = "fill_pattern";
/// The pattern that stands in for one that does not work, as the slicers'
/// own windows choose it.
pub const STAND_IN: &str = "rectilinear";
/// The patterns of [`PATTERN`] that every slicer held to the rule has among
/// its top surface's.
pub const PATTERNS: [&str; 6] = [
    "rectilinear",
    "alignedrectilinear",
    "concentric",
    "hilbertcurve",
    "archimedeanchords",
    "octagramspiral",
];

/// Whether a density (percent) is 100 %, as near as the slicers compare it.
pub fn is_full(density: f64) -> bool {
    (density - 100.0).abs() < 1e-4
}

/// Whether a value of [`DENSITY`] is 100 %.
pub fn is_full_value(density: &Value) -> bool {
    match density {
        Value::Number(x) | Value::Percent(x) => is_full(*x),
        Value::Integer(i) => *i == 100,
        _ => false,
    }
}

/// Whether a pattern prints at 100 %.
pub fn works(pattern: &str) -> bool {
    PATTERNS.contains(&pattern)
}

/// Whether a slicer is held to the rule.
pub fn limits(dialect: Dialect) -> bool {
    dialect != Dialect::Cura
}
