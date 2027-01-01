// SPDX-License-Identifier: MIT
//! Airfoil sections (mitcad#6183): one parametric definition and one
//! evaluator for the sketch's airfoil and the wing's root and tip. Pure
//! geometry and parameters: no kernel, no sketch entities.
//! `docs/airfoils.md` describes the model for its users in the code.
//!
//! - [`AirfoilDef`]: the profile ([`AirfoilProfile`]: the values of a NACA
//!   family), the [`TrailingEdge`] and the [`Placement`], generic over how
//!   a value refers to its parameter; [`AirfoilDef::resolve`] turns a
//!   command's inputs into parameters. A wing composes its own definition
//!   from the profile and the trailing edge.
//! - [`apply_preset`]: a designation (`2412`) set into a profile's literal
//!   inputs, formulas protected.
//! - [`AirfoilFamily`], [`change_family`]: the families a tool offers, and
//!   a profile made one of another family (mitcad#6187).
//! - [`FileSection`]: a Selig or Lednicer file's section kept in the design
//!   (mitcad#6186), a profile without values.
//! - [`AirfoilSection`]: the placed curves (upper, lower, closing segment)
//!   with names that stay ([`AirfoilEdge`]); [`UnitSection`]: the same on a
//!   chord of length 1, several on one knot vector for a loft.
//! - [`Surfaces`], [`ThicknessOnMeanLine`]: what another family or a stored
//!   section implements, in a file of its own.
//!
//! Insert Points (`crate::point_file`, mitcad#2232) is separate: it draws
//! an airfoil file once and keeps no definition; [`FileSection`] reads the
//! same files with the same reader.

mod conformal;
mod definition;
mod designation;
#[cfg(test)]
mod families_tests;
mod family;
mod file_fit;
mod file_section;
#[cfg(test)]
mod file_section_tests;
mod five_digit;
mod four_digit;
mod four_digit_modified;
mod plate;
mod preset;
mod section;
mod six_a_series;
mod six_series;
/// The splines sections are fitted with, for others that fit curves.
pub mod spline;
mod surfaces;
#[cfg(test)]
mod tests;

pub use definition::{AirfoilDef, AirfoilProfile, Placement, ResolvedAirfoil, TrailingEdge};
pub use family::AirfoilFamily;
pub use file_section::{FileReading, FileSection};
pub use five_digit::NacaFiveDigit;
pub use four_digit::NacaFourDigit;
pub use four_digit_modified::NacaFourDigitModified;
pub use plate::{CurvedPlate, Held, MOST_PLATE_THICKNESS};
pub use preset::{
    AppliedPreset, DroppedFormula, Formulas, KeptFormula, apply_preset, change_family,
    dropped_formulas, formulas_of,
};
pub use section::{
    AirfoilEdge, AirfoilSection, BASE_SPANS, FIT_TOLERANCE, MAX_CONTROL, MIN_TRAILING_EDGE,
    UnitSection,
};
pub use six_a_series::{NacaSixASeries, SixASeries};
pub use six_series::{NacaSixSeries, SixSeries};
pub use spline::{clamped_knots, interpolate};
pub use surfaces::{Offsets, Side, SurfacePoint, Surfaces, ThicknessOnMeanLine, UnitTrailingEdge};
