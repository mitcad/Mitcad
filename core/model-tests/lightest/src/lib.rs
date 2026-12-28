// SPDX-License-Identifier: MIT
//! The search for the lightest shape and the lightest print (mitcad#6645)
//! against closed solutions: a pulled bar's F·L/σ, a wall bracket's
//! 2·F·L/σ and a displacement's F·L²/(E·δ), shapes whose body has the wanted
//! safety factor, what is said when nothing holds, the voxels' stress of a
//! bent bar, and prints lighter than the lightest uniform infill.
//!
//! A test crate of its own above the model, whose solve makes the shape a
//! body, meshes and analyses it: the solver's own tests (`core/fea`) need no
//! model (core/model-tests/README.md).
#![cfg(test)]

mod mesh;
mod prints;
mod shapes;
mod stress;
