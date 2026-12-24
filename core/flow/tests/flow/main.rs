// SPDX-License-Identifier: MIT
//! The airflow solver against exact solutions and published cases
//! (mitcad#6076). The long ones run only with `MITCAD_FLOW_BENCHMARKS` set
//! (`benchmarks.rs`); the crate's README lists them all.

mod benchmarks;
mod cavity;
mod coarse;
mod common;
mod cylinder;
mod exact;
mod gpu_backend;
mod pictures;
mod refusals;
mod sphere;
