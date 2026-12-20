// SPDX-License-Identifier: MIT
//! DXF reader and writer for Mitcad's 2D sketches.
//!
//! Open source OCCT has no DXF support, so sketch import and export go
//! through this crate. It reads ASCII DXF files from R12 to R2018 and writes
//! R12 or R2000 files. Geometry is converted to neutral 2D entity types
//! ([`Geometry`]) that the sketch model maps to its own entities:
//!
//! - lines, circular arcs, circles, elliptical arcs and ellipses, NURBS
//!   splines (control points, knots, weights or fit points), points and text;
//! - polylines (`LWPOLYLINE`, `POLYLINE`) are split into lines and arcs, a
//!   bulge giving an arc;
//! - block references (`INSERT`, also arrays) are expanded with their
//!   transforms, so a non-uniformly scaled circle becomes an ellipse; an
//!   array reads at most [`MAX_ARRAY_CELLS`] cells, and a read places at
//!   most [`READ_BUDGET`] entities and references in all, with a warning
//!   for what is left out;
//! - entities whose object coordinate system is not the XY plane are
//!   projected onto it.
//!
//! Coordinates stay in drawing units ([`Drawing::units`], from `$INSUNITS`);
//! [`Drawing::to_millimeters`] converts them. Angles are radians,
//! counter-clockwise. Layers are kept as metadata.
//!
//! The R2000 files carry what strict readers expect besides the geometry
//! (mitcad#2315): the dimension style table's group 71, a plot style (390)
//! on each layer with the `ACAD_PLOTSTYLENAME` dictionary and its classes,
//! the text style of the standard dimension style, arc angles in
//! [0, 360). [`check_r2000`] holds written text to the DXF reference's
//! group order and references, independently of the reader and writer.
//!
//! Written texts are in the style `Standard` (font `txt`); a text with
//! Hangul, kana or other full-width characters is in a style with a
//! TrueType font of its script ([`TextStyle`], mitcad#4020); a bold or an
//! italic Latin text ([`TextFace`], mitcad#5247) in a style with Arial's
//! TrueType face of it.
//!
//! ```
//! let text = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n10\n21\n5\n0\nENDSEC\n0\nEOF\n";
//! let drawing = mitcad_dxf::read_str(text).unwrap();
//! assert_eq!(drawing.entities.len(), 1);
//! let out = mitcad_dxf::write_string(&drawing, &mitcad_dxf::WriteOptions::default()).unwrap();
//! assert!(out.contains("AC1015"));
//! ```

mod error;
mod fonts;
mod math;
mod reader;
mod testing;
mod text;
mod types;
mod units;
mod writer;

pub use error::Error;
pub use fonts::TextStyle;
pub use math::{Affine, bulge_arc};
pub use reader::{MAX_ARRAY_CELLS, READ_BUDGET, read, read_file, read_str, read_within};
// The groups of a file, for the drafting reader (mitcad#4736).
pub use reader::{Pair, Record, Section, records, sections, tokenize};
pub use testing::check_r2000;
pub use text::unicode_escapes;
pub use types::{Drawing, Entity, Geometry, Layer, Linetype, Point2, Spline, Text, TextFace};
pub use units::Units;
pub use writer::{DxfVersion, WriteOptions, write_file, write_string};
