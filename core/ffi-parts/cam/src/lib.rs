// SPDX-License-Identifier: MIT
//! CAM (W-156): setups, operations, machines and nests, their queries and
//! commands compiled for the OCCT kernel.

use mitcad_ffi_kernel::kernel::OcctKernel;
use mitcad_model_api::parts::{Answers, Families};

/// What answers the queries of this part.
pub fn answers() -> Answers<OcctKernel> {
    Answers::cam()
}

/// The families of commands of this part.
pub fn families() -> Families<OcctKernel> {
    Families::cam()
}
