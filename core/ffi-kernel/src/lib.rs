// SPDX-License-Identifier: MIT
//! The geometry kernel of the application: the model's
//! [`mitcad_model::Kernel`] on OCCT ([`kernel::OcctKernel`]) with its C++
//! bridges, and the two bridges the imports need beside it (the bodies of
//! .f3d files, the process's memory). The lowest of the crates that the
//! C++ bridges are split into (mitcad#6633; `docs/architecture.md`, "The
//! bridges' crates"): nothing here knows the model's JSON api.
//!
//! The bridges' generated headers keep their paths under `mitcad_bridge/`
//! (`core/CMakeLists.txt`).

pub mod kernel;

pub mod brep_import;
// The progress of a body's build, which the imports' watchdogs follow.
pub mod build_progress;
// The process's memory against its limits, for the import (mitcad#80).
pub mod memory;
// What the memory guards of commands and imports read (mitcad#1480).
pub mod guard_reading;
