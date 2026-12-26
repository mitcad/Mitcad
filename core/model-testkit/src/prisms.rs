// SPDX-License-Identifier: MIT
//! The geometry of extruded rectangles and circles
//! ([`MockKernel::prism_geometry`], mitcad#6630): what the construction
//! tests check planes, axes and points against.
//!
//! With the setting, a shape keeps the extrusions it is made of
//! ([`MockShape::prisms`]), and its faces, edges and vertices have the
//! places those give them (as they were before booleans changed them). An
//! option of the mock kernel and not a kernel of the tests' own: the model
//! and its api are generic over the kernel, so a second kernel type
//! compiles them once more.

use std::sync::Arc;

use mitcad_model_base::analysis::PhysicalProperties;
use mitcad_model_base::datum::{
    CurveGeometry, PathParameter, PathPoint, SurfaceGeometry, SurfacePoint,
};
use mitcad_model_base::ids::FeatureUid;
use mitcad_model_base::kernel::{BooleanOutput, ExtrudeSpec, Kernel, KernelError};
use mitcad_model_base::profile::{ProfileRegion, SegmentGeometry, SketchFrame};
use mitcad_model_base::topo::{EdgeName, FaceName, RoleKey, SegmentKey, VertexName};
use mitcad_model_base::transform::Transform;
use mitcad_vec3::{Vec3, add, cross, dot, norm, scale, sub, unit};

use crate::{MockKernel, MockShape};

/// The operations a mock kernel with [`MockKernel::prism_geometry`] has,
/// besides those every kernel has.
pub(crate) const OPERATIONS: &[&str] = &[
    "body_kind",
    "bounding_box",
    "count_faces",
    "edge_geometry",
    "face_geometry",
    "face_point_normal",
    "path_point",
    "physical_properties",
    "transform_shape",
    "triangle_mesh",
    "vertex_point",
    "write_file",
];

/// How [`MockKernel::prism_geometry`] reads the sides of extruded circles;
/// by default as the cylinders they are.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PrismGeometry {
    /// As cones of this half-angle (radians), their radius the circle's at
    /// the middle of the extrusion: for the tangent planes of cones
    /// (mitcad#1779).
    pub cone: Option<f64>,
    /// As spheres of the circle's radius about the middle of the
    /// extrusion: for planes perpendicular to a sphere at a point
    /// (mitcad#2111).
    pub sphere: bool,
}

/// An extrusion as the kernel received it ([`MockShape::prisms`]).
#[derive(Debug, PartialEq)]
pub struct Prism {
    feature: FeatureUid,
    frame: SketchFrame,
    regions: Vec<ProfileRegion>,
    direction: Vec3,
    start: f64,
    end: f64,
}

impl Prism {
    fn at(&self, uv: [f64; 2], offset: f64) -> Vec3 {
        add(self.frame.point(uv), scale(self.direction, offset))
    }

    fn segment(&self, key: &SegmentKey) -> Option<&SegmentGeometry> {
        self.regions
            .iter()
            .flat_map(|r| &r.loops)
            .flat_map(|l| &l.segments)
            .find(|s| &s.key == key)
            .map(|s| &s.geometry)
    }

    /// The offset of a cap face.
    fn cap(&self, face: &FaceName) -> Option<f64> {
        match face.role.as_str() {
            "start" => Some(self.start),
            "end" => Some(self.end),
            _ => None,
        }
    }

    fn side(&self, face: &FaceName) -> Option<&SegmentGeometry> {
        match (&face.role[..], &face.key) {
            ("side", Some(RoleKey::Segment(key))) => self.segment(key),
            _ => None,
        }
    }
}

/// A shape's prisms moved with it.
pub(crate) fn moved(prisms: &[Arc<Prism>], transform: &Transform) -> Vec<Arc<Prism>> {
    prisms
        .iter()
        .map(|p| {
            Arc::new(Prism {
                feature: p.feature,
                frame: transform.apply_frame(&p.frame),
                regions: p.regions.clone(),
                direction: transform.apply_vector(p.direction),
                start: p.start,
                end: p.end,
            })
        })
        .collect()
}

/// A boolean's pieces with the prisms of the targets each comes from and
/// the tool's.
pub(crate) fn carried(
    mut output: BooleanOutput<MockShape>,
    targets: &[&MockShape],
    tool: &MockShape,
) -> BooleanOutput<MockShape> {
    for piece in &mut output.pieces {
        piece.shape.prisms = piece
            .sources
            .iter()
            .flat_map(|i| &targets[*i].prisms)
            .chain(&tool.prisms)
            .cloned()
            .collect();
    }
    output
}

fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
}

/// The shared corner of two line sides, in sketch coordinates.
fn corner(a: &SegmentGeometry, b: &SegmentGeometry) -> Option<[f64; 2]> {
    let (
        SegmentGeometry::Line { start: s1, end: e1 },
        SegmentGeometry::Line { start: s2, end: e2 },
    ) = (a, b)
    else {
        return None;
    };
    [*s1, *e1]
        .into_iter()
        .find(|p| close(*p, *s2) || close(*p, *e2))
}

/// The point of `surface` nearest to `near` and the outward normal there.
pub(crate) fn nearest_on(
    surface: &SurfaceGeometry,
    near: Vec3,
) -> Result<SurfacePoint, KernelError> {
    match *surface {
        SurfaceGeometry::Plane { origin, normal } => Ok(SurfacePoint {
            point: sub(near, scale(normal, dot(sub(near, origin), normal))),
            normal,
        }),
        SurfaceGeometry::Cylinder {
            origin,
            axis,
            radius,
        } => {
            let on_axis = add(origin, scale(axis, dot(sub(near, origin), axis)));
            let out = unit(sub(near, on_axis)).ok_or_else(|| KernelError::failed("on the axis"))?;
            Ok(SurfacePoint {
                point: add(on_axis, scale(out, radius)),
                normal: out,
            })
        }
        // The nearest point of the generator in the half-plane of `near`.
        SurfaceGeometry::Cone {
            origin,
            axis,
            radius,
            half_angle,
        } => {
            let from = sub(near, origin);
            let out = unit(sub(from, scale(axis, dot(from, axis))))
                .ok_or_else(|| KernelError::failed("on the axis"))?;
            let (sin, cos) = half_angle.sin_cos();
            let start = add(origin, scale(out, radius));
            let along = add(scale(axis, cos), scale(out, sin));
            Ok(SurfacePoint {
                point: add(start, scale(along, dot(sub(near, start), along))),
                normal: sub(scale(out, cos), scale(axis, sin)),
            })
        }
        SurfaceGeometry::Sphere { center, radius } => {
            let out =
                unit(sub(near, center)).ok_or_else(|| KernelError::failed("at the centre"))?;
            Ok(SurfacePoint {
                point: add(center, scale(out, radius)),
                normal: out,
            })
        }
        _ => Err(KernelError::failed("no geometry")),
    }
}

/// The point at `at` along `curve` and the tangent there.
pub(crate) fn along(curve: &CurveGeometry, at: PathParameter) -> Result<PathPoint, KernelError> {
    match *curve {
        CurveGeometry::Line { start, end } => {
            let length = norm(sub(end, start));
            let tangent = unit(sub(end, start)).expect("a line");
            let along = match at {
                PathParameter::Fraction(f) => f * length,
                PathParameter::Length(l) => l,
                PathParameter::Near(p) => dot(sub(p, start), tangent).clamp(0.0, length),
            };
            Ok(PathPoint {
                point: add(start, scale(tangent, along)),
                tangent,
            })
        }
        CurveGeometry::Circle {
            center,
            normal,
            radius,
            start,
            ..
        } => {
            let x = unit(sub(start, center)).expect("a circle");
            let y = cross(normal, x);
            let angle = match at {
                PathParameter::Fraction(f) => f * std::f64::consts::TAU,
                PathParameter::Length(l) => l / radius,
                PathParameter::Near(p) => {
                    let v = sub(p, center);
                    dot(v, y).atan2(dot(v, x))
                }
            };
            let (sin, cos) = angle.sin_cos();
            Ok(PathPoint {
                point: add(center, scale(add(scale(x, cos), scale(y, sin)), radius)),
                tangent: add(scale(x, -sin), scale(y, cos)),
            })
        }
        CurveGeometry::Other { .. } => Err(KernelError::failed("no geometry")),
    }
}

/// The volume, area and centre of the shape's bounding box, its mass by
/// `density`, and a moment of inertia as large as the mass about any axis.
pub(crate) fn physical_properties(
    shape: &MockShape,
    density: f64,
) -> Result<PhysicalProperties, KernelError> {
    let bounds = shape
        .bounds
        .ok_or_else(|| KernelError::failed("no bounds"))?;
    let size: Vec3 = std::array::from_fn(|i| bounds.max[i] - bounds.min[i]);
    let volume = size[0] * size[1] * size[2];
    // g/cm³ × mm³: 1 cm³ = 1000 mm³, 1 kg = 1000 g.
    let mass = volume * density * 1e-6;
    Ok(PhysicalProperties {
        volume,
        area: 2.0 * (size[0] * size[1] + size[1] * size[2] + size[0] * size[2]),
        mass,
        center_of_mass: std::array::from_fn(|i| (bounds.max[i] + bounds.min[i]) / 2.0),
        inertia: [[mass, 0.0, 0.0], [0.0, mass, 0.0], [0.0, 0.0, mass]],
        principal_moments: [mass; 3],
        principal_axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    })
}

impl MockKernel {
    /// The prisms a shape extruded by `spec` is made of: that one, with
    /// [`MockKernel::prism_geometry`], else none.
    pub(crate) fn prisms_of(&self, spec: &ExtrudeSpec<'_>) -> Vec<Arc<Prism>> {
        if self.prism_geometry.get().is_none() {
            return Vec::new();
        }
        vec![Arc::new(Prism {
            feature: spec.feature,
            frame: spec.frame,
            regions: spec.regions.to_vec(),
            direction: spec.direction,
            start: spec.start,
            end: spec.end,
        })]
    }

    /// The prism a face of the shape was made by.
    fn prism<'a>(&self, shape: &'a MockShape, face: &FaceName) -> Result<&'a Prism, KernelError> {
        if self.count_faces(shape, face)? == 0 {
            return Err(KernelError::failed(format!("the body has no face {face}")));
        }
        shape
            .prisms
            .iter()
            .find(|p| p.feature == face.feature)
            .map(|p| &**p)
            .ok_or_else(|| KernelError::failed(format!("no geometry for {face}")))
    }

    /// The surface of a prism's face, the round sides as `reading` says.
    pub(crate) fn prism_surface(
        &self,
        reading: PrismGeometry,
        shape: &MockShape,
        face: &FaceName,
    ) -> Result<SurfaceGeometry, KernelError> {
        let prism = self.prism(shape, face)?;
        let plane = |point: Vec3, normal: Vec3| {
            let normal = unit(normal).expect("a normal");
            SurfaceGeometry::Plane {
                origin: scale(normal, dot(point, normal)),
                normal,
            }
        };
        if let Some(offset) = prism.cap(face) {
            let normal = if face.role == "end" {
                prism.direction
            } else {
                scale(prism.direction, -1.0)
            };
            return Ok(plane(prism.at([0.0, 0.0], offset), normal));
        }
        match prism.side(face) {
            // Loops run counter-clockwise about the sketch normal.
            Some(SegmentGeometry::Line { start, end }) => {
                let along = sub(prism.frame.point(*end), prism.frame.point(*start));
                Ok(plane(
                    prism.frame.point(*start),
                    cross(along, prism.frame.normal()),
                ))
            }
            Some(SegmentGeometry::Circle { center, radius, .. }) => {
                let origin = prism.at(*center, (prism.start + prism.end) / 2.0);
                let axis = prism.frame.normal();
                if reading.sphere {
                    return Ok(SurfaceGeometry::Sphere {
                        center: origin,
                        radius: *radius,
                    });
                }
                Ok(match reading.cone {
                    Some(half_angle) => SurfaceGeometry::Cone {
                        origin,
                        axis,
                        radius: *radius,
                        half_angle,
                    },
                    None => SurfaceGeometry::Cylinder {
                        origin,
                        axis,
                        radius: *radius,
                    },
                })
            }
            _ => Ok(SurfaceGeometry::Other {
                kind: "other".to_owned(),
            }),
        }
    }

    /// The curve of a prism's edge.
    pub(crate) fn prism_curve(
        &self,
        shape: &MockShape,
        edge: &EdgeName,
    ) -> Result<CurveGeometry, KernelError> {
        match self.count_edges(shape, edge) {
            0 => return Err(KernelError::failed(format!("the body has no edge {edge}"))),
            1 => {}
            n => return Err(KernelError::failed(format!("{edge} names {n} edges"))),
        }
        let [a, b] = edge.faces();
        let prism = self.prism(shape, a)?;
        let (cap, side) = match (prism.cap(a), prism.cap(b)) {
            (Some(offset), None) => (Some(offset), b),
            (None, Some(offset)) => (Some(offset), a),
            _ => (None, a),
        };
        let geometry = prism
            .side(side)
            .ok_or_else(|| KernelError::failed(format!("no geometry for {edge}")))?;
        match (cap, geometry) {
            (Some(offset), SegmentGeometry::Line { start, end }) => Ok(CurveGeometry::Line {
                start: prism.at(*start, offset),
                end: prism.at(*end, offset),
            }),
            (Some(offset), SegmentGeometry::Circle { center, radius, .. }) => {
                let start = prism.at([center[0] + radius, center[1]], offset);
                Ok(CurveGeometry::Circle {
                    center: prism.at(*center, offset),
                    normal: prism.frame.normal(),
                    radius: *radius,
                    start,
                    end: start,
                })
            }
            (None, SegmentGeometry::Circle { center, radius, .. }) => {
                // The seam of the cylinder.
                let at = [center[0] + radius, center[1]];
                Ok(CurveGeometry::Line {
                    start: prism.at(at, prism.start),
                    end: prism.at(at, prism.end),
                })
            }
            (None, first) => {
                let second = prism.side(b).expect("a side");
                let corner = corner(first, second)
                    .ok_or_else(|| KernelError::failed(format!("{edge} has no corner")))?;
                Ok(CurveGeometry::Line {
                    start: prism.at(corner, prism.start),
                    end: prism.at(corner, prism.end),
                })
            }
            _ => Err(KernelError::failed(format!("no geometry for {edge}"))),
        }
    }

    /// A prism's corner.
    pub(crate) fn prism_corner(
        &self,
        shape: &MockShape,
        vertex: &VertexName,
    ) -> Result<Vec3, KernelError> {
        let faces = vertex.faces();
        let prism = self.prism(shape, &faces[0])?;
        let offset = faces
            .iter()
            .find_map(|f| prism.cap(f))
            .ok_or_else(|| KernelError::failed(format!("{vertex} has no cap")))?;
        let sides: Vec<&SegmentGeometry> = faces.iter().filter_map(|f| prism.side(f)).collect();
        let [first, second] = sides[..] else {
            return Err(KernelError::failed(format!("{vertex} is not a corner")));
        };
        let corner = corner(first, second)
            .ok_or_else(|| KernelError::failed(format!("{vertex} has no corner")))?;
        Ok(prism.at(corner, offset))
    }

    /// The point at `at` along a path of one of a prism's edges.
    pub(crate) fn prism_path_point(
        &self,
        shape: &MockShape,
        edges: &[EdgeName],
        at: PathParameter,
    ) -> Result<PathPoint, KernelError> {
        let [edge] = edges else {
            return Err(KernelError::failed("paths of one edge only"));
        };
        along(&self.prism_curve(shape, edge)?, at)
    }
}
