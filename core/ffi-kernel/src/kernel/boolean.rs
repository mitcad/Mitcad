// SPDX-License-Identifier: MIT
//! Join, Cut and Intersect with participant bodies
//! (`geometry/include/mitcad/geometry/boolean.hpp`), and how the kernel's
//! booleans run so that a Cancel ends them (mitcad#6181).

use cxx::{SharedPtr, UniquePtr};
use mitcad_model::{BooleanOutput, BooleanPiece, KernelError};

use super::shape::ffi::{Shape, ShapeList, new_shape_list};
use super::{abandon, failed, occt};

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/boolean.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;
        type ShapeList = crate::kernel::shape::ffi::ShapeList;

        /// The pieces of a boolean and the targets they come from.
        type BooleanResult;

        fn boolean_join(targets: &ShapeList, tool: &Shape) -> Result<UniquePtr<BooleanResult>>;
        fn boolean_cut(targets: &ShapeList, tool: &Shape) -> Result<UniquePtr<BooleanResult>>;
        fn boolean_intersect(targets: &ShapeList, tool: &Shape)
        -> Result<UniquePtr<BooleanResult>>;

        /// `before` minus `after` where they differ by more than `slack`
        /// (`geometry/include/mitcad/geometry/removed.hpp`).
        fn removed_material(
            before: &Shape,
            after: &Shape,
            slack: f64,
        ) -> Result<UniquePtr<BooleanResult>>;

        /// The join of `body` with a near copy of it where they differ by
        /// more than `slack`; the body not touched when `copy` is not a
        /// near copy (`geometry/include/mitcad/geometry/removed.hpp`,
        /// mitcad#88).
        fn join_near_copy(
            body: &Shape,
            copy: &Shape,
            slack: f64,
        ) -> Result<UniquePtr<BooleanResult>>;

        /// A join where a tool that touches no target still joins those
        /// within `tolerance` mm, and an invalid result is retried with a
        /// fuzzy value up to it (`geometry::boolean`'s `within`, mitcad#298).
        fn boolean_join_within(
            targets: &ShapeList,
            tool: &Shape,
            tolerance: f64,
        ) -> Result<UniquePtr<BooleanResult>>;

        /// A cut whose failures are retried with a fuzzy value up to
        /// `tolerance` mm (`geometry::boolean`'s `within`, mitcad#235).
        fn boolean_cut_within(
            targets: &ShapeList,
            tool: &Shape,
            tolerance: f64,
        ) -> Result<UniquePtr<BooleanResult>>;

        /// The shape on surfaces and curves of its own, exact copies, its
        /// names kept (`geometry::own_surfaces`, mitcad#7449).
        fn own_surfaces(shape: &Shape) -> Result<SharedPtr<Shape>>;

        fn piece_count(self: &BooleanResult) -> usize;
        fn piece(self: &BooleanResult, index: usize) -> SharedPtr<Shape>;
        fn piece_sources(self: &BooleanResult, index: usize) -> Vec<usize>;
        fn touched(self: &BooleanResult, target: usize) -> bool;
    }
}

/// Runs `call`, a boolean of `targets` with `tool`, so that a Cancel ends it
/// whatever step the geometry kernel is in ([`abandon::abandonable_boolean`]):
/// under a monitor on a thread of its own, to which the shapes go as shapes
/// (a list of the bridge does not go between threads).
pub(super) fn with_tool<T: Send + 'static>(
    targets: &[&SharedPtr<Shape>],
    tool: &SharedPtr<Shape>,
    call: impl FnOnce(&ShapeList, &Shape) -> Result<T, KernelError> + Send + 'static,
) -> Result<T, KernelError> {
    occt(tool)?;
    let tool = tool.clone();
    of_list(targets, move |list| call(list, occt(&tool)?))
}

/// [`with_tool`] for a boolean of a list of shapes (a union).
pub(super) fn of_list<T: Send + 'static>(
    shapes: &[&SharedPtr<Shape>],
    call: impl FnOnce(&ShapeList) -> Result<T, KernelError> + Send + 'static,
) -> Result<T, KernelError> {
    let mut owned: Vec<SharedPtr<Shape>> = Vec::with_capacity(shapes.len());
    for shape in shapes {
        occt(shape)?;
        owned.push((*shape).clone());
    }
    abandon::abandonable_boolean(move || {
        let mut list = new_shape_list();
        for shape in owned {
            list.pin_mut().push(shape);
        }
        call(&list)
    })
}

/// [`with_tool`] with the bridge's result of `targets.len()` targets in the
/// model's form.
pub(super) fn output(
    targets: &[&SharedPtr<Shape>],
    tool: &SharedPtr<Shape>,
    call: impl FnOnce(&ShapeList, &Shape) -> Result<UniquePtr<ffi::BooleanResult>, cxx::Exception>
    + Send
    + 'static,
) -> Result<BooleanOutput<SharedPtr<Shape>>, KernelError> {
    let count = targets.len();
    with_tool(targets, tool, move |list, tool| {
        let result = call(list, tool).map_err(failed)?;
        Ok(BooleanOutput {
            pieces: pieces(&result),
            touched: (0..count).map(|i| result.touched(i)).collect(),
        })
    })
}

/// The pieces of the bridge's result, each with the targets it comes from.
pub(super) fn pieces(result: &ffi::BooleanResult) -> Vec<BooleanPiece<SharedPtr<Shape>>> {
    (0..result.piece_count())
        .map(|i| BooleanPiece {
            shape: result.piece(i),
            sources: result.piece_sources(i),
        })
        .collect()
}
