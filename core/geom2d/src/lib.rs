// SPDX-License-Identifier: MIT
//! Plain 2D geometry of MitCad (mitcad#4730): parametric curves with
//! evaluation, closest points, bounds and pieces ([`geometry`]), their
//! intersections ([`intersect`]), conics ([`conic`]), where two lines or
//! arcs extended meet ([`meet`]), offsets of chains of curves
//! ([`offset`]) and the circle that rounds a corner ([`fillet`]).
//!
//! The sketch (`mitcad-sketch`) builds on it, and so does the coming 2D
//! drafting of the Drawing workspace. Nothing here knows sketch ids,
//! constraints or the solver: the functions take curves and numbers and
//! give curves, points and parameters back (see `README.md`).

pub mod conic;
pub mod fillet;
pub mod geometry;
pub mod intersect;
pub mod meet;
pub mod offset;

// Derived offsets whose outer corners stay round where the offsets do not
// cross (mitcad#4016).
#[cfg(test)]
mod offset_sharp_round_4016_tests;
// The offset of a curve an offset made, with and without corners
// (mitcad#6368).
#[cfg(test)]
mod offset_of_offset_6368_tests;

// Polylines of lines and arcs by bulges with widths: pieces, offsets,
// fillets and chamfers at vertices, ends moved (mitcad#4742).
pub mod bulge;

// Polygons cut into triangles, in the plane and in space (mitcad#6466).
pub mod triangulate;
// The same for a region with many holes, by a grid (mitcad#6759).
pub mod region_triangles;

// The cubic B-spline helpers of the least-squares fits, from the sketch
// (mitcad#2232, mitcad#6408).
pub mod bspline;

/// A refusal in words, with the detail for agents and the log (the
/// model's feature error text, as the sketch's refusals are).
#[doc(hidden)]
pub fn said(said: impl Into<String>, named: impl Into<String>) -> String {
    mitcad_model_base::notice::FeatureError::new(said)
        .with_detail(named)
        .text()
}
