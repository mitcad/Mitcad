// SPDX-License-Identifier: MIT
//! Reader for XT data (neutral binary), the boundary representation the
//! `.sldprt` and `.sldasm` files embed (mitcad#2929), and its conversion
//! to the neutral B-rep model the import builds with OCCT.
//!
//! - [`schema`]: field types and the base schema (`SCH_13006`) the files'
//!   embedded schemas are given against.
//! - [`read`]: the header, the schema differences, the nodes; fields by
//!   name ([`read::NodeRef`]).
//! - [`geom`]: NURBS data and the evaluation of curves and surfaces in the
//!   file's parameters.
//! - [`convert`]: bodies to `mitcad_asm::brep::Body` (mm) with their
//!   colours.
//! - [`write`] and [`testdata`]: a writer and small bodies, for tests.
//! - [`profile`]: where a read spends its time by the reader's steps, for
//!   the tests of the reading time.
//!
//! The format knowledge comes from the published XT format reference
//! (its field tables and the layout of neutral binary files) and was
//! checked against a corpus: every partition of it reads to its
//! terminator (`core/xt/README.md`).

pub mod assembly;
pub mod convert;
mod exact;
pub mod geom;
pub mod profile;
pub mod read;
pub mod schema;
pub mod testdata;
pub mod write;

pub use convert::{BodyKind, Options, XtBody, bodies, body};
pub use read::{Header, TransmitKind, XtError, XtFile};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod file_tests;
