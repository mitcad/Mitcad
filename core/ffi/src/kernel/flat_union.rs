// SPDX-License-Identifier: MIT
//! Flat layers united in their plane (mitcad#5994;
//! `geometry/include/mitcad/geometry/flat_union.hpp`): a circuit board's
//! copper and silkscreen, straight prisms between two planes, united as
//! one union of their caps in the plane and one sweep
//! (`Kernel::unite_flat_layer`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/flat_union.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;
        type ShapeList = crate::kernel::shape::ffi::ShapeList;

        /// The union of the shapes, each a straight prism between z = `z0`
        /// and z = `z1`, made in the plane; an error when one is not such
        /// a prism or the union in the plane fails.
        fn unite_flat_layer(shapes: &ShapeList, z0: f64, z1: f64) -> Result<SharedPtr<Shape>>;
    }
}
