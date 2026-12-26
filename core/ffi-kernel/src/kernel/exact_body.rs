// SPDX-License-Identifier: MIT
//! Solids given face by face with the edges their faces share (mitcad#6787):
//! a board folded along a curved line (`core/cpp/bridge/exact_body.cpp`,
//! `geometry/src/exact_body.cpp`).
//!
//! Curves and surfaces cross as their kind and one list of numbers each, in
//! the order [`curve`] and [`surface`] write them and the bridge's C++ half
//! reads them.

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// Kind 0 a line (origin, direction), 1 a circle (centre, normal, x
    /// axis, radius), 2 cubic pieces (per point: its parameter, the point,
    /// its tangent).
    struct ExactEdgeData {
        kind: u8,
        numbers: Vec<f64>,
        first: f64,
        last: f64,
        from: u32,
        to: u32,
    }

    /// An edge of a face's loop `boundary`; `numbers` its curve on the face:
    /// none on a plane; kind 0 a straight one (per end: the edge's
    /// parameter, the point), 1 cubic pieces (per point: the parameter, the
    /// point, its tangent).
    struct ExactUseData {
        boundary: u32,
        edge: u32,
        reversed: bool,
        kind: u8,
        numbers: Vec<f64>,
    }

    /// Kind 0 a plane (origin, normal, x axis), 1 a cylinder (origin, axis,
    /// x axis, radius), 2 a cone (the same and its half angle), 3 a ruled
    /// surface (first and last v, then per station: the parameter, the first
    /// rail's point and tangent, the second's).
    struct ExactFaceData {
        name: String,
        kind: u8,
        numbers: Vec<f64>,
        reversed: bool,
        uses: Vec<ExactUseData>,
    }

    unsafe extern "C++" {
        include!("bridge/exact_body.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// `vertices` as x, y, z after one another.
        fn exact_body(
            vertices: &[f64],
            edges: &[ExactEdgeData],
            faces: &[ExactFaceData],
            tolerance: f64,
        ) -> Result<SharedPtr<Shape>>;
    }
}

use cxx::SharedPtr;
use mitcad_model::exact_body::{
    ExactBodySpec, ExactCurve, ExactCurve2, ExactEdge, ExactSurface, ExactUse,
};
use mitcad_model::kernel::KernelError;

type Shape = crate::kernel::shape::ffi::Shape;

fn index(at: usize) -> Result<u32, KernelError> {
    u32::try_from(at).map_err(|_| KernelError::failed("exact body: too many pieces"))
}

fn curve(c: &ExactCurve) -> (u8, Vec<f64>) {
    match c {
        ExactCurve::Line { origin, direction } => (0, [*origin, *direction].concat()),
        ExactCurve::Circle {
            centre,
            normal,
            x_axis,
            radius,
        } => {
            let mut numbers = [*centre, *normal, *x_axis].concat();
            numbers.push(*radius);
            (1, numbers)
        }
        ExactCurve::Cubic {
            params,
            points,
            tangents,
        } => {
            let mut numbers = Vec::with_capacity(7 * params.len());
            for ((t, p), d) in params.iter().zip(points).zip(tangents) {
                numbers.push(*t);
                numbers.extend(p);
                numbers.extend(d);
            }
            (2, numbers)
        }
    }
}

fn surface(s: &ExactSurface) -> (u8, Vec<f64>) {
    match s {
        ExactSurface::Plane {
            origin,
            x_axis,
            y_axis,
        } => {
            let (x, y) = (x_axis, y_axis);
            let normal = [
                x[1] * y[2] - x[2] * y[1],
                x[2] * y[0] - x[0] * y[2],
                x[0] * y[1] - x[1] * y[0],
            ];
            (0, [*origin, normal, *x_axis].concat())
        }
        ExactSurface::Cylinder {
            origin,
            axis,
            x_axis,
            radius,
        } => {
            let mut numbers = [*origin, *axis, *x_axis].concat();
            numbers.push(*radius);
            (1, numbers)
        }
        ExactSurface::Cone {
            origin,
            axis,
            x_axis,
            radius,
            half_angle,
        } => {
            let mut numbers = [*origin, *axis, *x_axis].concat();
            numbers.extend([*radius, *half_angle]);
            (2, numbers)
        }
        ExactSurface::Ruled {
            params,
            points,
            tangents,
            first,
            last,
        } => {
            let mut numbers = vec![*first, *last];
            for (i, t) in params.iter().enumerate() {
                numbers.push(*t);
                for rail in 0..2 {
                    numbers.extend(points[rail][i]);
                    numbers.extend(tangents[rail][i]);
                }
            }
            (3, numbers)
        }
    }
}

fn used(
    u: &ExactUse,
    boundary: usize,
    edges: &[ExactEdge],
) -> Result<ffi::ExactUseData, KernelError> {
    let edge = edges
        .get(u.edge)
        .ok_or_else(|| KernelError::failed("exact body: a face names an edge that is not there"))?;
    let (kind, numbers) = match &u.curve {
        None => (0, Vec::new()),
        Some(ExactCurve2::Line { start, end }) => (
            0,
            vec![edge.first, start[0], start[1], edge.last, end[0], end[1]],
        ),
        Some(ExactCurve2::Cubic {
            params,
            points,
            tangents,
        }) => {
            let mut numbers = Vec::with_capacity(5 * params.len());
            for ((t, p), d) in params.iter().zip(points).zip(tangents) {
                numbers.push(*t);
                numbers.extend(p);
                numbers.extend(d);
            }
            (1, numbers)
        }
    };
    Ok(ffi::ExactUseData {
        boundary: index(boundary)?,
        edge: index(u.edge)?,
        reversed: u.reversed,
        kind,
        numbers,
    })
}

pub fn body(spec: &ExactBodySpec) -> Result<SharedPtr<Shape>, KernelError> {
    let vertices: Vec<f64> = spec.vertices.iter().flatten().copied().collect();
    let edges = spec
        .edges
        .iter()
        .map(|e| {
            let (kind, numbers) = curve(&e.curve);
            Ok(ffi::ExactEdgeData {
                kind,
                numbers,
                first: e.first,
                last: e.last,
                from: index(e.vertices[0])?,
                to: index(e.vertices[1])?,
            })
        })
        .collect::<Result<Vec<_>, KernelError>>()?;
    let faces = spec
        .faces
        .iter()
        .map(|f| {
            let (kind, numbers) = surface(&f.surface);
            let mut uses = Vec::new();
            for (boundary, l) in f.loops.iter().enumerate() {
                for u in l {
                    uses.push(used(u, boundary, &spec.edges)?);
                }
            }
            Ok(ffi::ExactFaceData {
                name: f.name.to_string(),
                kind,
                numbers,
                reversed: f.reversed,
                uses,
            })
        })
        .collect::<Result<Vec<_>, KernelError>>()?;
    ffi::exact_body(&vertices, &edges, &faces, spec.tolerance).map_err(super::failed)
}
