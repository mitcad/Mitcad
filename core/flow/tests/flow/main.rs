// SPDX-License-Identifier: MIT
//! The airflow solver against exact solutions and published cases
//! (mitcad#6076). The long ones run only with `MITCAD_FLOW_BENCHMARKS` set
//! (`benchmarks.rs`); the crate's README lists them all.

mod benchmarks;
mod cancel;
mod cavity;
mod coarse;
mod common;
mod cooling;
mod cylinder;
mod exact;
mod forces;
mod gpu_backend;
mod heat;
mod heat_benchmarks;
mod pictures;
mod refusals;
mod sphere;
