// SPDX-License-Identifier: MIT
//! BUILD's planning without a document: the tests of single functions of
//! `core/model-build`, a file for each of its modules. That crate has no
//! test binary of its own (mitcad#831), so a test written there never runs;
//! what is private to it comes from `mitcad_model_build::internal`.

mod frame_plate;
mod mount_face;
mod part_swap;
mod piping;
mod piping_choice;
mod piping_set;
mod touching;
mod wood_list;
