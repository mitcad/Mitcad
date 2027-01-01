// SPDX-License-Identifier: MIT
//! The parts that share out the application's model and its JSON api, put
//! together (W-156; `docs/architecture.md`, "The bridges' crates").
//!
//! Each part is a crate in a folder here that compiles its share for
//! the OCCT kernel. They stand side by
//! side: none depends on another, and what one needs of another it calls
//! through the tables that this crate keeps. A crate that calls the model for
//! that kernel has to link this one (`use mitcad_ffi_parts as _;`).

use mitcad_model::instances::keep;
use mitcad_model_api::parts::{CommandTable, QueryTable};

use mitcad_ffi_part_assembly as assembly;
use mitcad_ffi_part_cam as cam;
use mitcad_ffi_part_drawing as drawing;
use mitcad_ffi_part_model as model;
use mitcad_ffi_part_queries as queries;
use mitcad_ffi_part_simulation as simulation;

/// Keeps the tables of the parts. The kernel, which is below them, calls it
/// by this name when a table is first asked for
/// (`OcctKernel::keep_instances`).
#[unsafe(no_mangle)]
pub fn mitcad_ffi_keep_instances() {
    keep(mitcad_ffi_engine::table());
    keep(QueryTable::new(
        queries::entry(),
        assembly::answers(),
        cam::answers(),
        drawing::answers(),
        simulation::answers(),
    ));
    keep(CommandTable::new(
        model::entry(),
        [
            model::families(),
            assembly::families(),
            cam::families(),
            drawing::families(),
            simulation::families(),
        ],
    ));
}
