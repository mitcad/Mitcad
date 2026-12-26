// SPDX-License-Identifier: MIT
//! The `.sldasm` import's logic above the reader (`mitcad-sldprt`) that
//! needs the model but no particular geometry kernel (mitcad#4444): the
//! bridges (`core/ffi-imports/src/sldprt_import.rs`) run it on OCCT, and its unit
//! tests run here (`core.import-sldprt`), which the bridges' crate cannot
//! do (it has no test binary, mitcad#4433).

// An assembly's mates as joints (mitcad#2930).
pub mod mates;
