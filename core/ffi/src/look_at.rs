// SPDX-License-Identifier: MIT
//! Look At on a plane or a planar face (mitcad#6565): Create Sketch's
//! upright rule (`mitcad_sketch::def::upright_view`) for the application,
//! which places the plane itself (`MainWindow::lookAt`).

use mitcad_model::features::sketch::{self, SketchPlane};

use crate::ffi::UprightView;

pub(crate) fn upright_view(plane: &str, x: f64, y: f64, z: f64) -> UprightView {
    let side = match plane {
        "xz" => SketchPlane::Xz.design_side(),
        _ => None,
    };
    let view = sketch::upright_view([x, y, z], side);
    UprightView {
        normal: view.normal,
        up: view.up,
    }
}
