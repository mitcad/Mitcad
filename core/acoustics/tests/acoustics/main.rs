// SPDX-License-Identifier: MIT
//! The acoustics against exact cases and the papers' formulas
//! (mitcad#7998). Every number wanted comes from a formula or a source
//! named beside it. The long cases run with `MITCAD_ACOUSTICS_LONG` set.

// The formulas index their arrays as they are written.
#![allow(clippy::needless_range_loop)]

mod boxes;
mod cavity;
mod crossover;
mod drivers;
mod files;
mod gpu_backend;
mod long;
mod meshes;
mod radiation;
mod sphere;
mod views;
